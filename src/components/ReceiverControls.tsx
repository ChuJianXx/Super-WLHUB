import { Check, Image as ImageIcon, MonitorSmartphone, Plus, RefreshCw, Trash2, Upload } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api, errorMessage } from "../lib/api";
import type { LiveState, ReceiverImagePreview, ReceiverImageSelection, ReceiverState } from "../types";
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
/** Receiver image editing is available only on the wireless receiver channel. */
// Real-device writes are still unsafe: keep receiver images strictly read-only.
const RECEIVER_WRITE_ENABLED = false;

type StagedImage = {
  key: string;
  source: "keep" | "preset" | "upload";
  keepIndex?: number;
  name: string;
  mime: string;
  bytes: number[];
  size: number;
  width: number;
  height: number;
  kind: number;
  previewSrc: string;
};

async function bytesFromBlob(blob: Blob) {
  return Array.from(new Uint8Array(await blob.arrayBuffer()));
}

/** Official static upload conversion: center-crop to 360 square, encode RGB565 type 1. */
async function normalizeStaticImage(file: File) {
  const bitmap = await createImageBitmap(file);
  const canvas = document.createElement("canvas");
  canvas.width = 360;
  canvas.height = 360;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("当前环境不支持图片转换");
  const scale = Math.max(360 / bitmap.width, 360 / bitmap.height);
  const width = bitmap.width * scale;
  const height = bitmap.height * scale;
  context.drawImage(bitmap, (360 - width) / 2, (360 - height) / 2, width, height);
  bitmap.close();
  const blob = await new Promise<Blob>((resolve, reject) => canvas.toBlob((value) => value ? resolve(value) : reject(new Error("PNG 编码失败")), "image/png"));
  return { bytes: await bytesFromBlob(blob), previewSrc: URL.createObjectURL(blob) };
}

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
  const [busy, setBusy] = useState<"lcd" | "parameter" | "mic" | null>(null);
  const [previews, setPreviews] = useState<ReceiverImagePreview[] | null>(null);
  const [previewError, setPreviewError] = useState<string | null>(null);
  // A confirmed write may be followed by a short interval where a fresh
  // read-only preview transfer returns A3. Keep that availability state
  // separate from the write result so a successful, readback-verified apply
  // never looks like a failed write.
  const [postWritePreviewPending, setPostWritePreviewPending] = useState(false);
  const [previewReload, setPreviewReload] = useState(0);
  const [currentIndex, setCurrentIndex] = useState(0);
  const [presetFile, setPresetFile] = useState<string | null>(null);
  const [staged, setStaged] = useState<StagedImage[] | null>(null);
  const [applyBusy, setApplyBusy] = useState(false);
  const [preparingImages, setPreparingImages] = useState(false);
  const mainUploadRef = useRef<HTMLInputElement>(null);
  const randomUploadRef = useRef<HTMLInputElement>(null);
  const blobUrlsRef = useRef<Set<string>>(new Set());
  const trackBlobUrl = (url: string) => {
    if (url.startsWith("blob:")) blobUrlsRef.current.add(url);
    return url;
  };
  const revokeAllBlobUrls = () => {
    for (const url of blobUrlsRef.current) {
      try { URL.revokeObjectURL(url); } catch { /* ignore */ }
    }
    blobUrlsRef.current.clear();
  };
  useEffect(() => () => revokeAllBlobUrls(), []);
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
    setPostWritePreviewPending(false);
    setPreviewReload(0);
    setCurrentIndex(0);
    setPresetFile(null);
    setStaged(null);
    revokeAllBlobUrls();
    if (!visible || !deviceId) return () => { cancelled = true; };
    void api.readReceiverState(deviceId).then((next) => {
      if (!cancelled) setState(next);
    }).catch((error) => {
      if (!cancelled) {
        setState({ supported: false, connection: "receiver", lcdEnabled: null, parameterEnabled: null, micEnabled: null });
        notify(errorMessage(error), "error");
      }
    });
    return () => { cancelled = true; };
  }, [visible, deviceId]);

  useEffect(() => {
    let cancelled = false;
    if (!visible || !deviceId) return () => { cancelled = true; };
    if (previewReload === 0) {
      const cached = previewCache.get(deviceId);
      setPreviews(cached ?? null);
      setPreviewError(null);
      return () => { cancelled = true; };
    }
    setPreviews(null);
    setPreviewError(null);
    void api.readReceiverImagePreviews(deviceId).then((items) => {
      previewCache.set(deviceId, items);
      if (!cancelled) {
        setPreviews(items);
        setPostWritePreviewPending(false);
      }
    }).catch((error) => {
      const message = errorMessage(error);
      if (!cancelled) {
        if (message.includes("让路")) setPreviewReload(0);
        else setPreviewError(message);
      }
    });
    return () => { cancelled = true; };
  }, [visible, deviceId, previewReload]);

  useEffect(() => {
    if (previews === null || staged !== null) return;
    setStaged(previews.map((item, index) => ({
      key: `keep-${item.index}-${index}`,
      source: "keep",
      keepIndex: item.index,
      name: index === 0 ? "当前主图" : `当前图片 ${item.index}`,
      mime: "",
      bytes: [],
      size: item.size,
      width: item.width,
      height: item.height,
      kind: item.kind,
      previewSrc: item.dataUrl,
    })));
  }, [previews, staged]);

  if (!visible || !deviceId) return null;

  const toggle = async (kind: "lcd" | "parameter" | "mic", enabled: boolean) => {
    setBusy(kind);
    try {
      setState(await api.setReceiverState(kind, enabled, deviceId));
    } catch (error) {
      notify(errorMessage(error), "error");
      try { setState(await api.readReceiverState(deviceId)); } catch { /* retain last read */ }
    } finally {
      setBusy(null);
      // A switch is an immediate receiver control. Never restart the slow
      // full image transfer merely because a control changed.
    }
  };

  const refreshPreviews = () => {
    previewCache.delete(deviceId);
    setPresetFile(null);
    setCurrentIndex(0);
    setStaged(null);
    setPreviewReload((value) => value + 1);
  };

  const placeStaged = (slot: "main" | "random", item: StagedImage) => {
    if (applyBusy) return;
    setStaged((current) => {
      if (!current) return current;
      if (slot === "main") return [item, ...current.slice(1)];
      if (current.length >= 8) {
        notify("最多保留 1 张主图和 7 张随机图", "error");
        return current;
      }
      const next = [...current, item];
      const total = next.reduce((sum, entry) => sum + entry.size, 0);
      if (total >= 650 * 1024) {
        notify("图片总体积须小于 650 KiB", "error");
        return current;
      }
      return next;
    });
  };

  const usePreset = async (file: string, slot: "main" | "random") => {
    if (!staged || applyBusy || preparingImages) return;
    setPreparingImages(true);
    try {
      const response = await fetch(`/receiver-presets/${file}`);
      if (!response.ok) throw new Error(`读取官方预设 ${file} 失败`);
      const blob = await response.blob();
      const gif = file.toLowerCase().endsWith(".gif");
      if (gif && slot === "main") {
        notify("GIF 动图请加入随机图；主图请选择静态官方图片或 PNG/JPG", "error");
        return;
      }
      const bytes = await bytesFromBlob(blob);
      placeStaged(slot, {
        key: `${slot}-preset-${file}-${Date.now()}`,
        source: "preset",
        name: file,
        mime: gif ? "image/gif" : "image/png",
        bytes,
        size: gif ? bytes.length : 360 * 360 * 2,
        width: gif ? 224 : 360,
        height: gif ? 224 : 360,
        kind: gif ? 4 : 1,
        previewSrc: `/receiver-presets/${file}`,
      });
      notify(slot === "main" ? `已设为待应用主图：${presetLabel(file)}` : `已加入随机图：${presetLabel(file)}`, "success");
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setPreparingImages(false);
    }
  };

  const addUploads = async (files: FileList | null, slot: "main" | "random") => {
    if (!files || files.length === 0 || !staged || applyBusy || preparingImages) return;
    setPreparingImages(true);
    try {
      for (const file of Array.from(files)) {
        if (file.type === "image/gif") {
          if (slot === "main") {
            notify("GIF 动图请添加为随机图；主图支持 PNG/JPG", "error");
            continue;
          }
          if (file.size >= 650 * 1024) throw new Error(`${file.name} 超过 650 KiB`);
          const bytes = await bytesFromBlob(file);
          const width = bytes[6] | (bytes[7] << 8);
          const height = bytes[8] | (bytes[9] << 8);
          if (!width || !height || width > 360 || height > 360) throw new Error(`${file.name} 的 GIF 尺寸超出支持范围`);
          placeStaged(slot, {
            key: `${slot}-upload-${file.name}-${Date.now()}`,
            source: "upload",
            name: file.name,
            mime: "image/gif",
            bytes,
            size: bytes.length,
            width,
            height,
            kind: 4,
            previewSrc: trackBlobUrl(URL.createObjectURL(file)),
          });
        } else if (file.type === "image/png" || file.type === "image/jpeg") {
          const converted = await normalizeStaticImage(file);
          placeStaged(slot, {
            key: `${slot}-upload-${file.name}-${Date.now()}`,
            source: "upload",
            name: file.name.replace(/\.(png|jpe?g)$/i, "") + ".png",
            mime: "image/png",
            bytes: converted.bytes,
            size: 360 * 360 * 2,
            width: 360,
            height: 360,
            kind: 1,
            previewSrc: trackBlobUrl(converted.previewSrc),
          });
        } else {
          notify(`${file.name} 格式不受支持，请选择 PNG、JPG 或 GIF`, "error");
        }
      }
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setPreparingImages(false);
    }
  };

  const removeStaged = (index: number) => {
    if (!staged || staged.length <= 1 || applyBusy) return;
    setStaged(staged.filter((_, itemIndex) => itemIndex !== index));
  };

  const applyStaged = async () => {
    if (!staged || staged.length === 0 || applyBusy || preparingImages) return;
    setApplyBusy(true);
    try {
      const images: ReceiverImageSelection[] = staged.map((item) => item.source === "keep"
        ? { keepIndex: item.keepIndex ?? null, name: item.name, mime: "", bytes: [] }
        : { keepIndex: null, name: item.name, mime: item.mime, bytes: item.bytes });
      const result = await api.applyReceiverImageSet(images, deviceId);
      notify(`已应用 ${result.count} 张屏幕图片并逐字节回读一致`, "success");
      setPostWritePreviewPending(true);
      previewCache.delete(deviceId);
      setPreviews(null);
      setStaged(null);
      setPresetFile(null);
      setCurrentIndex(0);
      setPreviewReload((value) => value + 1);
    } catch (error) {
      notify(errorMessage(error), "error");
      previewCache.delete(deviceId);
      setPreviewReload((value) => value + 1);
    } finally {
      setApplyBusy(false);
    }
  };

  const actual = previews?.[currentIndex] ?? previews?.[0] ?? null;
  const showingPreset = presetFile !== null;
  const previewSource = showingPreset ? `/receiver-presets/${presetFile}` : actual?.dataUrl || null;
  const previewTitle = showingPreset
    ? `官方预设 · ${presetLabel(presetFile)}`
    : actual ? `当前图片 · ${actual.width}×${actual.height}` : previewError ? (postWritePreviewPending ? "已写入 · 预览暂忙" : "当前图片读取失败") : (postWritePreviewPending ? "已写入 · 刷新预览" : previews === null ? "当前图片未读取" : "正在读取当前图片…");
  const controlsReady = state !== null;

  return (
    <section className="receiver-user-card panel" aria-label="接收器屏幕">
      <header>
        <span className="receiver-user-icon"><MonitorSmartphone size={19} /></span>
        <div>
          <h3>接收器屏幕</h3>
          <p>{`三档配置共用 · ${info?.displayName ?? "接收器"}`}</p>
        </div>
        <button type="button" className="receiver-refresh" aria-label="刷新接收器当前图片" title="读取当前图片" onClick={refreshPreviews} disabled={previews === null && previewReload > 0 && !previewError}>
          <RefreshCw size={14} className={previews === null && previewReload > 0 && !previewError ? "spin" : ""} />
        </button>
      </header>

      <div className="receiver-screen-main">
        <div className="receiver-current-pane">
          <div className={`receiver-preview-stage ${state?.lcdEnabled === false ? "is-screen-off" : ""} ${showingPreset ? "is-preset" : ""}`}>
            {previewSource ? <img src={previewSource} alt={previewTitle} draggable={false} /> : (!showingPreset && actual) || previewError ? <ImageIcon size={30} /> : previews === null ? <ImageIcon size={30} /> : <span className="receiver-preview-loader"><RefreshCw size={22} className="spin" /></span>}
            {state?.lcdEnabled === false && <span className="receiver-screen-off-label">屏幕已关闭</span>}
          </div>
          <div className="receiver-preview-caption">
            <b>{previewTitle}</b>
            {showingPreset ? <span>官方图库预览</span> : actual ? <span>图片 {actual.index} · {actual.kind === 1 ? "RGB565" : actual.dataUrl ? "动图" : "固件图像"}</span> : <span>{previewError ? (postWritePreviewPending ? "稍后重试" : "点击刷新重试") : previews === null ? "点击右上角刷新" : "读取中"}</span>}
          </div>
          <div className="receiver-current-strip" aria-label="设备当前保存的图片">
            {previews === null && previewReload > 0 && !previewError && [0, 1].map((slot) => <span key={slot} className="receiver-current-thumb is-loading" />)}
            {previews?.map((item, index) => (
              <button
                key={`${item.index}-${item.kind}`}
                type="button"
                className={`receiver-current-thumb ${!showingPreset && currentIndex === index ? "is-active" : ""}`}
                aria-label={`查看当前图片 ${item.index}`}
                aria-pressed={!showingPreset && currentIndex === index}
                onClick={() => { setPresetFile(null); setCurrentIndex(index); }}
              >
                {item.dataUrl ? <img src={item.dataUrl} alt="" draggable={false} /> : <ImageIcon size={14} />}
              </button>
            ))}
            {previews !== null && previews.length === 0 && !previewError && <span className="receiver-current-none">未读取到可预览图片</span>}
            {previewError && <button type="button" className="receiver-retry" onClick={refreshPreviews}>重试读取</button>}
          </div>
          {RECEIVER_WRITE_ENABLED && <div className="receiver-picked-actions">
            <button type="button" disabled={!showingPreset || Boolean(presetFile?.toLowerCase().endsWith(".gif")) || applyBusy || preparingImages} title={presetFile?.toLowerCase().endsWith(".gif") ? "GIF 动图用于随机图槽" : undefined} onClick={() => showingPreset && void usePreset(presetFile, "main")}>设为主图</button>
            <button type="button" disabled={!showingPreset || applyBusy || preparingImages} onClick={() => showingPreset && void usePreset(presetFile, "random")}>加入随机图</button>
          </div>}
        </div>

        <div className="receiver-user-rows">
          <div>
            <span><b>参数显示</b><small>接收器实时参数</small></span>
            <Switch checked={Boolean(state?.parameterEnabled)} onChange={(checked) => void toggle("parameter", checked)} disabled={busy !== null || !controlsReady || !state?.supported || state?.parameterEnabled === null} label="接收器参数显示" />
          </div>
          <div>
            <span><b>屏幕开关</b><small>接收器图像模式</small></span>
            <Switch checked={Boolean(state?.lcdEnabled)} onChange={(checked) => void toggle("lcd", checked)} disabled={busy !== null || !controlsReady || !state?.supported} label="接收器屏幕显示" />
          </div>
          <div>
            <span><b>语音开关</b><small>接收器音频状态</small></span>
            <Switch checked={Boolean(state?.micEnabled)} onChange={(checked) => void toggle("mic", checked)} disabled={busy !== null || !controlsReady || !state?.supported} label="接收器麦克风" />
          </div>
        </div>
      </div>

      <div className="receiver-preset-gallery">
        <div className="receiver-gallery-head">
          <span><ImageIcon size={14} /><b>官方预设</b></span>
          <div className="receiver-gallery-tools">
            <small>{RECEIVER_PRESETS.length} 款</small>
            {RECEIVER_WRITE_ENABLED && <><button type="button" onClick={() => mainUploadRef.current?.click()} disabled={applyBusy || preparingImages || !staged}><Upload size={11} />更换主图</button>
            <button type="button" onClick={() => randomUploadRef.current?.click()} disabled={applyBusy || preparingImages || !staged}><Plus size={12} />添加随机图</button>
            <input ref={mainUploadRef} className="visually-hidden" type="file" accept=".png,.jpg,.jpeg,image/png,image/jpeg" aria-label="导入自定义主图" onChange={(event) => { void addUploads(event.target.files, "main"); event.target.value = ""; }} />
            <input ref={randomUploadRef} className="visually-hidden" type="file" multiple accept=".png,.jpg,.jpeg,.gif,image/png,image/jpeg,image/gif" aria-label="导入自定义随机图片" onChange={(event) => { void addUploads(event.target.files, "random"); event.target.value = ""; }} /></>}
          </div>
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

      {RECEIVER_WRITE_ENABLED && <div className="receiver-staging" aria-label="待应用到接收器的图片">
        <div className="receiver-stage-head">
          <span><b>图片槽</b><small>{staged ? `${staged.length} / 8 · ${(staged.reduce((sum, item) => sum + item.size, 0) / 1024).toFixed(1)} KiB` : "读取板载图片…"}</small></span>
          <button type="button" className="receiver-apply-btn" disabled={!staged || staged.length === 0 || applyBusy || preparingImages} onClick={() => void applyStaged()}>
            {applyBusy ? <RefreshCw size={13} className="spin" /> : <Check size={13} />}
            {applyBusy ? "正在写入并回读…" : preparingImages ? "正在处理图片…" : "应用到屏幕"}
          </button>
        </div>
        <div className="receiver-stage-slots">
          {staged === null && <span className="receiver-stage-loading"><RefreshCw size={12} className="spin" />正在读取设备图片槽…</span>}
          {staged?.map((item, index) => (
            <div key={item.key} className={`receiver-stage-chip ${index === 0 ? "is-main" : ""}`} title={item.name}>
              <span className="receiver-stage-thumb">{item.previewSrc ? <img src={item.previewSrc} alt="" draggable={false} /> : <ImageIcon size={15} />}</span>
              <span className="receiver-stage-copy"><b>{index === 0 ? "主图" : `随机 ${index}`}</b><small>{item.source === "keep" ? "设备现有" : item.name}</small></span>
              <button type="button" aria-label={`移除${index === 0 ? "主图" : `随机图 ${index}`}`} title="移除" onClick={() => removeStaged(index)} disabled={applyBusy || staged.length <= 1}><Trash2 size={11} /></button>
            </div>
          ))}
        </div>
      </div>}
    </section>
  );
}
