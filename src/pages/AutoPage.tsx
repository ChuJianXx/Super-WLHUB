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
  Radar,
  RefreshCw,
  RotateCcw,
  Trash2,
  XCircle,
  Zap,
} from "lucide-react";
import { useMemo, useState } from "react";
import { api, errorMessage } from "../lib/api";
import { RuleDialog } from "../components/RuleDialog";
import {
  Button,
  ConfirmDialog,
  PageHeader,
  Switch,
  useToast,
} from "../components/ui";
import type {
  DeviceInfo,
  LiveState,
  LocalProfile,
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

function statePresentation(state: string) {
  switch (state) {
    case "disabled":
      return { title: "自动切换已暂停", tone: "amber", Icon: PauseCircle };
    case "candidate":
      return { title: "准备应用目标配置", tone: "amber", Icon: Clock };
    case "switched":
      return { title: "已完成设备目标切换", tone: "mint", Icon: CheckCircle2 };
    case "manual_hold":
      return { title: "本设备手动保持中", tone: "amber", Icon: Hand };
    case "no_device":
    case "offline":
      return { title: "设备离线，规则保持就绪", tone: "red", Icon: AlertTriangle };
    case "error":
      return { title: "目标应用需要处理", tone: "red", Icon: XCircle };
    case "observing":
    case "idle":
      return { title: "自动切换正在守护", tone: "mint", Icon: Radar };
    default:
      return { title: "自动切换引擎", tone: "muted", Icon: Radar };
  }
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
}: {
  live: LiveState;
  scenes: SceneRule[];
  localProfiles: LocalProfile[];
  onLive: (live: LiveState) => void;
  onScenesChange: (scenes: SceneRule[]) => void;
  onRefreshAll: () => Promise<void>;
}) {
  const { notify } = useToast();
  const [dialogOpen, setDialogOpen] = useState(false);
  const [editingScene, setEditingScene] = useState<SceneRule | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<SceneRule | null>(null);
  const [deleteLocal, setDeleteLocal] = useState<LocalProfile | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [reordering, setReordering] = useState(false);
  const [simulating, setSimulating] = useState<string | null>(null);
  const [newLocalName, setNewLocalName] = useState("");
  const [savingLocal, setSavingLocal] = useState(false);

  const demo = live.settings.demoMode;
  const selectedId = live.selectedDeviceId;
  const selectedDevice = live.devices.find((device) => device.id === selectedId) ?? live.devices[0] ?? null;
  const currentApp = live.runtime.currentApp;
  const onlineCount = live.devices.filter((device) => device.connected).length;
  const autoCount = live.activity.filter((event) => event.kind === "auto-switch" && event.source === "auto").length;
  const selectedRuntime = live.runtime.devices.find((view) => view.deviceId === selectedDevice?.id);
  const presentation = statePresentation(selectedRuntime?.state ?? live.runtime.state);
  const RuntimeIcon = presentation.Icon;
  const demoProcesses = useMemo(() => {
    const seen = new Set<string>();
    const items: string[] = [];
    for (const scene of scenes) {
      const key = scene.processName.toLowerCase();
      if (!seen.has(key)) {
        seen.add(key);
        items.push(scene.processName);
      }
    }
    return items;
  }, [scenes]);
  const selectedLocals = localProfiles.filter((profile) => profile.deviceId === selectedDevice?.id);

  const reload = async (nextScenes?: SceneRule[]) => {
    if (nextScenes) onScenesChange(nextScenes);
    await onRefreshAll();
  };

  const openNew = () => {
    setEditingScene(null);
    setDialogOpen(true);
  };

  const saveScene = async (nextScenes: SceneRule[]) => {
    onScenesChange(nextScenes);
    await onRefreshAll();
  };

  const updateAutoEnabled = async (enabled: boolean) => {
    try {
      const next = await api.updateSettings({ ...live.settings, autoSwitchEnabled: enabled });
      onLive(next);
      notify(enabled ? "自动切换已开启，每台设备将独立执行" : "自动切换已暂停，仍可手动切换", enabled ? "success" : "info");
    } catch (error) {
      notify(errorMessage(error), "error");
    }
  };

  const updateDebounce = async (value: string) => {
    try {
      const next = await api.updateSettings({ ...live.settings, debounceMs: Number(value) });
      onLive(next);
      notify(`切换防抖已设为 ${value} ms`);
    } catch (error) {
      notify(errorMessage(error), "error");
    }
  };

  const updateFallback = async (value: string) => {
    if (!selectedDevice) return;
    try {
      const next = await api.setDeviceFallback(selectedDevice.id, parseTargetValue(value));
      onLive(next);
      notify(
        value === "keep"
          ? `${selectedDevice.displayName} 未命中场景时保持当前配置`
          : `${selectedDevice.displayName} 未命中场景时使用 ${targetLabel(parseTargetValue(value), localProfiles, selectedDevice.id)}`,
        "success",
      );
    } catch (error) {
      notify(errorMessage(error), "error");
    }
  };

  const toggleScene = async (scene: SceneRule, enabled: boolean) => {
    try {
      const next = await api.upsertScene({ ...scene, enabled });
      await reload(next);
      notify(enabled ? `场景「${scene.processName}」已启用` : `场景「${scene.processName}」已停用`, "info");
    } catch (error) {
      notify(errorMessage(error), "error");
    }
  };

  const moveScene = async (scene: SceneRule, direction: -1 | 1) => {
    const index = scenes.findIndex((item) => item.id === scene.id);
    const swap = index + direction;
    if (index < 0 || swap < 0 || swap >= scenes.length || reordering) return;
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
    if (!deleteTarget) return;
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
      notify(processName ? `已模拟 ${processName} 来到前台，三台设备将分别解析目标` : "已释放前台模拟", "info");
      window.setTimeout(() => setSimulating(null), 750);
    } catch (error) {
      setSimulating(null);
      notify(errorMessage(error), "error");
    }
  };

  const saveCurrentAsLocal = async () => {
    if (!selectedDevice || !live.device) return;
    const name = newLocalName.trim();
    if (!name) {
      notify("请先填写本地配置名称，例如“修图 1600”", "error");
      return;
    }
    const base =
      live.device.profiles.find((profile) => profile.id === live.device!.activeProfile) ??
      live.device.profiles[0];
    if (!base) return;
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
      setSavingLocal(false);
    }
  };

  const removeLocal = async () => {
    if (!deleteLocal) return;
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

  return (
    <div className="page v2-auto-page">
      <PageHeader
        eyebrow="AUTOMATION · MULTI-DEVICE"
        title="自动切换"
        subtitle="同一前台应用，每台设备独立选择自己的板载配置或本地软件配置；切换、回读、失败重试互不影响。"
        actions={
          <Button variant="primary" icon={<Plus size={16} />} onClick={openNew}>
            新增场景
          </Button>
        }
      />

      <section className="v2-auto-hero panel">
        <div className="v2-auto-status">
          <div className="v2-auto-status-head">
            <span className={`v2-status-icon tone-${presentation.tone}`}><RuntimeIcon size={22} /></span>
            <div>
              <span className="side-kicker">ENGINE STATUS · {live.devices.length} DEVICES</span>
              <h2>{presentation.title}</h2>
              <p>{selectedRuntime?.message ?? live.runtime.message}</p>
            </div>
          </div>
          <div className="v2-app-flow">
            <div className="v2-app-node">
              <span className="v2-node-icon"><AppWindow size={18} /></span>
              <div>
                <small>当前前台应用（全局只读一次）</small>
                <b>{currentApp?.processName ?? "等待前台窗口"}</b>
                <span>{currentApp?.windowTitle || (demo ? "点击下方演示控制台模拟应用" : "切换应用后各设备独立解析目标")}</span>
              </div>
            </div>
            <ArrowRight size={18} className="v2-flow-arrow" />
            <div className="v2-app-node v2-app-node-target">
              <span className="v2-node-icon"><Zap size={18} /></span>
              <div>
                <small>当前选中设备 · {selectedDevice?.displayName ?? "—"}</small>
                <b>{selectedRuntime?.targetLabel ?? "保持当前"}</b>
                <span>
                  {selectedRuntime?.matchedRuleId ? `命中场景 ${selectedRuntime.matchedRuleId}` : "未命中场景时使用本设备默认目标"}
                </span>
              </div>
            </div>
          </div>
          <div className="v2-auto-stats">
            <div><small>启用场景</small><b>{scenes.filter((scene) => scene.enabled).length}<span> / {scenes.length}</span></b></div>
            <div><small>在线设备</small><b>{onlineCount}<span> / {live.devices.length}</span></b></div>
            <div><small>最近自动切换记录</small><b className="small-value">{autoCount} 条</b></div>
          </div>
        </div>
        <aside className="v2-auto-control">
          <div className="master-switch-card">
            <div>
              <span className="side-kicker">MASTER SWITCH</span>
              <strong>自动切换</strong>
              <small>{live.settings.autoSwitchEnabled ? "守护中" : "已暂停"} · 防抖 {live.settings.debounceMs} ms</small>
            </div>
            <Switch
              checked={live.settings.autoSwitchEnabled}
              onChange={(checked) => void updateAutoEnabled(checked)}
              size="lg"
              label="自动切换总开关"
            />
          </div>
          <label className="v2-debounce-row">
            <span><Clock size={14} /> 应用稳定后切换</span>
            <select
              aria-label="切换防抖时长"
              value={live.settings.debounceMs}
              onChange={(event) => void updateDebounce(event.target.value)}
            >
              {[200, 350, 500, 600, 800, 1000, 1500, 2000].map((ms) => (
                <option key={ms} value={ms}>{ms} ms</option>
              ))}
            </select>
          </label>
          <p className="v2-control-note">
            手动切换只锁定当前设备；切成其他前台应用后，该设备自动恢复规则匹配。
          </p>
        </aside>
      </section>

      <section className="v2-runtime-section">
        <div className="v2-section-head">
          <div>
            <span className="card-kicker">PER-DEVICE EXECUTION</span>
            <h2>每台设备的执行状态</h2>
          </div>
          <span className="v2-soft-note">同一设备串行写入 · 写入后回读校验 · 单设备重启不影响其他设备</span>
        </div>
        <div className="v2-runtime-grid">
          {live.devices.map((device) => {
            const view = live.runtime.devices.find((item) => item.deviceId === device.id);
            const localActive = localProfiles.find(
              (profile) => profile.id === (view?.activeLocalProfileId ?? device.activeLocalProfileId),
            );
            const state = statePresentation(view?.state ?? "idle");
            const StateIcon = state.Icon;
            return (
              <article key={device.id} className={`v2-runtime-card tone-${state.tone} ${device.id === selectedId ? "is-selected" : ""}`}>
                <header>
                  <div>
                    <span className="v2-device-model">{device.modelNameEn}</span>
                    <h3>{device.displayName}</h3>
                    <small>{device.modelName} · {device.connectionLabel} · 固件 {device.firmware}</small>
                  </div>
                  <span className={`v2-runtime-badge tone-${state.tone}`}><StateIcon size={13} /> {state.title}</span>
                </header>
                <p className="v2-runtime-message">{view?.message ?? "等待自动引擎评估"}</p>
                <div className="v2-runtime-meta">
                  <div>
                    <small>目标</small>
                    <b>{view?.target ? targetLabel(view.target, localProfiles, device.id) : "保持当前"}</b>
                  </div>
                  <div>
                    <small>当前配置</small>
                    <b>{localActive ? `本地 · ${localActive.name}` : `板载 ${device.activeProfile}`}</b>
                  </div>
                  <div>
                    <small>命中场景</small>
                    <b>{view?.matchedRuleId ?? "—"}</b>
                  </div>
                </div>
                <footer>
                  <span><span className={`device-dot ${device.connected ? "" : "is-offline"}`} /> {device.connected ? "在线" : "离线"}</span>
                  <span>{view?.suppressedProcess ? "手动保持当前应用" : view?.lastSwitch ? `最近：配置 ${view.lastSwitch.profile} · ${view.lastSwitch.source === "auto" ? "自动" : "手动"}` : "尚未切换"}</span>
                </footer>
              </article>
            );
          })}
        </div>
      </section>

      {demo && (
        <section className="demo-console panel v2-demo-console">
          <div className="demo-console-title">
            <span className="demo-console-icon"><FlaskConical size={18} /></span>
            <div>
              <b>演示控制台 · 三台虚拟设备</b>
              <p>模拟一个应用来到前台，同一场景会为幻、影、花•兽 X 分别解析各自目标；不操作真实前台窗口。</p>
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
                  style={{ ["--demo-color" as string]: active ? "#2AC8A5" : "#5B8CFF" }}
                >
                  {busy ? <RefreshCw size={14} className="spin" /> : <Play size={13} />}
                  <span>{scene.processName.replace(/\.exe$/i, "")}</span>
                  <i style={{ background: active ? "#2AC8A5" : "#5B8CFF" }} />
                </button>
              );
            })}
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
              <span className="card-kicker">APP SCENES</span>
              <h2>应用场景 <span>{scenes.length}</span></h2>
              <p>从上到下按优先级匹配；每行显示该应用在各设备上的实际目标。</p>
            </div>
            <Button variant="primary" icon={<Plus size={16} />} onClick={openNew}>新增场景</Button>
          </div>
          {scenes.length === 0 ? (
            <div className="rules-empty">
              <span><AppWindow size={26} /></span>
              <h3>还没有应用场景</h3>
              <p>新增一个场景，为每台设备指定各自的目标配置。</p>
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
                        <span className="rule-process"><AppWindow size={15} /> {scene.processName}</span>
                        <span className="v2-scope-badge">{scene.scope === "devices" ? `仅 ${scene.deviceIds.length} 台设备` : "全部设备"}</span>
                        {scene.windowTitleContains && <span className="v2-title-filter">标题包含“{scene.windowTitleContains}”</span>}
                      </div>
                      {scene.note && <p className="rule-note">{scene.note}</p>}
                      <div className="v2-target-chips">
                        {appliedDevices.map((device) => {
                          const target = resolveSceneTarget(scene, device);
                          return (
                            <span key={device.id} className={`v2-target-chip ${target.kind === "local" ? "is-local" : target.kind === "keep" ? "is-keep" : ""}`}>
                              <b>{device.displayName}</b>
                              <ArrowRight size={11} />
                              <span>{targetLabel(target, localProfiles, device.id)}</span>
                            </span>
                          );
                        })}
                        {appliedDevices.length === 0 && <span className="v2-target-chip is-keep">该场景不匹配当前任何设备</span>}
                      </div>
                    </div>
                    <div className="rule-actions">
                      <Switch checked={scene.enabled} onChange={(checked) => void toggleScene(scene, checked)} label={`启用场景 ${scene.processName}`} />
                      <div className="rule-icon-buttons">
                        <button type="button" className="icon-mini" disabled={index === 0 || reordering} onClick={() => void moveScene(scene, -1)} aria-label="上移场景"><ChevronUp size={15} /></button>
                        <button type="button" className="icon-mini" disabled={index === scenes.length - 1 || reordering} onClick={() => void moveScene(scene, 1)} aria-label="下移场景"><ChevronDown size={15} /></button>
                        <button type="button" className="icon-mini" onClick={() => { setEditingScene(scene); setDialogOpen(true); }} aria-label="编辑场景"><Pencil size={14} /></button>
                        <button type="button" className="icon-mini danger" onClick={() => setDeleteTarget(scene)} aria-label="删除场景"><Trash2 size={14} /></button>
                      </div>
                    </div>
                  </article>
                );
              })}
            </div>
          )}
          <div className="rules-footer">
            <div className="rules-hint">
              <span className="rules-hint-icon"><Radar size={15} /></span>
              <span>
                {selectedDevice
                  ? <>正在为 <b>{selectedDevice.displayName}</b> 设置未命中时的默认行为；其他设备的默认目标各自保存。</>
                  : "没有可用设备。"}
              </span>
            </div>
            <div className="rule-footer-controls">
              <label className="fallback-select">
                <span>当前设备未命中时</span>
                <select
                  aria-label="未命中规则时的默认配置"
                  value={targetValue(selectedDevice?.fallback)}
                  onChange={(event) => void updateFallback(event.target.value)}
                >
                  <option value="keep">保持当前配置</option>
                  {Array.from({ length: selectedDevice?.profileCount ?? 3 }, (_, i) => i + 1).map((slot) => (
                    <option key={slot} value={`onboard:${slot}`}>切换到板载配置 {slot}</option>
                  ))}
                  {selectedDevice?.fallback.kind === "local" && selectedLocals.some((p) => p.id === (selectedDevice.fallback as { profileId: string }).profileId) && (
                    <option value={targetValue(selectedDevice.fallback)}>{targetLabel(selectedDevice.fallback, localProfiles, selectedDevice.id)}</option>
                  )}
                </select>
              </label>
            </div>
          </div>
        </section>

        <aside className="v2-auto-side">
          <section className="panel v2-local-panel">
            <div className="v2-side-head">
              <div>
                <span className="card-kicker">LOCAL SOFTWARE PROFILES</span>
                <h2>本地软件配置</h2>
              </div>
              <span className="v2-count-badge">{selectedLocals.length}</span>
            </div>
            <p className="v2-side-desc">
              当前设备：<b>{selectedDevice?.displayName ?? "—"}</b>。没有额外板载槽的型号，也能用本地配置按应用切换；应用时会备份并回读，离开本地配置后恢复原始板载快照。
            </p>
            <div className="v2-local-create">
              <input
                value={newLocalName}
                onChange={(event) => setNewLocalName(event.target.value)}
                placeholder="例如：修图 1600 DPI"
                maxLength={32}
                aria-label="本地配置名称"
                onKeyDown={(event) => { if (event.key === "Enter") void saveCurrentAsLocal(); }}
              />
              <Button variant="primary" icon={<Plus size={15} />} loading={savingLocal} onClick={() => void saveCurrentAsLocal()} disabled={!selectedDevice}>
                存当前配置
              </Button>
            </div>
            {selectedLocals.length === 0 ? (
              <div className="v2-local-empty">该设备还没有本地配置。填好名称后，把当前板载配置存为本地软件配置。</div>
            ) : (
              <div className="v2-local-list">
                {selectedLocals.map((profile) => {
                  const active = selectedDevice?.activeLocalProfileId === profile.id;
                  return (
                    <div key={profile.id} className={`v2-local-row ${active ? "is-active" : ""}`}>
                      <div className="v2-local-main">
                        <div className="v2-local-name">
                          <b>{profile.name}</b>
                          {active && <span className="v2-active-badge">当前应用</span>}
                        </div>
                        <small>
                          {profile.settings.dpiStages[profile.settings.activeDpiStage - 1]?.x ?? profile.settings.activeDpiX} DPI · {profile.settings.pollingRate >= 1000 ? `${profile.settings.pollingRate / 1000}K` : profile.settings.pollingRate} Hz · 消抖 {profile.settings.debounceMs} ms · {profile.settings.lighting.color}
                        </small>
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

          <section className="panel v2-target-guide">
            <span className="card-kicker">TARGET RESOLUTION</span>
            <h2>目标解析顺序</h2>
            <ol>
              <li><b>指定设备目标</b><span>本场景为这台设备单独选择的配置</span></li>
              <li><b>型号目标</b><span>如 model:ying，覆盖同型号的未单独指定设备</span></li>
              <li><b>规则默认目标</b><span>新接入设备或未单独设置的设备</span></li>
              <li><b>设备自己的未命中策略</b><span>没有场景命中时按当前设备设置处理</span></li>
            </ol>
            <div className="v2-guide-footnote">
              <AlertTriangle size={14} /> 页面级“本地配置”只在场景指向它时写入，不替代板载配置编辑。
            </div>
          </section>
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
            ? `确定删除「${deleteTarget.processName}」的场景吗？删除后，该应用在前台时各设备将回到各自默认目标或保持当前。`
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
    </div>
  );
}
