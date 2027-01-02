import {
  AlertTriangle,
  AppWindow,
  ArrowRight,
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  Clock,
  FlaskConical,
  Hand,
  PauseCircle,
  Pencil,
  Play,
  Plus,
  Power,
  Radar,
  RefreshCw,
  RotateCcw,
  SlidersHorizontal,
  Trash2,
  X,
  XCircle,
  Zap,
} from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import "../styles/user-auto.css";
import { RuleDialog } from "../components/RuleDialog";
import {
  Button,
  ConfirmDialog,
  PageHeader,
  Switch,
  useToast,
} from "../components/ui";
import { api, errorMessage } from "../lib/api";
import type {
  DeviceInfo,
  LiveState,
  LocalProfile,
  PageKey,
  SceneRule,
  TargetSpec,
} from "../types";
import {
  clone,
  defaultProfile,
  parseTargetValue,
  targetLabel,
  targetValue,
  uid,
} from "../types";

type QuickDock = "top-left" | "top-right" | "bottom-left" | "bottom-right";

const QUICK_DOCK_KEY = "wlhub.auto.quick-dock";
const QUICK_DOCKS: { value: QuickDock; label: string }[] = [
  { value: "top-left", label: "左上" },
  { value: "top-right", label: "右上" },
  { value: "bottom-left", label: "左下" },
  { value: "bottom-right", label: "右下" },
];

function isQuickDock(value: string | null): value is QuickDock {
  return QUICK_DOCKS.some((item) => item.value === value);
}

function readQuickDock(): QuickDock {
  if (typeof window === "undefined") return "top-right";
  try {
    const stored = window.localStorage.getItem(QUICK_DOCK_KEY);
    return isQuickDock(stored) ? stored : "top-right";
  } catch {
    return "top-right";
  }
}

function statePresentation(state: string) {
  switch (state) {
    case "disabled":
      return { title: "自动切换已暂停", tone: "amber", Icon: PauseCircle };
    case "candidate":
      return { title: "准备切换配置", tone: "amber", Icon: Clock };
    case "pending":
      return { title: "切换等待中", tone: "amber", Icon: Clock };
    case "switched":
      return { title: "已切换目标配置", tone: "mint", Icon: CheckCircle2 };
    case "restored":
      return { title: "已恢复配置", tone: "mint", Icon: RotateCcw };
    case "manual_hold":
      return { title: "本设备手动保持中", tone: "amber", Icon: Hand };
    case "no_device":
    case "offline":
      return { title: "设备离线", tone: "red", Icon: AlertTriangle };
    case "sleeping":
      return { title: "设备休眠或离线", tone: "amber", Icon: Clock };
    case "error":
      return { title: "切换需要处理", tone: "red", Icon: XCircle };
    case "observing":
    case "idle":
      return { title: "自动切换正在守护", tone: "mint", Icon: Radar };
    default:
      return { title: "自动切换引擎", tone: "muted", Icon: Radar };
  }
}

/** A stopped master switch overrides passive per-device engine states. */
function deviceStatePresentation(state: string, autoEnabled: boolean) {
  const passive = state === "idle" || state === "observing";
  if (!autoEnabled && passive) return statePresentation("disabled");
  if (passive) return { title: "守护中", tone: "mint", Icon: Radar };
  return statePresentation(state);
}

function sceneApplies(scene: SceneRule, device: DeviceInfo) {
  return scene.scope === "all" || scene.deviceIds.includes(device.id);
}

function resolveSceneTarget(scene: SceneRule, device: DeviceInfo): TargetSpec {
  return (
    scene.targets[`device:${device.id}`] ??
    scene.targets[`model:${device.modelKey}`] ??
    scene.targets.default ?? { kind: "keep" }
  );
}

function emptyLocalProfile(deviceId: string, name: string, baseSlot: number) {
  const settings = clone(defaultProfile(baseSlot));
  const now = new Date().toISOString();
  return {
    id: uid("local"),
    deviceId,
    name,
    settings,
    createdAt: now,
    updatedAt: now,
  } satisfies LocalProfile;
}

export function AutoPage({
  live,
  scenes,
  localProfiles,
  onLive,
  onScenesChange,
  onRefreshAll,
  onNavigate,
}: {
  live: LiveState;
  scenes: SceneRule[];
  localProfiles: LocalProfile[];
  onLive: (live: LiveState) => void;
  onScenesChange: (scenes: SceneRule[]) => void;
  onRefreshAll: () => Promise<void>;
  onNavigate: (page: PageKey) => void;
}) {
  const { notify } = useToast();
  const [dialogOpen, setDialogOpen] = useState(false);
  const [editingScene, setEditingScene] = useState<SceneRule | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<SceneRule | null>(null);
  const [deleteLocal, setDeleteLocal] = useState<LocalProfile | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [reordering, setReordering] = useState(false);
  const [sceneBusy, setSceneBusy] = useState(false);
  const [settingsBusy, setSettingsBusy] = useState(false);
  const [simulating, setSimulating] = useState<string | null>(null);
  const [newLocalName, setNewLocalName] = useState("");
  const [savingLocal, setSavingLocal] = useState(false);
  const [manualSlotBusy, setManualSlotBusy] = useState<number | null>(null);
  const [defaultSavingId, setDefaultSavingId] = useState<string | null>(null);
  const [quickOpen, setQuickOpen] = useState(false);
  const [quickVisible, setQuickVisible] = useState(false);
  const [quickClosing, setQuickClosing] = useState(false);
  const [quickDock, setQuickDock] = useState<QuickDock>(readQuickDock);
  const [quickTop, setQuickTop] = useState(142);

  const pageHeaderRef = useRef<HTMLElement>(null);
  const quickTriggerRef = useRef<HTMLSpanElement>(null);
  const quickPanelRef = useRef<HTMLDivElement>(null);
  const quickShown = quickOpen || quickVisible;

  const demo = live.settings.demoMode;
  const selectedId = live.selectedDeviceId;
  const selectedDevice = live.devices.find((device) => device.id === selectedId) ?? live.devices[0] ?? null;
  const currentApp = live.runtime.currentApp;
  const onlineCount = live.devices.filter((device) => device.connected).length;
  const enabledSceneCount = scenes.filter((scene) => scene.enabled).length;
  const selectedRuntime = live.runtime.devices.find((view) => view.deviceId === selectedDevice?.id);
  const runtimeState = selectedRuntime?.state ?? live.runtime.state;
  const pausedAtRest = !live.settings.autoSwitchEnabled && (runtimeState === "observing" || runtimeState === "idle");
  const presentation = statePresentation(pausedAtRest ? "disabled" : runtimeState);
  const RuntimeIcon = presentation.Icon;
  const selectedLocals = localProfiles.filter((profile) => profile.deviceId === selectedDevice?.id);
  const selectedIsOyrein = selectedDevice?.modelKey === "oyrein-pong-zero";
  const selectedCanLocal = Boolean(selectedDevice && !selectedIsOyrein);
  const switchOyreinSlot = async (slot: number) => {
    if (!selectedDevice || selectedIsOyrein === false || manualSlotBusy !== null) return;
    setManualSlotBusy(slot);
    try {
      const next = await api.switchProfile(slot, selectedDevice.id);
      onLive(next);
      notify(`已切换到配置 ${slot}`, "success");
    } catch (error) {
      // The backend never retries a possibly delivered SET. Re-read snapshot
      // before asking the user whether to retry a failed confirmation.
      notify(errorMessage(error), "error");
    } finally {
      setManualSlotBusy(null);
    }
  };
  const updateDefaultTarget = async (deviceId: string, value: string) => {
    if (defaultSavingId !== null) return;
    const target = parseTargetValue(value);
    if (target.kind === "local") return;
    setDefaultSavingId(deviceId);
    try {
      const next = await api.setDeviceDefault(deviceId, target);
      onLive(next);
      notify(
        target.kind === "onboard"
          ? `已将配置 ${target.slot} 设为默认配置`
          : "已取消默认配置",
        "success",
      );
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setDefaultSavingId(null);
    }
  };
  const dockSide = quickDock.endsWith("left") ? "left" : "right";
  const matchedSceneLabel = (id?: string | null) => {
    if (!id) return null;
    const scene = scenes.find((item) => item.id === id);
    return scene ? scene.processName.replace(/\.exe$/i, "") : id;
  };

  useLayoutEffect(() => {
    if (!quickOpen) return;
    const syncQuickTop = () => {
      const rect = pageHeaderRef.current?.getBoundingClientRect();
      if (!rect) return;
      setQuickTop(Math.max(142, Math.round(rect.top)));
    };
    syncQuickTop();
    window.addEventListener("resize", syncQuickTop);
    document.addEventListener("scroll", syncQuickTop, true);
    return () => {
      window.removeEventListener("resize", syncQuickTop);
      document.removeEventListener("scroll", syncQuickTop, true);
    };
  }, [quickOpen, quickDock]);

  useEffect(() => {
    if (quickOpen) {
      setQuickVisible(true);
      setQuickClosing(false);
      return;
    }
    if (!quickVisible) return;
    setQuickClosing(true);
    const timer = window.setTimeout(() => {
      setQuickVisible(false);
      setQuickClosing(false);
    }, 180);
    return () => window.clearTimeout(timer);
  }, [quickOpen, quickVisible]);

  useEffect(() => {
    if (!quickOpen) return;
    quickPanelRef.current?.focus({ preventScroll: true });
    const handlePointerDown = (event: PointerEvent) => {
      const target = event.target;
      if (!(target instanceof Node)) return;
      if (quickPanelRef.current?.contains(target) || quickTriggerRef.current?.contains(target)) return;
      setQuickOpen(false);
    };
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      setQuickOpen(false);
      quickTriggerRef.current?.querySelector<HTMLButtonElement>("button")?.focus();
    };
    document.addEventListener("pointerdown", handlePointerDown);
    document.addEventListener("keydown", handleKeyDown);
    return () => {
      document.removeEventListener("pointerdown", handlePointerDown);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [quickOpen]);

  useEffect(() => {
    if (onlineCount === 0) setQuickOpen(false);
  }, [onlineCount]);

  const changeQuickDock = (next: QuickDock) => {
    setQuickDock(next);
    try {
      window.localStorage.setItem(QUICK_DOCK_KEY, next);
    } catch {
      // Storage can be unavailable in restricted previews; the session choice still applies.
    }
  };

  const reload = async (nextScenes?: SceneRule[]) => {
    if (nextScenes) onScenesChange(nextScenes);
    await onRefreshAll();
  };

  const openNew = () => {
    setQuickOpen(false);
    setEditingScene(null);
    setDialogOpen(true);
  };

  const saveScene = async (nextScenes: SceneRule[]) => {
    onScenesChange(nextScenes);
    await onRefreshAll();
  };

  const updateAutoEnabled = async (enabled: boolean) => {
    if (settingsBusy) return;
    setSettingsBusy(true);
    try {
      const next = await api.updateSettings({ ...live.settings, autoSwitchEnabled: enabled });
      onLive(next);
      notify(enabled ? "自动切换已开启，每台设备将独立执行" : "自动切换已暂停，仍可手动切换", enabled ? "success" : "info");
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setSettingsBusy(false);
    }
  };

  const updateDebounce = async (value: string) => {
    if (settingsBusy) return;
    setSettingsBusy(true);
    try {
      const next = await api.updateSettings({ ...live.settings, debounceMs: Number(value) });
      onLive(next);
      notify(`切换防抖已设为 ${value} ms`);
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setSettingsBusy(false);
    }
  };

  const savingLocalRef = useRef(false);
  const simTimerRef = useRef<number | null>(null);
  useEffect(() => () => {
    if (simTimerRef.current !== null) window.clearTimeout(simTimerRef.current);
  }, []);
  const sceneMutating = sceneBusy || reordering || deleting;

  const toggleScene = async (scene: SceneRule, enabled: boolean) => {
    if (sceneMutating) return;
    setSceneBusy(true);
    try {
      const next = await api.upsertScene({ ...scene, enabled });
      await reload(next);
      notify(enabled ? `场景「${scene.processName}」已启用` : `场景「${scene.processName}」已停用`, "info");
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setSceneBusy(false);
    }
  };

  const moveScene = async (scene: SceneRule, direction: -1 | 1) => {
    const index = scenes.findIndex((item) => item.id === scene.id);
    const swap = index + direction;
    if (index < 0 || swap < 0 || swap >= scenes.length || sceneMutating) return;
    const ids = scenes.map((item) => item.id);
    [ids[index], ids[swap]] = [ids[swap]!, ids[index]!];
    setReordering(true);
    try {
      const next = await api.reorderScenes(ids);
      await reload(next);
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setReordering(false);
    }
  };

  const deleteScene = async () => {
    if (!deleteTarget || sceneMutating) return;
    setDeleting(true);
    try {
      const next = await api.deleteScene(deleteTarget.id);
      await reload(next);
      notify(`场景「${deleteTarget.processName}」已删除`, "info");
      setDeleteTarget(null);
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setDeleting(false);
    }
  };

  const simulate = async (processName: string | null) => {
    setSimulating(processName ?? "__release__");
    try {
      const next = await api.setDemoForeground(processName, processName ? `${processName.replace(/\.exe$/i, "")} · 模拟窗口` : undefined);
      onLive(next);
      notify(processName ? `已模拟 ${processName} 来到前台，各设备将分别解析目标` : "已释放前台模拟", "info");
      if (simTimerRef.current !== null) window.clearTimeout(simTimerRef.current);
      simTimerRef.current = window.setTimeout(() => { simTimerRef.current = null; setSimulating(null); }, 750);
    } catch (error) {
      setSimulating(null);
      notify(errorMessage(error), "error");
    }
  };

  const saveCurrentAsLocal = async () => {
    if (!selectedDevice || !selectedCanLocal || !live.device || savingLocalRef.current) return;
    const name = newLocalName.trim();
    if (!name) {
      notify("请先填写本地配置名称，例如“修图 1600”", "error");
      return;
    }
    const base =
      live.device.profiles.find((profile) => profile.id === live.device!.activeProfile) ??
      live.device.profiles[0];
    if (!base) return;
    savingLocalRef.current = true;
    setSavingLocal(true);
    try {
      if (selectedLocals.some((profile) => profile.name === name)) {
        notify("当前设备已有同名本地配置，请换一个名称", "error");
        return;
      }
      const profile = emptyLocalProfile(selectedDevice.id, name, live.device.activeProfile);
      profile.settings = clone(base);
      profile.settings.id = live.device.activeProfile;
      await api.upsertLocalProfile(profile);
      setNewLocalName("");
      await onRefreshAll();
      notify(`已把 ${selectedDevice.displayName} 当前配置保存为本地配置“${name}”`, "success");
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      savingLocalRef.current = false;
      setSavingLocal(false);
    }
  };

  const removeLocal = async () => {
    if (!deleteLocal || sceneMutating) return;
    setDeleting(true);
    try {
      await api.deleteLocalProfile(deleteLocal.deviceId, deleteLocal.id);
      setDeleteLocal(null);
      await onRefreshAll();
      notify(`本地配置“${deleteLocal.name}”已删除`, "info");
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setDeleting(false);
    }
  };

  // Auto-switch only applies to a linked mouse. A persisted "enabled"
  // preference may briefly outlive the transport; it must not make this page
  // look active or expose restore/retry diagnostics while nothing is online.
  if (onlineCount === 0) {
    return (
      <div className="page page-profiles auto-disconnected-page">
        <PageHeader title="自动切换" subtitle="" />
        <section className="profiles-empty auto-disconnected-empty panel">
          <span className="profiles-empty-icon" aria-hidden="true"><Radar size={30} /></span>
          <h2>连接设备后即可使用自动切换</h2>
          <div>
            <Button variant="primary" icon={<ArrowRight size={16} />} onClick={() => onNavigate("device")}>
              前往我的设备
            </Button>
          </div>
        </section>
      </div>
    );
  }

  return (
    <div className={`page v2-auto-page user-auto${quickShown ? ` has-quick-panel ua-dock-${dockSide}` : ""}`}>
      <header className="ua-page-head" ref={pageHeaderRef}>
        <div className="ua-page-heading">
          <div className="ua-page-title-row">
            <h1>自动切换</h1>
            <span className={`ua-auto-pill ${live.settings.autoSwitchEnabled ? "is-on" : "is-off"}`}>
              <span aria-hidden="true" />
              {live.settings.autoSwitchEnabled ? "已开启" : "已暂停"}
            </span>
          </div>
        </div>
        <div className="page-actions">
          <span className="ua-quick-trigger" ref={quickTriggerRef}>
            <Button
              variant="secondary"
              icon={<SlidersHorizontal size={15} />}
              aria-label="打开自动切换快速开关"
              aria-haspopup="dialog"
              aria-expanded={quickOpen}
              aria-controls="ua-quick-switch-panel"
              onClick={() => setQuickOpen((open) => !open)}
            >
              快速开关
            </Button>
          </span>
          <Button variant="primary" icon={<Plus size={16} />} onClick={openNew}>
            新增场景
          </Button>
        </div>
      </header>

      <section className="v2-auto-hero panel">
        <div className="v2-auto-status">
          <div className="v2-auto-status-head">
            <span className={`v2-status-icon tone-${presentation.tone}`}><RuntimeIcon size={19} /></span>
            <div className="ua-status-copy">
              <h2 key={`${pausedAtRest ? "paused" : runtimeState}:${presentation.title}`} className="ua-state-swap">{presentation.title}</h2>
            </div>
            <div className="v2-auto-stats" aria-label="自动切换概况">
              <div><small>启用场景</small><b>{enabledSceneCount}<span> / {scenes.length}</span></b></div>
              <div><small>在线设备</small><b>{onlineCount}<span> / {live.devices.length}</span></b></div>
            </div>
          </div>
          <div className="v2-app-flow">
            <div className="v2-app-node">
              <span className="v2-node-icon"><AppWindow size={16} /></span>
              <div className="ua-node-copy">
                <small>当前前台</small>
                <b key={currentApp?.processName ?? "waiting"} className="ua-value-swap" title={currentApp?.processName}>{currentApp?.processName ?? "等待前台窗口"}</b>
              </div>
            </div>
            <ArrowRight size={16} className="v2-flow-arrow" />
            <div className="v2-app-node v2-app-node-target">
              <span className="v2-node-icon"><Zap size={16} /></span>
              <div className="ua-node-copy">
                <small>当前选中设备 · {selectedDevice?.displayName ?? "—"}</small>
                <b key={selectedRuntime?.targetLabel ?? "keep"} className="ua-value-swap" title={selectedRuntime?.targetLabel}>{selectedRuntime?.targetLabel ?? "保持当前"}</b>
              </div>
            </div>
          </div>
        </div>
        <aside className="v2-auto-control">
          <div className="master-switch-card">
            <div>
              <strong title="目标应用在前台时切换到绑定配置，退出后恢复默认配置；未设置时保持原选择。">自动切换</strong>
            </div>
            <Switch
              checked={live.settings.autoSwitchEnabled}
              onChange={(checked) => void updateAutoEnabled(checked)}
              disabled={settingsBusy}
              size="lg"
              label="自动切换总开关"
            />
          </div>
          <label className="v2-debounce-row">
            <span><Clock size={14} /> 切换防抖</span>
            <select
              aria-label="切换防抖时长"
              value={live.settings.debounceMs}
              disabled={settingsBusy}
              onChange={(event) => void updateDebounce(event.target.value)}
            >
              {[100, 150, 200, 350, 500, 600, 800, 1000, 1500, 2000].map((ms) => (
                <option key={ms} value={ms}>{ms} ms</option>
              ))}
            </select>
          </label>
        </aside>
      </section>

      <section className="v2-runtime-section">
        <div className="v2-section-head">
          <h2>设备运行状态</h2>
        </div>
        {live.devices.length === 0 ? (
          <div className="ua-runtime-empty panel">
            <Radar size={18} />
            <div>
              <b>暂无已接入设备</b>
              <span>连接设备后，这里会显示各设备的目标与运行状态。</span>
            </div>
          </div>
        ) : (
          <div className="v2-runtime-grid">
            {live.devices.map((device) => {
              const view = live.runtime.devices.find((item) => item.deviceId === device.id);
              const localActive = device.modelKey === "oyrein-pong-zero" ? undefined : localProfiles.find(
                (profile) => profile.id === (view?.activeLocalProfileId ?? device.activeLocalProfileId),
              );
              const rawState = device.sleeping ? "sleeping" : device.connected ? (view?.state ?? "idle") : "offline";
              const state = deviceStatePresentation(rawState, live.settings.autoSwitchEnabled);
              const StateIcon = state.Icon;
              const lastSource = view?.lastSwitch?.source === "auto"
                ? "自动"
                : view?.lastSwitch?.source === "restore" ? "恢复" : "手动";
              const footerDetail = view?.suppressedProcess
                ? "手动保持当前应用"
                : view?.lastSwitch
                  ? `最近：配置 ${view.lastSwitch.profile} · ${lastSource}`
                  : null;
              return (
                <article key={device.id} className={`v2-runtime-card tone-${state.tone} ${device.id === selectedId ? "is-selected" : ""}`}>
                  <header>
                    <div className="ua-runtime-title">
                      <h3 title={`${device.connectionLabel} · 固件 ${device.firmware}`}>{device.displayName}</h3>
                    </div>
                    <span key={`${rawState}:${state.title}:${live.settings.autoSwitchEnabled}`} className={`v2-runtime-badge tone-${state.tone} ua-state-swap`}><StateIcon size={12} /> {state.title}</span>
                  </header>
                  <div className="v2-runtime-meta">
                    <div>
                      <small>目标</small>
                      <b key={view?.target ? targetLabel(view.target, localProfiles, device.id) : "keep"} className="ua-value-swap" title={view?.target ? targetLabel(view.target, localProfiles, device.id) : undefined}>
                        {view?.target ? targetLabel(view.target, localProfiles, device.id) : "保持当前"}
                      </b>
                    </div>
                    <div>
                      <small>当前配置</small>
                      <b key={localActive ? `local:${localActive.id}:${localActive.name}` : `onboard:${device.activeProfile}`} className="ua-value-swap" title={localActive ? localActive.name : `板载 ${device.activeProfile}`}>
                        {localActive ? `本地 · ${localActive.name}` : `板载 ${device.activeProfile}`}
                      </b>
                    </div>
                    <div>
                      <small>命中场景</small>
                      <b key={matchedSceneLabel(view?.matchedRuleId) ?? "none"} className="ua-value-swap" title={view?.matchedRuleId ?? undefined}>{matchedSceneLabel(view?.matchedRuleId) ?? "—"}</b>
                    </div>
                  </div>
                  <label className="v2-runtime-default">
                    <span>默认配置</span>
                    <select
                      aria-label={`${device.displayName} 默认配置`}
                      value={targetValue(device.defaultTarget)}
                      disabled={defaultSavingId !== null}
                      onChange={(event) => void updateDefaultTarget(device.id, event.target.value)}
                    >
                      <option value="keep">保持当前</option>
                      {Array.from({ length: device.profileCount }, (_, index) => index + 1).map((slot) => (
                        <option key={slot} value={`onboard:${slot}`}>配置 {slot}</option>
                      ))}
                    </select>
                  </label>
                  <footer>
                    <span><span className={`device-dot ${device.sleeping ? "is-sleeping" : device.connected ? "" : "is-offline"}`} /> {device.sleeping ? "休眠或离线" : device.connected ? "在线" : "离线"}</span>
                    <span key={footerDetail ?? "idle"} className={footerDetail ? "ua-value-swap" : undefined} aria-hidden={!footerDetail}>{footerDetail ?? ""}</span>
                  </footer>
                </article>
              );
            })}
          </div>
        )}
      </section>

      {demo && (
        <section className="demo-console panel v2-demo-console">
          <div className="demo-console-title">
            <span className="demo-console-icon"><FlaskConical size={16} /></span>
            <div>
              <b>演示控制台 · {live.devices.length} 台虚拟设备</b>
            </div>
          </div>
          <div className="demo-console-actions">
            {scenes.map((scene) => {
              const active = currentApp?.processName.toLowerCase() === scene.processName.toLowerCase();
              const busy = simulating === scene.processName;
              return (
                <button
                  key={scene.id}
                  type="button"
                  className={`demo-app-btn ${active ? "is-active" : ""}`}
                  onClick={() => void simulate(scene.processName)}
                  disabled={simulating !== null}
                >
                  {busy ? <RefreshCw size={13} className="spin" /> : <Play size={12} />}
                  <span>{scene.processName.replace(/\.exe$/i, "")}</span>
                  <i aria-hidden="true" />
                </button>
              );
            })}
            <button
              type="button"
              className="demo-app-btn demo-release demo-other-app"
              onClick={() => void simulate("NotATarget.exe")}
              disabled={simulating !== null}
            >
              <AppWindow size={13} /> 非目标应用
            </button>
            <button
              type="button"
              className="demo-app-btn demo-release"
              onClick={() => void simulate(null)}
              disabled={simulating !== null}
            >
              <RotateCcw size={13} /> 释放前台模拟
            </button>
          </div>
        </section>
      )}

      <div className="v2-auto-columns">
        <section className="rules-panel panel v2-scenes-panel">
          <div className="rules-head">
            <div>
              <h2>应用场景 <span>{scenes.length}</span></h2>
            </div>
            <Button variant="primary" icon={<Plus size={16} />} onClick={openNew}>新增场景</Button>
          </div>
          {scenes.length === 0 ? (
            <div className="rules-empty">
              <span className="rules-empty-icon"><AppWindow size={21} /></span>
              <h3>还没有应用场景</h3>
              <p>新增场景，为各设备指定进入目标应用时的临时配置。</p>
              <Button variant="primary" icon={<Plus size={16} />} onClick={openNew}>新增场景</Button>
            </div>
          ) : (
            <div className="rules-list">
              {scenes.map((scene, index) => {
                const appliedDevices = live.devices.filter((device) => sceneApplies(scene, device));
                return (
                  <article key={scene.id} className={`rule-row v2-scene-row ${!scene.enabled ? "is-disabled" : ""}`}>
                    <div className="rule-order"><span>{String(index + 1).padStart(2, "0")}</span></div>
                    <div className="rule-main">
                      <div className="rule-title-line">
                        <span className="rule-process"><AppWindow size={14} /> {scene.processName}</span>
                        <span className="v2-scope-badge">{scene.scope === "devices" ? `仅 ${scene.deviceIds.length} 台设备` : "全部设备"}</span>
                        {scene.windowTitleContains && <span className="v2-title-filter">标题包含“{scene.windowTitleContains}”</span>}
                      </div>
                      {scene.note && <p className="rule-note">{scene.note}</p>}
                      <div className="v2-target-chips">
                        {appliedDevices.map((device) => {
                          const target = resolveSceneTarget(scene, device);
                          const label = targetLabel(target, localProfiles, device.id);
                          return (
                            <span key={device.id} className={`v2-target-chip ${target.kind === "local" ? "is-local" : target.kind === "keep" ? "is-keep" : ""}`}>
                              <b>{device.displayName}</b>
                              <ArrowRight size={10} />
                              <span title={label}>{label}</span>
                            </span>
                          );
                        })}
                        {appliedDevices.length === 0 && <span className="v2-target-chip is-keep">该场景不匹配当前任何设备</span>}
                      </div>
                    </div>
                    <div className="rule-actions">
                      <Switch
                        checked={scene.enabled}
                        onChange={(checked) => void toggleScene(scene, checked)}
                        disabled={sceneBusy}
                        size="sm"
                        label={`启用场景 ${scene.processName}`}
                      />
                      <div className="rule-icon-buttons">
                        <button type="button" className="icon-mini" disabled={index === 0 || sceneMutating} onClick={() => void moveScene(scene, -1)} aria-label="上移场景"><ChevronUp size={15} /></button>
                        <button type="button" className="icon-mini" disabled={index === scenes.length - 1 || sceneMutating} onClick={() => void moveScene(scene, 1)} aria-label="下移场景"><ChevronDown size={15} /></button>
                        <button type="button" className="icon-mini" disabled={sceneMutating} onClick={() => { setQuickOpen(false); setEditingScene(scene); setDialogOpen(true); }} aria-label="编辑场景"><Pencil size={14} /></button>
                        <button type="button" className="icon-mini danger" disabled={sceneMutating} onClick={() => setDeleteTarget(scene)} aria-label="删除场景"><Trash2 size={14} /></button>
                      </div>
                    </div>
                  </article>
                );
              })}
            </div>
          )}
        </section>

        <aside className="v2-auto-side">
          {selectedIsOyrein && <section className="panel v2-local-panel">
            <div className="v2-side-head">
              <div><h2>手动选择板载配置</h2></div>
            </div>
            <div className="v2-local-list">
              {[1, 2, 3].map((slot) => (
                <div key={slot} className={`v2-local-row ${selectedDevice?.activeProfile === slot ? "is-active" : ""}`}>
                  <div className="v2-local-main"><b>配置 {slot}</b></div>
                  <Button
                    variant={selectedDevice?.activeProfile === slot ? "primary" : "secondary"}
                    loading={manualSlotBusy === slot}
                    disabled={!selectedDevice?.connected || manualSlotBusy !== null}
                    onClick={() => void switchOyreinSlot(slot)}
                  >切换</Button>
                </div>
              ))}
            </div>
          </section>}
          {selectedCanLocal && <section className="panel v2-local-panel">
            <div className="v2-side-head">
              <div>
                <h2>本地软件配置</h2>
                <p>{selectedDevice?.displayName ?? "连接设备后可保存本地配置"}</p>
              </div>
              <span className="v2-count-badge">{selectedLocals.length}</span>
            </div>
            <div className="v2-local-create">
              <input
                value={newLocalName}
                onChange={(event) => setNewLocalName(event.target.value)}
                placeholder="例如：修图 1600 DPI"
                maxLength={32}
                aria-label="本地配置名称"
                onKeyDown={(event) => { if (event.key === "Enter" && !savingLocal) void saveCurrentAsLocal(); }}
              />
              <Button variant="primary" icon={<Plus size={15} />} loading={savingLocal} onClick={() => void saveCurrentAsLocal()} disabled={!selectedDevice}>
                存当前配置
              </Button>
            </div>
            {selectedLocals.length === 0 ? (
              <div className="v2-local-empty">
                {selectedDevice ? "暂无本地配置。保存当前配置后即可在场景中选用。" : "暂无可用设备配置。"}
              </div>
            ) : (
              <div className="v2-local-list">
                {selectedLocals.map((profile) => {
                  const active = selectedDevice?.activeLocalProfileId === profile.id;
                  const dpi = profile.settings.dpiStages[profile.settings.activeDpiStage - 1]?.x ?? profile.settings.activeDpiX;
                  const polling = profile.settings.pollingRate >= 1000
                    ? `${profile.settings.pollingRate / 1000}K`
                    : profile.settings.pollingRate;
                  return (
                    <div key={profile.id} className={`v2-local-row ${active ? "is-active" : ""}`}>
                      <div className="v2-local-main">
                        <div className="v2-local-name">
                          <b>{profile.name}</b>
                          {active && <span className="v2-active-badge">当前应用</span>}
                        </div>
                        <small>{dpi} DPI · {polling} Hz · 消抖 {profile.settings.debounceMs} ms</small>
                      </div>
                      <button type="button" className="icon-mini danger" aria-label={`删除本地配置 ${profile.name}`} onClick={() => setDeleteLocal(profile)}>
                        <Trash2 size={14} />
                      </button>
                    </div>
                  );
                })}
              </div>
            )}
          </section>
          }
        </aside>
      </div>

      <RuleDialog
        open={dialogOpen}
        scene={editingScene}
        devices={live.devices}
        localProfiles={localProfiles}
        defaultDeviceId={selectedId}
        onClose={() => setDialogOpen(false)}
        onSaved={(next) => void saveScene(next)}
      />

      <ConfirmDialog
        open={Boolean(deleteTarget)}
        title="删除应用场景"
        message={
          deleteTarget
            ? `确定删除「${deleteTarget.processName}」的场景吗？删除后，该应用不再触发自动切换；若设备正被该应用临时覆盖，将恢复默认配置（未设置时保持原选择配置）。`
            : ""
        }
        confirmLabel="删除场景"
        danger
        busy={deleting}
        onClose={() => setDeleteTarget(null)}
        onConfirm={() => void deleteScene()}
      />

      <ConfirmDialog
        open={Boolean(deleteLocal)}
        title="删除本地配置"
        message={
          deleteLocal
            ? `确定删除「${deleteLocal.name}」吗？仍被场景引用的本地配置会保留并提示先调整目标。`
            : ""
        }
        confirmLabel="删除本地配置"
        danger
        busy={deleting}
        onClose={() => setDeleteLocal(null)}
        onConfirm={() => void removeLocal()}
      />

      {quickShown && createPortal(
        <aside
          ref={quickPanelRef}
          id="ua-quick-switch-panel"
          className={`ua-quick-panel dock-${quickDock}${quickClosing && !quickOpen ? " is-closing" : ""}`}
          role="dialog"
          aria-label="自动切换快速开关"
          tabIndex={-1}
          style={{ ["--ua-quick-top" as string]: `${quickTop}px` }}
        >
          <header className="ua-quick-head">
            <div className="ua-quick-heading">
              <span className="ua-quick-icon"><SlidersHorizontal size={16} /></span>
              <div>
                <h2>快速开关</h2>
                <p>更改即时保存并生效</p>
              </div>
            </div>
            <button
              type="button"
              className="ua-quick-close"
              aria-label="关闭快速开关"
              onClick={() => {
                setQuickOpen(false);
                quickTriggerRef.current?.querySelector<HTMLButtonElement>("button")?.focus();
              }}
            >
              <X size={15} />
            </button>
          </header>

          <div className="ua-dock-row">
            <span>停靠位置</span>
            <div className="ua-dock-picker" role="radiogroup" aria-label="快速开关位置">
              {QUICK_DOCKS.map((item) => (
                <button
                  key={item.value}
                  type="button"
                  role="radio"
                  aria-checked={quickDock === item.value}
                  aria-label={item.label}
                  title={`停靠${item.label}`}
                  className={`ua-dock-btn ${quickDock === item.value ? "is-active" : ""} dock-${item.value}`}
                  onClick={() => changeQuickDock(item.value)}
                >
                  <span className={`ua-dock-glyph dock-${item.value}`} aria-hidden="true" />
                  {item.label}
                </button>
              ))}
            </div>
          </div>

          <div className="ua-quick-global">
            <div className="ua-quick-global-copy">
              <span className="ua-quick-row-icon"><Power size={15} /></span>
              <div>
                <b>自动切换</b>
                <small>{live.settings.autoSwitchEnabled ? "已开启" : "已暂停"} · 防抖 {live.settings.debounceMs} ms</small>
              </div>
            </div>
            <Switch
              checked={live.settings.autoSwitchEnabled}
              onChange={(checked) => void updateAutoEnabled(checked)}
              disabled={settingsBusy}
              label="快速开关：全局自动"
            />
          </div>

          <div className="ua-quick-section-title">
            <span>场景规则</span>
            <small>{enabledSceneCount} / {scenes.length} 已启用</small>
          </div>
          <div className="ua-quick-scenes">
            {scenes.length === 0 ? (
              <p className="ua-quick-empty">暂无应用场景</p>
            ) : (
              scenes.map((scene) => (
                <div key={scene.id} className={`ua-quick-scene ${!scene.enabled ? "is-off" : ""}`}>
                  <div className="ua-quick-scene-copy">
                    <b title={scene.processName}>{scene.processName}</b>
                    <small>
                      {scene.scope === "devices" ? `仅 ${scene.deviceIds.length} 台设备` : "全部设备"}
                      {scene.windowTitleContains ? ` · 标题含“${scene.windowTitleContains}”` : ""}
                    </small>
                  </div>
                  <Switch
                    checked={scene.enabled}
                    onChange={(checked) => void toggleScene(scene, checked)}
                    disabled={sceneBusy}
                    size="sm"
                    label={`快速启用场景 ${scene.processName}`}
                  />
                </div>
              ))
            )}
          </div>
        </aside>,
        document.body,
      )}
    </div>
  );
}
