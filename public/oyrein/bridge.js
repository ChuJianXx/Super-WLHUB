/* Super WLHUB local WebHID bridge for the pinned SuperOyrein page.
 *
 * The page remains unmodified in its UI and protocol layers. This classic
 * script replaces only the browser WebHID transport with opaque, one-shot
 * interface capabilities owned by the Rust service. It never impersonates an
 * acknowledgement: a bounded receive with no device reply returns the neutral
 * all-zero frame, and the pinned exchange decides its own timeout/retry policy.
 */
(function oyreinLocalWebHid(global) {
  "use strict";
  const embedded = global.parent !== global;
  const internals = global.__TAURI_INTERNALS__;
  // Same-origin embeds route every narrow HID/chooser request through the
  // host page. This does not depend on the webview injecting Tauri's own
  // initialization script into child frames. A standalone page keeps native
  // WebHID when no local desktop transport exists.
  if (!embedded && (!internals || typeof internals.invoke !== "function")) return;
  if (embedded && typeof global.parent.postMessage !== "function") return;
  const VENDOR = 0x373e;
  const WIRED = 0x0085;
  const RECEIVER = 0x0086;
  const devices = new Map();
  const listeners = { connect: new Set(), disconnect: new Set() };
  let refreshTail = Promise.resolve();
  let refreshTimer = 0;
  let started = false;
  let visible = true;
  let hostActive = !embedded;
  let hostTransport = !embedded;
  let rpcSequence = 0;
  const rpcPending = new Map();
  let hostReadyResolve = () => {};
  const waitForHost = embedded ? new Promise((resolve) => { hostReadyResolve = resolve; }) : Promise.resolve();
  let hostTimer;
  let readyTimer;

  function postToHost(message) {
    global.parent.postMessage({ source: "wlhub-oyrein-page", ...message }, global.location.origin);
  }
  function rpc(method, params) {
    if (!hostTransport) return Promise.reject(new Error("The local PONG ZERO host is unavailable."));
    return new Promise((resolve, reject) => {
      const id = ++rpcSequence;
      rpcPending.set(id, { resolve, reject });
      postToHost({ kind: "rpc", id, method, params });
    });
  }
  function invoke(command, args) {
    if (embedded) return rpc("invoke", { command, args });
    return internals.invoke(command, args);
  }
  try {
    Object.defineProperty(document, "hasFocus", {
      configurable: true,
      value: () => hostActive && !document.hidden,
    });
  } catch { /* page remains operable if a host wraps hasFocus differently */ }

  class LocalHidDevice extends EventTarget {
    constructor(info) {
      super();
      this.__info = info;
      this.id = info.id;
      this.vendorId = info.vendorId;
      this.productId = info.productId;
      this.name = info.productId === RECEIVER ? "PONG ZERO 2.4GHz Receiver" : "PONG ZERO USB";
      this.productName = this.name;
      // Positive collection with exactly one Feature Report ID 0, 64 bytes.
      // Deliberately NO inputReports: the original page only uses Feature
      // reports here and an invented input collection would alter its flow.
      this.collections = [{
        usagePage: 0xffff,
        usage: 0,
        type: 1,
        children: [],
        featureReports: [{
          reportId: 0,
          reportType: "feature",
          items: [{ reportSize: 8, reportCount: 64 }],
        }],
      }];
      this.opened = false;
      this.__token = 0;
      this.__closing = Promise.resolve();
    }

    async open() {
      if (this.opened) return;
      if (this.__closing) await this.__closing;
      if (!devices.has(this.id)) throw new Error("The PONG ZERO interface is no longer available.");
      const token = await invoke("cmd_oyrein_open", { id: this.id });
      if (!devices.has(this.id)) {
        await invoke("cmd_oyrein_close", { token }).catch(() => {});
        throw new Error("The PONG ZERO interface is no longer available.");
      }
      this.__token = token;
      this.opened = true;
    }

    async close() {
      this.opened = false;
      const token = this.__token;
      this.__token = 0;
      if (token) await invoke("cmd_oyrein_close", { token }).catch(() => {});
    }

    async sendFeatureReport(reportId, data) {
      if (reportId !== 0) throw new Error("Only Feature report ID 0 is supported.");
      if (!this.opened || !this.__token) throw new Error("The PONG ZERO interface is closed.");
      if (!data || data.length !== 64) throw new Error("A Feature report must contain 64 bytes.");
      await invoke("cmd_oyrein_send", { token: this.__token, report: Array.from(data) });
    }

    async receiveFeatureReport(reportId) {
      if (reportId !== 0) throw new Error("Only Feature report ID 0 is supported.");
      if (!this.opened || !this.__token) throw new Error("The PONG ZERO interface is closed.");
      const reply = await invoke("cmd_oyrein_receive", { token: this.__token });
      if (!Array.isArray(reply) || reply.length !== 64) {
        throw new Error("Invalid PONG ZERO Feature report length.");
      }
      // The original driver requires an ArrayBufferView, not a bare ArrayBuffer.
      return new DataView(Uint8Array.from(reply).buffer);
    }
  }

  function allowed(info, filters) {
    if (!info || info.vendorId !== VENDOR) return false;
    if (info.productId !== WIRED && info.productId !== RECEIVER) return false;
    if (!Array.isArray(filters) || filters.length === 0) return true;
    return filters.some((filter) => {
      if (!filter || typeof filter !== "object") return false;
      if ("vendorId" in filter && filter.vendorId !== info.vendorId) return false;
      if ("productId" in filter && filter.productId !== info.productId) return false;
      if (Number.isInteger(filter.usagePage) && filter.usagePage !== 0xffff) return false;
      if (Number.isInteger(filter.usage) && filter.usage !== 0) return false;
      return true;
    });
  }

  function emit(type, device) {
    for (const listener of Array.from(listeners[type])) {
      try { listener({ type, device }); } catch { /* page listener errors are its own */ }
    }
  }

  function initializeMetadata() {
    if (started) return;
    started = true;
    const begin = () => { if (visible && hostActive) refresh(); };
    if (visible && hostActive) begin();
    refreshTimer = global.setInterval(begin, 1200);
    document.addEventListener("visibilitychange", () => {
      visible = !document.hidden;
      if (visible) refresh();
    });
    global.addEventListener("pagehide", () => {
      global.clearInterval(refreshTimer);
      global.clearInterval(readyTimer);
      for (const device of devices.values()) {
        if (device.__token) void device.close();
      }
      for (const waiter of rpcPending.values()) waiter.reject(new Error("The PONG ZERO page is closing."));
      rpcPending.clear();
    }, { once: true });
  }

  function sync(list) {
    if (!Array.isArray(list) || !visible || !hostActive) return Promise.resolve(Array.from(devices.values()));
    const incoming = new Map();
    for (const item of list) {
      if (!item || typeof item.id !== "string" || !allowed(item, [])) continue;
      incoming.set(item.id, item);
    }
    for (const [id, device] of Array.from(devices)) {
      if (!incoming.has(id)) {
        devices.delete(id);
        device.opened = false;
        device.dispatchEvent(new Event("close"));
        emit("disconnect", device);
      }
    }
    for (const [id, info] of incoming) {
      if (!devices.has(id)) {
        const device = new LocalHidDevice(info);
        devices.set(id, device);
        emit("connect", device);
      }
    }
    return Array.from(devices.values());
  }

  function refresh() {
    refreshTail = refreshTail.then(async () => {
      if (!visible || !hostActive) return Array.from(devices.values());
      const list = await invoke("cmd_oyrein_interfaces");
      return sync(list);
    }).catch(() => Array.from(devices.values()));
    return refreshTail;
  }

  async function getDevices() {
    initializeMetadata();
    if (embedded) await waitForHost;
    if (!hostActive) return [];
    return refresh();
  }

  async function requestDevice(options) {
    initializeMetadata();
    if (embedded) await waitForHost;
    if (!hostActive) throw new DOMException("The PONG ZERO page is not active.", "NotFoundError");
    const list = await refresh();
    const filters = options && Array.isArray(options.filters) ? options.filters : [];
    const matches = list.filter((device) => allowed(device.__info, filters));
    if (matches.length === 0) {
      throw new DOMException("No PONG ZERO interface matched.", "NotFoundError");
    }
    if (matches.length === 1) return matches;
    const described = matches.map((device) => ({
      id: device.id, productId: device.productId, name: device.name,
    }));
    const choice = embedded
      ? await rpc("choose", { interfaces: described })
      : typeof global.__OYREIN_CHOOSE_INTERFACE__ === "function"
        ? await global.__OYREIN_CHOOSE_INTERFACE__(described)
        : null;
    if (choice === null || choice === undefined) return [];
    return choice ? [matches.find((device) => device.id === choice) ?? matches[0]] : [];
  }

  const manager = {
    getDevices,
    requestDevice,
    addEventListener(type, listener) {
      if ((type === "connect" || type === "disconnect") && typeof listener === "function") {
        listeners[type].add(listener);
        initializeMetadata();
      }
    },
    removeEventListener(type, listener) {
      if (type === "connect" || type === "disconnect") listeners[type].delete(listener);
    },
  };
  global.__OYREIN_LOCAL_HID_MANAGER__ = manager;

  // External links in the pinned page use target="_blank" (GitHub, release
  // downloads) or the cloud-drive handler (which copies "1234" then calls
  // window.location.assign). A WebView child frame must never replace the
  // local page or open a second webview. Intercept only https destinations
  // belonging to this page, mirror the original copy-and-alert UX, and ask
  // the host to open the system browser.
  if (embedded) {
    global.document?.addEventListener("click", async (event) => {
      if (event.defaultPrevented || event.button !== 0) return;
      if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
      let target = null;
      try {
        target = event.target instanceof global.Element
          ? event.target.closest("a[href]")
          : null;
      } catch { return; }
      if (!target) return;
      const href = target.getAttribute("href") || "";
      if (!/^https?:\/\//i.test(href)) return;
      event.preventDefault();
      event.stopPropagation();
      // Stop the page's own location.assign() for the cloud link too; the
      // currentTarget click handler would otherwise navigate this frame.
      event.stopImmediatePropagation();
      // Match the host allowlist even before asking the parent; keep the
      // embedded page from navigating itself away from its local origin.
      let parsed;
      try { parsed = new URL(href, global.location.href); } catch { return; }
      const hostAllowed = parsed.protocol === "https:"
        && (parsed.hostname === "github.com"
          || parsed.hostname === "api.github.com"
          || parsed.hostname === "wwbwg.lanzouv.com");
      if (!hostAllowed) {
        return;
      }
      if (parsed.hostname === "wwbwg.lanzouv.com") {
        try {
          await global.navigator.clipboard.writeText("1234");
        } catch {
          global.alert(global.document?.documentElement?.lang === "en"
            ? "Could not copy the access code. Check clipboard permissions and try again."
            : "无法复制云盘提取码，请检查剪贴板权限后重试。");
          return;
        }
        global.alert(global.document?.documentElement?.lang === "en"
          ? "Access code 1234 was copied to your clipboard."
          : "云盘提取码 1234 已复制到剪贴板。");
      }
      const download = Boolean(target.hasAttribute("download"));
      void rpc("open-external", { url: parsed.toString(), download }).catch(() => {
        // If the host cannot open the system browser, keep the page intact and
        // surface a visible message rather than navigating the WebView.
        global.alert("无法打开系统浏览器：" + href);
      });
    }, true);
  }

  try {
    Object.defineProperty(global.navigator, "hid", {
      value: manager,
      configurable: true,
      enumerable: true,
    });
  } catch { /* `so()` explicitly uses the local manager fallback above */ }
  initializeMetadata();
  global.addEventListener("message", (event) => {
    if (event.source !== global.parent || event.origin !== global.location.origin) return;
    const message = event.data;
    if (!message || message.source !== "wlhub-oyrein-host") return;
    if (message.kind === "rpc-result" && rpcPending.has(message.id)) {
      const waiter = rpcPending.get(message.id);
      rpcPending.delete(message.id);
      if (message.ok) waiter.resolve(message.value);
      else waiter.reject(new Error(typeof message.error === "string" ? message.error : "PONG ZERO host request failed"));
      return;
    }
    if ((message.kind === "init" || message.kind === "active") && typeof message.active === "boolean") {
      if (message.kind === "init") {
        hostTransport = true;
        clearTimeout(hostTimer);
        clearInterval(readyTimer);
        hostReadyResolve();
      }
      const next = message.active;
      if (next === hostActive) return;
      hostActive = next;
      if (!hostActive) {
        // Stop the original page's focused-device polling and the discovery
        // timer without closing its UI session or modifying the UI state.
        global.dispatchEvent(new Event("blur"));
      } else {
        // Let the original driver rescan and refresh an idle device on return.
        global.dispatchEvent(new Event("focus"));
      }
    }
  });
  if (embedded) {
    hostTimer = global.setTimeout(hostReadyResolve, 2500);
    const announce = () => postToHost({ kind: "ready" });
    announce();
    readyTimer = global.setInterval(announce, 200);
  }
})(typeof window !== "undefined" ? window : globalThis);
