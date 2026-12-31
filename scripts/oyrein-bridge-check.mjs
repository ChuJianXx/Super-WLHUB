/* Offline bridge protocol checks. Uses a real browser engine and a fake parent
 * host invoke; no HID device, Tauri runtime or hardware write is involved. */
import { chromium } from "playwright-core";
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import path from "node:path";

const EDGE = process.env.HUAN_EDGE || "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const bridge = await readFile(path.resolve("public/oyrein/bridge.js"));
const checks = [];
const failures = [];
function check(name, condition, detail = "") {
  checks.push({ name, ok: Boolean(condition), detail });
  if (!condition) failures.push(`${name}${detail ? `: ${detail}` : ""}`);
}

const parentHtml = `<!doctype html><meta charset="utf-8"><body><iframe id="frame" src="/frame"></iframe><script>
window.__parentCalls = [];
window.__parentList = [
  { id: "373e:0085:mouse", vendorId: 0x373e, productId: 0x0085, endpoint: "Mouse" },
  { id: "373e:0086:receiver", vendorId: 0x373e, productId: 0x0086, endpoint: "Receiver" },
];
window.__parentMode = { open: "ok", receive: "ok", choose: "mouse", delay: 0 };
window.__reply = Array.from({ length: 64 }, (_, i) => i);
window.__TAURI_INTERNALS__ = { invoke: async (command, args = {}) => {
  window.__parentCalls.push({ command, args });
  if (window.__parentMode.delay) await new Promise((resolve) => setTimeout(resolve, window.__parentMode.delay));
  if (command === "cmd_oyrein_interfaces") return window.__parentList.map((item) => ({ ...item, endpoint: undefined }));
  if (command === "cmd_oyrein_open") {
    if (window.__parentMode.open === "fail") throw new Error("device is busy");
    if (!window.__parentList.some((item) => item.id === args.id)) throw new Error("interface gone");
    return 41;
  }
  if (command === "cmd_oyrein_receive") {
    if (window.__parentMode.receive === "length") return [1, 2, 3];
    if (window.__parentMode.receive === "fail") throw new Error("transfer failed");
    return window.__reply.slice();
  }
  if (command === "cmd_oyrein_close" || command === "cmd_oyrein_send") return null;
  throw new Error("unexpected invoke " + command);
} };
window.addEventListener("message", (event) => {
  if (event.source !== document.querySelector("#frame").contentWindow) return;
  const message = event.data;
  if (!message || message.source !== "wlhub-oyrein-page") return;
  if (message.kind === "ready") {
    event.source.postMessage({ source: "wlhub-oyrein-host", kind: "init", active: window.__hostActive !== false }, "*");
    return;
  }
  if (message.kind !== "rpc") return;
  const reply = (payload) => event.source.postMessage({ source: "wlhub-oyrein-host", kind: "rpc-result", id: message.id, ...payload }, "*");
  if (message.method === "choose") {
    window.__choices = message.params.interfaces;
    const mode = window.__parentMode.choose;
    if (mode === "cancel") reply({ ok: true, value: null });
    else if (mode === "reject") reply({ ok: false, error: "selection cancelled" });
    else reply({ ok: true, value: window.__choices.find((item) => item.id.includes(mode))?.id ?? null });
    return;
  }
  if (message.method === "open-external") {
    window.__opened = window.__opened || [];
    window.__opened.push(message.params);
    reply({ ok: true, value: null });
    return;
  }
  const p = message.method === "invoke"
    ? window.__TAURI_INTERNALS__.invoke(message.params.command, message.params.args)
    : Promise.reject(new Error("unsupported"));
  p.then((value) => reply({ ok: true, value }), (error) => reply({ ok: false, error: error.message }));
});
</script>`;
const frameHtml = `<!doctype html><meta charset="utf-8"><body>
<a id="gh" href="https://github.com/Nuitfanee/superoyrein" target="_blank" rel="noopener noreferrer">GitHub</a>
<a id="cloud" href="https://wwbwg.lanzouv.com/b0szcm9he">Cloud</a>
<script src="/bridge.js"></script>
<script>
window.__cloudClicks = 0;
document.getElementById("cloud").addEventListener("click", (e) => {
  e.preventDefault();
  window.__cloudClicks++;
});
window.__alerts = [];
window.alert = (text) => window.__alerts.push(String(text));
</script></body>`;
const server = createServer((req, res) => {
  if (req.url === "/bridge.js") {
    res.writeHead(200, { "content-type": "text/javascript" });
    res.end(bridge);
  } else {
    res.writeHead(200, { "content-type": "text/html" });
    res.end(req.url === "/frame" ? frameHtml : parentHtml);
  }
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const base = `http://127.0.0.1:${server.address().port}`;
const browser = await chromium.launch({ executablePath: EDGE, headless: true, args: ["--disable-gpu", "--no-sandbox"] });
try {
  const page = await browser.newPage();
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
  await page.goto(`${base}/parent`);
  for (let i = 0; i < 100; i++) {
    if (await page.evaluate(() => document.querySelector("#frame").contentWindow.__OYREIN_LOCAL_HID_MANAGER__ !== undefined)) break;
    if (i === 99) {
      console.log(JSON.stringify({ checks, errors, frameUrl: await page.evaluate(() => document.querySelector("#frame").contentWindow.location.href) }, null, 2));
      process.exitCode = 1;
      throw new Error("Bridge did not start in the frame");
    }
    await page.waitForTimeout(50);
  }
  await page.evaluate(async () => {
    const w = document.querySelector("#frame").contentWindow;
    await w.__OYREIN_LOCAL_HID_MANAGER__.getDevices();
  });
  const listed = await page.evaluate(async () => {
    const w = document.querySelector("#frame").contentWindow;
    const list = await w.navigator.hid.getDevices();
    return list.map((d) => ({
      id: d.id, name: d.name, vendorId: d.vendorId, productId: d.productId,
      collections: d.collections, opened: d.opened,
    }));
  });
  check("exactly two pinned VID endpoints listed", listed.length === 2 && listed.every((d) => d.vendorId === 0x373e && [0x85, 0x86].includes(d.productId)), JSON.stringify(listed));
  check("descriptor is one Feature report ID 0 of 64 bytes and no Input", listed.every((d) => d.collections.length === 1 && d.collections[0].featureReports.length === 1 && d.collections[0].featureReports[0].reportId === 0 && d.collections[0].featureReports[0].items[0].reportSize === 8 && d.collections[0].featureReports[0].items[0].reportCount === 64 && !(d.collections[0].inputReports?.length)));
  const tokenOperations = await page.evaluate(async () => {
    const w = document.querySelector("#frame").contentWindow;
    const devices = await w.navigator.hid.getDevices();
    const receiver = devices.find((d) => d.productId === 0x86);
    const report = new Uint8Array(64); report[6] = 2;
    const out = {};
    try { await receiver.sendFeatureReport(0, report); out.closedSend = "accepted"; } catch { out.closedSend = "rejected"; }
    await receiver.open(); await receiver.open();
    out.opened = receiver.opened;
    out.openCalls = window.__parentCalls.filter((c) => c.command === "cmd_oyrein_open").length;
    const bad = [];
    for (const [rid, bytes] of [[1, report], [0, report.slice(0, 63)]]) {
      try { await receiver.sendFeatureReport(rid, bytes); bad.push("accepted"); } catch { bad.push("rejected"); }
    }
    out.badSends = bad;
    await receiver.sendFeatureReport(0, report);
    out.sent = window.__parentCalls.filter((c) => c.command === "cmd_oyrein_send").at(-1)?.args;
    const reply = await receiver.receiveFeatureReport(0);
    out.replyType = reply instanceof DataView || reply instanceof w.DataView || reply.constructor?.name === "DataView";
    out.reply = Array.from(new Uint8Array(reply.buffer, reply.byteOffset, reply.byteLength));
    window.__parentMode.receive = "length";
    try { await receiver.receiveFeatureReport(0); out.short = "accepted"; } catch { out.short = "rejected"; }
    window.__parentMode.receive = "fail";
    try { await receiver.receiveFeatureReport(0); out.failed = "accepted"; } catch (e) { out.failed = e.message; }
    window.__parentMode.receive = "ok";
    await receiver.close();
    out.closedAfter = receiver.opened;
    const closedToken = window.__parentCalls.filter((c) => c.command === "cmd_oyrein_close").at(-1)?.args.token;
    try { await receiver.sendFeatureReport(0, report); out.illegalWrite = "accepted"; } catch { out.illegalWrite = "rejected"; }
    out.closedToken = closedToken;
    return out;
  });
  check("closed device refuses send; second open reuses token", tokenOperations.closedSend === "rejected" && tokenOperations.openCalls === 1 && tokenOperations.opened);
  check("wrong report ID or length rejected before invoke", JSON.stringify(tokenOperations.badSends) === '["rejected","rejected"]');
  check("64-byte send forwarded once", tokenOperations.sent?.report?.length === 64 && tokenOperations.sent?.token === 41 && tokenOperations.sent.report[6] === 2);
  check("receive is ArrayBufferView with exact reply bytes", tokenOperations.replyType && tokenOperations.reply?.length === 64 && tokenOperations.reply[63] === 63 && tokenOperations.reply[6] === 6);
  check("invalid report reply length or transfer error rejects", tokenOperations.short === "rejected" && tokenOperations.failed?.includes("transfer failed"));
  check("close revokes local send and calls backend", tokenOperations.closedAfter === false && tokenOperations.closedToken === 41 && tokenOperations.illegalWrite === "rejected");

  const selection = await page.evaluate(async () => {
    const w = document.querySelector("#frame").contentWindow;
    const mouse = await w.navigator.hid.requestDevice({ filters: [{ vendorId: 0x373e, productId: 0x85 }] });
    window.__parentMode.choose = "receiver";
    const chosen = await w.navigator.hid.requestDevice({ filters: [{ vendorId: 0x373e, productId: 0x85 }, { vendorId: 0x373e, productId: 0x86 }] });
    window.__parentMode.choose = "cancel";
    const cancelled = await w.navigator.hid.requestDevice({ filters: [{ vendorId: 0x373e, productId: 0x85 }, { vendorId: 0x373e, productId: 0x86 }] });
    window.__parentMode.choose = "reject";
    let rejected = false;
    try { await w.navigator.hid.requestDevice({ filters: [{ vendorId: 0x373e, productId: 0x85 }, { vendorId: 0x373e, productId: 0x86 }] }); } catch { rejected = true; }
    let noMatch = 0;
    try { noMatch = (await w.navigator.hid.requestDevice({ filters: [{ vendorId: 0x1234, productId: 0x85 }] })).length; } catch { noMatch = -1; }
    return { mouse: mouse.length, chosen: chosen.map((d) => d.id), choices: window.__choices.map((x) => x.name), cancelled: cancelled.length, rejected, noMatch };
  });
  check("single matching endpoint does not prompt", selection.mouse === 1);
  check("two matching endpoints open chooser and return only selected opaque id", selection.chosen?.length === 1 && selection.chosen[0].includes("receiver") && selection.choices?.length === 2, JSON.stringify(selection));
  check("cancellation returns empty list, host failure rejects, nonmatching filter NotFound", selection.cancelled === 0 && selection.rejected && selection.noMatch === -1, JSON.stringify(selection));

  await page.evaluate(() => document.querySelector("#frame").contentDocument.defaultView.postMessage(
    { source: "wlhub-oyrein-host", kind: "active", active: false }, "*"));
  // Above postMessage is sent to itself; deliver from parent as the real host does.
  const inactive = await page.evaluate(async () => {
    const f = document.querySelector("#frame");
    f.contentWindow.postMessage({ source: "wlhub-oyrein-host", kind: "active", active: false }, "*");
    await new Promise((resolve) => setTimeout(resolve, 30));
    const before = window.__parentCalls.length;
    const list = await f.contentWindow.navigator.hid.getDevices();
    await new Promise((resolve) => setTimeout(resolve, 1350));
    return { list: list.length, focus: f.contentDocument.hasFocus(), callsAfter: window.__parentCalls.length - before };
  });
  check("inactive host hides devices, clears virtual focus and stops discovery", inactive.list === 0 && inactive.focus === false && inactive.callsAfter === 0, JSON.stringify(inactive));
  const resumed = await page.evaluate(async () => {
    const f = document.querySelector("#frame");
    f.contentWindow.postMessage({ source: "wlhub-oyrein-host", kind: "active", active: true }, "*");
    await new Promise((resolve) => setTimeout(resolve, 50));
    return { list: (await f.contentWindow.navigator.hid.getDevices()).length, focus: f.contentDocument.hasFocus() };
  });
  check("returning to host resumes focus and interface listing", resumed.list === 2 && resumed.focus, JSON.stringify(resumed));

  const hotplug = await page.evaluate(async () => {
    const w = document.querySelector("#frame").contentWindow;
    const events = [];
    const onConnect = (e) => events.push(`+${e.device.productId}`);
    const onDisconnect = (e) => events.push(`-${e.device.productId}`);
    w.navigator.hid.addEventListener("connect", onConnect);
    w.navigator.hid.addEventListener("disconnect", onDisconnect);
    window.__parentList = window.__parentList.filter((item) => item.productId !== 0x86);
    await w.navigator.hid.getDevices();
    window.__parentList.push({ id: "373e:0086:receiver2", vendorId: 0x373e, productId: 0x0086, endpoint: "Receiver" });
    const list = await w.navigator.hid.getDevices();
    // The previous receiver token was never manually closed; its close event
    // must reach the original page so it invokes backend close for that token.
    w.navigator.hid.removeEventListener("connect", onConnect);
    w.navigator.hid.removeEventListener("disconnect", onDisconnect);
    return { events, ids: list.map((d) => d.id) };
  });
  check("hot-unplug/return emits disconnect/connect and doesn't reuse ID", hotplug.events.includes("-134") && hotplug.events.filter((e) => e === "+134").length === 1 && hotplug.ids.includes("373e:0086:receiver2"), JSON.stringify(hotplug));
  check("no uncaught page errors in bridge fixture", errors.length === 0, errors.join("\n"));

  // External links: GitHub (target=_blank) and the cloud-drive handler.
  const external = await page.evaluate(async () => {
    const f = document.querySelector("#frame");
    const w = f.contentWindow;
    const d = f.contentDocument;
    window.__opened = [];
    w.__alerts = [];
    // Permission-granting clipboard API in this headless fake origin.
    if (!navigator.clipboard) {
      Object.defineProperty(navigator, "clipboard", { value: { writeText: async () => {} } });
    }
    let copied = null;
    try {
      Object.defineProperty(w.navigator, "clipboard", {
        configurable: true,
        value: { writeText: async (text) => { copied = text; } },
      });
    } catch {}
    d.getElementById("gh").click();
    await new Promise((r) => setTimeout(r, 80));
    const afterGh = { url: w.location.href, opened: (window.__opened || []).slice() };
    d.getElementById("cloud").click();
    await new Promise((r) => setTimeout(r, 160));
    const afterCloud = { url: w.location.href, opened: (window.__opened || []).slice(), copied, alerts: (w.__alerts || []).slice(), cloudClicks: w.__cloudClicks };
    return { afterGh, afterCloud, frameUrl: f.getAttribute("src") };
  });
  check("GitHub link opens host external action without navigating iframe",
    external.afterGh.opened.length === 1 && external.afterGh.opened[0].url === "https://github.com/Nuitfanee/superoyrein" && !external.afterGh.url.includes("github.com"),
    external.afterGh);
  check("cloud link copies 1234, shows original-style notice and opens host without navigating iframe",
    external.afterCloud.copied === "1234"
      && external.afterCloud.alerts.some((text) => /云盘提取码 1234|Access code 1234/.test(text))
      && external.afterCloud.opened.some((item) => item.url === "https://wwbwg.lanzouv.com/b0szcm9he")
      && !external.afterCloud.url.includes("lanzouv.com")
      && external.afterCloud.cloudClicks === 0,
    external.afterCloud);

  // Standalone page without the desktop bridge must keep native WebHID.
  const standalone = await browser.newPage();
  await standalone.addInitScript(() => {
    window.__nativeHid = { sentinel: "native", getDevices: async () => [] };
    Object.defineProperty(navigator, "hid", { configurable: true, value: window.__nativeHid });
  });
  await standalone.goto(`${base}/bridge.js`, { waitUntil: "domcontentloaded" }).catch(() => {});
  // Navigate to a blank same-origin HTML shell then inject bridge bytes as a classic script.
  await standalone.setContent("<!doctype html><body></body>");
  await standalone.addScriptTag({ content: bridge.toString("utf8") });
  const native = await standalone.evaluate(() => ({ same: navigator.hid === window.__nativeHid, noHook: window.__OYREIN_LOCAL_HID_MANAGER__ === undefined }));
  check("regular browser preserves native WebHID object and installs no hook", native.same && native.noHook);
  await standalone.close();

  console.log(JSON.stringify({ checks, failures }, null, 2));
  process.exitCode = failures.length ? 1 : 0;
} finally {
  await browser.close();
  await new Promise((resolve) => server.close(resolve));
}
