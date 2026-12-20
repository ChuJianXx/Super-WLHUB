import { Image as ImageIcon, MonitorSmartphone, RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";
import { api, errorMessage } from "../lib/api";
import type { LiveState, ReceiverImagePreview, ReceiverState } from "../types";
import "../styles/user-receiver.css";
import { Switch, useToast } from "./ui";

/** Official WLX_HUAN/Screen/WL gallery, in the vendor img.json order. */
export const RECEIVER_PRESETS = [
  "WL16.gif", "WL1.gif", "WL2.gif", "WL3.gif", "WL4.gif", "WL5.gif", "WL6.gif", "WL7.gif",
  "WL8.gif", "WL9.gif", "WL10.gif", "WL11.gif", "WL12.gif", "WL13.gif", "WL14.gif", "WL15.gif",
  "WL17.gif", "WL18.gif", "WL19.gif", "WL20.gif", "WL21.gif", "WL22.gif", "WL23.gif", "WL24.png", "WL25.png",
] as const;

// Keep the slow (~tens of seconds) read-only image transfer out of page layout
// and reuse its result while the app stays open.
const previewCache = new Map<string, ReceiverImagePreview[]>();

function presetLabel(file: string) {
  return file.replace(/\.(gif|png)$/i, "");
}

/**
 * Receiver-level controls shared by all three onboard profiles. The shell is
 * rendered immediately for eligible devices; switches and image data fill in
 * asynchronously, so entering the page never pushes nearby cards around.
 */
export function ReceiverControls({ live }: { live?: LiveState }) {
  const { notify } = useToast();
  const [fetched, setFetched] = useState<LiveState | null>(null);
  const [state, setState] = useState<ReceiverState | null>(null);
  const [busy, setBusy] = useState<"lcd" | "mic" | null>(null);
  const [previews, setPreviews] = useState<ReceiverImagePreview[] | null>(null);
  const [previewError, setPreviewError] = useState<string | null>(null);
  const [previewReload, setPreviewReload] = useState(0);
  const [currentIndex, setCurrentIndex] = useState(0);
  const [presetFile, setPresetFile] = useState<string | null>(null);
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
    setState(null);
    setPreviews(null);
    setPreviewError(null);
    setCurrentIndex(0);
    setPresetFile(null);
    if (!visible || !deviceId) return () => { cancelled = true; };
    void api.readReceiverState(deviceId).then((next) => {
      if (!cancelled) setState(next);
    }).catch((error) => {
      if (!cancelled) {
        setState({ supported: false, connection: "receiver", lcdEnabled: null, micEnabled: null });
        notify(errorMessage(error), "error");
      }
    });
    return () => { cancelled = true; };
  }, [visible, deviceId]);

  useEffect(() => {
    let cancelled = false;
    if (!visible || !deviceId) return () => { cancelled = true; };
    const cached = previewReload === 0 ? previewCache.get(deviceId) : undefined;
    if (cached) {
      setPreviews(cached);
      setPreviewError(null);
      return () => { cancelled = true; };
    }
    setPreviews(null);
    setPreviewError(null);
    void api.readReceiverImagePreviews(deviceId).then((items) => {
      previewCache.set(deviceId, items);
      if (!cancelled) setPreviews(items);
    }).catch((error) => {
      const message = errorMessage(error);
      if (!cancelled && !message.includes("让路")) setPreviewError(message);
    });
    return () => { cancelled = true; };
  }, [visible, deviceId, previewReload]);

  if (!visible || !deviceId) return null;

  const toggle = async (kind: "lcd" | "mic", enabled: boolean) => {
    setBusy(kind);
    try {
      setState(await api.setReceiverState(kind, enabled, deviceId));
    } catch (error) {
      notify(errorMessage(error), "error");
      try { setState(await api.readReceiverState(deviceId)); } catch { /* retain last read */ }
    } finally {
      setBusy(null);
      // The long read-only transfer yields to a real control write and resumes
      // automatically once the switch has been confirmed.
      if (previews === null) setPreviewReload((value) => value + 1);
    }
  };

  const refreshPreviews = () => {
    previewCache.delete(deviceId);
    setPresetFile(null);
    setCurrentIndex(0);
    setPreviewReload((value) => value + 1);
  };

  const actual = previews?.[currentIndex] ?? previews?.[0] ?? null;
  const showingPreset = presetFile !== null;
  const previewSource = showingPreset ? `/receiver-presets/${presetFile}` : actual?.dataUrl ?? null;
  const previewTitle = showingPreset
    ? `官方预设 · ${presetLabel(presetFile)}`
    : actual ? `当前图片 · ${actual.width}×${actual.height}` : previewError ? "当前图片读取失败" : "正在读取当前图片…";
  const controlsReady = state !== null;

  return (
    <section className="receiver-user-card panel" aria-label="接收器屏幕">
      <header>
        <span className="receiver-user-icon"><MonitorSmartphone size={19} /></span>
        <div>
          <h3>接收器屏幕</h3>
          <p>三档配置共用 · {info?.displayName ?? "接收器"}</p>
        </div>
        <button type="button" className="receiver-refresh" aria-label="刷新接收器当前图片" title="刷新当前图片" onClick={refreshPreviews} disabled={previews === null && !previewError}>
          <RefreshCw size={14} className={previews === null && !previewError ? "spin" : ""} />
        </button>
      </header>

      <div className="receiver-screen-main">
        <div className="receiver-current-pane">
          <div className={`receiver-preview-stage ${state?.lcdEnabled === false ? "is-screen-off" : ""} ${showingPreset ? "is-preset" : ""}`}>
            {previewSource ? <img src={previewSource} alt={previewTitle} draggable={false} /> : previewError ? <ImageIcon size={30} /> : <span className="receiver-preview-loader"><RefreshCw size={22} className="spin" /></span>}
            {state?.lcdEnabled === false && <span className="receiver-screen-off-label">屏幕已关闭</span>}
          </div>
          <div className="receiver-preview-caption">
            <b>{previewTitle}</b>
            {showingPreset ? <span>官方图库预览</span> : actual ? <span>图片 {actual.index} · {actual.kind === 1 ? "RGB565" : "动图"}</span> : <span>{previewError ? "可重试读取" : "只读"}</span>}
          </div>
          <div className="receiver-current-strip" aria-label="设备当前保存的图片">
            {previews === null && !previewError && [0, 1].map((slot) => <span key={slot} className="receiver-current-thumb is-loading" />)}
            {previews?.map((item, index) => (
              <button
                key={`${item.index}-${item.kind}`}
                type="button"
                className={`receiver-current-thumb ${!showingPreset && currentIndex === index ? "is-active" : ""}`}
                aria-label={`查看当前图片 ${item.index}`}
                aria-pressed={!showingPreset && currentIndex === index}
                onClick={() => { setPresetFile(null); setCurrentIndex(index); }}
              >
                <img src={item.dataUrl} alt="" draggable={false} />
              </button>
            ))}
            {previews !== null && previews.length === 0 && !previewError && <span className="receiver-current-none">未读取到可预览图片</span>}
            {previewError && <button type="button" className="receiver-retry" onClick={refreshPreviews}>重试读取</button>}
          </div>
        </div>

        <div className="receiver-user-rows">
          <div>
            <span><b>屏幕显示</b><small>接收器图像模式</small></span>
            <Switch checked={Boolean(state?.lcdEnabled)} onChange={(checked) => void toggle("lcd", checked)} disabled={busy !== null || !controlsReady || !state?.supported} label="接收器屏幕显示" />
          </div>
          <div>
            <span><b>麦克风</b><small>接收器音频状态</small></span>
            <Switch checked={Boolean(state?.micEnabled)} onChange={(checked) => void toggle("mic", checked)} disabled={busy !== null || !controlsReady || !state?.supported} label="接收器麦克风" />
          </div>
        </div>
      </div>

      <div className="receiver-preset-gallery">
        <div className="receiver-gallery-head">
          <span><ImageIcon size={14} /><b>官方预设</b></span>
          <small>{RECEIVER_PRESETS.length} 款 · 点击预览</small>
        </div>
        <div className="receiver-preset-grid" role="group" aria-label="万灵官方预设图片">
          {RECEIVER_PRESETS.map((file) => {
            const selected = presetFile === file;
            return (
              <button
                key={file}
                type="button"
                className={`receiver-preset ${selected ? "is-active" : ""}`}
                aria-label={`预览官方预设 ${presetLabel(file)}`}
                aria-pressed={selected}
                title={`官方预设 ${presetLabel(file)}`}
                onClick={() => setPresetFile(file)}
              >
                <img src={`/receiver-presets/${file}`} alt="" loading="lazy" draggable={false} />
                <span>{presetLabel(file)}</span>
              </button>
            );
          })}
        </div>
      </div>
    </section>
  );
}
