import {
  ArchiveRestore, Check, Copy, Database, Download, ExternalLink, FileJson, FolderOpen,
  HardDriveDownload, Info, Laptop, LogIn, Minimize2, Moon, Palette, RefreshCw,
  RotateCcw, Search, Sun, Upload, X,
} from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, errorMessage } from "../lib/api";
import { formatBytes, formatFullDateTime } from "../lib/format";
import type { AppSettings, BackupInfo, BootstrapState, ExportResult, LiveState } from "../types";
import { Button, ConfirmDialog, PageHeader, Segmented, Switch, useToast } from "../components/ui";
import "../styles/user-settings.css";

function SettingRow({ icon, title, children }: { icon: ReactNode; title: string; children: ReactNode }) {
  return (
    <div className="setting-row">
      <span className="setting-icon">{icon}</span>
      <div className="setting-copy"><strong>{title}</strong></div>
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
    try { ok = document.execCommand("copy"); } catch { ok = false; }
    area.remove();
    return ok;
  }
}

export function SettingsPage({
  bootstrap, live, backups, onLive, onRefreshAll,
}: {
  bootstrap: BootstrapState;
  live: LiveState;
  backups: BackupInfo[];
  onLive: (live: LiveState) => void;
  onRefreshAll: () => Promise<void>;
}) {
  const settings = live.settings;
  const { notify } = useToast();
  const fileInput = useRef<HTMLInputElement>(null);
  const [exporting, setExporting] = useState(false);
  const [exported, setExported] = useState<ExportResult | null>(null);
  const [importBusy, setImportBusy] = useState(false);
  const [pendingImport, setPendingImport] = useState<{ name: string; text: string } | null>(null);
  const [restoreTarget, setRestoreTarget] = useState<BackupInfo | null>(null);
  const [restoreBusy, setRestoreBusy] = useState(false);
  const [refreshingBackups, setRefreshingBackups] = useState(false);
  const [officialPath, setOfficialPath] = useState(() => live.settings.officialHubPath ?? "");
  useEffect(() => {
    setOfficialPath(live.settings.officialHubPath ?? "");
  }, [live.settings.officialHubPath]);
  const [detectBusy, setDetectBusy] = useState(false);
  const [launchBusy, setLaunchBusy] = useState(false);
  const importBusyRef = useRef(false);
  const restoreBusyRef = useRef(false);
  const exportBusyRef = useRef(false);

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

  const pickImport = (file: File | undefined) => {
    if (!file) return;
    if (file.size > 5 * 1024 * 1024) {
      notify("配置文件超过 5 MB 上限，无法导入", "error");
      return;
    }
    const reader = new FileReader();
    reader.onload = () => setPendingImport({ name: file.name, text: String(reader.result ?? "") });
    reader.onerror = () => notify("读取配置文件失败", "error");
    reader.readAsText(file);
  };

  const confirmImport = async () => {
    if (!pendingImport || importBusyRef.current) return;
    importBusyRef.current = true;
    setImportBusy(true);
    try {
      const result = await api.importConfig(pendingImport.text);
      notify(`已导入 ${result.length} 条应用场景`);
      setPendingImport(null);
      await onRefreshAll();
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      importBusyRef.current = false;
      setImportBusy(false);
    }
  };

  const exportConfig = async () => {
    if (exportBusyRef.current) return;
    exportBusyRef.current = true;
    setExporting(true);
    try {
      const result = await api.exportConfig();
      setExported(result);
      notify(`配置已导出：${result.fileName}`);
      await onRefreshAll();
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      exportBusyRef.current = false;
      setExporting(false);
    }
  };

  const copyExport = async () => {
    if (!exported) return;
    notify(await copyText(JSON.stringify(exported, null, 2)) ? "已复制导出信息" : "复制失败", "info");
  };

  const detectOfficialHub = async () => {
    setDetectBusy(true);
    try {
      const found = await api.detectOfficialHub();
      if (found) { setOfficialPath(found); notify("已检测到官方 HUB"); }
      else notify("未检测到官方 HUB，请选择安装路径", "error");
    } catch (error) { notify(errorMessage(error), "error"); } finally { setDetectBusy(false); }
  };

  const saveOfficialPath = async () => {
    const trimmed = officialPath.trim();
    if (await update({ officialHubPath: trimmed || null }, trimmed ? "路径已保存" : "路径已清除")) setOfficialPath(trimmed);
  };

  const launchOfficialHub = async () => {
    if (!officialPath.trim()) { notify("请先选择官方 HUB", "error"); return; }
    setLaunchBusy(true);
    try { notify(await api.launchOfficialHub(officialPath.trim())); await onRefreshAll(); }
    catch (error) { notify(errorMessage(error), "error"); } finally { setLaunchBusy(false); }
  };

  const refreshBackups = async () => {
    setRefreshingBackups(true);
    try { await onRefreshAll(); } finally { setRefreshingBackups(false); }
  };

  const restoreBackup = async () => {
    if (!restoreTarget || restoreBusyRef.current) return;
    restoreBusyRef.current = true;
    setRestoreBusy(true);
    try {
      const next = await api.restoreBackup(restoreTarget.id);
      onLive(next);
      await onRefreshAll();
      notify("备份已恢复到设备");
      setRestoreTarget(null);
    } catch (error) {
      notify(errorMessage(error), "error");
      await onRefreshAll();
    } finally {
      restoreBusyRef.current = false;
      setRestoreBusy(false);
    }
  };

  return (
    <div className="page page-settings super-settings">
      <PageHeader
        title="设置"
        subtitle=""
        actions={<Button variant="secondary" icon={<FolderOpen size={16} />} onClick={() => void api.openDataDir().catch((error) => notify(errorMessage(error), "error"))}>数据目录</Button>}
      />
      <div className="settings-grid">
        <div className="settings-column">
          <section className="settings-card panel" aria-label="外观与常规">
            <div className="settings-card-head">
              <span className="settings-head-icon"><Palette size={19} /></span><h2>外观与启动</h2>
            </div>
            <SettingRow icon={settings.theme === "light" ? <Sun size={18} /> : <Moon size={18} />} title="界面主题">
              <Segmented options={[{ value: "light", label: "浅色" }, { value: "dark", label: "深色" }]} value={settings.theme} onChange={(theme) => void update({ theme })} size="sm" ariaLabel="界面主题" />
            </SettingRow>
            <SettingRow icon={<Minimize2 size={18} />} title="关闭窗口时最小化到托盘">
              <Switch checked={settings.minimizeToTray} onChange={(checked) => void update({ minimizeToTray: checked })} label="关闭窗口时最小化到托盘" />
            </SettingRow>
            <SettingRow icon={<LogIn size={18} />} title="登录 Windows 后自动启动">
              <Switch checked={settings.startOnLogin} onChange={(checked) => void update({ startOnLogin: checked })} label="登录 Windows 后自动启动" />
            </SettingRow>
            <SettingRow icon={<Laptop size={18} />} title="启动时最小化到托盘">
              <Switch checked={settings.startMinimized} onChange={(checked) => void update({ startMinimized: checked }, checked && !settings.startOnLogin ? "请同时开启登录后自动启动" : undefined)} label="启动时最小化到托盘" />
            </SettingRow>
          </section>

          <section className="settings-card panel">
            <div className="settings-card-head">
              <span className="settings-head-icon"><Database size={19} /></span><h2>配置导入与导出</h2>
            </div>
            <div className="data-action-row">
              <Button variant="primary" icon={<Download size={16} />} onClick={() => void exportConfig()} loading={exporting}>导出配置</Button>
              <Button variant="secondary" icon={<Upload size={16} />} onClick={() => fileInput.current?.click()} disabled={importBusy}>导入配置</Button>
              <input ref={fileInput} type="file" accept="application/json,.json" className="visually-hidden" onChange={(event) => { pickImport(event.target.files?.[0]); event.target.value = ""; }} />
              <span className="data-action-hint"><FileJson size={15} /> JSON · 不含设备备份</span>
            </div>
            {exported && (
              <div className="export-result">
                <span className="export-result-icon"><Check size={17} /></span>
                <div><b>{exported.fileName}</b><p title={exported.path}>{exported.path}</p></div>
                <button type="button" onClick={() => void copyExport()}><Copy size={14} /> 复制</button>
                <button type="button" onClick={() => setExported(null)} aria-label="关闭导出结果"><X size={15} /></button>
              </div>
            )}
            <div className="data-note"><Info size={15} /><p>导入只更新本地规则与设置，不直接写入设备。</p></div>
            {bootstrap.migratedFromV1 && <div className="data-note"><Info size={15} /><p>旧版配置已自动迁移。</p></div>}
          </section>


          <section className="settings-card panel official-hub-card">
            <div className="settings-card-head">
              <span className="settings-head-icon"><ExternalLink size={19} /></span><h2>官方 HUB</h2>
            </div>
            <div className="official-hub-body">
              <label className="official-hub-field">
                <span>程序路径</span>
                <input aria-label="官方 HUB 可执行文件路径" value={officialPath} maxLength={512} placeholder="选择官方 HUB 安装位置" onChange={(event) => setOfficialPath(event.target.value)} />
              </label>
              <div className="official-hub-actions">
                <Button variant="secondary" size="sm" icon={<Search size={14} />} onClick={() => void detectOfficialHub()} loading={detectBusy}>自动检测</Button>
                <Button variant="secondary" size="sm" icon={<Check size={14} />} onClick={() => void saveOfficialPath()}>保存</Button>
                <Button variant="primary" size="sm" icon={<ExternalLink size={14} />} onClick={() => void launchOfficialHub()} loading={launchBusy}>启动官方 HUB</Button>
              </div>
              <p className="hub-helper">固件升级请在官方 HUB 中完成。</p>
            </div>
          </section>
        </div>

        <div className="settings-column">
          <section className="settings-card backup-card panel" aria-label="设备备份">
            <div className="settings-card-head">
              <span className="settings-head-icon"><HardDriveDownload size={19} /></span>
              <h2>设备备份 <span>{backups.length}</span></h2>
              <span className="backup-policy">每台设备最多 3 份</span>
              <Button variant="ghost" size="sm" icon={<RefreshCw size={14} className={refreshingBackups ? "spin" : ""} />} onClick={() => void refreshBackups()} disabled={refreshingBackups}>刷新</Button>
            </div>
            {backups.length === 0 ? (
              <div className="backups-empty"><span><ArchiveRestore size={26} /></span><b>暂无备份</b><p>连接设备或修改配置时自动保存。</p></div>
            ) : (
              <div className="backup-list">
                {backups.slice(0, 12).map((backup) => (
                  <div className="backup-item" key={backup.id}>
                    <span className="backup-icon"><ArchiveRestore size={17} /></span>
                    <div className="backup-copy">
                      <div className="backup-title-row"><b>{backup.reason}</b><span className="soft-chip">配置 {backup.activeProfile}</span></div>
                      <p>{formatFullDateTime(backup.createdAt)}<span>·</span>{backup.deviceId ?? "本地"}<span>·</span>{formatBytes(backup.sizeBytes)}</p>
                    </div>
                    <Button variant="secondary" size="sm" icon={<RotateCcw size={14} />} onClick={() => setRestoreTarget(backup)}>恢复</Button>
                  </div>
                ))}
              </div>
            )}
            {backups.length > 0 && <p className="backup-foot">连接备份覆盖上一次；宏录制备份单独保留。</p>}
          </section>

          <section className="settings-card about-card panel">
            <div className="settings-card-head">
              <span className="settings-head-icon"><Info size={19} /></span><h2>关于 Super WLHUB</h2>
            </div>
            <div className="about-grid">
              <div><small>版本</small><b>v{bootstrap.appVersion}</b></div>
              <div><small>平台</small><b>{bootstrap.platform}</b></div>
              <div className="about-wide"><small>数据目录</small><code>{bootstrap.dataDir}</code></div>
            </div>
            <p className="about-line">本地运行 · 非万灵官方发行版</p>
          </section>

        </div>
      </div>

      <ConfirmDialog open={pendingImport !== null} title="导入配置" message={pendingImport ? `导入「${pendingImport.name}」并替换本地规则与设置？` : ""} confirmLabel="导入" busy={importBusy} onClose={() => setPendingImport(null)} onConfirm={() => void confirmImport()} />
      <ConfirmDialog open={restoreTarget !== null} title="恢复设备备份" message={restoreTarget ? `将把 ${formatFullDateTime(restoreTarget.createdAt)} 的配置恢复到当前设备，是否继续？` : ""} confirmLabel="恢复此备份" busy={restoreBusy} onClose={() => setRestoreTarget(null)} onConfirm={() => void restoreBackup()} />
    </div>
  );
}
