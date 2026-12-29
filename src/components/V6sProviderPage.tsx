import { useCallback, useEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { call as invoke } from "../lib/api";
import {
  AlertTriangle,
  ArrowRight,
  BatteryCharging,
  BatteryMedium,
  Check,
  ChevronDown,
  ChevronRight,
  ChevronUp,
  Circle,
  CircleDot,
  Clock3,
  Crosshair,
  ExternalLink,
  Gauge,
  Keyboard,
  Layers3,
  MousePointer2,
  MousePointerClick,
  Palette,
  Pencil,
  Plus,
  Radar,
  Radio,
  RefreshCw,
  Save,
  SlidersHorizontal,
  Square,
  Target,
  Trash2,
  Usb,
  Wifi,
  Zap,
} from "lucide-react";
import { Button, ConfirmDialog, PageHeader, ProfileIcon, Segmented, Switch, ToggleTile, useToast } from "./ui";
import { DpiValueInput } from "./DpiValueInput";
import { MotionSyncIcon } from "./MotionSyncIcon";
import { ProfileMetaDialog } from "./ProfileMetaDialog";
import { V6sButtonMap, V6S_MACRO_MODES } from "./V6sButtonMap";
import { createV6sHydrationController, v6sOverviewMatchesDevice } from "../lib/v6sPersistence";
import { PROFILE_COLORS, clone, normalizeHex, type ProfileIconKey, type ProfileMeta } from "../types";

type Version = { major: number; minor: number };
type MacroEvent = { code: number; state: number; delay: number };
type Macro = { name: string; created: boolean; events: MacroEvent[] };
type Mapping = { key: number; kind: string; action?: number; modifiers?: number; hidKey?: number; usage?: number; mode?: number; count?: number; slot?: number };
type Snapshot = {
  activeProfileIndex: number; activeDpiLevel: number; dpiStageCount: number; dpi: number[];
  pollingRateIndex: number; lodIndex: number; performanceMode: number; debounceRaw: number;
  sleepMs: number; motionSync: boolean; angleRaw: number; dynamicDpi: boolean;
  samplingMode: boolean; angleSnap: boolean; macros: Macro[]; buttonMappings: Mapping[];
};
type Overview = {
  role: "wiredMouse" | "receiver"; productId: string;
  firmwareVersion: Version | null; editableFields: string[];
  mouseCard: { batteryPercent: number | null; charging: boolean | null; bodyColorIndex?: number | null };
  snapshot: Snapshot;
};
type Outcome = { success: boolean; changed: boolean; message: string; restoredOnFailure: boolean | null; targetVerified?: boolean; overview: Overview | null };
type EventKind = "key" | "modifier" | "mouse";
type DraftEvent = { kind: EventKind; code: string; pressed: boolean; delay: string };

const POLLING_RATES = [125, 250, 500, 1000, 2000, 4000, 8000];
const RATES = ["125 Hz", "250 Hz", "500 Hz", "1 kHz", "2 kHz", "4 kHz", "8 kHz"];
const PHYSICAL_KEYS = ["左键", "右键", "中键", "后退", "前进", "DPI"];
const MOUSE_EVENT_CODES = ["左键", "右键", "中键", "后退", "前进"];
const MODIFIER_KEYS = [
  { value: 1, label: "左 Ctrl" }, { value: 2, label: "左 Shift" }, { value: 4, label: "左 Alt" }, { value: 8, label: "左 Win" },
  { value: 16, label: "右 Ctrl" }, { value: 32, label: "右 Shift" }, { value: 64, label: "右 Alt" }, { value: 128, label: "右 Win" },
];
const LOD = Array.from({ length: 11 }, (_, value) => ({ value, label: `${(0.7 + value / 10).toFixed(1)}` }));
const SLEEP_OPTIONS = [
  { value: 15000, label: "15 秒" },
  { value: 30000, label: "30 秒" },
  { value: 60000, label: "1 分钟" },
  { value: 120000, label: "2 分钟" },
  { value: 300000, label: "5 分钟" },
  { value: 600000, label: "10 分钟" },
];
const PROFILE_META_KEY = "wlhub.scyrox-v6s.profileMeta.v1";
const LEGACY_PROFILE_NAMES_KEY = "wlhub.scyrox-v6s.profileNames.v1";
const APPEARANCE_KEY = "huan-hub:v6s-appearance";
const V6S_PROFILE_ICONS: ProfileIconKey[] = ["gamepad", "briefcase", "music", "sparkles"];
const V6S_APPEARANCES = [
  { id: "pink", label: "樱粉", src: "/assets/scyrox/v6/mouse_pink1.png" },
  { id: "black", label: "曜黑", src: "/assets/scyrox/v6/mouse_black1.png" },
  { id: "white", label: "皓白", src: "/assets/scyrox/v6/mouse_white1.png" },
  { id: "blue", label: "冰蓝", src: "/assets/scyrox/v6/mouse_blue1.png" },
] as const;
const BODY_APPEARANCE: Record<number, string> = { 3: "black", 4: "white", 8: "pink", 9: "blue" };

function defaultProfileMeta(index: number): ProfileMeta {
  return {
    slot: index + 1,
    alias: `配置 ${index + 1}`,
    color: PROFILE_COLORS[index % PROFILE_COLORS.length],
    icon: V6S_PROFILE_ICONS[index % V6S_PROFILE_ICONS.length],
    note: "",
  };
}

function loadProfileMetas(): ProfileMeta[] {
  const defaults = [0, 1, 2, 3].map(defaultProfileMeta);
  try {
    const saved = JSON.parse(localStorage.getItem(PROFILE_META_KEY) ?? "null");
    let legacyNames: unknown = null;
    if (!Array.isArray(saved)) {
      try { legacyNames = JSON.parse(localStorage.getItem(LEGACY_PROFILE_NAMES_KEY) ?? "[]"); } catch { legacyNames = null; }
    }
    return defaults.map((fallback, index) => {
      const item = Array.isArray(saved) && saved[index] && typeof saved[index] === "object" ? saved[index] as Partial<ProfileMeta> : null;
      const legacyAlias = Array.isArray(legacyNames) && typeof legacyNames[index] === "string" ? legacyNames[index] as string : null;
      const alias = item && typeof item.alias === "string" ? item.alias.slice(0, 24) : legacyAlias !== null ? legacyAlias.slice(0, 24) : fallback.alias;
      const color = item && typeof item.color === "string" && /^#[0-9a-fA-F]{6}$/.test(item.color) ? normalizeHex(item.color) : fallback.color;
      const icon = item && typeof item.icon === "string" && item.icon ? item.icon : fallback.icon;
      const note = item && typeof item.note === "string" ? item.note.slice(0, 60) : "";
      return { slot: index + 1, alias, color, icon, note };
    });
  } catch {
    return defaults;
  }
}

function loadAppearance(): string {
  try {
    const stored = localStorage.getItem(APPEARANCE_KEY) ?? "";
    return V6S_APPEARANCES.some((item) => item.id === stored) ? stored : "";
  } catch {
    return "";
  }
}

function eventToDraft(event: MacroEvent): DraftEvent {
  const kind: EventKind = event.state >= 0xb0 ? "mouse" : event.state >= 0xa0 ? "modifier" : "key";
  return { kind, code: String(event.code), pressed: (event.state & 1) === 1, delay: String(event.delay) };
}

function defaultDraft(): DraftEvent[] {
  return [];
}

function keyInfo(code: string): { kind: "key" | "modifier"; code: number } | null {
  const modifiers: Record<string, number> = {
    ControlLeft: 1, ShiftLeft: 2, AltLeft: 4, MetaLeft: 8,
    ControlRight: 16, ShiftRight: 32, AltRight: 64, MetaRight: 128,
  };
  if (modifiers[code]) return { kind: "modifier", code: modifiers[code] };
  if (/^Key[A-Z]$/.test(code)) return { kind: "key", code: code.charCodeAt(3) - 61 };
  if (/^Digit[0-9]$/.test(code)) return { kind: "key", code: code[5] === "0" ? 39 : Number(code[5]) + 29 };
  if (/^Numpad[0-9]$/.test(code)) return { kind: "key", code: code[6] === "0" ? 98 : Number(code[6]) + 88 };
  if (/^F(1[3-9]|2[0-4])$/.test(code)) return { kind: "key", code: 91 + Number(code.slice(1)) };
  if (/^F([1-9]|1[0-2])$/.test(code)) return { kind: "key", code: 57 + Number(code.slice(1)) };
  const named: Record<string, number> = {
    Enter: 40, Escape: 41, Backspace: 42, Tab: 43, Space: 44, Minus: 45, Equal: 46, BracketLeft: 47,
    BracketRight: 48, Backslash: 49, Semicolon: 51, Quote: 52, Backquote: 53, Comma: 54, Period: 55,
    Slash: 56, CapsLock: 57, PrintScreen: 70, ScrollLock: 71, Pause: 72, Insert: 73, Home: 74,
    PageUp: 75, Delete: 76, End: 77, PageDown: 78, ArrowRight: 79, ArrowLeft: 80, ArrowDown: 81,
    ArrowUp: 82, NumLock: 83, NumpadDivide: 84, NumpadMultiply: 85, NumpadSubtract: 86, NumpadAdd: 87,
    NumpadEnter: 88, NumpadDecimal: 99, ContextMenu: 101,
  };
  return named[code] ? { kind: "key", code: named[code] } : null;
}

function rangeStyle(value: number, min: number, max: number): CSSProperties {
  const percent = max === min ? 0 : Math.min(100, Math.max(0, ((value - min) / (max - min)) * 100));
  return { ["--range-percent" as string]: `${percent}%` };
}

/**
 * Keyboard-style slider copied from the WLMouse profile studio. The range
 * moves locally while dragging and writes once on release/blur so hardware
 * receives one transaction instead of a flood of intermediate values.
 */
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
  disabled = false,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  unit: string;
  onChange: (value: number) => Promise<boolean>;
  ends?: [string, string];
  accent?: string;
  icon?: ReactNode;
  hideLabel?: boolean;
  disabled?: boolean;
}) {
  const [local, setLocal] = useState(value);
  const draggingRef = useRef(false);
  useEffect(() => {
    if (!draggingRef.current) setLocal(value);
  }, [value]);
  const commit = async (next: number) => {
    draggingRef.current = false;
    if (disabled) {
      setLocal(value);
      return;
    }
    if (next === value) {
      setLocal(value);
      return;
    }
    const ok = await onChange(next);
    if (!ok) setLocal(value);
  };
  return (
    <div className={`range-field${icon ? " has-icon" : ""}${disabled ? " is-disabled" : ""}`} style={{ ["--field-accent" as string]: accent ?? "var(--mint)" }}>
      <div className="range-head">
        {!hideLabel && (
          <div className="range-label">
            {icon && <span className="field-icon" aria-hidden="true">{icon}</span>}
            <label>{label}</label>
          </div>
        )}
        <span className="range-value">
          {local}
          <small>{unit}</small>
        </span>
      </div>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={local}
        disabled={disabled}
        aria-label={label}
        style={rangeStyle(local, min, max)}
        onChange={(event) => {
          draggingRef.current = true;
          setLocal(Number(event.target.value));
        }}
        onPointerDown={() => { draggingRef.current = true; }}
        onPointerUp={(event) => void commit(Number((event.target as HTMLInputElement).value))}
        onKeyUp={(event) => void commit(Number((event.target as HTMLInputElement).value))}
        onBlur={(event) => {
          if (draggingRef.current) void commit(Number(event.target.value));
        }}
      />
      <div className="range-ends">
        <span>{ends?.[0] ?? `${min} ${unit}`}</span>
        <span>{ends?.[1] ?? `${max} ${unit}`}</span>
      </div>
    </div>
  );
}

export function V6sProviderPage({
  active = true,
  mode,
  deviceId = null,
  liveActiveProfile = null,
  autoSwitchEnabled = false,
  onToggleAutoSwitch,
  onNavigate,
  onLive,
}: {
  active?: boolean;
  mode: "device" | "config";
  deviceId?: string | null;
  liveActiveProfile?: number | null;
  autoSwitchEnabled?: boolean;
  onToggleAutoSwitch?: (enabled: boolean) => Promise<void> | void;
  onNavigate: (page: "auto" | "profiles") => void;
  onLive: (next: unknown) => void;
}) {
  const { notify } = useToast();
  const [overview, setOverview] = useState<Overview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [saving, setSaving] = useState<string | null>(null);
  const [locked, setLocked] = useState(false);
  const [dpiNonce, setDpiNonce] = useState(0);
  const [profileMetas, setProfileMetas] = useState<ProfileMeta[]>(loadProfileMetas);
  const [metaDialogSlot, setMetaDialogSlot] = useState<number | null>(null);
  const [storedAppearance, setStoredAppearance] = useState(loadAppearance);
  const [autoBusy, setAutoBusy] = useState(false);
  const [macroName, setMacroName] = useState("");
  const [macroEvents, setMacroEvents] = useState<DraftEvent[]>(defaultDraft);
  const [macroSlot, setMacroSlot] = useState<number | null>(null);
  const [recording, setRecording] = useState(false);
  const [insertMouseCode, setInsertMouseCode] = useState("0");
  const [bindKey, setBindKey] = useState("1");
  const [bindMode, setBindMode] = useState("4");
  const [bindCount, setBindCount] = useState("1");
  const [deleteSlot, setDeleteSlot] = useState<number | null>(null);
  const macroEventsRef = useRef(macroEvents);
  const recordingRef = useRef(false);
  const previousEventAt = useRef(0);
  const overviewRef = useRef<Overview | null>(overview);
  overviewRef.current = overview;
  const deviceIdRef = useRef(deviceId);
  deviceIdRef.current = deviceId;
  const mountedRef = useRef(true);
  const refreshingDeviceRef = useRef<string | null>(null);
  const refreshSeqRef = useRef(0);
  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const hydrationRef = useRef<ReturnType<typeof createV6sHydrationController<Overview>> | null>(null);
  if (!hydrationRef.current) {
    hydrationRef.current = createV6sHydrationController<Overview>({
      readCached: (targetDeviceId) =>
        invoke<Overview | null>("cmd_cached_scyrox_v6s", { deviceId: targetDeviceId }),
      readHardware: () => invoke<Overview | null>("cmd_read_scyrox_v6s"),
    });
  }

  const showMacroEvents = (next: DraftEvent[]) => {
    macroEventsRef.current = next;
    setMacroEvents(next);
  };
  const stopRecording = useCallback(() => {
    if (!recordingRef.current) return;
    recordingRef.current = false;
    previousEventAt.current = 0;
    setRecording(false);
  }, []);
  const persistProfileMetas = (next: ProfileMeta[]): boolean => {
    try {
      localStorage.setItem(PROFILE_META_KEY, JSON.stringify(next));
      return true;
    } catch {
      return false;
    }
  };
  const renameProfile = (slot: number, value: string) => {
    const next = profileMetas.map((meta, index) => index === slot ? { ...meta, alias: value.slice(0, 24) } : meta);
    setProfileMetas(next);
    if (!persistProfileMetas(next)) setError("配置名称未能保存到本地");
  };
  const profileName = (slot: number) => profileMetas[slot]?.alias?.trim() || `配置 ${slot + 1}`;
  const profileColor = (slot: number) => profileMetas[slot]?.color ?? PROFILE_COLORS[slot % PROFILE_COLORS.length];
  const profileIcon = (slot: number) => profileMetas[slot]?.icon ?? V6S_PROFILE_ICONS[slot % V6S_PROFILE_ICONS.length];
  const refresh = useCallback(async () => {
    const reqDeviceId = deviceIdRef.current;
    if (refreshingDeviceRef.current !== null && refreshingDeviceRef.current === reqDeviceId) return;
    refreshingDeviceRef.current = reqDeviceId;
    const seq = ++refreshSeqRef.current;
    stopRecording();
    setBusy(true);
    try {
      const next = await hydrationRef.current!.forceRefresh();
      if (!mountedRef.current || deviceIdRef.current !== reqDeviceId || refreshSeqRef.current !== seq) return;
      if (next === null) {
        setOverview(null);
        setError("未检测到赛洛斯 V6S，请检查连接后重试");
      } else if (!v6sOverviewMatchesDevice(next, reqDeviceId)) {
        setOverview(null);
        setError("赛洛斯 V6S 连接通道已变化，请稍后重试");
      } else {
        setOverview(next);
        setLocked(false);
        setError(null);
      }
    } catch (cause) {
      if (mountedRef.current && deviceIdRef.current === reqDeviceId && refreshSeqRef.current === seq) {
        setError(String(cause));
      }
    } finally {
      if (refreshSeqRef.current === seq) {
        refreshingDeviceRef.current = null;
        if (mountedRef.current && deviceIdRef.current === reqDeviceId) {
          setBusy(false);
        }
      }
    }
  }, [stopRecording]);

  const applyOutcome = useCallback(
    async (outcome: Outcome, successMessage: string, expectedDeviceId: string | null = deviceIdRef.current) => {
      if (!mountedRef.current || deviceIdRef.current !== expectedDeviceId) return;
      if (outcome.overview && v6sOverviewMatchesDevice(outcome.overview, expectedDeviceId)) {
        setOverview(outcome.overview);
      }
      if (outcome.success) {
        notify(successMessage, "success");
        return;
      }
      setError(outcome.message);
      if (outcome.restoredOnFailure === false) {
        setLocked(true);
      } else if (hydrationRef.current!.shouldRefreshAfterWriteOutcome(outcome)) {
        try {
          const refreshed = await hydrationRef.current!.forceRefresh();
          if (
            mountedRef.current &&
            deviceIdRef.current === expectedDeviceId &&
            refreshed &&
            v6sOverviewMatchesDevice(refreshed, expectedDeviceId)
          ) {
            setOverview(refreshed);
          }
        } catch {
          /* keep primary write error message visible */
        }
      }
    },
    [notify],
  );

  useEffect(() => {
    if (!active) {
      stopRecording();
      return;
    }
    const current = overviewRef.current;
    // Every activation re-syncs from the shared cache (no HID read when a
    // trusted snapshot exists). After a receiver disconnect/reconnect the
    // retained component may still hold the pre-disconnect local overview;
    // skipping hydration here would show stale firmware/values on return.
    if (current && !v6sOverviewMatchesDevice(current, deviceId)) {
      stopRecording();
      setOverview(null);
      setLocked(false);
      setError(null);
      setMacroSlot(null);
      setMacroName("");
      showMacroEvents(defaultDraft());
    }
    let cancelled = false;
    setBusy(true);
    void hydrationRef.current!
      .hydrate(deviceId)
      .then(({ overview: next }) => {
        if (cancelled) return;
        if (next && !v6sOverviewMatchesDevice(next, deviceId)) {
          setOverview(null);
          setError("赛洛斯 V6S 连接通道已变化，请重新读取");
          return;
        }
        setOverview(next);
        setError(null);
      })
      .catch((cause) => {
        if (cancelled) return;
        if (overviewRef.current && !v6sOverviewMatchesDevice(overviewRef.current, deviceId)) {
          setOverview(null);
        }
        setError(String(cause));
      })
      .finally(() => {
        if (!cancelled) setBusy(false);
      });
    return () => {
      cancelled = true;
    };
  }, [active, deviceId, stopRecording]);

  useEffect(() => {
    if (!active || liveActiveProfile === null) return;
    const current = overviewRef.current;
    if (!current || !v6sOverviewMatchesDevice(current, deviceId)) return;
    if (current.snapshot.activeProfileIndex + 1 === liveActiveProfile) return;
    let cancelled = false;
    void hydrationRef.current!
      .syncCached(deviceId)
      .then((cached) => {
        if (!cancelled && cached) {
          setOverview(cached);
        }
      })
      .catch(() => {
        /* ignore cache sync errors */
      });
    return () => {
      cancelled = true;
    };
  }, [active, deviceId, liveActiveProfile]);

  useEffect(() => {
    if (!recording || !active) return;
    const onKey = (event: KeyboardEvent, down: boolean) => {
      if (event.code === "F8") {
        event.preventDefault();
        event.stopPropagation();
        if (down) { stopRecording(); notify("录制已停止，保存后写入设备", "info"); }
        return;
      }
      if (event.repeat || !recordingRef.current) return;
      const info = keyInfo(event.code);
      if (!info) return;
      event.preventDefault();
      event.stopPropagation();
      const current = macroEventsRef.current;
      if (current.length >= 64) {
        stopRecording();
        setError("已达到 64 个事件上限");
        return;
      }
      const now = performance.now();
      let next = current;
      if (previousEventAt.current && next.length) {
        const delay = String(Math.min(65535, Math.max(0, Math.round(now - previousEventAt.current))));
        next = next.map((item, index) => index === next.length - 1 ? { ...item, delay } : item);
      }
      showMacroEvents([...next, { kind: info.kind, code: String(info.code), pressed: down, delay: "0" }]);
      previousEventAt.current = now;
    };
    const keyDown = (event: KeyboardEvent) => onKey(event, true);
    const keyUp = (event: KeyboardEvent) => onKey(event, false);
    const blur = () => { stopRecording(); notify("录制已停止，保存后写入设备", "info"); };
    window.addEventListener("keydown", keyDown, true);
    window.addEventListener("keyup", keyUp, true);
    window.addEventListener("blur", blur);
    return () => {
      window.removeEventListener("keydown", keyDown, true);
      window.removeEventListener("keyup", keyUp, true);
      window.removeEventListener("blur", blur);
    };
  }, [recording, active, stopRecording]);

  if (!overview) {
    return (
      <div className={`page ${mode === "device" ? "page-device" : "page-profiles super-profiles"} v6s-provider-page`}>
        {mode === "device" && <PageHeader title="我的设备" subtitle="正在读取设备状态" />}
        <div className="panel v6s-provider-loading">
          <span>{error ?? "正在读取赛洛斯 V6S 设备状态…"}</span>
          <Button variant="secondary" size="sm" icon={<RefreshCw size={14} />} onClick={() => void refresh()} loading={busy} disabled={busy}>重新读取</Button>
        </div>
      </div>
    );
  }

  const s = overview.snapshot;
  const wired = overview.role === "wiredMouse";
  const activeIndex = Math.min(3, Math.max(0, s.activeProfileIndex));
  const accent = profileColor(activeIndex);
  const firstEmpty = s.macros.findIndex((macro) => macro.events.length === 0);
  const targetMacroSlot = macroSlot ?? (firstEmpty >= 0 ? firstEmpty : 0);
  const targetMacro = s.macros[targetMacroSlot] ?? { name: "", created: false, events: [] as MacroEvent[] };
  const pid = Number.parseInt(overview.productId.split(":")[1], 16);
  const storedOrDeviceAppearance = V6S_APPEARANCES.some((item) => item.id === storedAppearance)
    ? storedAppearance
    : BODY_APPEARANCE[overview.mouseCard.bodyColorIndex ?? 8] ?? "black";
  const activeAppearance = V6S_APPEARANCES.find((item) => item.id === storedOrDeviceAppearance) ?? V6S_APPEARANCES[0];
  const mouseImage = activeAppearance.src;
  const editable = new Set(overview.editableFields);
  const disabled = busy || saving !== null || locked;
  const currentDpi = s.dpi[Math.min(s.activeDpiLevel, s.dpi.length - 1)] ?? 0;
  const currentRate = RATES[s.pollingRateIndex] ?? "—";
  const firmwareText = overview.firmwareVersion ? `${overview.firmwareVersion.major}.${overview.firmwareVersion.minor}` : "未提供";
  const connectionLabel = wired ? "USB 有线连接" : "接收器在线";
  const batteryPercent = overview.mouseCard.batteryPercent;
  const charging = Boolean(overview.mouseCard.charging);
  const BatteryIcon = batteryPercent != null ? (charging ? BatteryCharging : BatteryMedium) : wired ? Usb : Wifi;
  const batteryLabel = batteryPercent != null
    ? `${charging ? "充电中 · " : ""}电量 ${batteryPercent}%`
    : wired ? "有线供电" : "电量待读取";
  const lodLabel = `${(0.7 + Math.min(10, Math.max(0, s.lodIndex)) / 10).toFixed(1)} mm`;
  const sleepLabel = s.sleepMs >= 60000 ? `${Math.round(s.sleepMs / 60000)} min` : `${Math.round(s.sleepMs / 1000)} s`;
  const angleLabel = `${s.angleRaw > 0 ? "+" : ""}${s.angleRaw}°`;
  const saveState = saving ? "saving" : busy ? "pending" : error ? "error" : "saved";
  const saveStatusLabel = saving
    ? "正在写入设备并回读…"
    : busy
      ? "正在读取设备状态…"
      : error
        ? "操作失败，请处理"
        : "已与设备同步";

  const selectAppearance = (nextId: string) => {
    setStoredAppearance(nextId);
    try { localStorage.setItem(APPEARANCE_KEY, nextId); } catch { /* local appearance is best-effort */ }
  };
  const cycleAppearance = () => {
    const index = V6S_APPEARANCES.findIndex((item) => item.id === activeAppearance.id);
    selectAppearance(V6S_APPEARANCES[(index + 1) % V6S_APPEARANCES.length].id);
  };
  const toggleAutoSwitch = async () => {
    if (!onToggleAutoSwitch || autoBusy || disabled || recording) return;
    setAutoBusy(true);
    try {
      await onToggleAutoSwitch(!autoSwitchEnabled);
      notify(!autoSwitchEnabled ? "自动切换已开启" : "自动切换已暂停", !autoSwitchEnabled ? "success" : "info");
    } catch (cause) {
      setError(String(cause));
    } finally {
      setAutoBusy(false);
    }
  };
  const update = async (setting: Record<string, unknown>): Promise<boolean> => {
    const reqDeviceId = deviceIdRef.current;
    stopRecording();
    setSaving(String(setting.field)); setError(null);
    try {
      const outcome = await invoke<Outcome>("cmd_write_scyrox_v6s", { pid, setting });
      await applyOutcome(outcome, outcome.changed ? "已写入，并由设备独立回读确认" : "当前值与设备一致，无需写入", reqDeviceId);
      return outcome.success;
    } catch (cause) {
      if (mountedRef.current && deviceIdRef.current === reqDeviceId) setError(String(cause));
      return false;
    } finally {
      if (mountedRef.current) setSaving(null);
    }
  };
  const switchSlot = async (slot: number) => {
    const reqDeviceId = deviceIdRef.current;
    stopRecording();
    setBusy(true); setError(null);
    try {
      const targetDeviceId = wired ? "scyrox-v6s-wired" : "scyrox-v6s-receiver";
      const next = await invoke("cmd_switch_profile", { profile: slot, deviceId: targetDeviceId });
      if (!mountedRef.current || deviceIdRef.current !== reqDeviceId) return;
      onLive(next);
      const synced = await hydrationRef.current!.syncAfterProfileSwitch(targetDeviceId, slot);
      if (!mountedRef.current || deviceIdRef.current !== reqDeviceId) return;
      if (synced && v6sOverviewMatchesDevice(synced, reqDeviceId)) setOverview(synced);
      notify(`已切换到配置 ${slot}，由设备独立回读确认`, "success");
    } catch (cause) {
      if (mountedRef.current && deviceIdRef.current === reqDeviceId) setError(String(cause));
    } finally {
      if (mountedRef.current) setBusy(false);
    }
  };
  const openProfileCard = async (index: number) => {
    if (disabled || recording) return;
    if (index === activeIndex) {
      onNavigate("profiles");
      return;
    }
    await switchSlot(index + 1);
  };
  const openOfficialConfig = async () => {
    setError(null);
    try { await invoke("cmd_open_scyrox_official_config"); }
    catch (cause) { setError(String(cause)); }
  };
  const remapMouseAction = async (key: number, action: number) => {
    const reqDeviceId = deviceIdRef.current;
    stopRecording();
    setSaving(`map-${key}`); setError(null);
    try {
      const outcome = await invoke<Outcome>("cmd_write_scyrox_v6s_button_action", { pid, key, action: { kind: "mouse", action } });
      await applyOutcome(outcome, "改键已写入并回读确认", reqDeviceId);
    } catch (cause) {
      if (mountedRef.current && deviceIdRef.current === reqDeviceId) setError(String(cause));
    } finally {
      if (mountedRef.current) setSaving(null);
    }
  };
  const remapMacroBinding = async (key: number, slot: number, mode: number, count: number) => {
    const reqDeviceId = deviceIdRef.current;
    if (!s.macros[slot]?.events.length) { setError("请选择已保存的宏"); return; }
    stopRecording();
    setSaving(`map-${key}`); setError(null);
    try {
      const outcome = await invoke<Outcome>("cmd_write_scyrox_v6s_macro_binding", { pid, key, slot, mode, count });
      await applyOutcome(outcome, `${PHYSICAL_KEYS[key] ?? `按键 ${key}`}已绑定宏并回读确认`, reqDeviceId);
    } catch (cause) {
      if (mountedRef.current && deviceIdRef.current === reqDeviceId) setError(String(cause));
    } finally {
      if (mountedRef.current) setSaving(null);
    }
  };
  const saveMacro = async (slot: number) => {
    stopRecording();
    const events: MacroEvent[] = [];
    let validation: string | null = null;
    for (const item of macroEventsRef.current) {
      const code = Number(item.code);
      const delay = Number(item.delay);
      if (!Number.isInteger(delay) || delay < 0 || delay > 65535) { validation = "延时必须是 0–65535 的整数"; break; }
      let state: number;
      if (item.kind === "mouse") {
        if (!Number.isInteger(code) || code < 0 || code > 4) { validation = "鼠标事件只支持左键、右键、中键、后退、前进"; break; }
        state = item.pressed ? 0xb1 : 0xb0;
      } else if (item.kind === "modifier") {
        if (!MODIFIER_KEYS.some((modifier) => modifier.value === code)) { validation = "请选择有效的修饰键"; break; }
        state = item.pressed ? 0xa1 : 0xa0;
      } else {
        if (!Number.isInteger(code) || code < 0 || code > 255) { validation = "键盘 HID 键码必须是 0–255 的整数"; break; }
        state = item.pressed ? 1 : 0;
      }
      events.push({ code, state, delay });
    }
    if (!validation && !macroName.trim()) validation = "请填写宏名称";
    if (!validation && (events.length < 1 || events.length > 64)) validation = "宏需要 1–64 个事件";
    if (validation) { setError(validation); return; }
    const reqDeviceId = deviceIdRef.current;
    setSaving("macro"); setError(null);
    try {
      const replacing = s.macros[slot].events.length > 0;
      const name = macroName.trim();
      const command = replacing ? "cmd_replace_scyrox_v6s_macro" : "cmd_create_scyrox_v6s_macro";
      const outcome = await invoke<Outcome>(command, { pid, slot, name, events });
      await applyOutcome(outcome, !outcome.changed ? "宏内容与设备一致" : replacing ? "宏已覆盖，原按键绑定保留并回读确认" : "新宏已写入并回读确认", reqDeviceId);
      if (outcome.success && mountedRef.current && deviceIdRef.current === reqDeviceId) {
        setMacroSlot(slot);
        setMacroName(name);
      }
    } catch (cause) {
      if (mountedRef.current && deviceIdRef.current === reqDeviceId) setError(String(cause));
    } finally {
      if (mountedRef.current) setSaving(null);
    }
  };
  const deleteMacro = async (slot: number) => {
    const reqDeviceId = deviceIdRef.current;
    stopRecording();
    setSaving(`delete-macro-${slot}`); setError(null);
    try {
      const outcome = await invoke<Outcome>("cmd_delete_scyrox_v6s_macro", { pid, slot });
      await applyOutcome(outcome, "宏已删除，引用按键已恢复并回读确认", reqDeviceId);
      if (outcome.success && mountedRef.current && deviceIdRef.current === reqDeviceId) {
        if (targetMacroSlot === slot) { setMacroSlot(null); setMacroName(""); showMacroEvents(defaultDraft()); }
        setDeleteSlot(null);
      }
    } catch (cause) {
      if (mountedRef.current && deviceIdRef.current === reqDeviceId) setError(String(cause));
    } finally {
      if (mountedRef.current) setSaving(null);
    }
  };
  const chooseMacroSlot = (slot: number) => {
    stopRecording();
    setMacroSlot(slot);
    const macro = s.macros[slot];
    if (macro.events.length) {
      setMacroName(macro.name || `宏 ${slot + 1}`);
      showMacroEvents(macro.events.map(eventToDraft));
    } else {
      setMacroName("");
      showMacroEvents(defaultDraft());
    }
  };
  const editEvent = (index: number, patch: Partial<DraftEvent>) => showMacroEvents(macroEventsRef.current.map((event, at) => at === index ? { ...event, ...patch } : event));
  const changeEventKind = (index: number, kind: EventKind) => {
    const event = macroEventsRef.current[index];
    if (!event) return;
    const defaultCode = kind === "modifier" ? "1" : kind === "mouse" ? "0" : "30";
    const valid = kind === "key" ? Number(event.code) >= 0 && Number(event.code) <= 255 : kind === "modifier" ? MODIFIER_KEYS.some((item) => item.value === Number(event.code)) : Number(event.code) >= 0 && Number(event.code) <= 4 && event.kind === "mouse";
    editEvent(index, { kind, code: valid && event.kind === kind ? event.code : defaultCode });
  };
  const moveEvent = (index: number, delta: number) => {
    const target = index + delta;
    const items = macroEventsRef.current;
    if (target < 0 || target >= items.length) return;
    const next = items.slice();
    [next[index], next[target]] = [next[target], next[index]];
    showMacroEvents(next);
  };
  const insertMouseEvent = () => {
    stopRecording();
    const items = macroEventsRef.current;
    if (items.length + 2 > 64) { setError("最多 64 个事件"); return; }
    const code = insertMouseCode;
    showMacroEvents([...items, { kind: "mouse", code, pressed: true, delay: "10" }, { kind: "mouse", code, pressed: false, delay: "10" }]);
  };
  const addKeyEvent = () => {
    const items = macroEventsRef.current;
    showMacroEvents([...items, { kind: "key", code: "30", pressed: !items[items.length - 1]?.pressed, delay: "0" }]);
  };
  const startOrStopRecording = () => {
    if (recordingRef.current) { stopRecording(); notify("录制已停止，保存后写入设备", "info"); return; }
    if (disabled) return;
    if (macroEventsRef.current.length >= 64) { setError("已达到 64 个事件上限"); return; }
    previousEventAt.current = 0;
    recordingRef.current = true;
    setRecording(true);
    setError(null);
    notify("录制中：按 F8 停止", "info");
  };
  const bindMacro = async () => {
    stopRecording();
    const count = Number(bindCount);
    if (!Number.isInteger(count) || count < 1 || count > 255) { setError("执行次数必须是 1–255 的整数"); return; }
    if (targetMacro.events.length === 0) { setError("请先保存当前宏"); return; }
    const reqDeviceId = deviceIdRef.current;
    setSaving("bind-macro"); setError(null);
    try {
      const outcome = await invoke<Outcome>("cmd_write_scyrox_v6s_macro_binding", {
        pid, key: Number(bindKey), slot: targetMacroSlot, mode: Number(bindMode), count,
      });
      await applyOutcome(outcome, "宏已绑定并回读确认", reqDeviceId);
    } catch (cause) {
      if (mountedRef.current && deviceIdRef.current === reqDeviceId) setError(String(cause));
    } finally {
      if (mountedRef.current) setSaving(null);
    }
  };
  const saveDpiValue = async (index: number, value: number) => {
    if (saving !== null) { setDpiNonce((nonce) => nonce + 1); return; }
    if (!Number.isInteger(value) || value < 100 || value > 50000) {
      setDpiNonce((nonce) => nonce + 1);
      setError("DPI 必须是 100–50000 的整数");
      return;
    }
    if (value === s.dpi[index]) return;
    const reqDeviceId = deviceIdRef.current;
    stopRecording();
    setSaving(`dpi-${index}`); setError(null);
    try {
      const outcome = await invoke<Outcome>("cmd_write_scyrox_v6s_dpi", { pid, index, value });
      await applyOutcome(outcome, `DPI 第 ${index + 1} 档已写入并回读确认`, reqDeviceId);
    } catch (cause) {
      if (mountedRef.current && deviceIdRef.current === reqDeviceId) setError(String(cause));
    } finally {
      if (mountedRef.current) { setSaving(null); setDpiNonce((nonce) => nonce + 1); }
    }
  };
  const selectDpiLevel = async (level: number) => {
    const reqDeviceId = deviceIdRef.current;
    stopRecording();
    setSaving(`dpi-level-${level}`); setError(null);
    try {
      const outcome = await invoke<Outcome>("cmd_select_scyrox_v6s_dpi_stage", { pid, level });
      await applyOutcome(outcome, `已切换到 DPI 第 ${level + 1} 档并回读确认`, reqDeviceId);
    } catch (cause) {
      if (mountedRef.current && deviceIdRef.current === reqDeviceId) setError(String(cause));
    } finally {
      if (mountedRef.current) setSaving(null);
    }
  };
  const setDpiCount = async (count: number) => {
    if (count < 1 || count > 5 || count === s.dpiStageCount) return;
    const reqDeviceId = deviceIdRef.current;
    stopRecording();
    setSaving("dpi-count"); setError(null);
    try {
      const outcome = await invoke<Outcome>("cmd_set_scyrox_v6s_dpi_count", { pid, count });
      await applyOutcome(outcome, `已启用 ${count} 个 DPI 档位并回读确认`, reqDeviceId);
    } catch (cause) {
      if (mountedRef.current && deviceIdRef.current === reqDeviceId) setError(String(cause));
    } finally {
      if (mountedRef.current) setSaving(null);
    }
  };
  const bindCountDisabled = disabled || recording || saving !== null || targetMacro.events.length === 0;
  const recordingHint = recording ? `${macroEvents.length} / 64` : "";

  return (
    <div className={`page ${mode === "device" ? "page-device" : "page-profiles super-profiles"} v6s-provider-page`}>
      {mode === "device" ? (
        <>
          <PageHeader
            title="我的设备"
            subtitle={`${connectionLabel} · 固件 ${firmwareText}`}
            actions={(
              <Button variant="secondary" size="sm" icon={<RefreshCw size={15} />} onClick={() => void refresh()} loading={busy} disabled={busy}>
                刷新设备
              </Button>
            )}
          />
          {error && <div className="editor-note warning v6s-alert" role="alert"><AlertTriangle size={16} /><span>{error}</span></div>}

          <section className="device-hero panel" style={{ ["--device-accent" as string]: accent }}>
            <div className="device-visual ud-stage" data-appearance={activeAppearance.id}>
              <div className="ud-hero-status">
                <span className="ud-status-primary">
                  <span className="ud-status-dot" />
                  {connectionLabel}
                </span>
                <span className="ud-status-battery">
                  <BatteryIcon size={15} strokeWidth={2.1} />
                  {batteryLabel}
                </span>
              </div>
              <button
                type="button"
                className="hero-appearance-toggle"
                onClick={cycleAppearance}
                aria-label={`当前${activeAppearance.label}外观，点击切换为${V6S_APPEARANCES[(V6S_APPEARANCES.findIndex((item) => item.id === activeAppearance.id) + 1) % V6S_APPEARANCES.length].label}外观`}
                title="点击切换外观"
              >
                <img
                  key={activeAppearance.id}
                  className="hero-mouse"
                  src={mouseImage}
                  alt={`赛洛斯 V6S ${activeAppearance.label}外观`}
                  draggable={false}
                />
              </button>
              <div className="ud-appearance-picker" role="group" aria-label="设备外观">
                {V6S_APPEARANCES.map((option) => {
                  const selected = option.id === activeAppearance.id;
                  return (
                    <button
                      key={option.id}
                      type="button"
                      className={`ud-appearance-option ${selected ? "is-active" : ""}`}
                      aria-pressed={selected}
                      aria-label={`${option.label}外观`}
                      title={`切换为${option.label}外观`}
                      onClick={() => selectAppearance(option.id)}
                    >
                      <span className="ud-appearance-swatch">
                        <img src={option.src} alt="" draggable={false} />
                      </span>
                      <span>{option.label}</span>
                    </button>
                  );
                })}
              </div>
            </div>

            <div className="device-info-card ud-info">
              <div className="di-top">
                <div className="ud-info-copy">
                  <div className="di-title-row">
                    <h2>赛洛斯 V6S</h2>
                    <span
                      className="hero-profile-badge"
                      style={{ ["--pill-color" as string]: accent, background: `color-mix(in srgb, ${accent} 12%, transparent)` }}
                    >
                      当前配置 · {profileName(activeIndex)}
                    </span>
                  </div>
                  <p className="ud-firmware">固件 {firmwareText}</p>
                </div>
              </div>

              <div className="stat-grid">
                <div className="stat-tile">
                  <span className="stat-icon"><Gauge size={17} /></span>
                  <span className="stat-copy"><small>当前 DPI</small><b>{currentDpi}</b></span>
                </div>
                <div className="stat-tile">
                  <span className="stat-icon"><Radio size={17} /></span>
                  <span className="stat-copy"><small>回报率</small><b>{currentRate}</b></span>
                </div>
                <div className="stat-tile">
                  <span className="stat-icon"><Layers3 size={17} /></span>
                  <span className="stat-copy"><small>静默高度</small><b>{lodLabel}</b></span>
                </div>
              </div>

              <div className="stat-grid performance-grid" aria-label="传感器性能">
                <div className="stat-tile performance-tile" data-performance-card="debounce">
                  <span className="stat-icon"><MousePointerClick size={17} /></span>
                  <span className="stat-copy"><small>消抖</small><b>{s.debounceRaw} ms</b></span>
                </div>
                <div className="stat-tile performance-tile" data-performance-card="sleep">
                  <span className="stat-icon"><Clock3 size={17} /></span>
                  <span className="stat-copy"><small>休眠</small><b>{sleepLabel}</b></span>
                </div>
                <div className="stat-tile performance-tile" data-performance-card="angle">
                  <span className="stat-icon"><Crosshair size={17} /></span>
                  <span className="stat-copy"><small>角度调整</small><b>{angleLabel}</b></span>
                </div>
              </div>

              <div className="di-actions">
                <Button variant="primary" icon={<SlidersHorizontal size={16} />} onClick={() => onNavigate("profiles")}>
                  编辑当前配置
                </Button>
                {onToggleAutoSwitch && (
                  <button
                    type="button"
                    role="switch"
                    aria-checked={autoSwitchEnabled}
                    aria-label="自动切换"
                    className={`device-auto-switch ${autoSwitchEnabled ? "is-on" : "is-off"}`}
                    disabled={disabled || recording || autoBusy}
                    onClick={() => void toggleAutoSwitch()}
                    data-auto-quick-switch
                  >
                    <Radar size={16} aria-hidden="true" />
                    <span>自动切换</span>
                  </button>
                )}
              </div>
            </div>
          </section>

          <div className="device-lower-grid">
            <section className="quick-profiles panel">
              <div className="card-heading-row ud-section-head">
                <h2>板载配置</h2>
                <button type="button" className="text-link compact" onClick={() => onNavigate("profiles")}>
                  配置中心 <ChevronRight size={15} />
                </button>
              </div>
              <div className="quick-profile-grid v6s-quick-profile-grid">
                {[0, 1, 2, 3].map((index) => {
                  const active = index === activeIndex;
                  const color = profileColor(index);
                  const cardDisabled = disabled || recording;
                  const cardLabel = active
                    ? `当前配置「${profileName(index)}」，点击进入编辑`
                    : `切换到「${profileName(index)}」`;
                  return (
                    <div
                      key={index}
                      className={`quick-profile-card dock-slot ${active ? "is-active" : ""} ${cardDisabled ? "is-disabled" : ""}`}
                      style={{ ["--qp-color" as string]: color, ["--slot-color" as string]: color }}
                      role="button"
                      tabIndex={cardDisabled ? -1 : 0}
                      aria-label={cardLabel}
                      aria-pressed={active}
                      aria-disabled={cardDisabled || undefined}
                      onClick={() => void openProfileCard(index)}
                      onKeyDown={(event) => {
                        if (event.target !== event.currentTarget) return;
                        if (event.key === "Enter" || event.key === " ") {
                          event.preventDefault();
                          if (!cardDisabled) void openProfileCard(index);
                        }
                      }}
                    >
                      <div className="qp-top">
                        <button
                          type="button"
                          className="qp-icon qp-icon-button"
                          style={{ background: `color-mix(in srgb, ${color} 14%, transparent)`, color }}
                          onClick={(event) => { event.stopPropagation(); setMetaDialogSlot(index + 1); }}
                          onKeyDown={(event) => event.stopPropagation()}
                          disabled={cardDisabled || metaDialogSlot !== null}
                          aria-label={`自定义「${profileName(index)}」的图标与外观`}
                          aria-haspopup="dialog"
                          title="自定义图标与外观"
                        >
                          <ProfileIcon icon={profileIcon(index)} size={20} />
                          <span className="qp-icon-edit-mark" aria-hidden="true"><Pencil size={10} strokeWidth={2.3} /></span>
                        </button>
                        {active ? (
                          <span className="active-chip">
                            <span className="qp-active-dot" style={{ background: color }} />
                            使用中
                          </span>
                        ) : (
                          <span className="qp-swap">
                            切换 <ArrowRight size={13} />
                          </span>
                        )}
                      </div>
                      <b className="qp-name">{profileName(index)}</b>
                      <div className="qp-specs">
                        {active ? (
                          <>
                            <span><Gauge size={13} /> {currentDpi} DPI</span>
                            <span><Radio size={13} /> {currentRate}</span>
                          </>
                        ) : (
                          <>
                            <span><SlidersHorizontal size={13} /> 5 DPI 槽</span>
                            <span><Keyboard size={13} /> 4 宏槽</span>
                          </>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            </section>
          </div>
        </>
      ) : (
        <>
          <div className="profile-topline">
            <div className="profile-rail profile-top-tabs" role="tablist" aria-label="板载配置">
              {[0, 1, 2, 3].map((index) => {
                const active = index === activeIndex;
                const color = profileColor(index);
                return (
                  <button
                    key={index}
                    type="button"
                    role="tab"
                    aria-selected={active}
                    className={`profile-tab ${active ? "is-selected" : ""}`}
                    style={{ ["--tab-color" as string]: color }}
                    disabled={disabled || recording}
                    onClick={() => void switchSlot(index + 1)}
                  >
                    <span className="profile-tab-icon" style={{ background: `color-mix(in srgb, ${color} 14%, transparent)`, color }}>
                      <ProfileIcon icon={profileIcon(index)} size={19} />
                    </span>
                    <span className="profile-tab-copy">
                      <span className="profile-tab-top">
                        <b>{profileName(index)}</b>
                        {active && <i>使用中</i>}
                      </span>
                      <span className="profile-tab-specs">
                        {active ? <>{currentDpi} DPI<em>·</em>{currentRate}</> : <>5 DPI 槽<em>·</em>4 宏槽</>}
                      </span>
                    </span>
                  </button>
                );
              })}
            </div>
            <div className="profile-top-actions">
              <span className={`profile-save-status state-${saveState}`} role="status" aria-live="polite">
                {saveState === "saved" ? <Check size={14} /> : <Clock3 size={14} />}
                <span className="profile-save-status-label">{saveStatusLabel}</span>
              </span>
              <Button variant="secondary" icon={<Palette size={16} />} onClick={() => setMetaDialogSlot(activeIndex + 1)}>
                自定义外观
              </Button>
              <Button variant="secondary" icon={<ExternalLink size={16} />} onClick={() => void openOfficialConfig()}>
                去官网配置
              </Button>
            </div>
          </div>

          <div className="profiles-layout">
            <div className="editor-column">
              <div className="editor-toolbar panel" style={{ ["--editor-color" as string]: accent }}>
                <div className="editor-identity">
                  <span className="editor-icon" style={{ background: accent }}>
                    <ProfileIcon icon={profileIcon(activeIndex)} size={22} color="#fff" />
                  </span>
                  <div>
                    <div className="editor-title-row">
                      <h2>{profileName(activeIndex)}</h2>
                      <span className="soft-chip">板载配置 {activeIndex + 1}</span>
                      <span className="active-chip"><CircleDot size={12} /> 当前使用中</span>
                      {saveState === "saved" && <span className="saved-chip"><Check size={12} /> 已同步</span>}
                    </div>
                    <div className="board-name-row">
                      <span>配置名称</span>
                      <input
                        className="board-name-input"
                        aria-label="当前配置名称"
                        value={profileMetas[activeIndex]?.alias ?? ""}
                        maxLength={24}
                        placeholder={`配置 ${activeIndex + 1}`}
                        disabled={disabled || recording}
                        onChange={(event) => renameProfile(activeIndex, event.target.value)}
                      />
                    </div>
                  </div>
                </div>
                <div className="editor-toolbar-actions">
                  <Button variant="ghost" size="sm" icon={<RefreshCw size={15} />} onClick={() => void refresh()} loading={busy} disabled={busy}>
                    重新读取
                  </Button>
                </div>
              </div>

              {error && <div className="editor-note warning v6s-alert" role="alert"><AlertTriangle size={16} /><span>{error}</span></div>}

              <div className="profile-primary-row">
                <V6sButtonMap
                  mappings={s.buttonMappings}
                  macros={s.macros}
                  mouseImage={mouseImage}
                  disabled={disabled || recording}
                  onMouseAction={remapMouseAction}
                  onMacroBinding={remapMacroBinding}
                />

                <section className="edit-card panel dpi-primary-card">
                  <div className="edit-card-head">
                    <span className="edit-card-icon"><Crosshair size={19} /></span>
                    <div><h3>DPI 与回报率</h3></div>
                  </div>
                  <p className="dpi-entry-hint">100–50000 DPI · 步进 1 · 回车或离开输入框保存，Esc 取消</p>
                  <div className="dpi-grid v6s-dpi-grid">
                    {s.dpi.map((value, index) => {
                      const enabled = index < s.dpiStageCount;
                      const active = index === s.activeDpiLevel;
                      const stageColor = PROFILE_COLORS[index % PROFILE_COLORS.length];
                      return (
                        <div
                          key={index}
                          className={`dpi-stage ${active ? "is-active" : ""} ${enabled ? "" : "is-inactive"}`}
                          style={{
                            ["--stage-accent" as string]: stageColor,
                            ["--stage-ink" as string]: "#ffffff",
                          }}
                        >
                          <button
                            type="button"
                            className="stage-marker"
                            disabled={disabled || recording || !enabled || saving !== null}
                            onClick={() => void selectDpiLevel(index)}
                            title={active ? "当前 DPI 阶段" : enabled ? "设为当前 DPI 阶段" : "此阶段未启用"}
                            aria-current={active ? "true" : undefined}
                            aria-label={`阶段 ${index + 1}${active ? "，当前使用" : ""}`}
                          >
                            <span>{index + 1}</span>
                          </button>
                          <div className="stage-inputs">
                            <label className="dpi-input">
                              <DpiValueInput
                                key={`${activeIndex}-${index}-${value}-${dpiNonce}`}
                                disabled={disabled || recording || !enabled || saving !== null}
                                value={value}
                                minDpi={100}
                                maxDpi={50000}
                                dpiStep={1}
                                clampBelowMin={false}
                                label={`第 ${index + 1} 阶段 DPI`}
                                onCommit={(next) => void saveDpiValue(index, next)}
                              />
                              <small>DPI</small>
                            </label>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                  <div className="dpi-footer">
                    <div className="dpi-stage-actions">
                      <button
                        type="button"
                        className="mini-action"
                        onClick={() => void setDpiCount(s.dpiStageCount + 1)}
                        disabled={disabled || recording || saving !== null || s.dpiStageCount >= 5}
                      >
                        <Plus size={14} /> 启用下一阶段
                      </button>
                      <button
                        type="button"
                        className="mini-action"
                        onClick={() => void setDpiCount(s.dpiStageCount - 1)}
                        disabled={disabled || recording || saving !== null || s.dpiStageCount <= 1}
                      >
                        <Trash2 size={14} /> 停用最后阶段
                      </button>
                      <span className="dpi-count">已启用 {s.dpiStageCount} / 5 个阶段</span>
                    </div>
                  </div>
                  <div className="polling-row">
                    <div className="polling-label">
                      <span className="polling-icon"><Radio size={18} /></span>
                      <div><strong>回报率</strong></div>
                    </div>
                    <Segmented
                      options={POLLING_RATES.map((rate, value) => ({
                        value,
                        label: rate >= 1000 ? `${rate / 1000}K` : String(rate),
                        hint: "Hz",
                      }))}
                      value={s.pollingRateIndex}
                      onChange={(value) => void update({ field: "pollingRateIndex", value })}
                      ariaLabel="回报率"
                      className="polling-segmented"
                      disabled={disabled || recording || saving !== null || !editable.has("pollingRateIndex")}
                    />
                  </div>
                </section>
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
                      <div><strong>静默高度（mm）</strong></div>
                    </div>
                    <Segmented
                      options={LOD}
                      value={s.lodIndex}
                      onChange={(value) => void update({ field: "lodIndex", value })}
                      ariaLabel="静默高度"
                      stretch
                      className="v6s-lod-segmented"
                      disabled={disabled || recording || saving !== null || !editable.has("lodIndex")}
                    />
                  </div>
                  <RangeField
                    label="按键消抖"
                    icon={<MousePointerClick size={17} />}
                    value={Math.min(30, Math.max(0, s.debounceRaw))}
                    min={0}
                    max={30}
                    unit="ms"
                    onChange={(value) => update({ field: "debounceRaw", value })}
                    ends={["0 ms", "30 ms"]}
                    accent={accent}
                    disabled={disabled || recording || saving !== null || !editable.has("debounceRaw")}
                  />
                  <div className="field-block">
                    <div className="field-block-head">
                      <span className="field-icon"><Clock3 size={17} /></span>
                      <div><strong>休眠时间</strong></div>
                    </div>
                    <Segmented
                      options={SLEEP_OPTIONS}
                      value={s.sleepMs}
                      onChange={(value) => void update({ field: "sleepMs", value })}
                      ariaLabel="休眠时间"
                      stretch
                      className="v6s-sleep-segmented"
                      disabled={disabled || recording || saving !== null || !editable.has("sleepMs")}
                    />
                  </div>
                  <RangeField
                    label="角度调整"
                    icon={<Crosshair size={17} />}
                    value={Math.min(30, Math.max(-30, s.angleRaw))}
                    min={-30}
                    max={30}
                    unit="°"
                    onChange={(value) => update({ field: "angleDegrees", value })}
                    ends={["-30°", "30°"]}
                    accent={accent}
                    disabled={disabled || recording || saving !== null || !editable.has("angleDegrees")}
                  />
                </div>
                <div className="toggle-grid v6s-toggle-grid">
                  <ToggleTile
                    title="移动同步"
                    description="使指针和鼠标移动更加同步，轨迹更准确"
                    checked={s.motionSync}
                    onChange={(checked) => void update({ field: "motionSync", value: checked })}
                    icon={<MotionSyncIcon size={15} />}
                    disabled={disabled || recording || saving !== null || !editable.has("motionSync")}
                  />
                  <ToggleTile
                    title="20K FPS 采样"
                    description="开启 20K FPS 采样率以降低延迟，会增加功耗，可和高回报率同时开启"
                    checked={s.samplingMode}
                    onChange={(checked) => void update({ field: "samplingMode", value: checked })}
                    icon={<Zap size={15} />}
                    disabled={disabled || recording || saving !== null || !editable.has("samplingMode")}
                  />
                  <ToggleTile
                    title="赛场模式"
                    description="开启赛场模式以提高追踪性能，会增加功耗，可以和高回报率同时开启"
                    checked={s.performanceMode !== 0}
                    onChange={(checked) => void update({ field: "performanceMode", value: checked ? 1 : 0 })}
                    icon={<Gauge size={15} />}
                    disabled={disabled || recording || saving !== null || !editable.has("performanceMode")}
                  />
                  <ToggleTile
                    title="直线修正"
                    description="修正鼠标移动时指针的偏移抖动"
                    checked={s.angleSnap}
                    onChange={(checked) => void update({ field: "angleSnap", value: checked })}
                    icon={<Target size={15} />}
                    disabled={disabled || recording || saving !== null || !editable.has("angleSnap")}
                  />
                </div>
              </section>

              <section className="edit-card panel macro-editor-card">
                <div className="edit-card-head">
                  <span className="edit-card-icon"><Keyboard size={19} /></span>
                  <div><h3>板载宏</h3></div>
                  <span className="soft-chip button-count-chip">{s.macros.filter((macro) => macro.events.length > 0).length} / 4 个已保存</span>
                </div>
                <div className="macro-slot-tabs" role="tablist" aria-label="宏槽位">
                  {s.macros.map((macro, index) => (
                    <button
                      key={index}
                      type="button"
                      role="tab"
                      aria-selected={index === targetMacroSlot}
                      className={`macro-slot-tab ${index === targetMacroSlot ? "is-selected" : ""}`}
                      disabled={disabled || recording || saving !== null}
                      onClick={() => chooseMacroSlot(index)}
                    >
                      <b>宏 {index + 1}</b>
                      <small>{macro.events.length > 0 ? `${macro.name.trim() || "未命名"} · ${macro.events.length} 个事件` : "空槽"}</small>
                    </button>
                  ))}
                </div>
                <div className="macro-editor-body">
                  <div className={`macro-recorder-bar ${recording ? "is-recording" : ""}`} data-macro-recorder-control>
                    <div className="macro-recorder-status">
                      <span className="macro-record-dot" />
                      <div>
                        <b>{recording ? `正在录制 · ${recordingHint}` : "宏录制"}</b>
                      </div>
                    </div>
                    <div className="macro-recorder-controls">
                      <Button
                        variant={recording ? "danger" : "primary"}
                        size="sm"
                        icon={recording ? <Square size={13} fill="currentColor" /> : <Circle size={13} fill="currentColor" />}
                        disabled={disabled}
                        onClick={startOrStopRecording}
                      >
                        {recording ? "停止录制" : "开始录制"}
                      </Button>
                    </div>
                  </div>
                  <div className="macro-editor-top">
                    <label className="macro-name-field">
                      <span>宏名称</span>
                      <input
                        aria-label="宏名称"
                        placeholder={`宏 ${targetMacroSlot + 1} 名称`}
                        maxLength={56}
                        value={macroName}
                        disabled={disabled || recording}
                        onChange={(event) => setMacroName(event.target.value)}
                      />
                    </label>
                    <div className="macro-size-chip"><b>{macroEvents.length}</b><span>/ 64 个事件</span></div>
                  </div>
                  {macroEvents.length === 0 ? (
                    <div className="macro-empty">宏 {targetMacroSlot + 1} 是空槽，点击下方“添加事件”或“插入鼠标”开始编辑。</div>
                  ) : (
                  <div className="macro-step-list">
                    {macroEvents.map((event, index) => (
                      <div className="macro-step-row v6s-macro-event" key={index}>
                        <span className="macro-step-icon key">
                          {event.kind === "mouse" ? <MousePointer2 size={14} /> : <Keyboard size={14} />}
                        </span>
                        <b className="v6s-event-order">#{index + 1}</b>
                        <select aria-label={`事件 ${index + 1} 类型`} value={event.kind} disabled={disabled || recording} onChange={(event) => changeEventKind(index, event.target.value as EventKind)}>
                          <option value="key">键盘</option><option value="modifier">修饰键</option><option value="mouse">鼠标</option>
                        </select>
                        {event.kind === "modifier"
                          ? <select aria-label={`事件 ${index + 1} 键码`} value={event.code} disabled={disabled || recording} onChange={(change) => editEvent(index, { code: change.target.value })}>{MODIFIER_KEYS.map((item) => <option key={item.value} value={item.value}>{item.label}</option>)}</select>
                          : event.kind === "mouse"
                            ? <select aria-label={`事件 ${index + 1} 键码`} value={event.code} disabled={disabled || recording} onChange={(change) => editEvent(index, { code: change.target.value })}>{MOUSE_EVENT_CODES.map((label, code) => <option key={code} value={code}>{label}</option>)}</select>
                            : <input aria-label={`事件 ${index + 1} 键码`} type="number" min={0} max={255} value={event.code} disabled={disabled || recording} onChange={(change) => editEvent(index, { code: change.target.value })} />}
                        <select aria-label={`事件 ${index + 1} 状态`} value={event.pressed ? "1" : "0"} disabled={disabled || recording} onChange={(change) => editEvent(index, { pressed: change.target.value === "1" })}>
                          <option value="1">按下</option><option value="0">释放</option>
                        </select>
                        <input aria-label={`事件 ${index + 1} 延时`} type="number" min={0} max={65535} value={event.delay} disabled={disabled || recording} onChange={(change) => editEvent(index, { delay: change.target.value })} />
                        <span className="macro-step-unit">ms</span>
                        <div className="v6s-macro-row-actions">
                          <button type="button" className="macro-remove-step" aria-label={`上移事件 ${index + 1}`} title="上移" disabled={disabled || recording || index === 0} onClick={() => moveEvent(index, -1)}><ChevronUp size={14} /></button>
                          <button type="button" className="macro-remove-step" aria-label={`下移事件 ${index + 1}`} title="下移" disabled={disabled || recording || index === macroEvents.length - 1} onClick={() => moveEvent(index, 1)}><ChevronDown size={14} /></button>
                          <button type="button" className="macro-remove-step" aria-label={`移除事件 ${index + 1}`} title="移除" disabled={disabled || recording || macroEvents.length <= 1} onClick={() => showMacroEvents(macroEventsRef.current.filter((_, at) => at !== index))}><Trash2 size={14} /></button>
                        </div>
                      </div>
                    ))}
                  </div>
                  )}
                  <div className="macro-add-row">
                    <label>
                      <span>插入鼠标事件</span>
                      <select aria-label="插入鼠标事件" value={insertMouseCode} disabled={disabled || recording} onChange={(event) => setInsertMouseCode(event.target.value)}>
                        {MOUSE_EVENT_CODES.map((label, code) => <option key={code} value={code}>{label}</option>)}
                      </select>
                    </label>
                    <Button variant="secondary" size="sm" disabled={disabled || recording || macroEvents.length + 2 > 64} onClick={insertMouseEvent}>插入鼠标</Button>
                    <Button variant="secondary" size="sm" icon={<Plus size={14} />} disabled={disabled || recording || macroEvents.length >= 64} onClick={addKeyEvent}>添加事件</Button>
                  </div>
                  <div className="macro-actions">
                    {targetMacro.events.length > 0 && (
                      <Button variant="ghost" size="sm" icon={<Trash2 size={14} />} disabled={disabled || saving !== null} onClick={() => setDeleteSlot(targetMacroSlot)}>
                        {saving === `delete-macro-${targetMacroSlot}` ? "删除中…" : "删除宏"}
                      </Button>
                    )}
                    <Button variant="primary" size="sm" icon={<Save size={14} />} disabled={disabled || saving !== null || macroEvents.length === 0} loading={saving === "macro"} onClick={() => void saveMacro(targetMacroSlot)}>
                      {targetMacro.events.length > 0 ? "覆盖宏" : "保存新宏"}
                    </Button>
                  </div>
                  {targetMacro.events.length > 0 && (
                    <div className="macro-add-row v6s-macro-bind">
                      <label>
                        <span>绑定按键</span>
                        <select aria-label="宏绑定按键" value={bindKey} disabled={disabled || recording} onChange={(event) => setBindKey(event.target.value)}>
                          {[1, 2, 3, 4, 5].map((key) => <option key={key} value={key}>{PHYSICAL_KEYS[key]}</option>)}
                        </select>
                      </label>
                      <label>
                        <span>执行方式</span>
                        <select aria-label="宏绑定方式" value={bindMode} disabled={disabled || recording} onChange={(event) => setBindMode(event.target.value)}>
                          {V6S_MACRO_MODES.map((mode) => <option key={mode.value} value={mode.value}>{mode.label}</option>)}
                        </select>
                      </label>
                      <label>
                        <span>执行次数</span>
                        <input aria-label="宏执行次数" type="number" min={1} max={255} value={bindCount} disabled={disabled || recording} onChange={(event) => setBindCount(event.target.value)} />
                      </label>
                      <Button variant="primary" size="sm" disabled={bindCountDisabled} loading={saving === "bind-macro"} onClick={() => void bindMacro()}>绑定</Button>
                    </div>
                  )}
                </div>
              </section>
            </div>
          </div>
        </>
      )}
      <ProfileMetaDialog
        open={metaDialogSlot !== null}
        metas={clone(profileMetas)}
        initialSlot={metaDialogSlot ?? activeIndex + 1}
        onClose={() => setMetaDialogSlot(null)}
        onSave={(next) => {
          if (!persistProfileMetas(next)) throw new Error("配置外观未能保存到本地");
          return next;
        }}
        onSaved={(next) => setProfileMetas(next)}
        footnote="配色与图标仅保存在本机，并同步用于配置标签、配置卡与设备主卡。"
      />
      <ConfirmDialog
        open={deleteSlot !== null}
        title={`删除宏 ${(deleteSlot ?? 0) + 1}`}
        message={`确定删除「${s.macros[deleteSlot ?? 0]?.name.trim() || `宏 ${(deleteSlot ?? 0) + 1}`}」吗？引用该宏的按键将恢复默认。`}
        confirmLabel="删除宏"
        danger
        busy={deleteSlot !== null && saving === `delete-macro-${deleteSlot}`}
        onClose={() => { if (saving === null) setDeleteSlot(null); }}
        onConfirm={() => { if (deleteSlot !== null) void deleteMacro(deleteSlot); }}
      />
    </div>
  );
}
