import {
  ArrowRight,
  Check,
  CircleDot,
  Clock3,
  Crosshair,
  Gauge,
  Layers3,
  Lightbulb,
  MousePointer2,
  MousePointerClick,
  Palette,
  Pencil,
  Plus,
  Radio,
  RotateCcw,
  SlidersHorizontal,
  Target,
  Trash2,
  Waves,
  Zap,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { api, errorMessage } from "../lib/api";
import { formatPolling } from "../lib/format";
import type {
  BeastXv2ProfileSettings,
  DeviceSnapshot,
  DpiStage,
  LiveState,
  PageKey,
  ProfileMeta,
  ProfileSettings,
  WheelLighting,
} from "../types";
import {
  DPI_STAGE_COLORS,
  LIGHT_COLORS,
  LOD_VALUES,
  POLLING_RATES,
  PROFILE_COLORS,
  SLEEP_DISABLED,
  clamp,
  clone,
  normalizeHex,
  normalizeLighting,
  withAlpha,
} from "../types";
import { ProfileMetaDialog } from "../components/ProfileMetaDialog";
import { DpiValueInput } from "../components/DpiValueInput";
import { BeastXv2CurveDialog } from "../components/BeastXv2CurveDialog";
import "../styles/user-profiles.css";
import { ButtonMapper, validateButtonMappings } from "../components/ButtonMapper";
import { MacroEditor } from "../components/MacroEditor";
import { MotionSyncIcon } from "../components/MotionSyncIcon";
import {
  Button,
  ConfirmDialog,
  PageHeader,
  ProfileIcon,
  Segmented,
  Switch,
  ToggleTile,
  useToast,
} from "../components/ui";

function rangeStyle(value: number, min: number, max: number): CSSProperties {
  const percent = max === min ? 0 : clamp(((value - min) / (max - min)) * 100, 0, 100);
  return { ["--range-percent" as string]: `${percent}%` };
}

function markerInk(hex: string): string {
  const value = normalizeHex(hex).slice(1);
  const r = parseInt(value.slice(0, 2), 16);
  const g = parseInt(value.slice(2, 4), 16);
  const b = parseInt(value.slice(4, 6), 16);
  return (r * 299 + g * 587 + b * 114) / 1000 > 168 ? "#10231d" : "#ffffff";
}

function lightModeLabel(mode: number): string {
  switch (mode) {
    case 0: return "关闭";
    case 1: return "频谱";
    case 2: return "波浪";
    case 4: return "常亮";
    case 5: return "呼吸";
    case 6: return "电量指示";
    default: return `未知 0x${mode.toString(16).padStart(2, "0")}`;
  }
}

function RangeField({
  label,
  value,
  min,
  max,
  step = 1,
  unit,
  onChange,
  ends,
  accent,
  icon,
  hideLabel = false,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  unit: string;
  onChange: (value: number) => void;
  ends?: [string, string, string?];
  accent?: string;
  icon?: ReactNode;
  hideLabel?: boolean;
}) {
  return (
    <div className={`range-field${icon ? " has-icon" : ""}`} style={{ ["--field-accent" as string]: accent ?? "var(--mint)" }}>
      <div className="range-head">
        {!hideLabel && (
          <div className="range-label">
            {icon && <span className="field-icon" aria-hidden="true">{icon}</span>}
            <label>{label}</label>
          </div>
        )}
        <span className="range-value">
          {value}
          <small>{unit}</small>
        </span>
      </div>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        aria-label={label}
        style={rangeStyle(value, min, max)}
        onChange={(event) => onChange(Number(event.target.value))}
      />
      <div className="range-ends">
        <span>{ends?.[0] ?? `${min} ${unit}`}</span>
        <span>{ends?.[1] ?? `${max} ${unit}`}</span>
      </div>
    </div>
  );
}

function validateDraft(draft: ProfileSettings, supportedEffects: number[], maxDpi = 30000, minDpi = 50, dpiStep = 50): string | null {
  if (draft.dpiStages.length !== 6) return "DPI 阶段必须保留 6 个槽位";
  if (draft.dpiStageCount < 1 || draft.dpiStageCount > 6) return "DPI 阶段数必须在 1–6 之间";
  for (let index = 0; index < 6; index++) {
    const stage = draft.dpiStages[index];
    const x = Number(stage.x);
    const y = Number(stage.y);
    if (!Number.isFinite(x) || !Number.isFinite(y)) return `第 ${index + 1} 阶段 DPI 不是有效数字`;
    if (x < minDpi || x > maxDpi || (x - minDpi) % dpiStep !== 0) return `第 ${index + 1} 阶段 X 轴 DPI 须按 ${dpiStep} 步进且在 ${minDpi}–${maxDpi} 之间`;
    if (draft.independentXy && (y < minDpi || y > maxDpi || (y - minDpi) % dpiStep !== 0)) return `第 ${index + 1} 阶段 Y 轴 DPI 须按 ${dpiStep} 步进且在 ${minDpi}–${maxDpi} 之间`;
    if (!draft.independentXy && y !== x) return `第 ${index + 1} 阶段关闭独立 XY 时 Y 轴应等于 X 轴`;
  }
  if (draft.activeDpiStage < 1 || draft.activeDpiStage > draft.dpiStageCount) return "当前 DPI 阶段必须落在启用阶段内";
  if (draft.lighting.mode !== 0 && !supportedEffects.includes(draft.lighting.mode)) return "当前灯效模式不在该型号官方能力表范围内";
  if (draft.lighting.speed < 0 || draft.lighting.speed > 6) return "滚轮灯效速度须在 0–6 之间";
  const buttonError = validateButtonMappings(draft.buttons ?? []);
  if (buttonError) return buttonError;
  return null;
}

export type PendingProfileSwitch = { deviceId: string; slot: number; startedAt: number };

export function ProfilesPage({
  live,
  profileMeta,
  onLive,
  onRefreshAll,
  onNavigate,
  registerSaveFlush,
  pendingProfileSwitch,
  onProfileSwitchPendingChange,
}: {
  live: LiveState;
  profileMeta: ProfileMeta[];
  onLive: (live: LiveState) => void;
  onRefreshAll: () => Promise<void>;
  onNavigate: (page: PageKey) => void;
  registerSaveFlush?: (flush: (() => Promise<boolean>) | null) => void;
  pendingProfileSwitch?: PendingProfileSwitch | null;
  onProfileSwitchPendingChange?: (pending: PendingProfileSwitch | null) => void;
}) {
  const { notify } = useToast();
  const device = live.device;
  const [selected, setSelected] = useState<number>(() => device?.activeProfile ?? 1);
  const [draft, setDraft] = useState<ProfileSettings | null>(null);
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState(false);
  const [metaOpen, setMetaOpen] = useState(false);
  const [curveOpen, setCurveOpen] = useState(false);
  const [boardName, setBoardName] = useState("");
  const [resetOpen, setResetOpen] = useState(false);
  const [saveState, setSaveState] = useState<"idle" | "pending" | "saving" | "saved" | "error">("idle");
  const [saveError, setSaveError] = useState<string | null>(null);
  const [lastSavedAt, setLastSavedAt] = useState<string | null>(null);
  const draftRef = useRef<ProfileSettings | null>(null);
  const boardNameRef = useRef("");
  const dirtyRef = useRef(false);
  const revisionRef = useRef(0);
  const saveTimerRef = useRef<number | null>(null);
  const inflightRef = useRef<Promise<boolean> | null>(null);
  const flushRef = useRef<() => Promise<boolean>>(async () => true);
  const performSaveRef = useRef<() => Promise<boolean>>(async () => true);
  const mountedRef = useRef(true);
  const activeDeviceIdRef = useRef(live.selectedDeviceId);
  activeDeviceIdRef.current = live.selectedDeviceId;
  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);
  const switchingProfileSlot =
    pendingProfileSwitch && pendingProfileSwitch.deviceId === live.selectedDeviceId
      ? pendingProfileSwitch.slot
      : null;
  const switchingProfile = switchingProfileSlot !== null;

  const sourceProfile = useMemo(
    () => device?.profiles.find((profile) => profile.id === selected) ?? null,
    [device?.profiles, selected],
  );

  useEffect(() => {
    if (!sourceProfile) {
      draftRef.current = null;
      setDraft(null);
      return;
    }
    if (!dirtyRef.current) {
      const next = clone(sourceProfile);
      draftRef.current = next;
      setDraft(next);
    }
  }, [sourceProfile, dirty]);

  useEffect(() => {
    if (sourceProfile && !dirtyRef.current) {
      const nextName = sourceProfile.deviceName ?? "";
      boardNameRef.current = nextName;
      setBoardName(nextName);
    }
  }, [sourceProfile?.id, sourceProfile?.deviceName, dirty]);

  // Keep the selected slot valid when connecting/disconnecting or changing modes.
  useEffect(() => {
    if (device && !dirty) {
      const exists = device.profiles.some((profile) => profile.id === selected);
      if (!exists) setSelected(device.activeProfile);
    }
  }, [device, dirty, selected]);

  useEffect(() => {
    if (device && !dirtyRef.current && device.activeProfile !== selected) {
      setSelected(device.activeProfile);
    }
  }, [device?.activeProfile]);

  const scheduleSave = (delay = 60) => {
    if (saveTimerRef.current !== null) window.clearTimeout(saveTimerRef.current);
    saveTimerRef.current = window.setTimeout(() => {
      saveTimerRef.current = null;
      void flushRef.current();
    }, delay);
  };

  const markDirty = (delay = 60) => {
    revisionRef.current += 1;
    dirtyRef.current = true;
    setDirty(true);
    setSaveState("pending");
    setSaveError(null);
    scheduleSave(delay);
  };

  const flushSave = async (): Promise<boolean> => {
    if (saveTimerRef.current !== null) {
      window.clearTimeout(saveTimerRef.current);
      saveTimerRef.current = null;
    }
    if (inflightRef.current) {
      const currentOk = await inflightRef.current;
      if (!currentOk) return false;
      return dirtyRef.current ? flushSave() : true;
    }
    if (!dirtyRef.current) return true;
    const task = performSaveRef.current();
    inflightRef.current = task;
    let ok = false;
    try {
      ok = await task;
    } finally {
      if (inflightRef.current === task) inflightRef.current = null;
    }
    if (!ok) return false;
    return dirtyRef.current ? flushSave() : true;
  };
  flushRef.current = flushSave;

  useEffect(() => {
    if (!registerSaveFlush) return;
    registerSaveFlush(() => flushRef.current());
    return () => {
      registerSaveFlush(null);
      if (saveTimerRef.current !== null) {
        window.clearTimeout(saveTimerRef.current);
        saveTimerRef.current = null;
      }
      if (dirtyRef.current) void flushRef.current();
    };
  }, [registerSaveFlush]);

  if (!device || !sourceProfile) {
    return (
      <div className="page page-profiles">
        <PageHeader
          title="配置"
          subtitle=""
        />
        <section className="profiles-empty panel">
          <span className="profiles-empty-icon"><SlidersHorizontal size={30} /></span>
          <h2>连接设备后即可编辑配置</h2>
          <div>
            <Button variant="primary" icon={<ArrowRight size={16} />} onClick={() => onNavigate("device")}>
              前往我的设备
            </Button>
          </div>
        </section>
      </div>
    );
  }

  const working = draft ?? sourceProfile;
  const stageColors = (working.dpiStageColors?.length === 6 ? working.dpiStageColors : DPI_STAGE_COLORS).map(normalizeHex);
  const meta = profileMeta.find((item) => item.slot === selected) ?? profileMeta[0];
  const activeMeta = profileMeta.find((item) => item.slot === device.activeProfile) ?? profileMeta[0];
  const stageCount = working.dpiStageCount;
  const activeStageIndex = clamp(working.activeDpiStage - 1, 0, 5);
  const activeStage = working.dpiStages[activeStageIndex] ?? { x: 800, y: 800 };
  const sleepDisabled = working.sleepSeconds === SLEEP_DISABLED || working.sleepSeconds === 0;
  const sleepMinutes = sleepDisabled ? 5 : clamp(Math.round(working.sleepSeconds / 60) || 1, 1, 30);
  const selectedInfo = live.devices.find((item) => item.id === live.selectedDeviceId);
  const beastV1Family = selectedInfo ? ["beast-mini", "beast-x", "beast-max"].includes(selectedInfo.modelKey) : false;
  const supportedEffects = selectedInfo?.capabilities.lightEffects ?? [4, 5];
  const lodValues = selectedInfo?.capabilities.lodValues ?? LOD_VALUES;
  const pollingRates = !selectedInfo
    ? POLLING_RATES
    : (selectedInfo.connectionLabel.includes("2.4GHz")
      ? selectedInfo.capabilities.pollingRatesWireless
      : selectedInfo.capabilities.pollingRatesWired);
  const lightModeOptions = [...[1, 2, 4, 5, 6].filter((mode) => supportedEffects.includes(mode)), 0].map((mode) => ({ value: mode, label: lightModeLabel(mode) }));
  const lightModeValid = working.lighting.mode === 0 || supportedEffects.includes(working.lighting.mode);
  const commitDraft = (next: ProfileSettings | null, delay = 60) => {
    if (!next) return;
    draftRef.current = next;
    setDraft(next);
    markDirty(delay);
  };

  const patch = (changes: Partial<ProfileSettings>, delay = 60) => {
    const current = draftRef.current;
    if (current) commitDraft({ ...current, ...changes }, delay);
  };

  const patchLighting = (changes: Partial<WheelLighting>) => {
    // 滚轮灯效写入仅 HUAN 有实机依据；其它型号保持原始只读数据。
    if (selectedInfo?.modelKey !== "huan") return;
    const current = draftRef.current;
    if (current) {
      const continuous = changes.brightness !== undefined || changes.speed !== undefined;
      commitDraft(
        { ...current, lighting: normalizeLighting({ ...current.lighting, ...changes }) },
        continuous ? 80 : 0,
      );
    }
  };

  const patchV2 = (changes: Partial<BeastXv2ProfileSettings>, delay = 0) => {
    const current = draftRef.current;
    if (!current?.beastXv2) return;
    commitDraft({ ...current, beastXv2: { ...current.beastXv2, ...changes } }, delay);
  };

  const updateStage = (index: number, part: Partial<DpiStage>, delay = 60) => {
    const current = draftRef.current;
    if (!current) return;
    const stages = current.dpiStages.map((stage, stageIndex) => {
        if (stageIndex !== index) return stage;
        const next = { ...stage, ...part };
        if (!current.independentXy && part.x !== undefined) next.y = part.x;
        return next;
    });
    commitDraft({ ...current, dpiStages: stages }, delay);
  };

  const updateStageColor = (index: number, value: string) => {
    const current = draftRef.current;
    if (!current) return;
    const colors = current.dpiStageColors?.length === 6 ? [...current.dpiStageColors] : [...DPI_STAGE_COLORS];
    colors[index] = normalizeHex(value);
    commitDraft({ ...current, dpiStageColors: colors }, 0);
  };

  const changeIndependentXy = (enabled: boolean) => {
    const current = draftRef.current;
    if (!current) return;
    const stages = enabled
      ? current.dpiStages
      : current.dpiStages.map((stage) => ({ ...stage, y: stage.x }));
    commitDraft({ ...current, independentXy: enabled, dpiStages: stages }, 0);
  };

  const addStage = () => {
    if (stageCount >= 6) return;
    patch({ dpiStageCount: stageCount + 1 }, 0);
  };

  const removeStage = () => {
    if (stageCount <= 1) return;
    const nextCount = stageCount - 1;
    patch({
      dpiStageCount: nextCount,
      activeDpiStage: Math.min(working.activeDpiStage, nextCount),
    }, 0);
  };

  const selectProfile = async (slot: number) => {
    if (slot === selected || saving || switchingProfile) return;
    if (!(await flushSave())) {
      notify(saveError ?? "自动保存失败，请先重试", "error");
      return;
    }
    const info = live.devices.find((item) => item.id === live.selectedDeviceId);
    if (info?.sleeping) {
      notify("设备睡眠中，移动鼠标唤醒后再切换", "error");
      return;
    }
    const deviceId = live.selectedDeviceId ?? "";
    onProfileSwitchPendingChange?.({ deviceId, slot, startedAt: Date.now() });
    setSaving(true);
    try {
      const nextLive = await api.switchProfile(slot, deviceId);
      onLive(nextLive);
      setSelected(slot);
      setDirty(false);
      const nextDevice = nextLive.device ?? device;
      const nextSource = nextDevice.profiles.find((profile) => profile.id === slot);
      if (nextSource) {
        const next = clone(nextSource);
        draftRef.current = next;
        setDraft(next);
        boardNameRef.current = next.deviceName ?? "";
        setBoardName(nextSource.deviceName ?? "");
      }
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setSaving(false);
      onProfileSwitchPendingChange?.(null);
    }
  };

  performSaveRef.current = async () => {
    const working = draftRef.current;
    if (!working) return true;
    if (!lightModeValid) {
      const message = "当前滚轮灯效模式未验证，已阻止写入";
      setSaveState("error");
      setSaveError(message);
      return false;
    }
    const normalizedLighting = normalizeLighting(working.lighting);
    const stages = working.dpiStages.map((stage) => ({
      x: Number(stage.x),
      y: Number(working.independentXy ? stage.y : stage.x),
    }));
    const activeIndex = clamp(working.activeDpiStage, 1, working.dpiStageCount) - 1;
    const next: ProfileSettings = {
      ...clone(working),
      dpiStages: stages,
      activeDpiStage: activeIndex + 1,
      activeDpiX: stages[activeIndex].x,
      activeDpiY: stages[activeIndex].y,
      dpiStageColors: (working.dpiStageColors?.length === 6 ? working.dpiStageColors : DPI_STAGE_COLORS).map(normalizeHex),
      dpiIndicator: Boolean(working.dpiIndicator),
      buttons: clone(working.buttons ?? []),
      lighting: normalizedLighting,
    };
    const caps = selectedInfo?.capabilities;
    const error = validateDraft(next, supportedEffects, caps?.dpiMax ?? 30000, caps?.dpiMin ?? 50, caps?.dpiStep ?? 50);
    if (error) {
      setSaveState("error");
      setSaveError(error);
      return false;
    }
    const desiredName = boardNameRef.current.trim();
    if (!desiredName) {
      const message = "板载配置名称不能为空";
      setSaveState("error");
      setSaveError(message);
      return false;
    }
    const revision = revisionRef.current;
    const deviceId = live.selectedDeviceId;
    setSaving(true);
    setSaveState("saving");
    setSaveError(null);
    try {
      if (desiredName !== (sourceProfile.deviceName ?? "")) {
        const renamed = await api.renameProfile(next.id, desiredName, deviceId);
        if (!mountedRef.current || activeDeviceIdRef.current !== deviceId) return true;
        onLive(renamed);
      }
      const nextLive = await api.applyProfile(next, deviceId);
      if (!mountedRef.current || activeDeviceIdRef.current !== deviceId) return true;
      onLive(nextLive);
      if (revisionRef.current === revision) {
        const updated = nextLive.device?.profiles.find((profile) => profile.id === next.id);
        if (updated) {
          const saved = clone(updated);
          draftRef.current = saved;
          setDraft(saved);
          boardNameRef.current = updated.deviceName ?? desiredName;
          setBoardName(boardNameRef.current);
        }
        dirtyRef.current = false;
        setDirty(false);
        setSaveState("saved");
        setLastSavedAt(new Date().toLocaleTimeString("zh-CN", { hour12: false, hour: "2-digit", minute: "2-digit", second: "2-digit" }));
      } else {
        // Newer edits arrived while the HID write was in flight. Keep them
        // dirty; the serialized flush loop will save the newer snapshot next.
        setSaveState("pending");
      }
      return true;
    } catch (failure) {
      const message = errorMessage(failure);
      setSaveState("error");
      setSaveError(message);
      notify(message, "error");
      return false;
    } finally {
      setSaving(false);
    }
  };

  const resetProfile = async () => {
    if (saveTimerRef.current !== null) {
      window.clearTimeout(saveTimerRef.current);
      saveTimerRef.current = null;
    }
    if (inflightRef.current) await inflightRef.current;
    setSaving(true);
    setSaveState("saving");
    setSaveError(null);
    try {
      const nextLive = await api.resetProfile(selected, live.selectedDeviceId);
      onLive(nextLive);
      const updated = nextLive.device?.profiles.find((profile) => profile.id === selected);
      if (updated) {
        const resetDraft = clone(updated);
        draftRef.current = resetDraft;
        setDraft(resetDraft);
        boardNameRef.current = updated.deviceName ?? "";
        setBoardName(boardNameRef.current);
      }
      dirtyRef.current = false;
      setDirty(false);
      setResetOpen(false);
      setSaveState("saved");
      setLastSavedAt(new Date().toLocaleTimeString("zh-CN", { hour12: false, hour: "2-digit", minute: "2-digit", second: "2-digit" }));
      notify(`板载配置 ${selected} 已恢复默认并通过回读校验`);
    } catch (failure) {
      const message = errorMessage(failure);
      setSaveState("error");
      setSaveError(message);
      notify(message, "error");
    } finally {
      setSaving(false);
    }
  };

  const dpiPresets = [400, 800, 1600, 3200, 6400];
  const saveStatusLabel =
    switchingProfile
      ? `正在切换到配置 ${switchingProfileSlot}…`
      : saving || saveState === "saving"
      ? "正在写入设备并回读校验…"
      : saveState === "pending"
        ? "已修改，正在自动保存…"
        : saveState === "error"
          ? `自动保存失败：${saveError ?? "请重试"}`
          : saveState === "saved"
            ? `已自动保存${lastSavedAt ? ` · ${lastSavedAt}` : ""}`
            : "修改后自动保存并回读";

  return (
    <div className={`page page-profiles super-profiles ${selectedInfo?.sleeping ? "is-sleeping" : ""} ${switchingProfile ? "is-switching-profile" : ""}`}>
      <div className="profile-topline">
        <div className="profile-rail profile-top-tabs" role="tablist" aria-label="板载配置">
          {profileMeta.map((item) => {
            const profile = device.profiles.find((entry) => entry.id === item.slot);
            const isSelected = item.slot === selected;
            const isActive = item.slot === device.activeProfile;
            if (!profile) return null;
            return (
              <button
                key={item.slot}
                type="button"
                className={`profile-tab ${isSelected ? "is-selected" : ""}`}
                style={{ ["--tab-color" as string]: item.color }}
                onClick={() => void selectProfile(item.slot)}
                role="tab"
                aria-selected={isSelected}
                disabled={saving || switchingProfile}
              >
                <span className="profile-tab-icon" style={{ background: withAlpha(item.color, 0.14), color: item.color }}>
                  <ProfileIcon icon={item.icon} size={19} />
                </span>
                <span className="profile-tab-copy">
                  <span className="profile-tab-top">
                    <b>{item.alias}</b>
                    {item.slot === switchingProfileSlot && <i className="profile-switching-chip">切换中</i>}
                    {isActive && <i>使用中</i>}
                  </span>
                  <span className="profile-tab-specs">
                    {profile.dpiStages[Math.min(profile.activeDpiStage - 1, 5)]?.x ?? profile.activeDpiX} DPI
                    <em>·</em>
                    {formatPolling(profile.pollingRate)}
                  </span>
                </span>
              </button>
            );
          })}
        </div>
        <div className="profile-top-actions">
          <span className={`profile-save-status state-${switchingProfile || saving ? "saving" : saveState}`} role="status" aria-live="polite">
            {saveState === "saved" && !saving && !switchingProfile ? <Check size={14} /> : <Clock3 size={14} />}
            <span className="profile-save-status-label">{saveStatusLabel}</span>
          </span>
          <Button variant="secondary" icon={<Palette size={16} />} onClick={() => setMetaOpen(true)}>
            自定义外观
          </Button>
        </div>
      </div>

      <div className="profiles-layout">
        <div className="editor-column">
          <div className="editor-toolbar panel" style={{ ["--editor-color" as string]: meta.color }}>
            <div className="editor-identity">
              <span className="editor-icon" style={{ background: meta.color }}>
                <ProfileIcon icon={meta.icon} size={24} color="#fff" />
              </span>
              <div>
                <div className="editor-title-row">
                  <h2>{meta.alias}</h2>
                  <span className="soft-chip">板载配置 {selected}</span>
                  {selected === device.activeProfile && <span className="active-chip"><CircleDot size={12} /> 当前使用中</span>}
                  {saveState === "saved" && !saving && <span className="saved-chip"><Check size={12} /> 已自动保存</span>}
                  {saveState === "error" && <span className="dirty-chip">自动保存失败</span>}
                </div>
                <div className="board-name-row">
                  <span>板载名称</span>
                  <input
                    className="board-name-input"
                    aria-label="板载配置名称"
                    value={boardName}
                    maxLength={24}
                    placeholder={sourceProfile.deviceName || `配置 ${selected}`}
                    onChange={(event) => {
                      boardNameRef.current = event.target.value;
                      setBoardName(event.target.value);
                      markDirty(280);
                    }}
                  />
                </div>
              </div>
            </div>
            <div className="editor-toolbar-actions">
              <Button variant="ghost" size="sm" icon={<RotateCcw size={15} />} onClick={() => setResetOpen(true)} disabled={saving}>
                恢复默认
              </Button>
              {saveState === "error" && (
                <Button variant="primary" size="sm" icon={<RotateCcw size={15} />} onClick={() => void flushSave()} loading={saving}>
                  重试保存
                </Button>
              )}
            </div>
          </div>

          {working.specialDpiActive && (
            <div className="editor-note warning">
              <Target size={16} />
              <span>音频 DPI 当前生效</span>
            </div>
          )}

          <div className="profile-primary-row">
          <section className="edit-card panel dpi-primary-card">
            <div className="edit-card-head">
              <span className="edit-card-icon"><Crosshair size={19} /></span>
              <div><h3>DPI 与回报率</h3></div>
              <label className="head-toggle">
                <span>独立 XY 轴</span>
                <Switch checked={working.independentXy} onChange={changeIndependentXy} label="独立 XY 轴灵敏度" size="sm" />
              </label>
            </div>
            <p className="dpi-entry-hint">回车或离开输入框保存，按 {selectedInfo?.capabilities.dpiStep ?? 50} 步进取值，Esc 取消</p>
            <div className="dpi-grid">
              {working.dpiStages.slice(0, 5).map((stage, index) => {
                const enabled = index < stageCount;
                const active = working.activeDpiStage === index + 1;
                return (
                  <div
                    key={index}
                    className={`dpi-stage ${active ? "is-active" : ""} ${!enabled ? "is-inactive" : ""}`}
                    style={{
                      ["--stage-accent" as string]: stageColors[index] ?? DPI_STAGE_COLORS[index],
                      ["--stage-ink" as string]: markerInk(stageColors[index] ?? DPI_STAGE_COLORS[index]),
                    }}
                  >
                    <button
                      type="button"
                      className="stage-marker"
                      onClick={() => enabled && patch({ activeDpiStage: index + 1 }, 0)}
                      disabled={!enabled}
                      title={enabled ? `设为当前 DPI 阶段` : "此阶段未启用"}
                      aria-current={active ? "true" : undefined}
                      aria-label={`阶段 ${index + 1}${active ? "，当前使用" : ""}`}
                    >
                      <span>{index + 1}</span>
                    </button>
                    <div className="stage-inputs">
                      <label className={`dpi-input ${working.independentXy ? "has-axis" : ""}`} data-axis={working.independentXy ? "X" : undefined}>
                        <DpiValueInput
                          key={`${live.selectedDeviceId}:${selected}:${working.independentXy}:${index}:x`}
                          disabled={!enabled || Boolean(selectedInfo?.sleeping)}
                          value={stage.x}
                          minDpi={selectedInfo?.capabilities.dpiMin ?? 50}
                          dpiStep={selectedInfo?.capabilities.dpiStep ?? 50}
                          maxDpi={selectedInfo?.capabilities.dpiMax ?? 30000}
                          label={`第 ${index + 1} 阶段 DPI`}
                          onCommit={(value) => updateStage(index, { x: value }, 0)}
                        />
                        <small>DPI</small>
                      </label>
                      {working.independentXy && (
                        <label className="dpi-input has-axis" data-axis="Y">
                          <DpiValueInput
                            key={`${live.selectedDeviceId}:${selected}:true:${index}:y`}
                            disabled={!enabled || Boolean(selectedInfo?.sleeping)}
                            value={stage.y}
                            minDpi={selectedInfo?.capabilities.dpiMin ?? 50}
                            dpiStep={selectedInfo?.capabilities.dpiStep ?? 50}
                            maxDpi={selectedInfo?.capabilities.dpiMax ?? 30000}
                            label={`第 ${index + 1} 阶段 Y 轴 DPI`}
                            onCommit={(value) => updateStage(index, { y: value }, 0)}
                          />
                          <small>DPI</small>
                        </label>
                      )}
                    </div>
                  </div>
                );
              })}
              <div
                className={`dpi-stage dpi-stage-sixth ${working.activeDpiStage === 6 ? "is-active" : ""} ${stageCount < 6 ? "is-inactive" : ""}`}
                style={{
                  ["--stage-accent" as string]: stageColors[5] ?? DPI_STAGE_COLORS[5],
                  ["--stage-ink" as string]: markerInk(stageColors[5] ?? DPI_STAGE_COLORS[5]),
                }}
              >
                <button
                  type="button"
                  className="stage-marker"
                  onClick={() => stageCount >= 6 && patch({ activeDpiStage: 6 }, 0)}
                  disabled={stageCount < 6}
                  title={stageCount >= 6 ? "设为当前 DPI 阶段" : "此阶段未启用"}
                  aria-current={working.activeDpiStage === 6 ? "true" : undefined}
                  aria-label={`阶段 6${working.activeDpiStage === 6 ? "，当前使用" : ""}`}
                >
                  <span>6</span>
                </button>
                <div className="stage-inputs">
                  <label className={`dpi-input ${working.independentXy ? "has-axis" : ""}`} data-axis={working.independentXy ? "X" : undefined}>
                    <DpiValueInput
                      key={`${live.selectedDeviceId}:${selected}:${working.independentXy}:5:x`}
                      disabled={stageCount < 6 || Boolean(selectedInfo?.sleeping)}
                      value={working.dpiStages[5]?.x ?? 24000}
                      maxDpi={selectedInfo?.capabilities.dpiMax ?? 30000}
                      label="第 6 阶段 DPI"
                      onCommit={(value) => updateStage(5, { x: value }, 0)}
                    />
                    <small>DPI</small>
                  </label>
                  {working.independentXy && (
                    <label className="dpi-input has-axis" data-axis="Y">
                      <DpiValueInput
                        key={`${live.selectedDeviceId}:${selected}:true:5:y`}
                        disabled={stageCount < 6 || Boolean(selectedInfo?.sleeping)}
                        value={working.dpiStages[5]?.y ?? 24000}
                        maxDpi={selectedInfo?.capabilities.dpiMax ?? 30000}
                        label="第 6 阶段 Y 轴 DPI"
                        onCommit={(value) => updateStage(5, { y: value }, 0)}
                      />
                      <small>DPI</small>
                    </label>
                  )}
                </div>
              </div>
            </div>
            <div className="dpi-colors-row">
              <div className="dpi-colors-label">
                <Lightbulb size={15} />
                <span>阶段指示灯色</span>
                
              </div>
              <div className="dpi-color-list">
                {stageColors.map((color, index) => (
                  <label key={index} className={`dpi-color-item ${index >= stageCount ? "is-inactive" : ""}`}>
                    <input
                      type="color"
                      value={normalizeHex(color)}
                      aria-label={`第 ${index + 1} 阶段指示灯色`}
                      onChange={(event) => updateStageColor(index, event.target.value)}
                    />
                    <span>{index + 1}</span>
                  </label>
                ))}
              </div>
            </div>
            <div className="dpi-footer">
              <div className="dpi-stage-actions">
                <button type="button" className="mini-action" onClick={addStage} disabled={stageCount >= 6}>
                  <Plus size={14} /> 启用下一阶段
                </button>
                <button type="button" className="mini-action" onClick={removeStage} disabled={stageCount <= 1}>
                  <Trash2 size={14} /> 停用最后阶段
                </button>
                <span className="dpi-count">已启用 {stageCount} / 6 个阶段</span>
              </div>
              <div className="dpi-presets">
                <span>快速填入当前阶段</span>
                {dpiPresets.map((preset) => (
                  <button key={preset} type="button" onClick={() => updateStage(activeStageIndex, { x: preset, y: preset }, 0)}>
                    {preset}
                  </button>
                ))}
              </div>
            </div>

            <div className="polling-row">
              <div className="polling-label">
                <span className="polling-icon"><Radio size={18} /></span>
                <div>
                  <strong>回报率</strong>
                </div>
              </div>
              <Segmented
            options={pollingRates.map((rate) => ({
                  value: rate,
                  label: rate >= 1000 ? `${rate / 1000}K` : String(rate),
                  hint: "Hz",
                }))}
                value={working.pollingRate}
                onChange={(rate) => patch({ pollingRate: rate }, 0)}
                ariaLabel="回报率"
                className="polling-segmented"
              />
            </div>
          </section>
          <ButtonMapper
            buttons={working.buttons ?? []}
            onChange={(buttons) => patch({ buttons }, 0)}
            disabled={saving}
          />
          </div>

          <section className="edit-card panel sensor-card">
            <div className="edit-card-head">
              <span className="edit-card-icon"><SlidersHorizontal size={19} /></span>
              <div><h3>传感器与按键响应</h3></div>
            </div>
            <div className="sensor-grid">
              <div className="field-block">
                <div className="field-block-head">
                  <span className="field-icon"><Layers3 size={17} /></span>
                  <div>
                    <strong>静默高度（LOD）</strong>
                    <small>传感器离开表面后停止追踪的距离</small>
                  </div>
                </div>
                <Segmented
                options={lodValues.map((value) => ({ value, label: `${value} mm` }))}
                  value={working.lodMm}
                  onChange={(value) => patch({ lodMm: value }, 0)}
                  ariaLabel="静默高度"
                  stretch
                />
              </div>
              <RangeField
                label="按键消抖"
                icon={<MousePointerClick size={17} />}
                value={working.debounceMs}
                min={0}
                max={15}
                unit="ms"
                  onChange={(value) => patch({ debounceMs: value }, 80)}
                accent={meta.color}
              />
              <div className="field-block sleep-block">
                <div className="field-block-head">
                  <span className="field-icon"><Clock3 size={17} /></span>
                  <div>
                    <strong>休眠时间</strong>
                    <small>{sleepDisabled ? "关闭自动休眠" : "静止后进入低功耗模式"}</small>
                  </div>
                  <Switch
                    checked={!sleepDisabled}
                    onChange={(enabled) => patch({ sleepSeconds: enabled ? 300 : SLEEP_DISABLED }, 0)}
                    label="启用休眠计时"
                    size="sm"
                  />
                </div>
                <div className={`sleep-range ${sleepDisabled ? "is-disabled" : ""}`}>
                  <RangeField
                    label="定时时长"
                    hideLabel
                    value={sleepMinutes}
                    min={1}
                    max={30}
                    unit="min"
                    onChange={(minutes) => patch({ sleepSeconds: minutes * 60 }, 80)}
                    ends={["1 min", "30 min"]}
                    accent={meta.color}
                  />
                </div>
              </div>
              {!beastV1Family && <div className="field-block angle-block">
                <div className="field-block-head">
                  <span className="field-icon"><Crosshair size={17} /></span>
                  <div>
                    <strong>角度调整</strong>
                    <small>按握持习惯微调传感器旋转角度</small>
                  </div>
                </div>
                <RangeField
                  label="旋转角度"
                  hideLabel
                  value={working.angleTuneDeg}
                  min={-30}
                  max={30}
                  unit="°"
                  onChange={(value) => patch({ angleTuneDeg: value }, 80)}
                  ends={["-30°", "0°", "30°"]}
                  accent={meta.color}
                />
                <div className="angle-scale-marks"><span>-30°</span><span>0°</span><span>30°</span></div>
              </div>}
            </div>

            <div className="toggle-grid">
              <ToggleTile
                title="移动同步"
                description="使指针和鼠标移动更加同步，轨迹更准确"
                checked={working.motionSync}
                  onChange={(checked) => patch({ motionSync: checked }, 0)}
                icon={<MotionSyncIcon size={15} />}
              />
              <ToggleTile
                title="高速模式"
                description="高速模式有利于提高性能，但会增加功耗，可以和高回报率同时开启"
                checked={working.hyperMode}
                  onChange={(checked) => patch(checked ? { hyperMode: true } : { hyperMode: false, trackingMode: false }, 0)}
                icon={<Gauge size={15} />}
              />
              <ToggleTile
                title="极速模式"
                description="20K扫描率，极致性能，但会增加功耗，可以和高回报率同时开启，此模式需先开启高速模式"
                checked={working.trackingMode}
                  onChange={(checked) => patch(checked ? { hyperMode: true, trackingMode: true } : { trackingMode: false }, 0)}
                icon={<Zap size={15} />}
              />
              <ToggleTile
                title="波纹控制"
                description="消除鼠标高速移动时指针的波纹抖动"
                checked={working.rippleControl}
                  onChange={(checked) => patch({ rippleControl: checked }, 0)}
                icon={<Waves size={15} />}
              />
              <ToggleTile
                title="直线修正"
                description="修正鼠标移动时指针的偏移抖动"
                checked={working.angleSnap}
                  onChange={(checked) => patch({ angleSnap: checked }, 0)}
                icon={<Target size={15} />}
              />
              <ToggleTile
                title="按键组合"
                description="通过同时按压鼠标组合按键修改鼠标设置，关闭后，无法使用组合键的配对和1K/8K接收器切换功能"
                checked={working.buttonCombine}
                  onChange={(checked) => patch({ buttonCombine: checked }, 0)}
                icon={<MousePointer2 size={15} />}
              />
            </div>
          </section>

          {working.beastXv2 && (() => {
            const v2 = working.beastXv2;
            const bhopOn = v2.bhop.direction !== "off";
            return (
              <section className="edit-card panel v2-settings-card">
                <div className="edit-card-head">
                  <span className="edit-card-icon"><Crosshair size={19} /></span>
                  <div><h3>BEAST X V2 专属</h3></div>
                </div>
                <div className="sensor-grid">
                  <div className="field-block">
                    <div className="field-block-head">
                      <div><strong>精确静默高度</strong></div>
                    </div>
                    <RangeField
                      label="精确静默高度"
                      hideLabel
                      value={v2.lodTenths / 10}
                      min={0.7}
                      max={2}
                      step={0.1}
                      unit="mm"
                      accent={meta.color}
                      onChange={(value) => patchV2({ lodTenths: Math.round(value * 10) }, 80)}
                    />
                    <Segmented
                      options={[{ value: "standard", label: "标准" }, { value: "precise", label: "精准" }]}
                      value={v2.lodMode}
                      onChange={(value) => patchV2({ lodMode: value as BeastXv2ProfileSettings["lodMode"] })}
                      ariaLabel="静默高度模式"
                      stretch
                    />
                  </div>
                  <div className="field-block">
                    <div className="field-block-head">
                      <div><strong>BHop 滚轮滤波</strong></div>
                      <Switch
                        checked={bhopOn}
                        onChange={(enabled) => patchV2({ bhop: { ...v2.bhop, direction: enabled ? "both" : "off" } })}
                        label="启用 BHop 滚轮滤波"
                        size="sm"
                      />
                    </div>
                    {bhopOn && (
                      <>
                        <Segmented
                          options={[{ value: "both", label: "双向" }, { value: "up", label: "向上" }, { value: "down", label: "向下" }]}
                          value={v2.bhop.direction}
                          onChange={(value) => patchV2({ bhop: { ...v2.bhop, direction: value as BeastXv2ProfileSettings["bhop"]["direction"] } })}
                          ariaLabel="BHop 方向"
                          stretch
                        />
                        <RangeField
                          label="滤波窗口"
                          value={v2.bhop.windowMs}
                          min={0}
                          max={750}
                          step={10}
                          unit="ms"
                          accent={meta.color}
                          onChange={(value) => patchV2({ bhop: { ...v2.bhop, windowMs: value } }, 80)}
                        />
                      </>
                    )}
                  </div>
                  <RangeField
                    label="传感器 X"
                    value={v2.sensorPosition.x}
                    min={-5}
                    max={5}
                    unit=""
                    accent={meta.color}
                    onChange={(value) => patchV2({ sensorPosition: { ...v2.sensorPosition, x: value } }, 80)}
                  />
                  <RangeField
                    label="传感器 Y"
                    value={v2.sensorPosition.y}
                    min={-5}
                    max={5}
                    unit=""
                    accent={meta.color}
                    onChange={(value) => patchV2({ sensorPosition: { ...v2.sensorPosition, y: value } }, 80)}
                  />
                  <div className="field-block">
                    <div className="field-block-head">
                      <div><strong>动态 DPI</strong></div>
                      <Switch
                        checked={v2.dynamicDpi.enabled}
                        onChange={(enabled) => patchV2({ dynamicDpi: { ...v2.dynamicDpi, enabled } })}
                        label="启用动态 DPI"
                        size="sm"
                      />
                    </div>
                    <Button variant="ghost" onClick={() => setCurveOpen(true)}>编辑曲线 · {v2.dynamicDpi.points.length} 个速度点</Button>
                  </div>
                </div>
              </section>
            );
          })()}

          {selectedInfo?.modelKey === "huan" && <section className="edit-card lighting-card panel">
            <div className="edit-card-head">
              <span className="edit-card-icon"><Lightbulb size={19} /></span>
              <div><h3>滚轮灯效</h3></div>
            </div>
            {!lightModeValid ? (
              <div className="editor-note warning">
                <Target size={16} /> 检测到未验证的灯效模式 0x{working.lighting.mode.toString(16).padStart(2, "0")}，编辑已暂停以保护设备。
              </div>
            ) : (
              <div className="lighting-layout">
                <div className="lighting-controls">
                  <div className="lighting-row">
                    <span className="lighting-row-label">灯效模式</span>
                    <Segmented
                      options={lightModeOptions}
                      value={working.lighting.mode}
                      onChange={(mode) => patchLighting({ mode })}
                      ariaLabel="滚轮灯效模式"
                    />
                    <span className={`light-state-tag mode-${working.lighting.mode}`}>
                      <i style={{ background: working.lighting.mode === 0 ? "var(--text-3)" : working.lighting.color }} />
                      {working.lighting.mode === 0 ? "已关闭" : working.lighting.mode === 5 ? "呼吸中" : lightModeLabel(working.lighting.mode)}
                    </span>
                  </div>
                  <div className="lighting-row">
                    <span className="lighting-row-label">主色</span>
                    <div className="light-colors">
                      {LIGHT_COLORS.map((color) => {
                        const selectedColor = normalizeHex(working.lighting.color) === color;
                        return (
                          <button
                            key={color}
                            type="button"
                            aria-label={`选择颜色 ${color}`}
                            title={color}
                            className={`light-color ${selectedColor ? "is-selected" : ""}`}
                            style={{ background: color }}
                            onClick={() => patchLighting({ color })}
                          >
                            {selectedColor && <Check size={13} color={color === "#FFFFFF" || color === "#FFEA00" || color === "#6FFF00" ? "#10201c" : "#ffffff"} />}
                          </button>
                        );
                      })}
                      <label className="light-color-custom" title="自定义颜色">
                        <input
                          type="color"
                          value={normalizeHex(working.lighting.color)}
                          onChange={(event) => patchLighting({ color: event.target.value.toUpperCase() })}
                        />
                        <span>自定义</span>
                      </label>
                      <code>{normalizeHex(working.lighting.color)}</code>
                    </div>
                  </div>
                  <div className="lighting-sliders">
                    <RangeField
                      label="亮度"
                      value={working.lighting.brightness}
                      min={0}
                      max={255}
                      unit="/ 255"
                      onChange={(brightness) => patchLighting({ brightness })}
                      accent={working.lighting.color === "#FFFFFF" ? meta.color : working.lighting.color}
                    />
                    {working.lighting.mode === 5 && (
                      <RangeField
                        label="呼吸速度"
                        value={working.lighting.speed}
                        min={1}
                        max={6}
                        unit="/ 6"
                        onChange={(speed) => patchLighting({ speed })}
                        ends={["柔和", "迅捷"]}
                        accent={working.lighting.color === "#FFFFFF" ? meta.color : working.lighting.color}
                      />
                    )}
                  </div>
                </div>
                <div className="wheel-preview-wrap">
                  <div
                    className={`wheel-preview ${working.lighting.mode === 5 ? "is-breath" : ""} ${working.lighting.mode === 1 ? "is-spectrum" : ""} ${working.lighting.mode === 2 ? "is-wave" : ""} ${working.lighting.mode === 0 ? "is-off" : ""}`}
                    style={{
                      ["--wheel-color" as string]: working.lighting.color,
                      ["--wheel-opacity" as string]: String(clamp(working.lighting.brightness / 255, 0.12, 1)),
                      ["--wheel-speed" as string]: `${Math.max(0.6, 3.4 - working.lighting.speed * 0.42)}s`,
                    }}
                  >
                    <div className="wheel-preview-ring" />
                    <div className="wheel-preview-rim">
                      <div className="wheel-preview-ticks" />
                      <div className="wheel-preview-core" />
                    </div>
                    <span className="wheel-preview-glow" />
                  </div>
                  <div className="wheel-preview-caption">
                    <b>滚轮灯预览</b>
                    <span>{working.lighting.mode === 0 ? "关闭" : `${Math.round((working.lighting.brightness / 255) * 100)}% 亮度`}</span>
                  </div>
                </div>
              </div>
            )}
          </section>}

          <MacroEditor deviceId={live.selectedDeviceId} onChanged={() => void onRefreshAll()} />
        </div>
      </div>

      <ProfileMetaDialog
        open={metaOpen}
        metas={profileMeta}
        initialSlot={selected}
        onClose={() => setMetaOpen(false)}
        onSaved={() => void onRefreshAll()}
      />
      {working.beastXv2 && (
        <BeastXv2CurveDialog
          open={curveOpen}
          curve={working.beastXv2.dynamicDpi}
          onClose={() => setCurveOpen(false)}
          onApply={(points) => patchV2({ dynamicDpi: { ...working.beastXv2!.dynamicDpi, points } })}
        />
      )}
      <ConfirmDialog
        open={resetOpen}
        title="恢复板载配置默认值"
        message={`确定将板载配置 ${selected} 恢复为设备默认值吗？该配置下的 DPI、回报率、传感器开关、灯效、名称与 DPI 指示灯色都会重置。写入前会自动创建完整三档备份。`}
        confirmLabel="恢复默认"
        danger
        busy={saving}
        onClose={() => setResetOpen(false)}
        onConfirm={() => void resetProfile()}
      />
    </div>
  );
}
