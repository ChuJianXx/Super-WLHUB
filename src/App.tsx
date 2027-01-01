import { AlertTriangle, RefreshCw } from "lucide-react";
import { memo, startTransition, useCallback, useEffect, useRef, useState, type ComponentProps } from "react";
import { AppHeader, TitleBar, ToastProvider, useToast } from "./components/ui";
import { api, errorMessage, isTauriRuntime } from "./lib/api";
import { ActivityPage } from "./pages/ActivityPage";
import { AutoPage } from "./pages/AutoPage";
import { DevicePage } from "./pages/DevicePage";
import { ProfilesPage, type PendingProfileSwitch } from "./pages/ProfilesPage";
import { SettingsPage } from "./pages/SettingsPage";
import { V6sProviderPage } from "./components/V6sProviderPage";
import { OyreinProviderPage } from "./components/OyreinProviderPage";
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

/**
 * Keep the heavy Device page (including the read-only receiver gallery)
 * mounted while the user visits another tab. Plain display:none is deliberate:
 * React Activity would destroy and re-run the receiver effects on every return,
 * competing with a second navigation click. Memoization skips all hidden
 * polling re-renders; on return the latest props render in the same DOM.
 */
const RetainedDevicePage = memo(
  function RetainedDevicePage({ active, ...props }: ComponentProps<typeof DevicePage> & { active: boolean }) {
    return (
      <div className="retained-device-page" style={{ display: active ? "block" : "none" }} aria-hidden={!active}>
        <DevicePage {...props} />
      </div>
    );
  },
  (previous, next) => previous.active === next.active && !next.active,
);

const RetainedV6sProviderPage = memo(
  function RetainedV6sProviderPage({
    active,
    ...props
  }: ComponentProps<typeof V6sProviderPage>) {
    return (
      <div className="retained-v6s-page" style={{ display: active ? "block" : "none" }} aria-hidden={!active}>
        <V6sProviderPage active={active} {...props} />
      </div>
    );
  },
  (previous, next) => previous.active === next.active && !next.active,
);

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
  // Native window visibility is pushed by Rust on show/hide/minimize; browser
  // fixtures start visible. The iframe must not think it owns the Oyrein HID
  // lane while the native window is hidden (startup-to-tray / tray hide).
  // Browser/dev fixtures have no native window and start visible. In Tauri
  // start hidden until Rust reports the actual state, so a hidden startup
  // never briefly activates the embedded HID page.
  const [nativeWindowVisible, setNativeWindowVisible] = useState(() => !isTauriRuntime());
  const [refreshing, setRefreshing] = useState(false);
  const [fatalError, setFatalError] = useState<string | null>(null);
  const [pendingProfileSwitch, setPendingProfileSwitch] = useState<PendingProfileSwitch | null>(null);
  const lastActivityId = useRef<string>("__init__");
  const liveRef = useRef<LiveState | null>(null);
  const liveSignatureRef = useRef("");
  const profileSaveFlushRef = useRef<(() => Promise<boolean>) | null>(null);
  const deviceSwitchSeqRef = useRef(0);
  const refreshingRef = useRef(false);
  const themeSeqRef = useRef(0);
  const lastV6sModeRef = useRef<"device" | "config">("device");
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
    if (refreshingRef.current) return;
    refreshingRef.current = true;
    setRefreshing(true);
    try {
      await api.refreshDevice();
      const data = await api.bootstrap();
      applyBootstrap(data);
      notify(data.connected ? "设备状态已刷新" : "已重新扫描，等待兼容设备", data.connected ? "success" : "info");
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      refreshingRef.current = false;
      setRefreshing(false);
    }
  }, [applyBootstrap, notify]);

  const applyLive = useCallback((next: LiveState) => {
    liveSignatureRef.current = JSON.stringify(next);
    setLive(next);
    applyTheme(next.settings.theme);
  }, []);

  // Native window visibility (minimized/tray-hidden) cannot be inferred from
  // DOM visibilityState in a hidden WebView. Rust emits these events at the
  // exact hide/show points, and the Oyrein lane gate releases immediately on
  // hide so background probes continue while the window is not shown.
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let disposed = false;
    const unlisteners: Array<() => void> = [];
    const applyVisible = (visible: boolean) => {
      if (disposed) return;
      setNativeWindowVisible(visible);
      void api.oyreinWindowVisible(visible).catch(() => {});
    };
    const attach = async () => {
      // Rust owns the native visibility state (startup hidden, tray hide,
      // minimize button, restore). Read it once and subscribe to changes.
      const initial = await api.oyreinWindowVisibleState();
      applyVisible(initial);
      const [{ listen }, { getCurrentWindow }] = await Promise.all([
        import("@tauri-apps/api/event"),
        import("@tauri-apps/api/window"),
      ]);
      const offShow = await listen("oyrein-window-visible", () => applyVisible(true));
      const offHide = await listen("oyrein-window-hidden", () => applyVisible(false));
      if (disposed) {
        offShow();
        offHide();
        return;
      }
      unlisteners.push(offShow, offHide);
      // Fallback for window managers where the native event is delayed or
      // coalesced: focus implies the window was shown/restored.
      const unlistenFocus = await getCurrentWindow().onFocusChanged(({ payload }) => {
        if (payload) applyVisible(true);
      });
      unlisteners.push(unlistenFocus);
    };
    void attach().catch(() => {});
    return () => {
      disposed = true;
      for (const off of unlisteners) off();
    };
  }, []);

  const toggleAutoSwitch = useCallback(
    async (enabled: boolean) => {
      const current = liveRef.current;
      if (!current) return;
      const next = await api.updateSettings({ ...current.settings, autoSwitchEnabled: enabled });
      applyLive(next);
    },
    [applyLive],
  );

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
    let generation = 0;
    let startedAt = 0;
    let busy = false;
    const timeoutIds = new Set<number>();
    // A WebView can be occluded by a full-screen capture overlay (for example
    // QQ's screenshot tool). A reply may then be delayed indefinitely. Keep
    // the read-only poll recoverable instead of latching on "busy" forever.
    const POLL_TIMEOUT_MS = 4000;
    const POLL_FOCUS_RETRY_MS = 1000;
    const poll = async (resume = false) => {
      if (cancelled) return;
      const now = performance.now();
      if (busy) {
        if (!resume || now - startedAt < POLL_FOCUS_RETRY_MS) return;
        // Invalidate the stalled attempt. Its late reply must not overwrite
        // the state fetched by the resumed poll.
        generation += 1;
      }
      const token = ++generation;
      startedAt = now;
      busy = true;
      let active = true;
      let timeoutId: number | undefined;
      try {
        const refresh = async () => {
          const switchSeq = deviceSwitchSeqRef.current;
          const next = await api.liveState();
          if (!active || cancelled || token !== generation || switchSeq !== deviceSwitchSeqRef.current) return;
          const signature = JSON.stringify(next);
          if (signature !== liveSignatureRef.current) {
            liveSignatureRef.current = signature;
            setLive(next);
            applyTheme(next.settings.theme);
          }
          const latestId = next.activity[0]?.id ?? "";
          if (latestId !== lastActivityId.current) {
            const full = await api.bootstrap();
            if (active && !cancelled && token === generation && switchSeq === deviceSwitchSeqRef.current) {
              applyBootstrap(full);
            }
          }
        };
        const timeout = new Promise<never>((_, reject) => {
          timeoutId = window.setTimeout(() => {
            active = false;
            reject(new Error("Live state poll timed out"));
          }, POLL_TIMEOUT_MS);
          timeoutIds.add(timeoutId);
        });
        await Promise.race([refresh(), timeout]);
        active = false;
      } catch {
        // Transient IPC failures/timeouts are retried on the next tick or as
        // soon as the window returns to the foreground. Fatal startup errors
        // are shown separately.
      } finally {
        if (timeoutId !== undefined) {
          window.clearTimeout(timeoutId);
          timeoutIds.delete(timeoutId);
        }
        if (token === generation) busy = false;
      }
    };
    const interval = window.setInterval(() => void poll(), 520);
    const resume = () => {
      if (document.visibilityState !== "hidden") void poll(true);
    };
    window.addEventListener("focus", resume);
    window.addEventListener("pageshow", resume);
    document.addEventListener("visibilitychange", resume);
    return () => {
      cancelled = true;
      window.clearInterval(interval);
      for (const id of timeoutIds) window.clearTimeout(id);
      timeoutIds.clear();
      window.removeEventListener("focus", resume);
      window.removeEventListener("pageshow", resume);
      document.removeEventListener("visibilitychange", resume);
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
    const themeSeq = ++themeSeqRef.current;
    const switchSeq = deviceSwitchSeqRef.current;
    const prevTheme = current.settings.theme;
    const nextTheme = prevTheme === "dark" ? "light" : "dark";
    setLive((prev) => (prev ? { ...prev, settings: { ...prev.settings, theme: nextTheme } } : prev));
    applyTheme(nextTheme);
    try {
      const next = await api.updateSettings({ ...current.settings, theme: nextTheme });
      if (themeSeq !== themeSeqRef.current) return;
      if (switchSeq === deviceSwitchSeqRef.current) {
        applyLive(next);
      } else {
        setLive((prev) => (prev ? { ...prev, settings: { ...prev.settings, theme: next.settings.theme } } : prev));
        applyTheme(next.settings.theme);
      }
      notify(nextTheme === "dark" ? "已切换到深色主题" : "已切换到浅色主题", "info");
    } catch (error) {
      if (themeSeq !== themeSeqRef.current) return;
      setLive((prev) => (prev ? { ...prev, settings: { ...prev.settings, theme: prevTheme } } : prev));
      applyTheme(prevTheme);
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
        : "等待兼容设备连接";
  const statusTone = demo || sleeping ? "amber" : live.connected ? "mint" : "red";
  const changeScenes = (next: SceneRule[]) => setScenes(next);
  const selectedProviderIsScyrox = Boolean(live.selectedDeviceId?.startsWith("scyrox-v6s-"));
  const selectedProviderIsOyrein = selectedInfo?.modelKey === "oyrein-pong-zero";
  const hasOyreinDevice = live.devices.some((item) => item.modelKey === "oyrein-pong-zero");
  const hasScyroxDevice = live.devices.some((item) => item.id.startsWith("scyrox-v6s-"));
  const retainV6sPage = hasScyroxDevice || selectedProviderIsScyrox;
  if (page === "device") {
    lastV6sModeRef.current = "device";
  } else if (page === "profiles") {
    lastV6sModeRef.current = "config";
  }
  const v6sActive = selectedProviderIsScyrox && (page === "device" || page === "profiles");
  const v6sMode: "device" | "config" =
    page === "device" ? "device" : page === "profiles" ? "config" : lastV6sModeRef.current;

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
          <RetainedDevicePage
              active={page === "device" && !selectedProviderIsScyrox && !selectedProviderIsOyrein}
              live={live}
              profileMeta={profileMeta}
              activity={activity}
              backupsCount={backups.length}
              onLive={applyLive}
              onNavigate={(next) => void navigate(next)}
              onRefreshAll={refreshDevice}
              refreshing={refreshing}
          />
          {retainV6sPage && (
            <RetainedV6sProviderPage
              active={v6sActive}
              mode={v6sMode}
              deviceId={selectedProviderIsScyrox ? live.selectedDeviceId : null}
              liveActiveProfile={selectedProviderIsScyrox ? (selectedInfo?.activeProfile ?? null) : null}
              autoSwitchEnabled={live.settings.autoSwitchEnabled}
              onToggleAutoSwitch={toggleAutoSwitch}
              onNavigate={(next) => void navigate(next)}
              onLive={(next) => applyLive(next as LiveState)}
            />
          )}
          {(selectedProviderIsOyrein || hasOyreinDevice) && (
            <div
              className="retained-oyrein-page"
              style={{ display: nativeWindowVisible && selectedProviderIsOyrein && (page === "device" || page === "profiles") ? "block" : "none" }}
              aria-hidden={!(nativeWindowVisible && selectedProviderIsOyrein && (page === "device" || page === "profiles"))}
            >
              <OyreinProviderPage
                active={nativeWindowVisible && selectedProviderIsOyrein && (page === "device" || page === "profiles")}
              />
            </div>
          )}
          {page === "auto" && (
            <AutoPage
              live={live}
              scenes={scenes}
              localProfiles={localProfiles}
              onLive={applyLive}
              onScenesChange={changeScenes}
              onRefreshAll={reloadData}
              onNavigate={(next) => void navigate(next)}
            />
          )}
          {page === "profiles" && !selectedProviderIsScyrox && !selectedProviderIsOyrein && (
            <ProfilesPage
              key={live.selectedDeviceId ?? "none"}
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
