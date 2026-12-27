import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ArrowRight, BatteryCharging, Cable, ExternalLink, Radio, RefreshCw, SlidersHorizontal } from "lucide-react";
import { createV6sHydrationController, v6sOverviewMatchesDevice } from "../lib/v6sPersistence";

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

const RATES = ["125 Hz", "250 Hz", "500 Hz", "1 kHz", "2 kHz", "4 kHz", "8 kHz"];
const MOUSE_ACTIONS = ["左键", "右键", "中键", "后退", "前进", "DPI"];
const PHYSICAL_KEYS = ["左键", "右键", "中键", "后退", "前进", "DPI"];
const MOUSE_EVENT_CODES = ["左键", "右键", "中键", "后退", "前进"];
const MODIFIER_KEYS = [
  { value: 1, label: "左 Ctrl" }, { value: 2, label: "左 Shift" }, { value: 4, label: "左 Alt" }, { value: 8, label: "左 Win" },
  { value: 16, label: "右 Ctrl" }, { value: 32, label: "右 Shift" }, { value: 64, label: "右 Alt" }, { value: 128, label: "右 Win" },
];
const MACRO_MODES = [
  { value: 4, label: "执行指定次数" },
  { value: 2, label: "宏执行 N 次" },
  { value: 1, label: "宏执行直至按键释放" },
  { value: 3, label: "宏执行直至按键再次被按下" },
];
const LOD = Array.from({ length: 11 }, (_, value) => ({ value, label: `${(0.7 + value / 10).toFixed(1)} mm` }));
const PERFORMANCE_MODES = [{ value: 0, label: "关闭赛场模式" }, { value: 1, label: "赛场模式" }];
const range = (a: number, b: number) => Array.from({ length: b - a + 1 }, (_, i) => a + i);
const PROFILE_NAMES_KEY = "wlhub.scyrox-v6s.profileNames.v1";

function loadProfileNames(): string[] {
  try {
    const saved = JSON.parse(localStorage.getItem(PROFILE_NAMES_KEY) ?? "[]");
    if (Array.isArray(saved)) return [0, 1, 2, 3].map((index) => typeof saved[index] === "string" ? saved[index].slice(0, 24) : "");
  } catch { /* reset malformed local metadata */ }
  return ["", "", "", ""];
}

function eventToDraft(event: MacroEvent): DraftEvent {
  const kind: EventKind = event.state >= 0xb0 ? "mouse" : event.state >= 0xa0 ? "modifier" : "key";
  return { kind, code: String(event.code), pressed: (event.state & 1) === 1, delay: String(event.delay) };
}

function defaultDraft(): DraftEvent[] {
  return [{ kind: "key", code: "30", pressed: true, delay: "80" }, { kind: "key", code: "30", pressed: false, delay: "0" }];
}

function macroModeShort(mode: number | undefined, count: number | undefined): string {
  const times = count ?? 1;
  if (mode === 4) return `执行 ${times} 次`;
  if (mode === 2) return `宏执行 ${times} 次`;
  if (mode === 1) return "直至按键释放";
  if (mode === 3) return "直至再次按下";
  return `模式 ${mode ?? "—"} ×${times}`;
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

export function V6sProviderPage({
  active = true,
  mode,
  deviceId = null,
  liveActiveProfile = null,
  onNavigate,
  onLive,
}: {
  active?: boolean;
  mode: "device" | "config";
  deviceId?: string | null;
  liveActiveProfile?: number | null;
  onNavigate: (page: "auto" | "profiles") => void;
  onLive: (next: unknown) => void;
}) {
  const [overview, setOverview] = useState<Overview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [saving, setSaving] = useState<string | null>(null);
  const [locked, setLocked] = useState(false);
  const [profileNames, setProfileNames] = useState(loadProfileNames);
  const [macroName, setMacroName] = useState("");
  const [macroEvents, setMacroEvents] = useState<DraftEvent[]>(defaultDraft);
  const [macroSlot, setMacroSlot] = useState<number | null>(null);
  const [recording, setRecording] = useState(false);
  const [insertMouseCode, setInsertMouseCode] = useState("0");
  const [bindKey, setBindKey] = useState("1");
  const [bindMode, setBindMode] = useState("4");
  const [bindCount, setBindCount] = useState("1");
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
  const renameProfile = (slot: number, value: string) => {
    const next = profileNames.map((name, index) => index === slot ? value.slice(0, 24) : name);
    setProfileNames(next);
    try { localStorage.setItem(PROFILE_NAMES_KEY, JSON.stringify(next)); } catch { setError("配置名称未能保存到本地"); }
  };
  const profileName = (slot: number) => profileNames[slot]?.trim() || `配置 ${slot + 1}`;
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
        setNotice(successMessage);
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
    [],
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
      setNotice(null);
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
        if (down) { stopRecording(); setNotice("录制已停止，保存后写入设备"); }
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
    const blur = () => { stopRecording(); setNotice("录制已停止，保存后写入设备"); };
    window.addEventListener("keydown", keyDown, true);
    window.addEventListener("keyup", keyUp, true);
    window.addEventListener("blur", blur);
    return () => {
      window.removeEventListener("keydown", keyDown, true);
      window.removeEventListener("keyup", keyUp, true);
      window.removeEventListener("blur", blur);
    };
  }, [recording, active, stopRecording]);

  if (!overview) return <section className="v6s-provider-page"><div className="panel v6s-provider-loading">{error ?? "正在读取赛洛斯 V6S 真机状态…"}<button onClick={() => void refresh()}>重新读取</button></div></section>;
  const s = overview.snapshot;
  const wired = overview.role === "wiredMouse";
  const firstEmpty = s.macros.findIndex((macro) => macro.events.length === 0);
  const targetMacroSlot = macroSlot ?? (firstEmpty >= 0 ? firstEmpty : 0);
  const targetMacro = s.macros[targetMacroSlot];
  const pid = Number.parseInt(overview.productId.split(":")[1], 16);
  const color = ({ 1: "red", 2: "yellow", 3: "black", 4: "white", 5: "orange", 6: "purple", 7: "gray", 8: "pink", 9: "blue", 10: "red" } as Record<number, string>)[overview.mouseCard.bodyColorIndex ?? 8] ?? "black";
  const mouseImage = `/assets/scyrox/v6/mouse_${["black", "white", "pink", "blue"].includes(color) ? color : "black"}1.png`;
  const editable = new Set(overview.editableFields);
  const disabled = busy || saving !== null || locked;
  const update = async (setting: Record<string, unknown>) => {
    const reqDeviceId = deviceIdRef.current;
    stopRecording();
    setSaving(String(setting.field)); setError(null); setNotice(null);
    try {
      const outcome = await invoke<Outcome>("cmd_write_scyrox_v6s", { pid, setting });
      await applyOutcome(outcome, outcome.changed ? "已写入，并由设备独立回读确认" : "当前值与设备一致，无需写入", reqDeviceId);
    } catch (cause) {
      if (mountedRef.current && deviceIdRef.current === reqDeviceId) setError(String(cause));
    } finally {
      if (mountedRef.current) setSaving(null);
    }
  };
  const switchSlot = async (slot: number) => {
    const reqDeviceId = deviceIdRef.current;
    stopRecording();
    setBusy(true); setError(null); setNotice(null);
    try {
      const targetDeviceId = wired ? "scyrox-v6s-wired" : "scyrox-v6s-receiver";
      const next = await invoke("cmd_switch_profile", { profile: slot, deviceId: targetDeviceId });
      if (!mountedRef.current || deviceIdRef.current !== reqDeviceId) return;
      onLive(next);
      const synced = await hydrationRef.current!.syncAfterProfileSwitch(targetDeviceId, slot);
      if (!mountedRef.current || deviceIdRef.current !== reqDeviceId) return;
      if (synced && v6sOverviewMatchesDevice(synced, reqDeviceId)) setOverview(synced);
      setNotice(`已切换到配置 ${slot}，由设备独立回读确认`);
    } catch (cause) {
      if (mountedRef.current && deviceIdRef.current === reqDeviceId) setError(String(cause));
    } finally {
      if (mountedRef.current) setBusy(false);
    }
  };
  const openOfficialConfig = async () => {
    setError(null);
    try { await invoke("cmd_open_scyrox_official_config"); }
    catch (cause) { setError(String(cause)); }
  };
  const remapAction = async (key: number, value: string) => {
    const reqDeviceId = deviceIdRef.current;
    const [type, a, b, c] = value.split(":").map(Number);
    if (type === 3) {
      if (!Number.isInteger(a) || a < 0 || a > 3 || !s.macros[a]?.events.length || !Number.isInteger(b) || b < 1 || b > 4 || !Number.isInteger(c) || c < 1 || c > 255) { setError("请选择已保存的宏"); return; }
      stopRecording();
      setSaving(`map-${key}`); setError(null); setNotice(null);
      try {
        const outcome = await invoke<Outcome>("cmd_write_scyrox_v6s_macro_binding", { pid, key, slot: a, mode: b, count: c });
        await applyOutcome(outcome, `${PHYSICAL_KEYS[key] ?? `按键 ${key}`}已绑定宏并回读确认`, reqDeviceId);
      } catch (cause) {
        if (mountedRef.current && deviceIdRef.current === reqDeviceId) setError(String(cause));
      } finally {
        if (mountedRef.current) setSaving(null);
      }
      return;
    }
    if (type !== 0) return;
    const action = { kind: "mouse", action: a };
    stopRecording();
    setSaving(`map-${key}`); setError(null); setNotice(null);
    try {
      const outcome = await invoke<Outcome>("cmd_write_scyrox_v6s_button_action", { pid, key, action });
      await applyOutcome(outcome, "改键已写入并回读确认", reqDeviceId);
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
    setSaving("macro"); setError(null); setNotice(null);
    try {
      const replacing = s.macros[slot].events.length > 0;
      const name = macroName.trim();
      const command = replacing ? "cmd_replace_scyrox_v6s_macro" : "cmd_create_scyrox_v6s_macro";
      const outcome = await invoke<Outcome>(command, { pid, slot, name, events });
      await applyOutcome(outcome, !outcome.changed ? "宏内容与设备一致" : replacing ? "宏已覆盖，原按键绑定保留并回读确认" : "新宏已写入并回读确认", reqDeviceId);
      if (outcome.success && mountedRef.current && deviceIdRef.current === reqDeviceId) {
        if (replacing) { setMacroSlot(slot); setMacroName(name); } else { setMacroName(""); setMacroSlot(null); showMacroEvents(defaultDraft()); }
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
    setSaving(`delete-macro-${slot}`); setError(null); setNotice(null);
    try {
      const outcome = await invoke<Outcome>("cmd_delete_scyrox_v6s_macro", { pid, slot });
      await applyOutcome(outcome, "宏已删除，引用按键已恢复并回读确认", reqDeviceId);
      if (outcome.success && targetMacroSlot === slot && mountedRef.current && deviceIdRef.current === reqDeviceId) {
        setMacroSlot(null); setMacroName(""); showMacroEvents(defaultDraft());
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
  const startOrStopRecording = () => {
    if (recordingRef.current) { stopRecording(); setNotice("录制已停止，保存后写入设备"); return; }
    if (disabled) return;
    if (macroEventsRef.current.length >= 64) { setError("已达到 64 个事件上限"); return; }
    previousEventAt.current = 0;
    recordingRef.current = true;
    setRecording(true);
    setError(null);
    setNotice("录制中：按 F8 停止");
  };
  const bindMacro = async () => {
    stopRecording();
    const count = Number(bindCount);
    if (!Number.isInteger(count) || count < 1 || count > 255) { setError("执行次数必须是 1–255 的整数"); return; }
    if (targetMacro.events.length === 0) { setError("请先保存当前宏"); return; }
    const reqDeviceId = deviceIdRef.current;
    setSaving("bind-macro"); setError(null); setNotice(null);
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
  const saveDpi = async (index: number, input: HTMLInputElement) => {
    const value = Number(input.value);
    if (!Number.isInteger(value) || value < 100 || value > 50000) { input.value = String(s.dpi[index]); setError("DPI 必须是 100–50000 的整数"); return; }
    if (value === s.dpi[index]) return;
    const reqDeviceId = deviceIdRef.current;
    stopRecording();
    setSaving(`dpi-${index}`); setError(null); setNotice(null);
    try {
      const outcome = await invoke<Outcome>("cmd_write_scyrox_v6s_dpi", { pid, index, value });
      if (!outcome.overview) input.value = String(s.dpi[index]);
      await applyOutcome(outcome, `DPI 第 ${index + 1} 档已写入并回读确认`, reqDeviceId);
    } catch (cause) {
      input.value = String(s.dpi[index]);
      if (mountedRef.current && deviceIdRef.current === reqDeviceId) setError(String(cause));
    } finally {
      if (mountedRef.current) setSaving(null);
    }
  };
  const selectDpiLevel = async (level: number) => {
    const reqDeviceId = deviceIdRef.current;
    stopRecording();
    setSaving(`dpi-level-${level}`); setError(null); setNotice(null);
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
    setSaving("dpi-count"); setError(null); setNotice(null);
    try {
      const outcome = await invoke<Outcome>("cmd_set_scyrox_v6s_dpi_count", { pid, count });
      await applyOutcome(outcome, `已启用 ${count} 个 DPI 档位并回读确认`, reqDeviceId);
    } catch (cause) {
      if (mountedRef.current && deviceIdRef.current === reqDeviceId) setError(String(cause));
    } finally {
      if (mountedRef.current) setSaving(null);
    }
  };
  const select = (label: string, field: string, value: number, options: { value: number; label: string }[]) => (
    <label className="v6s-field"><span>{label}</span><select value={value} disabled={disabled || recording || !editable.has(field)} onChange={(e) => void update({ field, value: Number(e.target.value) })}>{options.map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}</select>{saving === field && <small>正在写入并回读…</small>}</label>
  );
  const toggle = (label: string, field: string, value: boolean) => (
    <button type="button" className={`v6s-toggle ${value ? "is-on" : ""}`} disabled={disabled || recording || !editable.has(field)} onClick={() => void update({ field, value: !value })}><i /><span>{label}</span></button>
  );
  const bindCountDisabled = disabled || recording || saving !== null || targetMacro.events.length === 0;
  const recordingHint = recording ? `${macroEvents.length} / 64` : "";

  return <section className="v6s-provider-page">
    <div className="v6s-page-head">
      <div><h1>赛洛斯 V6S</h1><p>{wired ? "USB 有线直连" : "2.4GHz 无线接收器"} · 固件 {overview.firmwareVersion ? `${overview.firmwareVersion.major}.${overview.firmwareVersion.minor}` : "未提供"}</p></div>
      <button className="v6s-refresh" onClick={() => void refresh()} disabled={busy}><RefreshCw size={15} />重新读取</button>
    </div>
    {(error || notice) && <div className={`v6s-message ${error ? "is-error" : ""}`} role={error ? "alert" : "status"}>{error ?? notice}</div>}
    {mode === "device" ? <>
      <div className="panel v6s-device-hero">
        <div className="v6s-device-mark"><img className="v6s-mouse-image" src={mouseImage} alt="赛洛斯 V6S" draggable={false} /><div className="v6s-device-badge">{wired ? <Cable size={15} /> : <Radio size={15} />}<span>{wired ? "有线直连" : "无线在线"}</span></div></div>
        <div className="v6s-device-info"><h2>赛洛斯 V6S</h2><div className="v6s-stat-grid">
          <div><small>当前 DPI</small><b>{s.dpi[Math.min(s.activeDpiLevel, s.dpi.length - 1)]}</b></div>
          <div><small>回报率</small><b>{RATES[s.pollingRateIndex] ?? "—"}</b></div>
          <div><small>当前配置</small><b>{s.activeProfileIndex + 1} <em>/ 4</em></b></div>
          <div><small>电量</small><b>{overview.mouseCard.batteryPercent ?? "—"}%{overview.mouseCard.charging && <BatteryCharging size={14} />}</b></div>
        </div><button className="v6s-primary" onClick={() => onNavigate("profiles")}><SlidersHorizontal size={16} />打开配置<ArrowRight size={15} /></button></div>
      </div>
      <div className="panel v6s-slots"><div className="v6s-block-title"><h2>通用配置槽</h2></div><div className="v6s-slot-grid">
        {[0, 1, 2, 3].map((index) => <div key={index} className={`v6s-slot ${index === s.activeProfileIndex ? "is-active" : ""}`}><small>板载配置 {index + 1}</small><input aria-label={`配置 ${index + 1} 名称`} value={profileNames[index]} maxLength={24} placeholder={`配置 ${index + 1}`} onChange={(event) => renameProfile(index, event.target.value)} /><button disabled={disabled || recording || index === s.activeProfileIndex} onClick={() => void switchSlot(index + 1)}><b>{index === s.activeProfileIndex ? `${s.dpi[Math.min(s.activeDpiLevel, s.dpi.length - 1)]} DPI` : "切换"}</b>{index === s.activeProfileIndex && <span>当前使用</span>}</button></div>)}
      </div></div>
      <div className="v6s-shared-links"><button className="panel" onClick={() => onNavigate("auto")}><b>自动切换配置</b></button><button className="panel" onClick={() => onNavigate("profiles")}><b>设备配置</b></button></div>
    </> : <>
      <div className="panel v6s-config-head">
        <div className="v6s-config-name"><small>配置 {s.activeProfileIndex + 1} / 4 · 当前名称</small><input aria-label="当前配置名称" value={profileNames[s.activeProfileIndex]} maxLength={24} placeholder={`配置 ${s.activeProfileIndex + 1}`} onChange={(event) => renameProfile(s.activeProfileIndex, event.target.value)} /></div>
        <div className="v6s-slot-pills">{[1, 2, 3, 4].map((slot) => <button key={slot} className={slot === s.activeProfileIndex + 1 ? "is-active" : ""} disabled={disabled || recording} onClick={() => void switchSlot(slot)}>{profileName(slot - 1)}</button>)}</div>
      </div>
      <div className="panel v6s-settings"><div className="v6s-setting-grid">
        {select("回报率", "pollingRateIndex", s.pollingRateIndex, RATES.map((label, value) => ({ value, label })))}
        {select("LOD 高度", "lodIndex", s.lodIndex, LOD)}
        {select("性能模式", "performanceMode", s.performanceMode === 0 ? 0 : 1, PERFORMANCE_MODES)}
        {select("按键消抖", "debounceRaw", s.debounceRaw, range(0, 30).map((value) => ({ value, label: `${value}` })))}
        {select("休眠时间", "sleepMs", s.sleepMs, [15000, 30000, 60000, 120000, 300000, 600000].map((value) => ({ value, label: `${value / 1000} 秒` })))}
        {select("传感器角度", "angleDegrees", s.angleRaw, range(-30, 30).map((value) => ({ value, label: `${value}°` })))}
      </div><div className="v6s-toggles">{toggle("Motion Sync", "motionSync", s.motionSync)}{toggle("20K FPS 采样", "samplingMode", s.samplingMode)}{toggle("直线修正", "angleSnap", s.angleSnap)}<button type="button" className="v6s-official-link" onClick={() => void openOfficialConfig()}><ExternalLink size={13} /><span>去官网配置</span></button></div></div>
      {wired && <div className="panel v6s-slots"><div className="v6s-block-title"><h2>DPI 档位</h2><div className="v6s-dpi-count" aria-label="DPI 启用档数"><button aria-label="减少 DPI 档数" disabled={disabled || recording || s.dpiStageCount <= 1} onClick={() => void setDpiCount(s.dpiStageCount - 1)}>−</button><b>{s.dpiStageCount}</b><button aria-label="增加 DPI 档数" disabled={disabled || recording || s.dpiStageCount >= 5} onClick={() => void setDpiCount(s.dpiStageCount + 1)}>＋</button></div></div><div className="v6s-dpi-grid">
        {s.dpi.map((value, index) => { const enabled = index < s.dpiStageCount; return <div key={`${s.activeProfileIndex}-${index}-${value}`} className={`v6s-dpi-stage ${index === s.activeDpiLevel ? "active" : ""} ${enabled ? "" : "inactive"}`}><label><small>等级 {index + 1}{index === s.activeDpiLevel ? " · 当前" : !enabled ? " · 未启用" : ""}</small><input aria-label={`DPI 第 ${index + 1} 档`} type="number" min={100} max={50000} step={100} defaultValue={value} disabled={disabled || recording || saving !== null} onBlur={(event) => void saveDpi(index, event.currentTarget)} /></label>{enabled && index !== s.activeDpiLevel && <button disabled={disabled || recording || saving !== null} onClick={() => void selectDpiLevel(index)}>{saving === `dpi-level-${index}` ? "切换中…" : "切换到此档"}</button>}</div>; })}
      </div></div>}
      <div className="panel v6s-slots">
        <div className="v6s-block-title"><h2>配置 {s.activeProfileIndex + 1} 的宏</h2>{recording && <span className="v6s-record-state" role="status">录制中 · {recordingHint}</span>}</div>
        <div className="v6s-macro-grid">
          {s.macros.map((macro, index) => {
            const refs = s.buttonMappings.filter((mapping) => mapping.kind === "macro" && mapping.slot === index).map((mapping) => `${PHYSICAL_KEYS[mapping.key] ?? `按键 ${mapping.key}`}（${macroModeShort(mapping.mode, mapping.count)}）`);
            const defaultName = macro.name.trim() === "" || macro.name.replace(/\s/g, "") === `宏${index + 1}`;
            return <div key={index} className={`v6s-macro ${macro.events.length ? "has-events" : ""}`}>
              {!defaultName && <small>宏位 {index + 1}</small>}
              <b>{macro.name || `宏 ${index + 1}`}</b>
              <span>{macro.events.length ? `${macro.events.length} 个事件` : "空"}</span>
              {refs.length > 0 && <em className="v6s-macro-ref">绑定：{refs.join(" / ")}</em>}
              {macro.events.length > 0 && <button className="v6s-macro-delete" disabled={disabled || saving !== null} onClick={() => void deleteMacro(index)}>{saving === `delete-macro-${index}` ? "删除中…" : "删除宏"}</button>}
            </div>;
          })}
        </div>
        <div className="v6s-macro-editor">
          <div className="v6s-macro-meta">
            <select aria-label="宏槽位" value={targetMacroSlot} disabled={disabled || recording} onChange={(e) => chooseMacroSlot(Number(e.target.value))}>
              {s.macros.map((macro, index) => <option key={index} value={index}>宏 {index + 1}{macro.events.length > 0 ? " · 覆盖" : ""}</option>)}
            </select>
            <input aria-label="宏名称" placeholder="宏名称" maxLength={56} value={macroName} disabled={disabled || recording} onChange={(e) => setMacroName(e.target.value)} />
            <button type="button" className={`v6s-record-button ${recording ? "is-recording" : ""}`} disabled={disabled} onClick={startOrStopRecording}>{recording ? "停止录制" : "开始录制"}</button>
          </div>
          <div className="v6s-event-table">
            <div className="v6s-event-head"><span>序号</span><span>事件</span><span>按键 / 动作</span><span>状态</span><span>延时 ms</span><span /></div>
            {macroEvents.map((event, index) => <div className="v6s-event-row" key={index}>
            <b>{index + 1}</b>
            <select aria-label={`事件 ${index + 1} 类型`} value={event.kind} disabled={disabled || recording} onChange={(e) => changeEventKind(index, e.target.value as EventKind)}><option value="key">键盘</option><option value="modifier">修饰键</option><option value="mouse">鼠标</option></select>
            {event.kind === "modifier"
              ? <select aria-label={`事件 ${index + 1} 键码`} value={event.code} disabled={disabled || recording} onChange={(e) => editEvent(index, { code: e.target.value })}>{MODIFIER_KEYS.map((item) => <option key={item.value} value={item.value}>{item.label}</option>)}</select>
              : event.kind === "mouse"
                ? <select aria-label={`事件 ${index + 1} 键码`} value={event.code} disabled={disabled || recording} onChange={(e) => editEvent(index, { code: e.target.value })}>{MOUSE_EVENT_CODES.map((label, code) => <option key={code} value={code}>{label}</option>)}</select>
                : <input aria-label={`事件 ${index + 1} 键码`} type="number" min={0} max={255} value={event.code} disabled={disabled || recording} onChange={(e) => editEvent(index, { code: e.target.value })} />}
            <select aria-label={`事件 ${index + 1} 状态`} value={event.pressed ? "1" : "0"} disabled={disabled || recording} onChange={(e) => editEvent(index, { pressed: e.target.value === "1" })}><option value="1">按下</option><option value="0">释放</option></select>
            <input aria-label={`事件 ${index + 1} 延时`} type="number" min={0} max={65535} value={event.delay} disabled={disabled || recording} onChange={(e) => editEvent(index, { delay: e.target.value })} />
            <div className="v6s-event-actions">
              <button type="button" aria-label={`上移事件 ${index + 1}`} title="上移" disabled={disabled || recording || index === 0} onClick={() => moveEvent(index, -1)}>↑</button>
              <button type="button" aria-label={`下移事件 ${index + 1}`} title="下移" disabled={disabled || recording || index === macroEvents.length - 1} onClick={() => moveEvent(index, 1)}>↓</button>
              <button type="button" aria-label={`移除事件 ${index + 1}`} title="移除" disabled={disabled || recording || macroEvents.length <= 1} onClick={() => showMacroEvents(macroEventsRef.current.filter((_, at) => at !== index))}>×</button>
            </div>
            </div>)}
          </div>
          <div className="v6s-macro-actions">
            <div className="v6s-insert-mouse"><select aria-label="插入鼠标事件" value={insertMouseCode} disabled={disabled || recording} onChange={(e) => setInsertMouseCode(e.target.value)}>{MOUSE_EVENT_CODES.map((label, code) => <option key={code} value={code}>{label}</option>)}</select><button type="button" disabled={disabled || recording || macroEvents.length + 2 > 64} onClick={insertMouseEvent}>插入鼠标</button></div>
            <button type="button" disabled={disabled || recording || macroEvents.length >= 64} onClick={() => { const items = macroEventsRef.current; showMacroEvents([...items, { kind: "key", code: "30", pressed: !items[items.length - 1]?.pressed, delay: "0" }]); }}>＋ 添加事件</button>
            <button type="button" className="v6s-primary" disabled={disabled || saving !== null} onClick={() => void saveMacro(targetMacroSlot)}>{saving === "macro" ? "写入中…" : targetMacro.events.length > 0 ? "覆盖宏" : "保存新宏"}</button>
          </div>
          {targetMacro.events.length > 0 && <div className="v6s-macro-bind">
            <span>绑定当前宏</span>
            <select aria-label="宏绑定按键" value={bindKey} disabled={disabled || recording} onChange={(e) => setBindKey(e.target.value)}>{[1, 2, 3, 4, 5].map((key) => <option key={key} value={key}>{PHYSICAL_KEYS[key]}</option>)}</select>
            <select aria-label="宏绑定方式" value={bindMode} disabled={disabled || recording} onChange={(e) => setBindMode(e.target.value)}>{MACRO_MODES.map((mode) => <option key={mode.value} value={mode.value}>{mode.label}</option>)}</select>
            <input aria-label="宏执行次数" type="number" min={1} max={255} value={bindCount} disabled={disabled || recording} onChange={(e) => setBindCount(e.target.value)} />
            <button type="button" disabled={bindCountDisabled || saving !== null} onClick={() => void bindMacro()}>{saving === "bind-macro" ? "绑定中…" : "绑定"}</button>
          </div>}
        </div>
      </div>
      <div className="panel v6s-slots">
        <div className="v6s-block-title"><h2>改键</h2></div>
        <div className="v6s-mapping-grid">
          {PHYSICAL_KEYS.map((label, key) => {
            const mapping = s.buttonMappings.find((item) => item.key === key);
            const mouse = mapping?.kind === "mouse";
            const macro = mapping?.kind === "macro";
            const editableMapping = mouse || macro;
            const value = !mapping ? "" : mouse ? `0:${mapping.action}` : macro ? `3:${mapping.slot}:${mapping.mode}:${mapping.count}` : mapping.kind === "keyboard" ? `1:${mapping.modifiers}:${mapping.hidKey}` : `2:${mapping.usage}`;
            const targetName = !mapping ? "默认" : mouse ? MOUSE_ACTIONS[mapping.action ?? -1] ?? `动作 ${mapping.action}` : macro ? `宏 ${mapping.slot! + 1} · ${macroModeShort(mapping.mode, mapping.count)}` : mapping.kind === "keyboard" ? `键盘 ${mapping.modifiers}/${mapping.hidKey}` : `动作 ${mapping.usage ?? mapping.action}`;
            return <label key={key} className="v6s-mapping">
              {targetName !== label && <small>{label}</small>}
              {editableMapping
                ? <select aria-label={label} value={value} disabled={disabled || recording || key === 0 || saving !== null} onChange={(e) => void remapAction(key, e.target.value)}>
                  {macro && <option value={`3:${mapping!.slot}:${mapping!.mode}:${mapping!.count}`}>{targetName}</option>}
                  {s.macros.map((macroItem, slot) => {
                    const macroValue = `3:${slot}:4:1`;
                    return macroItem.events.length > 0 && macroValue !== value ? <option key={`macro-${slot}`} value={macroValue}>{`${macroItem.name.trim() || `宏 ${slot + 1}`} · 执行 1 次`}</option> : null;
                  })}
                  {MOUSE_ACTIONS.map((name, action) => <option key={`m${action}`} value={`0:${action}`}>{name}</option>)}
                </select>
                : <b>{targetName}</b>}
            </label>;
          })}
        </div>
      </div>
    </>}
  </section>;
}
