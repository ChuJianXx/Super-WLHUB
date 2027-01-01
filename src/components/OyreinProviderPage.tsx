import { useEffect, useRef, useState } from "react";
import "../styles/oyrein-provider.css";

/**
 * The original SuperOyrein configuration application is the UI for Oyrein's
 * device/config screens. This component only provides the local iframe host,
 * lifecycle, an optional native interface picker and an offline status shell.
 * The page itself is never redesigned or replaced by a React clone.
 */
type Props = {
  active: boolean;
};

type Choice = {
  id: string;
  productId: number;
  name: string;
};

declare global {
  interface Window {
    __OYREIN_CHOOSE_INTERFACE__?: (interfaces: Choice[]) => Promise<string | null>;
  }
}

const OYREIN_BRIDGE_COMMANDS = new Set([
  "cmd_oyrein_interfaces",
  "cmd_oyrein_open",
  "cmd_oyrein_close",
  "cmd_oyrein_send",
  "cmd_oyrein_receive",
]);

function hostInvoke(method: string, params: Record<string, unknown>): Promise<unknown> {
  const internals = (window as unknown as {
    __TAURI_INTERNALS__?: { invoke?: (command: string, args?: Record<string, unknown>) => Promise<unknown> };
  }).__TAURI_INTERNALS__;
  const invoke = internals?.invoke;
  if (typeof invoke !== "function") {
    return Promise.reject(new Error("本地由刃桥仅在桌面应用中可用"));
  }
  if (method === "choose") {
    return Promise.resolve(null);
  }
  if (method === "open-external") {
    const url = params.url;
    if (typeof url !== "string") return Promise.reject(new Error("由刃外部链接无效"));
    return invoke("cmd_oyrein_open_external", { url });
  }
  if (method !== "invoke") return Promise.reject(new Error("不支持的由刃桥请求"));
  const command = params.command;
  if (typeof command !== "string" || !OYREIN_BRIDGE_COMMANDS.has(command)) {
    return Promise.reject(new Error("不在白名单中的由刃桥命令"));
  }
  const args = (params.args && typeof params.args === "object" ? params.args : {}) as Record<string, unknown>;
  const keys = Object.keys(args);
  const only = (...allowed: string[]) => keys.every((key) => allowed.includes(key));
  const report = args.report;
  const valid = command === "cmd_oyrein_interfaces"
    ? keys.length === 0
    : command === "cmd_oyrein_open"
      ? only("id") && typeof args.id === "string"
      : command === "cmd_oyrein_close"
        ? only("token") && Number.isSafeInteger(args.token) && (args.token as number) > 0
        : command === "cmd_oyrein_send"
          ? only("token", "report")
            && Number.isSafeInteger(args.token) && (args.token as number) > 0
            && Array.isArray(report) && report.length === 64
            && report.every((byte) => Number.isInteger(byte) && byte >= 0 && byte <= 255)
          : only("token") && Number.isSafeInteger(args.token) && (args.token as number) > 0;
  if (!valid) return Promise.reject(new Error("由刃桥参数无效"));
  return invoke(command, args);
}

export function OyreinProviderPage({ active }: Props) {
  const frameRef = useRef<HTMLIFrameElement>(null);
  const [ready, setReady] = useState(false);
  const [choices, setChoices] = useState<Choice[] | null>(null);
  const activeRef = useRef(active);
  const choiceResolverRef = useRef<((id: string | null) => void) | null>(null);
  activeRef.current = active;

  useEffect(() => {
    const finishChoice = (id: string | null) => {
      const resolve = choiceResolverRef.current;
      choiceResolverRef.current = null;
      setChoices(null);
      resolve?.(id);
    };
    const listener = (event: MessageEvent) => {
      if (event.source !== frameRef.current?.contentWindow) return;
      if (event.origin !== window.location.origin) return;
      const message = event.data;
      if (!message || message.source !== "wlhub-oyrein-page") return;
      const reply = (payload: Record<string, unknown>) => {
        frameRef.current?.contentWindow?.postMessage(
          { source: "wlhub-oyrein-host", ...payload },
          window.location.origin,
        );
      };
      if (message.kind === "ready") {
        setReady(true);
        reply({ kind: "init", active: activeRef.current });
        return;
      }
      if (message.kind !== "rpc" || !Number.isSafeInteger(message.id) || typeof message.method !== "string") return;
      const id = message.id as number;
      if (message.method === "open-external") {
        const rawUrl = typeof message.params?.url === "string" ? message.params.url : "";
        let parsed: URL | null = null;
        try { parsed = new URL(rawUrl); } catch { parsed = null; }
        // The embedded original page only needs its own upstream links:
        // GitHub project / release pages and its documented cloud-drive
        // download. Refuse everything else (no file:, javascript:, data:).
        const allowed = Boolean(parsed
          && parsed.protocol === "https:"
          && (parsed.hostname === "github.com"
            || parsed.hostname === "api.github.com"
            || parsed.hostname === "wwbwg.lanzouv.com"));
        if (!allowed) {
          reply({ kind: "rpc-result", id, ok: false, error: "不支持的由刃外部链接" });
          return;
        }
        Promise.resolve().then(() => hostInvoke("open-external", { url: parsed!.toString() })).then(
          () => reply({ kind: "rpc-result", id, ok: true, value: null }),
          (error) => reply({ kind: "rpc-result", id, ok: false, error: error instanceof Error ? error.message : String(error) }),
        );
        return;
      }
      if (message.method === "choose") {
        const items = Array.isArray(message.params?.interfaces) ? message.params.interfaces : [];
        const valid = items.length >= 2 && items.length <= 8 && items.every((item: unknown) => {
          if (!item || typeof item !== "object") return false;
          const value = item as Record<string, unknown>;
          return typeof value.id === "string" && value.id.length > 0 && value.id.length <= 512
            && (value.productId === 0x0085 || value.productId === 0x0086)
            && typeof value.name === "string" && value.name.length <= 100;
        });
        if (!valid) {
          reply({ kind: "rpc-result", id, ok: false, error: "无效的接口选择请求" });
        } else {
          finishChoice(null);
          setChoices(items as Choice[]);
          choiceResolverRef.current = (selected: string | null) => {
            if (selected !== null && !items.some((item: Choice) => item.id === selected)) {
              reply({ kind: "rpc-result", id, ok: false, error: "所选接口已失效" });
              return;
            }
            reply({ kind: "rpc-result", id, ok: true, value: selected });
          };
        }
        return;
      }
      const params = message.params && typeof message.params === "object" ? message.params : {};
      Promise.resolve().then(() => hostInvoke(message.method, params)).then(
        (value) => reply({ kind: "rpc-result", id, ok: true, value }),
        (error) => reply({ kind: "rpc-result", id, ok: false, error: error instanceof Error ? error.message : String(error) }),
      );
    };
    window.addEventListener("message", listener);
    return () => {
      window.removeEventListener("message", listener);
      finishChoice(null);
    };
  }, []);

  useEffect(() => {
    if (!ready) return;
    frameRef.current?.contentWindow?.postMessage(
      { source: "wlhub-oyrein-host", kind: "active", active },
      window.location.origin,
    );
  }, [active, ready]);

  // Tell the Rust service as soon as the embedded page becomes visible, so
  // background probes never race the iframe's own HID exchanges. This is
  // intentionally independent of the iframe's ready handshake and is sent
  // only to the Rust service, never into the page.
  useEffect(() => {
    const invoke = (window as unknown as {
      __TAURI_INTERNALS__?: { invoke?: (command: string, args?: Record<string, unknown>) => Promise<unknown> };
    }).__TAURI_INTERNALS__?.invoke;
    if (typeof invoke !== "function") return;
    void invoke("cmd_oyrein_page_active", { active }).catch(() => {});
    return () => {
      // Unmounting (e.g. switching to HUAN or leaving the device view) must
      // not leave the manager permanently gated.
      if (active) void invoke("cmd_oyrein_page_active", { active: false }).catch(() => {});
    };
  }, [active]);

  // The host owns the iframe instance lifetime. A Hub view switch keeps the
  // iframe mounted (and its HID session/token valid). An actual unmount or
  // remount means the previous page instance is gone, so release any bridge
  // token it left behind before a fresh page tries to open the device.
  useEffect(() => {
    const invoke = (window as unknown as {
      __TAURI_INTERNALS__?: { invoke?: (command: string, args?: Record<string, unknown>) => Promise<unknown> };
    }).__TAURI_INTERNALS__?.invoke;
    if (typeof invoke !== "function") return;
    void invoke("cmd_oyrein_page_reset").catch(() => {});
    return () => {
      void invoke("cmd_oyrein_page_reset").catch(() => {});
    };
  }, []);

  const pick = (id: string | null) => {
    const resolve = choiceResolverRef.current;
    choiceResolverRef.current = null;
    setChoices(null);
    resolve?.(id);
  };

  return (
    <section className="oyrein-provider-page" aria-label="由刃 PONG ZERO 原站配置">
      <iframe
        ref={frameRef}
        title="由刃 PONG ZERO"
        src="/oyrein/index.html"
        allow="hid"
      />
      {choices && (
        <div className="oyrein-provider-choice-backdrop" role="presentation">
          <div className="panel oyrein-provider-choice" role="dialog" aria-modal="true" aria-label="选择由刃连接类型">
            <h2>选择由刃连接类型</h2>
            {choices.map((item) => (
              <button
                key={item.id}
                className="btn btn-secondary"
                type="button"
                onClick={() => pick(item.id)}
              >{item.name}</button>
            ))}
            <button className="btn btn-primary" type="button" onClick={() => pick(null)}>取消</button>
          </div>
        </div>
      )}
    </section>
  );
}
