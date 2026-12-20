import { MonitorSmartphone } from "lucide-react";
import { useEffect, useState } from "react";
import { api, errorMessage } from "../lib/api";
import type { LiveState, ReceiverState } from "../types";
import "../styles/user-receiver.css";
import { Switch, useToast } from "./ui";

/**
 * Receiver-level controls. The HID commands carry no profile id, so these
 * settings are shared by all three onboard profiles. Visibility is driven by
 * the model capability table; only models with a screen receiver qualify.
 */
export function ReceiverControls({ live }: { live?: LiveState }) {
  const { notify } = useToast();
  const [fetched, setFetched] = useState<LiveState | null>(null);
  const [state, setState] = useState<ReceiverState | null>(null);
  const [busy, setBusy] = useState<"lcd" | "mic" | null>(null);
  const current = live ?? fetched;
  const info = current?.devices.find((device) => device.id === current.selectedDeviceId) ?? null;
  const visible = Boolean(
    info?.capabilities.receiverState &&
    current?.device &&
    !info.sleeping &&
    (info.demo || current.device.connection === "receiver"),
  );
  const deviceId = current?.selectedDeviceId ?? null;

  useEffect(() => {
    if (live) return;
    let cancelled = false;
    void api.bootstrap().then((data) => { if (!cancelled) setFetched(data); }).catch(() => undefined);
    return () => { cancelled = true; };
  }, [live]);

  useEffect(() => {
    let cancelled = false;
    if (!visible || !deviceId) {
      setState(null);
      return () => { cancelled = true; };
    }
    void api.readReceiverState(deviceId).then((next) => {
      if (!cancelled) setState(next);
    }).catch((error) => {
      if (!cancelled) notify(errorMessage(error), "error");
    });
    return () => { cancelled = true; };
  }, [visible, deviceId]);

  if (!visible || !deviceId || !state) return null;

  const toggle = async (kind: "lcd" | "mic", enabled: boolean) => {
    setBusy(kind);
    try {
      setState(await api.setReceiverState(kind, enabled, deviceId));
    } catch (error) {
      notify(errorMessage(error), "error");
      try { setState(await api.readReceiverState(deviceId)); } catch { /* retain last read */ }
    } finally {
      setBusy(null);
    }
  };

  return (
    <section className="receiver-user-card panel">
      <header>
        <span className="receiver-user-icon"><MonitorSmartphone size={19} /></span>
        <div>
          <h3>接收器屏幕</h3>
          <p>三档配置共用 · {info?.displayName ?? "接收器"}</p>
        </div>
      </header>
      <div className="receiver-user-rows">
        <div>
          <span><b>屏幕显示</b><small>接收器图像模式</small></span>
          <Switch checked={Boolean(state.lcdEnabled)} onChange={(checked) => void toggle("lcd", checked)} disabled={busy !== null} label="接收器屏幕显示" />
        </div>
        <div>
          <span><b>麦克风</b><small>接收器音频状态</small></span>
          <Switch checked={Boolean(state.micEnabled)} onChange={(checked) => void toggle("mic", checked)} disabled={busy !== null} label="接收器麦克风" />
        </div>
      </div>
    </section>
  );
}
