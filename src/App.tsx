import { AlertTriangle, RefreshCw } from "lucide-react";
import { startTransition, useCallback, useEffect, useRef, useState } from "react";
import { AppHeader, TitleBar, ToastProvider, useToast } from "./components/ui";
import { api, errorMessage } from "./lib/api";
import { ActivityPage } from "./pages/ActivityPage";
import { AutoPage } from "./pages/AutoPage";
import { DevicePage } from "./pages/DevicePage";
import { ProfilesPage, type PendingProfileSwitch } from "./pages/ProfilesPage";
import { SettingsPage } from "./pages/SettingsPage";
import type {
  ActivityEvent,
  BackupInfo,
  BootstrapState,
  LocalProfile,
  LiveState,
  PageKey,
  ProfileMeta,
  SceneRule,
  Theme,
} from "./types";

function applyTheme(theme: string) {
  const next: Theme = theme === "dark" ? "dark" : "light";
  document.documentElement.dataset.theme = next;
  document.documentElement.style.colorScheme = next;
}

function HubApp() {
  const { notify } = useToast();
  const [bootstrap, setBootstrap] = useState<BootstrapState | null>(null);
  const [live, setLive] = useState<LiveState | null>(null);
  const [scenes, setScenes] = useState<SceneRule[]>([]);
  const [localProfiles, setLocalProfiles] = useState<LocalProfile[]>([]);
  const [profileMeta, setProfileMeta] = useState<ProfileMeta[]>([]);
  const [activity, setActivity] = useState<ActivityEvent[]>([]);
  const [backups, setBackups] = useState<BackupInfo[]>([]);
  const [page, setPage] = useState<PageKey>("device");
  const [refreshing, setRefreshing] = useState(false);
  const [fatalError, setFatalError] = useState<string | null>(null);
  const [pendingProfileSwitch, setPendingProfileSwitch] = useState<PendingProfileSwitch | null>(null);
  const lastActivityId = useRef<string>("__init__");
  const pollBusy = useRef(false);
  const liveRef = useRef<LiveState | null>(null);
  const liveSignatureRef = useRef("");
  const profileSaveFlushRef = useRef<(() => Promise<boolean>) | null>(null);
  const deviceSwitchSeqRef = useRef(0);
  liveRef.current = live;

  const registerProfileSaveFlush = useCallback((flush: (() => Promise<boolean>) | null) => {
    profileSaveFlushRef.current = flush;
  }, []);

  const registerProfileSwitchPending = useCallback((pending: PendingProfileSwitch | null) => {
    setPendingProfileSwitch(pending);
  }, []);

  const navigate = useCallback(async (next: PageKey) => {
    if (next === page) return;
    if (page === "profiles" && next !== "profiles") {
      const flush = profileSaveFlushRef.current;
      if (flush && !(await flush())) {
        notify("当前配置尚未成功保存，请处理错误后重试", "error");
        return;
      }
    }
    startTransition(() => setPage(next));
  }, [notify, page]);

  const applyBootstrap = useCallback((data: BootstrapState) => {
    setBootstrap(data);
    const liveData: LiveState = {
      device: data.device,
      runtime: data.runtime,
      activity: data.activity.slice(0, 40),
      settings: data.settings,
      connected: data.connected,
      deviceError: data.deviceError,
      devices: data.devices,
      selectedDeviceId: data.selectedDeviceId,
      scenes: data.scenes,
      localProfiles: data.localProfiles,
    };
    liveSignatureRef.current = JSON.stringify(liveData);
    setLive(liveData);
    setScenes(data.scenes);
    setLocalProfiles(data.localProfiles);
    setProfileMeta(data.profileMeta);
    setActivity(data.activity);
    setBackups(data.backups);
    lastActivityId.current = data.activity[0]?.id ?? "";
    applyTheme(data.settings.theme);
  }, []);

  const reloadData = useCallback(async () => {
    try {
      const data = await api.bootstrap();
      applyBootstrap(data);
    } catch (error) {
      notify(errorMessage(error), "error");
    }
  }, [applyBootstrap, notify]);

  const refreshDevice = useCallback(async () => {
    if (refreshing) return;
    setRefreshing(true);
    try {
      await api.refreshDevice();
      const data = await api.bootstrap();
      applyBootstrap(data);
      notify(data.connected ? "设备状态已刷新" : "已重新扫描，等待兼容的万灵设备", data.connected ? "success" : "info");
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setRefreshing(false);
    }
  }, [applyBootstrap, notify, refreshing]);

  const applyLive = useCallback((next: LiveState) => {
    liveSignatureRef.current = JSON.stringify(next);
    setLive(next);
    applyTheme(next.settings.theme);
  }, []);

  const selectDevice = useCallback(
    async (id: string) => {
      if (id === liveRef.current?.selectedDeviceId) return;
      // Rapid clicks must not let an older response land on top of a newer one.
      const seq = ++deviceSwitchSeqRef.current;
      const stale = () => seq !== deviceSwitchSeqRef.current;
      // The profile editor autosaves on a debounce and also on blur. Switching the
      // device re-reads the snapshot and unmounts that editor, so a pending write
      // must finish first or it would land on the newly selected device.
      const flush = profileSaveFlushRef.current;
      if (flush) {
        let saved = false;
        try {
          saved = await flush();
        } catch (error) {
          if (!stale()) notify(errorMessage(error), "error");
          return;
        }
        if (stale()) return;
        if (!saved) {
          notify("当前配置尚未成功保存，已取消切换设备", "error");
          return;
        }
        // The flush re-reads the device; ignore a click that a newer selection made stale.
        if (id === liveRef.current?.selectedDeviceId) return;
      }
      try {
        const next = await api.selectDevice(id);
        if (stale()) return;
        applyLive(next);
        const full = await api.bootstrap();
        if (stale()) return;
        applyBootstrap(full);
      } catch (error) {
        if (!stale()) notify(errorMessage(error), "error");
      }
    },
    [applyBootstrap, applyLive, notify],
  );

  useEffect(() => {
    let cancelled = false;
    api
      .bootstrap()
      .then((data) => {
        if (cancelled) return;
        applyBootstrap(data);
        setFatalError(null);
      })
      .catch((error) => {
        if (!cancelled) setFatalError(errorMessage(error));
      });
    return () => {
      cancelled = true;
    };
  }, [applyBootstrap]);

  useEffect(() => {
    if (!bootstrap) return;
    let cancelled = false;
    const poll = async () => {
      if (pollBusy.current) return;
      pollBusy.current = true;
      try {
        const next = await api.liveState();
        if (cancelled) return;
        const signature = JSON.stringify(next);
        if (signature !== liveSignatureRef.current) {
          liveSignatureRef.current = signature;
          setLive(next);
          applyTheme(next.settings.theme);
        }
        const latestId = next.activity[0]?.id ?? "";
        if (latestId !== lastActivityId.current) {
          lastActivityId.current = latestId;
          const full = await api.bootstrap();
          if (!cancelled) applyBootstrap(full);
        }
      } catch {
        // Transient IPC failures are retried on the next tick; fatal startup errors are shown separately.
      } finally {
        pollBusy.current = false;
      }
    };
    const interval = window.setInterval(() => void poll(), 520);
    return () => {
      cancelled = true;
      window.clearInterval(interval);
    };
  }, [applyBootstrap, bootstrap !== null]);

  // Desktop shell: the browser/webview context menu is never part of the product.
  // A document-level capture listener also covers portals (modal overlays, toasts)
  // and native select/input menus, which React handlers on the shell would miss.
  // Only the contextmenu event is cancelled: mousedown/mouseup still deliver the
  // real right-button events the macro recorder and button mapping rely on.
  useEffect(() => {
    const suppressContextMenu = (event: MouseEvent) => {
      event.preventDefault();
    };
    document.addEventListener("contextmenu", suppressContextMenu, true);
    return () => {
      document.removeEventListener("contextmenu", suppressContextMenu, true);
    };
  }, []);

  const toggleTheme = useCallback(async () => {
    const current = liveRef.current;
    if (!current) return;
    const nextTheme = current.settings.theme === "dark" ? "light" : "dark";
    setLive({ ...current, settings: { ...current.settings, theme: nextTheme } });
    applyTheme(nextTheme);
    try {
      const next = await api.updateSettings({ ...current.settings, theme: nextTheme });
      applyLive(next);
      notify(nextTheme === "dark" ? "已切换到深色主题" : "已切换到浅色主题", "info");
    } catch (error) {
      setLive(current);
      applyTheme(current.settings.theme);
      notify(errorMessage(error), "error");
    }
  }, [applyLive, notify]);

  if (fatalError && !bootstrap) {
    return (
      <div className="boot-screen">
        <div className="boot-card">
          <span className="boot-error-icon"><AlertTriangle size={28} /></span>
          <h1>本地服务初始化失败</h1>
          <p>{fatalError}</p>
          <button type="button" className="btn btn-primary btn-md" onClick={() => window.location.reload()}>
            <RefreshCw size={16} /><span>重新尝试</span>
          </button>
        </div>
      </div>
    );
  }

  if (!bootstrap || !live) {
    return (
      <div className="boot-screen">
        <div className="boot-brand">
          <span className="super-brandmark"><em>Super</em><b>WLHUB</b></span>
          <span>LOCAL</span>
        </div>
        <div className="boot-spinner"><RefreshCw size={24} className="spin" /></div>
        <h1>正在启动 Super WLHUB</h1>
      </div>
    );
  }

  const demo = live.settings.demoMode;
  const selectedInfo = live.devices.find((item) => item.id === live.selectedDeviceId);
  const onlineCount = live.devices.filter((item) => item.connected).length;
  const sleeping = Boolean(selectedInfo?.sleeping);
  const statusText = demo
    ? `${live.devices.length} 台演示设备 · 本地虚拟 HID`
    : sleeping
      ? `${selectedInfo?.displayName} · 设备睡眠中，移动鼠标唤醒`
      : selectedInfo?.connected
      ? `${selectedInfo.displayName} · ${selectedInfo.connectionLabel} · 固件 ${selectedInfo.firmware}`
      : onlineCount > 0
        ? `${onlineCount} 台万灵设备在线`
        : "等待万灵设备连接";
  const statusTone = demo || sleeping ? "amber" : live.connected ? "mint" : "red";
  const changeScenes = (next: SceneRule[]) => setScenes(next);

  return (
    <div className="root-frame">
      <TitleBar statusText={statusText} statusTone={statusTone as "mint" | "amber" | "red" | "muted"} />
      <div className="app-shell">
        <AppHeader
          page={page}
          onNavigate={(next) => void navigate(next)}
          live={live}
          onRefresh={() => void refreshDevice()}
          refreshing={refreshing}
          onToggleTheme={() => void toggleTheme()}
        />
        <main className="app-main">
          {live.devices.length > 1 && (
            <div className="device-switcher" aria-label="选择当前设备">
              <span className="device-switcher-label">当前设备</span>
              <div className="device-switcher-pills">
                {live.devices.map((item) => (
                  <button
                    key={item.id}
                    type="button"
                    className={`device-switch-pill ${item.id === live.selectedDeviceId ? "is-active" : ""} ${item.sleeping ? "is-sleeping" : ""}`}
                    onClick={() => void selectDevice(item.id)}
                  >
                    <span className={`device-dot ${item.connected ? (item.sleeping ? "is-sleeping" : "") : "is-offline"}`} />
                    <span className="device-switch-name">{item.displayName}</span>
                    <span className="device-switch-model">{item.modelNameEn}</span>
                    <span className="device-switch-profile">
                      {item.activeLocalProfileId
                        ? `本地 · ${localProfiles.find((p) => p.id === item.activeLocalProfileId)?.name ?? "软件配置"}`
                        : `配置 ${item.activeProfile}`}
                    </span>
                  </button>
                ))}
              </div>
            </div>
          )}
          {page === "device" && (
            <DevicePage
              live={live}
              profileMeta={profileMeta}
              activity={activity}
              backupsCount={backups.length}
              onLive={applyLive}
              onNavigate={(next) => void navigate(next)}
              onRefreshAll={refreshDevice}
              refreshing={refreshing}
            />
          )}
          {page === "auto" && (
            <AutoPage
              live={live}
              scenes={scenes}
              localProfiles={localProfiles}
              onLive={applyLive}
              onScenesChange={changeScenes}
              onRefreshAll={reloadData}
            />
          )}
          {page === "profiles" && (
            <ProfilesPage
              live={live}
              profileMeta={profileMeta}
              onLive={applyLive}
              onRefreshAll={reloadData}
              onNavigate={(next) => void navigate(next)}
              registerSaveFlush={registerProfileSaveFlush}
              pendingProfileSwitch={pendingProfileSwitch}
              onProfileSwitchPendingChange={registerProfileSwitchPending}
            />
          )}
          {page === "activity" && (
            <ActivityPage activity={activity} profileMeta={profileMeta} onRefreshAll={reloadData} />
          )}
          {page === "settings" && (
            <SettingsPage
              bootstrap={bootstrap}
              live={live}
              backups={backups}
              onLive={applyLive}
              onRefreshAll={reloadData}
            />
          )}
        </main>
      </div>
    </div>
  );
}

export default function App() {
  return (
    <ToastProvider>
      <HubApp />
    </ToastProvider>
  );
}
