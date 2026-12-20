import {
  ArchiveRestore,
  Check,
  ChevronRight,
  CircleHelp,
  Copy,
  Database,
  Download,
  ExternalLink,
  FileJson,
  FlaskConical,
  FolderOpen,
  HardDriveDownload,
  Info,
  Laptop,
  LogIn,
  Mic,
  Minimize2,
  MonitorSmartphone,
  Moon,
  Palette,
  RefreshCw,
  RotateCcw,
  Search,
  ShieldCheck,
  Sun,
  Upload,
  X,
} from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, errorMessage } from "../lib/api";
import { formatBytes, formatFullDateTime, truncate } from "../lib/format";
import type {
  AppSettings,
  BackupInfo,
  BootstrapState,
  ExportResult,
  LiveState,
  ProfileMeta,
  ReceiverState,
  ReceiverImageInfo,
  ReceiverImageExport,
  ReceiverImageWriteResult,
} from "../types";
import {
  Button,
  ConfirmDialog,
  PageHeader,
  Segmented,
  StatusDot,
  Switch,
  useToast,
} from "../components/ui";

function SettingRow({
  icon,
  title,
  description,
  children,
}: {
  icon: ReactNode;
  title: string;
  description: string;
  children: ReactNode;
}) {
  return (
    <div className="setting-row">
      <span className="setting-icon">{icon}</span>
      <div className="setting-copy">
        <strong>{title}</strong>
        <p>{description}</p>
      </div>
      <div className="setting-control">{children}</div>
    </div>
  );
}

async function copyText(text: string) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    const area = document.createElement("textarea");
    area.value = text;
    area.style.position = "fixed";
    area.style.opacity = "0";
    document.body.appendChild(area);
    area.select();
    let ok = false;
    try {
      ok = document.execCommand("copy");
    } catch {
      ok = false;
    }
    area.remove();
    return ok;
  }
}

export function SettingsPage({
  bootstrap,
  live,
  backups,
  onLive,
  onRefreshAll,
}: {
  bootstrap: BootstrapState;
  live: LiveState;
  backups: BackupInfo[];
  onLive: (live: LiveState) => void;
  onRefreshAll: () => Promise<void>;
}) {
  const { notify } = useToast();
  const [demoBusy, setDemoBusy] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [exported, setExported] = useState<ExportResult | null>(null);
  const [importBusy, setImportBusy] = useState(false);
  const [pendingImport, setPendingImport] = useState<{ name: string; text: string } | null>(null);
  const [restoreTarget, setRestoreTarget] = useState<BackupInfo | null>(null);
  const [restoreBusy, setRestoreBusy] = useState(false);
  const [refreshingBackups, setRefreshingBackups] = useState(false);
  const [officialPath, setOfficialPath] = useState(() => live.settings.officialHubPath ?? "");
  const [detectBusy, setDetectBusy] = useState(false);
  const [launchBusy, setLaunchBusy] = useState(false);
  const [receiverState, setReceiverState] = useState<ReceiverState | null>(null);
  const [receiverBusy, setReceiverBusy] = useState(false);
  const [receiverImages, setReceiverImages] = useState<ReceiverImageInfo[]>([]);
  const [receiverExports, setReceiverExports] = useState<ReceiverImageExport[]>([]);
  const [exportImagesBusy, setExportImagesBusy] = useState(false);
  const [writeMainBusy, setWriteMainBusy] = useState(false);
  const [writeMainResult, setWriteMainResult] = useState<ReceiverImageWriteResult | null>(null);
  const [pairBusy, setPairBusy] = useState(false);
  const [pairConfirmTarget, setPairConfirmTarget] = useState(false);
  const [restoreAllBusy, setRestoreAllBusy] = useState(false);
  const [logicalClearBusy, setLogicalClearBusy] = useState(false);
  const [logicalClearTarget, setLogicalClearTarget] = useState(false);
  const [logicalClearResult, setLogicalClearResult] = useState<string | null>(null);
  const mainImageInputRef = useRef<HTMLInputElement | null>(null);
  const fileInput = useRef<HTMLInputElement>(null);
  const settings = live.settings;
  const selectedInfo = live.devices.find((device) => device.id === live.selectedDeviceId) ?? null;
  const receiverVisible = Boolean(
    selectedInfo?.capabilities.receiverState &&
    live.device &&
    (selectedInfo.demo || live.device.connection === "receiver"),
  );

  useEffect(() => {
    let cancelled = false;
    if (!receiverVisible || !live.selectedDeviceId) {
      setReceiverState(null);
      setReceiverImages([]);
      setReceiverExports([]);
      return () => { cancelled = true; };
    }
    void Promise.all([api.readReceiverState(live.selectedDeviceId), api.readReceiverImages(live.selectedDeviceId)])
      .then(([next, images]) => { if (!cancelled) { setReceiverState(next); setReceiverImages(images); } })
      .catch((error) => { if (!cancelled) { setReceiverState(null); notify(errorMessage(error), "error"); } });
    return () => { cancelled = true; };
  }, [receiverVisible, live.selectedDeviceId]);

  const toggleReceiver = async (kind: "lcd" | "mic", enabled: boolean) => {
    setReceiverBusy(true);
    try {
      const next = await api.setReceiverState(kind, enabled, live.selectedDeviceId);
      setReceiverState(next);
      notify(`已${enabled ? "开启" : "关闭"}${kind === "lcd" ? "接收器 LCD 状态" : "接收器麦克风状态"}并通过回读确认`);
      await onRefreshAll();
    } catch (error) {
      notify(errorMessage(error), "error");
      try { setReceiverState(await api.readReceiverState(live.selectedDeviceId)); } catch { /* keep last known state */ }
    } finally {
      setReceiverBusy(false);
    }
  };

  const exportReceiverImages = async () => {
    if (!live.selectedDeviceId) return;
    setExportImagesBusy(true);
    try {
      const exported = await api.exportReceiverImages(live.selectedDeviceId);
      setReceiverExports(exported);
      notify(exported.length > 0 ? `已只读导出接收器图片 ${exported.length} 张到本地原始备份` : "当前没有可导出的真实接收器图片（演示模式或设备未存图片）");
      await onRefreshAll();
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setExportImagesBusy(false);
    }
  };

  const replaceMainImage = async (event: React.ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    event.target.value = "";
    if (!file || !live.selectedDeviceId) return;
    if (file.size > 2 * 1024 * 1024) {
      notify("主图 PNG 文件过大（上限 2 MiB）", "error");
      return;
    }
    setWriteMainBusy(true);
    setWriteMainResult(null);
    try {
      const png = Array.from(new Uint8Array(await file.arrayBuffer()));
      const result = await api.replaceReceiverMainImage(png, live.selectedDeviceId);
      setWriteMainResult(result);
      notify("主图已写入并整包回读一致；原主图已备份");
      await onRefreshAll();
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setWriteMainBusy(false);
    }
  };

  const pairReceiver = async () => {
    if (!live.selectedDeviceId) return;
    setPairBusy(true);
    try {
      const message = await api.pairHuanReceiver(live.selectedDeviceId);
      notify(message);
      setPairConfirmTarget(false);
      await onRefreshAll();
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setPairBusy(false);
    }
  };

  const restoreAllImages = async () => {
    if (!live.selectedDeviceId) return;
    setRestoreAllBusy(true);
    try {
      const message = await api.restoreReceiverImagesFromLatestExport(live.selectedDeviceId);
      notify(message);
      await onRefreshAll();
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setRestoreAllBusy(false);
    }
  };

  const clearLogicalExpressions = async () => {
    if (!live.selectedDeviceId) return;
    setLogicalClearBusy(true);
    setLogicalClearResult(null);
    try {
      const message = await api.clearReceiverImageExpressions(live.selectedDeviceId);
      setLogicalClearResult(message);
      setLogicalClearTarget(false);
      notify(message);
      await onRefreshAll();
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setLogicalClearBusy(false);
    }
  };

  const update = async (patch: Partial<AppSettings>, successMessage?: string) => {
    try {
      const next = await api.updateSettings({ ...settings, ...patch });
      onLive(next);
      if (successMessage) notify(successMessage);
      return true;
    } catch (error) {
      notify(errorMessage(error), "error");
      return false;
    }
  };

  const toggleDemo = async (enabled: boolean) => {
    setDemoBusy(true);
    try {
      await api.setDemoMode(enabled);
      await onRefreshAll();
      notify(enabled ? "演示模式已开启：所有操作只作用于虚拟设备" : "已退出演示模式，正在使用真实设备", "success");
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setDemoBusy(false);
    }
  };

  const detectOfficialHub = async () => {
    setDetectBusy(true);
    try {
      const found = await api.detectOfficialHub();
      if (found) {
        setOfficialPath(found);
        notify("已检测到官方 HUB 路径，请核对后保存");
      } else {
        notify("未在常见安装位置检测到官方 HUB，请手动填写可执行文件路径", "error");
      }
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setDetectBusy(false);
    }
  };

  const saveOfficialPath = async () => {
    const trimmed = officialPath.trim();
    const ok = await update({ officialHubPath: trimmed || null }, trimmed ? "官方 HUB 路径已保存" : "已清除官方 HUB 路径");
    if (ok) setOfficialPath(trimmed);
  };

  const launchOfficialHub = async () => {
    if (!officialPath.trim()) {
      notify("请先填写或检测官方 HUB 可执行文件路径", "error");
      return;
    }
    setLaunchBusy(true);
    try {
      const message = await api.launchOfficialHub(officialPath.trim());
      notify(message);
      await onRefreshAll();
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setLaunchBusy(false);
    }
  };

  const exportConfig = async () => {
    setExporting(true);
    try {
      const result = await api.exportConfig();
      setExported(result);
      notify(`配置已导出：${result.fileName}`);
      await onRefreshAll();
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setExporting(false);
    }
  };

  const copyExport = async () => {
    if (!exported) return;
    const ok = await copyText(exported.json);
    notify(ok ? "配置 JSON 已复制到剪贴板" : "复制失败，可打开数据目录查看导出文件", ok ? "success" : "error");
  };

  const pickImport = (file: File | undefined) => {
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      setPendingImport({ name: file.name, text: String(reader.result ?? "") });
    };
    reader.onerror = () => notify("读取所选文件失败", "error");
    reader.readAsText(file);
  };

  const confirmImport = async () => {
    if (!pendingImport) return;
    setImportBusy(true);
    try {
      await api.importConfig(pendingImport.text);
      setPendingImport(null);
      await onRefreshAll();
      notify("配置已导入，规则、设置与展示外观已更新");
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setImportBusy(false);
    }
  };

  const refreshBackups = async () => {
    setRefreshingBackups(true);
    try {
      await onRefreshAll();
    } finally {
      setRefreshingBackups(false);
    }
  };

  const restoreBackup = async () => {
    if (!restoreTarget) return;
    setRestoreBusy(true);
    try {
      const next = await api.restoreBackup(restoreTarget.id);
      onLive(next);
      await onRefreshAll();
      notify(`已恢复备份：三档配置与活动配置已按快照还原`);
      setRestoreTarget(null);
    } catch (error) {
      notify(errorMessage(error), "error");
      await onRefreshAll();
    } finally {
      setRestoreBusy(false);
    }
  };

  return (
    <div className="page page-settings">
      <PageHeader
        eyebrow="SETTINGS"
        title="设置与备份"
        subtitle="管理运行方式、开机启动、配置导入导出，以及随时可回滚的设备快照。"
        actions={
          <>
            <span className={`state-chip state-${settings.demoMode ? "amber" : live.connected ? "mint" : "muted"}`}>
              <StatusDot tone={settings.demoMode ? "amber" : live.connected ? "mint" : "muted"} pulse={settings.demoMode || live.connected} />
              {settings.demoMode ? "演示模式" : live.connected ? "真实设备" : "未连接设备"}
            </span>
            <Button variant="secondary" icon={<FolderOpen size={16} />} onClick={() => void api.openDataDir()}>
              打开数据目录
            </Button>
          </>
        }
      />

      <div className="settings-grid">
        <div className="settings-column">
          <section className="settings-card panel">
            <div className="settings-card-head">
              <span className="settings-head-icon"><Palette size={19} /></span>
              <div><h2>外观与常规</h2><p>界面偏好会立即保存，不影响设备配置。</p></div>
            </div>
            <SettingRow icon={settings.theme === "light" ? <Sun size={18} /> : <Moon size={18} />} title="界面主题" description="浅色沿用原厂白绿风格，深色适合夜间使用。">
              <Segmented
                options={[
                  { value: "light", label: "浅色" },
                  { value: "dark", label: "深色" },
                ]}
                value={settings.theme}
                onChange={(theme) => void update({ theme }, theme === "light" ? "已切换到浅色主题" : "已切换到深色主题")}
                size="sm"
                ariaLabel="界面主题"
              />
            </SettingRow>
            <SettingRow icon={<Minimize2 size={18} />} title="关闭窗口时最小化到托盘" description="关闭主窗口后继续在后台监听前台应用并执行自动切换。">
              <Switch checked={settings.minimizeToTray} onChange={(checked) => void update({ minimizeToTray: checked }, checked ? "关闭窗口将隐藏到系统托盘" : "关闭窗口将直接退出程序")} label="关闭窗口时最小化到托盘" />
            </SettingRow>
            <SettingRow icon={<LogIn size={18} />} title="登录 Windows 后自动启动" description="在当前用户启动项中注册本程序，由系统登录时自动拉起。">
              <Switch checked={settings.startOnLogin} onChange={(checked) => void update({ startOnLogin: checked }, checked ? "已设置开机自启" : "已关闭开机自启")} label="登录 Windows 后自动启动" />
            </SettingRow>
            <SettingRow icon={<Laptop size={18} />} title="启动时直接最小化到托盘" description={settings.startOnLogin ? "开机自启后不弹出主窗口，继续后台运行。" : "需要同时开启“登录后自动启动”才能完整发挥作用。"}>
              <Switch checked={settings.startMinimized} onChange={(checked) => void update({ startMinimized: checked }, checked ? "启动后将最小化到托盘" : "启动后将显示主窗口")} label="启动时最小化到托盘" />
            </SettingRow>
          </section>

          <section className="settings-card panel">
            <div className="settings-card-head">
              <span className="settings-head-icon"><Database size={19} /></span>
              <div><h2>配置导入与导出</h2><p>导出内容包含应用规则、常规设置与三档展示外观；设备备份另行保存。</p></div>
            </div>
            <div className="data-action-row">
              <Button variant="primary" icon={<Download size={16} />} onClick={() => void exportConfig()} loading={exporting}>
                导出配置 JSON
              </Button>
              <Button variant="secondary" icon={<Upload size={16} />} onClick={() => fileInput.current?.click()}>
                导入配置文件
              </Button>
              <input
                ref={fileInput}
                type="file"
                accept="application/json,.json"
                className="visually-hidden"
                onChange={(event) => {
                  pickImport(event.target.files?.[0]);
                  event.target.value = "";
                }}
              />
              <span className="data-action-hint"><FileJson size={15} /> 跨电脑迁移时，导入后再逐档应用到设备。</span>
            </div>
            {exported && (
              <div className="export-result">
                <span className="export-result-icon"><Check size={17} /></span>
                <div>
                  <b>{exported.fileName}</b>
                  <p title={exported.path}>{exported.path}</p>
                </div>
                <button type="button" onClick={() => void copyExport()}><Copy size={14} /> 复制 JSON</button>
                <button type="button" onClick={() => setExported(null)} aria-label="关闭导出结果"><X size={15} /></button>
              </div>
            )}
            <div className="data-note">
              <Info size={15} />
              <p>导入会替换当前应用的场景规则、每设备默认目标、本地软件配置、常规设置与展示外观，但不会直接写入鼠标；请检查后逐档保存。写入真实设备前仍会自动创建备份。旧版 v1 配置会自动迁移。</p>
            </div>
            {bootstrap.migratedFromV1 && (
              <div className="data-note">
                <Info size={15} />
                <p>已从 v1 自动迁移：旧应用规则只绑定原 HUAN 逻辑设备，不扩大到其他设备；迁移前的原始文件已备份在数据目录，可在场景规则中按需改为“全部设备”或为其他设备单独设定目标。</p>
              </div>
            )}
          </section>

          <section className={`settings-card mode-card panel ${settings.demoMode ? "is-demo" : ""}`}>
            <div className="settings-card-head">
              <span className="settings-head-icon"><FlaskConical size={19} /></span>
              <div><h2>运行模式</h2><p>多设备演示模式提供幻 HUAN 8K、影 YING、花•兽 X 三台虚拟设备，用于离线验证每设备目标场景、本地软件配置、编辑与自动切换。</p></div>
            </div>
            <div className="demo-mode-row">
              <div>
                <strong>{settings.demoMode ? "演示模式运行中" : "真实设备模式"}</strong>
                <p>
                  {settings.demoMode
                    ? "所有切换、写入与恢复只作用于内存中的虚拟设备，不会向真实鼠标发送命令。"
                    : "当前真实设备通道支持万灵幻 HUAN 8K（官方型号目录已收录 12 个型号）；若未检测到设备，可重新扫描或临时开启多设备演示模式。"}
                </p>
              </div>
              <Switch checked={settings.demoMode} onChange={(checked) => void toggleDemo(checked)} disabled={demoBusy} size="lg" label="演示模式" />
            </div>
          </section>
        </div>

        <div className="settings-column">
          {receiverVisible && (
            <section className="settings-card panel receiver-state-card">
              <div className="settings-card-head">
                <span className="settings-head-icon"><MonitorSmartphone size={19} /></span>
                <div><h2>接收器 LCD 与麦克风</h2><p>HUAN 接收器专属 report type 0 状态；仅在接收器通道开放，写入后回读校验。</p></div>
              </div>
              <SettingRow icon={<MonitorSmartphone size={18} />} title="接收器 LCD / 图像模式" description="对应官方 getDongleLcdState / setDongleLcdState（group 5）。当前读到开启时表示接收器图像/LCD 模式处于启用状态。">
                <Switch checked={Boolean(receiverState?.lcdEnabled)} onChange={(checked) => void toggleReceiver("lcd", checked)} disabled={receiverBusy || !receiverState?.supported} label="接收器 LCD / 图像模式" />
              </SettingRow>
              <SettingRow icon={<Mic size={18} />} title="接收器麦克风状态" description="对应官方 getAudioMicState / setAudioMicState（group 6）。仅切换接收器音频麦克风状态，不更改鼠标音频 DPI 数值。">
                <Switch checked={Boolean(receiverState?.micEnabled)} onChange={(checked) => void toggleReceiver("mic", checked)} disabled={receiverBusy || !receiverState?.supported} label="接收器麦克风状态" />
              </SettingRow>
              <div className="receiver-image-list">
                <div className="receiver-image-head"><b>已存 LCD 图片元数据 · {receiverImages.length} 张</b><small>原图可备份；主图可替换并回读验证</small><Button className="receiver-export-btn" variant="secondary" size="sm" icon={<Download size={14} />} onClick={() => void exportReceiverImages()} loading={exportImagesBusy} disabled={!receiverState?.supported || receiverImages.length === 0 || writeMainBusy || pairBusy || restoreAllBusy || logicalClearBusy}>导出原始备份</Button><Button variant="secondary" size="sm" onClick={() => mainImageInputRef.current?.click()} loading={writeMainBusy} disabled={!receiverState?.supported || exportImagesBusy || receiverImages.length === 0 || pairBusy || restoreAllBusy || logicalClearBusy}>替换主图 PNG</Button>{selectedInfo?.modelKey === "huan" && <Button variant="secondary" size="sm" onClick={() => void restoreAllImages()} loading={restoreAllBusy} disabled={receiverBusy || exportImagesBusy || writeMainBusy || pairBusy || restoreAllBusy || logicalClearBusy}>从最近导出恢复全部</Button>}{selectedInfo?.modelKey === "huan" && <Button variant="secondary" size="sm" title="官方 cmd0x09 [02]：只清除主/随机表情激活状态，不擦除原始图片槽" onClick={() => setLogicalClearTarget(true)} loading={logicalClearBusy} disabled={receiverBusy || exportImagesBusy || writeMainBusy || pairBusy || restoreAllBusy || logicalClearBusy || !receiverState?.supported}>清除表情关联（逻辑）</Button>}{selectedInfo?.modelKey === "huan" && <Button variant="secondary" size="sm" title="需鼠标数据线直连且接收器同时在线；执行前二次确认" onClick={() => setPairConfirmTarget(true)} loading={pairBusy} disabled={receiverBusy || exportImagesBusy || writeMainBusy || restoreAllBusy || logicalClearBusy || pairBusy || !receiverState?.supported}>RF 配对（双有线）</Button>}<input ref={mainImageInputRef} type="file" accept="image/png" aria-label="选择用于替换主图的 PNG 文件" style={{ display: "none" }} onChange={(event) => void replaceMainImage(event)} /></div>
                {receiverImages.length === 0 ? (
                  <span className="receiver-image-empty">当前未读取到已存图片元数据（演示模式或设备未存图片）</span>
                ) : receiverImages.map((image) => (
                  <span key={image.index} className="receiver-image-item">#{image.index} · {image.width}×{image.height} · {formatBytes(image.size)} · 类型 {image.kind}</span>
                ))}
                {receiverExports.length > 0 && (
                  <div className="receiver-export-result">
                    {receiverExports.map((item) => (
                      <span key={item.index} title={item.pngPath ?? item.path}>已导出 #{item.index} → {item.path}{item.pngPath ? `；PNG 预览 → ${item.pngPath}` : ""}</span>
                    ))}
                  </div>
                )}
                {writeMainResult && (
                  <div className="receiver-export-result">
                    <span>主图写入回读一致：{writeMainResult.width}×{writeMainResult.height} · {formatBytes(writeMainResult.size)} · 原主图备份 → {writeMainResult.backupPath}</span>
                  </div>
                )}
                {logicalClearResult && (
                  <div className="receiver-export-result">
                    <span>{logicalClearResult}</span>
                  </div>
                )}
              </div>
              <div className="data-note">
                <Info size={15} />
                <p>切换前先读取原值；写入后回读，不一致会自动恢复原值并报错。仅 HUAN 接收器通道开放真实状态与图片操作，演示模式只模拟界面。<b>“清除表情关联（逻辑）”</b>按官方抓包结果发送 cmd0x09 data[02]，只清除主/随机表情的激活状态；固件 0.1.1.4 不会擦除已存原始图片槽，本页仍会显示并从设备读回的图片元数据，不能用它清除隐私数据或释放存储。RF 配对仅在鼠标数据线直连且接收器同时在线时可用，执行前需二次确认，写入期间设备会短暂断开。</p>
              </div>
            </section>
          )}

          <section className="settings-card panel official-hub-card">
            <div className="settings-card-head">
              <span className="settings-head-icon"><ShieldCheck size={19} /></span>
              <div><h2>官方 HUB 与固件升级</h2><p>保留原厂驱动升级 / Bug 修复通道；本程序只启动官方工具，不自行刷写固件。</p></div>
            </div>
            <div className="official-hub-body">
              <label className="official-hub-field">
                <span>官方 HUB 可执行文件路径</span>
                <input
                  aria-label="官方 HUB 可执行文件路径"
                  value={officialPath}
                  maxLength={512}
                  placeholder="例如 C:\Program Files\HUAN-HUB\HUAN-HUB.exe"
                  onChange={(event) => setOfficialPath(event.target.value)}
                />
              </label>
              <div className="official-hub-actions">
                <Button variant="secondary" size="sm" icon={<Search size={14} />} onClick={() => void detectOfficialHub()} loading={detectBusy}>自动检测</Button>
                <Button variant="secondary" size="sm" icon={<Check size={14} />} onClick={() => void saveOfficialPath()}>保存路径</Button>
                <Button variant="primary" size="sm" icon={<ExternalLink size={14} />} onClick={() => void launchOfficialHub()} loading={launchBusy}>启动官方 HUB</Button>
              </div>
              <div className="data-note">
                <Info size={15} />
                <p>固件更新请只在官方 HUB 中操作，并确保升级期间不断开线缆或接收器。升级完成后返回本程序点击右上角刷新，或重新打开程序。当前已保存路径：{settings.officialHubPath ? <b>{settings.officialHubPath}</b> : "未配置"}。本程序不会在后台自动运行官方升级器或自行刷写。</p>
              </div>
            </div>
          </section>

          <section className="settings-card backup-card panel">
            <div className="settings-card-head">
              <span className="settings-head-icon"><HardDriveDownload size={19} /></span>
              <div><h2>设备备份 <span>{backups.length}</span></h2><p>保存配置或恢复备份前自动留存，最多保留最近 40 份。</p></div>
              <Button variant="ghost" size="sm" icon={<RefreshCw size={14} className={refreshingBackups ? "spin" : ""} />} onClick={() => void refreshBackups()} disabled={refreshingBackups}>
                刷新
              </Button>
            </div>
            {backups.length === 0 ? (
              <div className="backups-empty">
                <span><ArchiveRestore size={26} /></span>
                <b>还没有设备快照</b>
                <p>在配置中心点击“保存并应用到设备”后，这里会出现自动备份，可用于恢复三档配置和当前活动配置。</p>
              </div>
            ) : (
              <div className="backup-list">
                {backups.slice(0, 12).map((backup) => (
                  <div className="backup-item" key={backup.id}>
                    <span className="backup-icon"><ArchiveRestore size={17} /></span>
                    <div className="backup-copy">
                      <div className="backup-title-row">
                        <b>{backup.reason}</b>
                        <span className="soft-chip">配置 {backup.activeProfile} 使用中</span>
                      </div>
                      <p>
                        {formatFullDateTime(backup.createdAt)}
                        {backup.deviceId ? <><span>·</span> {backup.deviceId} </> : null}
                        <span>·</span> {backup.connection}
                        <span>·</span> FW {backup.firmware}
                        <span>·</span> {formatBytes(backup.sizeBytes)}
                      </p>
                      <code>{truncate(backup.id, 36)}</code>
                    </div>
                    <Button variant="secondary" size="sm" icon={<RotateCcw size={14} />} onClick={() => setRestoreTarget(backup)}>
                      恢复
                    </Button>
                  </div>
                ))}
              </div>
            )}
          </section>

          <section className="settings-card about-card panel">
            <div className="settings-card-head">
              <span className="settings-head-icon"><ShieldCheck size={19} /></span>
              <div><h2>关于 HUAN HUB Local</h2><p>将万灵鼠标的板载配置带到桌面，用每设备独立目标场景、本地软件配置与官方更新合并通道补上按应用自动切换。</p></div>
            </div>
            <div className="about-grid">
              <div><small>应用版本</small><b>v{bootstrap.appVersion}</b></div>
              <div><small>后端</small><b>Rust · 本地 HID</b></div>
              <div><small>平台</small><b>{bootstrap.platform}</b></div>
              <div><small>数据全部保存在本机</small><b>无云端依赖</b></div>
            </div>
            <div className="about-list">
              <div><CircleHelp size={16} /><p><b>支持设备：</b>已内置官方 12 型号目录用于能力校验与场景目标；当前真实 HID 通道实测万灵幻 HUAN 8K（A864 / 配对 A863）。影 YING、花•兽 X 及其他型号先以官方目录与离线仿真适配，按路线图逐型号完成真机验证后再标记为实机已验证。</p></div>
              <div><ShieldCheck size={16} /><p><b>写入保护：</b>滚轮灯效只处理已验证的关闭/常亮/呼吸模式，保留原厂色表其余字节；遇到未知模式或回读不一致会停止并保留备份。</p></div>
              <div><FolderOpen size={16} /><p><b>数据目录：</b><code>{bootstrap.dataDir}</code></p></div>
            </div>
            <div className="about-footer">
              <span>基于开源项目 <b>ChuJianXx/huan-wheel-light-fix</b> 的协议研究</span>
              <span>独立本地工具 · 非万灵官方发行版</span>
            </div>
          </section>
        </div>
      </div>

      <ConfirmDialog
        open={pairConfirmTarget}
        title="HUAN 8K RF 配对"
        message="将按官方 HUB 1.0.43 顺序读取两端 RF 地址，向接收器写入 RF 地址与有线鼠标 VID/PID，两次重启接收器并切换鼠标到 8K 模式。需要鼠标数据线直连且接收器同时在线；写入期间设备会短暂断开。若配对后出现异常，请在官方 HUB 中对接收器恢复默认。是否继续？"
        confirmLabel="执行 RF 配对"
        danger
        busy={pairBusy}
        onClose={() => { if (!pairBusy) setPairConfirmTarget(false); }}
        onConfirm={() => void pairReceiver()}
      />
      <ConfirmDialog
        open={logicalClearTarget}
        title="清除主/随机表情关联"
        message="将发送官方 cmd0x09 data[02]，清除接收器当前的主表情/随机表情激活状态。此操作为官方逻辑删除：固件不会擦除已存原始图片槽，原始图片仍可被本程序读取和导出，不能用于清除隐私数据或释放存储。是否继续？"
        confirmLabel="清除表情关联"
        danger
        busy={logicalClearBusy}
        onClose={() => { if (!logicalClearBusy) setLogicalClearTarget(false); }}
        onConfirm={() => void clearLogicalExpressions()}
      />
      <ConfirmDialog
        open={pendingImport !== null}
        title="导入配置"
        message={
          pendingImport
            ? `将导入「${pendingImport.name}」并替换当前的应用规则、常规设置与三档展示外观。此操作不会直接写入鼠标，是否继续？`
            : ""
        }
        confirmLabel="导入并替换"
        busy={importBusy}
        onClose={() => setPendingImport(null)}
        onConfirm={() => void confirmImport()}
      />
      <ConfirmDialog
        open={restoreTarget !== null}
        title="恢复设备备份"
        message={
          restoreTarget
            ? `将把 ${formatFullDateTime(restoreTarget.createdAt)} 保存的三档配置与活动配置（配置 ${restoreTarget.activeProfile}）写回当前${settings.demoMode ? "演示" : "真实"}设备。恢复前会再次备份当前状态，是否继续？`
            : ""
        }
        confirmLabel="恢复此备份"
        busy={restoreBusy}
        onClose={() => setRestoreTarget(null)}
        onConfirm={() => void restoreBackup()}
      />
    </div>
  );
}
