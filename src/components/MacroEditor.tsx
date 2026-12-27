import { Circle, Clock3, Keyboard, Plus, RotateCcw, Save, Square, Trash2, X } from "lucide-react";
import { ScrollWheelIcon } from "./ScrollWheelIcon";
import { MouseButtonIcon } from "./MouseButtonIcon";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorMessage } from "../lib/api";
import { keyEventToMacro, mouseButtonToMacro, recordingDelay, type RecordDelayMode } from "../lib/macroRecorder";
import type { MacroMouseButton, MacroSlot, MacroStep } from "../types";
import { KEY_OPTIONS } from "./ButtonMapper";
import { Button, ConfirmDialog, useToast } from "./ui";

function estimateSize(steps: MacroStep[]): number {
  return steps.reduce((total, step) => {
    if (step.kind !== "delay") return total + 2;
    if (step.ms <= 0xff) return total + 2;
    if (step.ms <= 0xffff) return total + 3;
    return total + 4;
  }, 0);
}

function validateSteps(steps: MacroStep[]): string | null {
  if (steps.length === 0) return "宏至少需要一个事件（按键或延时）";
  if (steps.length > 128) return "宏事件数量最多 128 条";
  const mouseBits: Record<MacroMouseButton, number> = { left: 1, right: 2, middle: 4, backward: 8, forward: 16 };
  let mouseMask = 0;
  for (const step of steps) {
    if (step.kind === "mouseDown") {
      const bit = mouseBits[step.button];
      if (!bit) return "宏鼠标事件包含未知按键";
      if (mouseMask & bit) return "宏中同一鼠标按键在未松开前不能再次按下";
      mouseMask |= bit;
      continue;
    }
    if (step.kind === "mouseUp") {
      const bit = mouseBits[step.button];
      if (!bit) return "宏鼠标事件包含未知按键";
      if (!(mouseMask & bit)) return "宏中鼠标按键未按下就出现松开事件";
      mouseMask &= ~bit;
      continue;
    }
    if (step.kind === "delay") {
      if (!Number.isInteger(step.ms) || step.ms < 1 || step.ms > 60000) return "宏延时必须在 1..=60000 ms 之间";
    } else if ((step.kind === "keyDown" || step.kind === "keyUp") && (!Number.isInteger(step.key) || step.key < 1 || step.key > 255)) {
      return "宏键盘事件缺少有效 HID 键码";
    } else if ((step.kind === "modifierDown" || step.kind === "modifierUp") && !MODIFIER_OPTIONS.some(([value]) => value === step.modifier)) {
      return "宏修饰键必须为单个官方左/右 Ctrl、Shift、Alt 或 Win 掩码位";
    }
  }
  if (mouseMask !== 0) return "宏结束时仍有未松开的鼠标按键，请补全松开事件";
  if (estimateSize(steps) > 1024) return "宏数据超过 1024 字节上限";
  return null;
}

const MOUSE_MACRO_LABELS: Record<MacroMouseButton, string> = {
  left: "左键",
  right: "右键",
  middle: "中键",
  backward: "后退侧键",
  forward: "前进侧键",
};

const MODIFIER_OPTIONS: [number, string][] = [
  [1, "左 Ctrl"], [2, "左 Shift"], [4, "左 Alt"], [8, "左 Win"],
  [16, "右 Ctrl"], [32, "右 Shift"], [64, "右 Alt"], [128, "右 Win"],
];
const MODIFIER_LABELS = Object.fromEntries(MODIFIER_OPTIONS) as Record<number, string>;

export function MacroEditor({ deviceId, onChanged }: { deviceId?: string | null; onChanged?: () => void }) {
  const { notify } = useToast();
  const [slots, setSlots] = useState<MacroSlot[]>([]);
  const [selected, setSelected] = useState(1);
  const [name, setName] = useState("");
  const [steps, setSteps] = useState<MacroStep[]>([]);
  const [newKey, setNewKey] = useState(0x04);
  const [newMouseButton, setNewMouseButton] = useState<MacroMouseButton>("left");
  const [newModifier, setNewModifier] = useState(1);
  const [dirty, setDirty] = useState(false);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [deleteOpen, setDeleteOpen] = useState(false);
  const [recording, setRecording] = useState(false);
  const [recordDelayMode, setRecordDelayMode] = useState<RecordDelayMode>("actual");
  const [fixedRecordDelay, setFixedRecordDelay] = useState(200);
  const [recordWarning, setRecordWarning] = useState<string | null>(null);
  const recordingRef = useRef(false);
  const stepsRef = useRef<MacroStep[]>([]);
  const lastRecordedAtRef = useRef<number | null>(null);
  const heldKeysRef = useRef(new Map<string, { kind: "key" | "modifier"; value: number }>());
  const heldMouseRef = useRef<MacroMouseButton[]>([]);
  const recordBackupRef = useRef<{ steps: MacroStep[]; name: string; dirty: boolean } | null>(null);
  const recordDelayModeRef = useRef<RecordDelayMode>("actual");
  const fixedRecordDelayRef = useRef(200);
  const mountedRef = useRef(true);
  const deviceIdRef = useRef(deviceId);
  const loadSeqRef = useRef(0);
  const blurTimerRef = useRef<number | null>(null);
  deviceIdRef.current = deviceId;
  stepsRef.current = steps;
  recordDelayModeRef.current = recordDelayMode;
  fixedRecordDelayRef.current = Math.min(60_000, Math.max(1, Math.round(Number.isFinite(fixedRecordDelay) ? fixedRecordDelay : 200)));
  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      if (blurTimerRef.current !== null) {
        window.clearTimeout(blurTimerRef.current);
        blurTimerRef.current = null;
      }
    };
  }, []);

  const applySlot = (slot: MacroSlot | undefined) => {
    const nextSteps = slot?.steps ?? [];
    setSelected(slot?.slot ?? 1);
    setName(slot?.name ?? "");
    setSteps(nextSteps);
    stepsRef.current = nextSteps;
    setDirty(false);
  };

  const load = useCallback(async () => {
    const seq = ++loadSeqRef.current;
    const reqDeviceId = deviceId;
    if (recordingRef.current) {
      recordingRef.current = false;
      setRecording(false);
      recordBackupRef.current = null;
      setRecordWarning(null);
    }
    setLoading(true);
    try {
      const result = await api.readMacros(reqDeviceId);
      if (!mountedRef.current || seq !== loadSeqRef.current || deviceIdRef.current !== reqDeviceId) return;
      setSlots(result);
      setError(null);
      const slot = result.find((entry) => entry.slot === selected) ?? result[0];
      setSelected(slot?.slot ?? 1);
      setName(slot?.name ?? "");
      const nextSteps = slot?.steps ?? [];
      setSteps(nextSteps);
      stepsRef.current = nextSteps;
      setDirty(false);
    } catch (failure) {
      if (!mountedRef.current || seq !== loadSeqRef.current || deviceIdRef.current !== reqDeviceId) return;
      setError(errorMessage(failure));
    } finally {
      if (mountedRef.current && seq === loadSeqRef.current) {
        setLoading(false);
      }
    }
  }, [deviceId]);

  useEffect(() => {
    void load();
  }, [load]);

  const current = slots.find((entry) => entry.slot === selected);
  const size = estimateSize(steps);
  const stepError = dirty ? validateSteps(steps) : null;
  const canSave = Boolean(current?.editable) && dirty && !saving && !recording && !stepError && name.trim().length > 0;

  const selectSlot = (slot: MacroSlot) => {
    if (saving || recording) return;
    applySlot(slot);
  };

  const appendRecordedStep = (step: MacroStep, at: number): boolean => {
    if (!recordingRef.current) return false;
    let next = stepsRef.current.slice();
    if (next.length > 0) {
      const delay = recordingDelay(recordDelayModeRef.current, at - (lastRecordedAtRef.current ?? at), fixedRecordDelayRef.current);
      if (delay) {
        const withDelay = [...next, delay];
        if (withDelay.length <= 128 && estimateSize(withDelay) <= 1024) next = withDelay;
      }
    }
    const withEvent = [...next, step];
    if (withEvent.length > 128 || estimateSize(withEvent) > 1024) {
      setRecordWarning("录制内容已达到 128 个事件或 1024 字节上限；后续事件未写入，请停止录制并保存或删除部分步骤。");
      return false;
    }
    stepsRef.current = withEvent;
    lastRecordedAtRef.current = at;
    setSteps(withEvent);
    return true;
  };

  const finishRecording = () => {
    if (!recordingRef.current) return;
    recordingRef.current = false;
    const finalSteps = stepsRef.current.slice();
    // If a key/button is released after Stop or outside the window, synthesize
    // its up event while respecting the 128-event / 1024-byte hardware limits.
    const tryPushRelease = (step: MacroStep) => {
      if (finalSteps.length < 128 && estimateSize([...finalSteps, step]) <= 1024) {
        finalSteps.push(step);
      }
    };
    for (const held of Array.from(heldKeysRef.current.values()).reverse()) {
      tryPushRelease(held.kind === "modifier" ? { kind: "modifierUp", modifier: held.value } : { kind: "keyUp", key: held.value });
    }
    for (const button of [...heldMouseRef.current].reverse()) tryPushRelease({ kind: "mouseUp", button });
    heldKeysRef.current.clear();
    heldMouseRef.current = [];
    stepsRef.current = finalSteps;
    setSteps(finalSteps);
    setRecording(false);
    setDirty(true);
  };

  const startRecording = () => {
    if (!current?.editable || saving || recording || loading) return;
    recordBackupRef.current = { steps: stepsRef.current.map((step) => ({ ...step })) as MacroStep[], name, dirty };
    stepsRef.current = [];
    heldKeysRef.current.clear();
    heldMouseRef.current = [];
    lastRecordedAtRef.current = null;
    setSteps([]);
    setRecordWarning(null);
    setDirty(true);
    if (!name.trim()) setName(`录制宏${selected}`);
    recordingRef.current = true;
    setRecording(true);
    if (blurTimerRef.current !== null) window.clearTimeout(blurTimerRef.current);
    blurTimerRef.current = window.setTimeout(() => {
      blurTimerRef.current = null;
      if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    }, 0);
  };

  const cancelRecording = () => {
    if (!recordingRef.current) return;
    recordingRef.current = false;
    heldKeysRef.current.clear();
    heldMouseRef.current = [];
    const backup = recordBackupRef.current;
    if (backup) {
      stepsRef.current = backup.steps;
      setSteps(backup.steps);
      setName(backup.name);
      setDirty(backup.dirty);
    }
    recordBackupRef.current = null;
    setRecordWarning(null);
    setRecording(false);
  };

  useEffect(() => {
    if (!recording) return;
    const insideControl = (target: EventTarget | null) => target instanceof Element && Boolean(target.closest("[data-macro-recorder-control]"));
    const onKeyDown = (event: KeyboardEvent) => {
      if (insideControl(event.target)) return;
      const mapped = keyEventToMacro(event.code);
      if (!mapped) return;
      event.preventDefault();
      event.stopPropagation();
      if (event.repeat || heldKeysRef.current.has(event.code)) return;
      const appended = mapped.kind === "modifier"
        ? appendRecordedStep({ kind: "modifierDown", modifier: mapped.modifier }, performance.now())
        : appendRecordedStep({ kind: "keyDown", key: mapped.key }, performance.now());
      if (appended) {
        heldKeysRef.current.set(event.code, mapped.kind === "modifier" ? { kind: "modifier", value: mapped.modifier } : { kind: "key", value: mapped.key });
      }
    };
    const onKeyUp = (event: KeyboardEvent) => {
      if (insideControl(event.target)) return;
      const held = heldKeysRef.current.get(event.code);
      if (!held) return;
      event.preventDefault();
      event.stopPropagation();
      heldKeysRef.current.delete(event.code);
      if (held.kind === "modifier") appendRecordedStep({ kind: "modifierUp", modifier: held.value }, performance.now());
      else appendRecordedStep({ kind: "keyUp", key: held.value }, performance.now());
    };
    const onMouseDown = (event: MouseEvent) => {
      if (insideControl(event.target)) return;
      const button = mouseButtonToMacro(event.button);
      if (!button) return;
      event.preventDefault();
      event.stopPropagation();
      if (heldMouseRef.current.includes(button)) return;
      if (appendRecordedStep({ kind: "mouseDown", button }, performance.now())) {
        heldMouseRef.current.push(button);
      }
    };
    const onMouseUp = (event: MouseEvent) => {
      if (insideControl(event.target)) return;
      const button = mouseButtonToMacro(event.button);
      if (!button) return;
      event.preventDefault();
      event.stopPropagation();
      const index = heldMouseRef.current.indexOf(button);
      if (index < 0) return;
      heldMouseRef.current.splice(index, 1);
      appendRecordedStep({ kind: "mouseUp", button }, performance.now());
    };
    const onWheel = (event: WheelEvent) => {
      if (insideControl(event.target)) return;
      event.preventDefault();
      if (event.deltaY === 0) return;
      appendRecordedStep(event.deltaY > 0 ? { kind: "scrollDown" } : { kind: "scrollUp" }, performance.now());
    };
    const onContextMenu = (event: MouseEvent) => event.preventDefault();
    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("keyup", onKeyUp, true);
    window.addEventListener("mousedown", onMouseDown, true);
    window.addEventListener("mouseup", onMouseUp, true);
    window.addEventListener("wheel", onWheel, { capture: true, passive: false });
    window.addEventListener("contextmenu", onContextMenu, true);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("keyup", onKeyUp, true);
      window.removeEventListener("mousedown", onMouseDown, true);
      window.removeEventListener("mouseup", onMouseUp, true);
      window.removeEventListener("wheel", onWheel, true);
      window.removeEventListener("contextmenu", onContextMenu, true);
    };
  }, [recording]);

  const addTap = () => {
    if (recording) return;
    setSteps((previous) => [...previous, { kind: "keyDown", key: newKey }, { kind: "keyUp", key: newKey }]);
    setDirty(true);
  };

  const addDelay = () => {
    setSteps((previous) => [...previous, { kind: "delay", ms: 200 }]);
    setDirty(true);
  };

  const addScroll = (up: boolean) => {
    setSteps((previous) => [...previous, up ? { kind: "scrollUp" } : { kind: "scrollDown" }]);
    setDirty(true);
  };

  const addMouse = (down: boolean) => {
    setSteps((previous) => [...previous, down ? { kind: "mouseDown", button: newMouseButton } : { kind: "mouseUp", button: newMouseButton }]);
    setDirty(true);
  };

  const addModifier = (down: boolean) => {
    setSteps((previous) => [...previous, down ? { kind: "modifierDown", modifier: newModifier } : { kind: "modifierUp", modifier: newModifier }]);
    setDirty(true);
  };

  const updateDelay = (index: number, ms: number) => {
    setSteps((previous) => previous.map((step, position) => (position === index ? { kind: "delay", ms } : step)));
    setDirty(true);
  };

  const updateKey = (index: number, key: number) => {
    setSteps((previous) => previous.map((step, position) => (position === index && (step.kind === "keyDown" || step.kind === "keyUp") ? { ...step, key } : step)));
    setDirty(true);
  };

  const removeStep = (index: number) => {
    setSteps((previous) => previous.filter((_, position) => position !== index));
    setDirty(true);
  };

  const save = async () => {
    if (recording) { notify("请先停止录制再保存宏", "error"); return; }
    const invalid = validateSteps(steps);
    if (invalid) { notify(invalid, "error"); return; }
    if (!name.trim()) { notify("宏名称不能为空", "error"); return; }
    const reqDeviceId = deviceIdRef.current;
    setSaving(true);
    try {
      const result = await api.writeMacro(selected, name.trim(), steps, reqDeviceId);
      if (!mountedRef.current || deviceIdRef.current !== reqDeviceId) return;
      setSlots(result);
      applySlot(result.find((entry) => entry.slot === selected));
      notify(`宏 ${selected}「${name.trim()}」已保存并通过回读校验`);
      onChanged?.();
    } catch (failure) {
      if (!mountedRef.current || deviceIdRef.current !== reqDeviceId) return;
      notify(errorMessage(failure), "error");
      await load();
    } finally {
      if (mountedRef.current) setSaving(false);
    }
  };

  const remove = async () => {
    const reqDeviceId = deviceIdRef.current;
    setSaving(true);
    try {
      const result = await api.deleteMacro(selected, reqDeviceId);
      if (!mountedRef.current || deviceIdRef.current !== reqDeviceId) return;
      setSlots(result);
      applySlot(result.find((entry) => entry.slot === selected));
      setDeleteOpen(false);
      notify(`宏 ${selected} 已删除，槽位回读为空`);
      onChanged?.();
    } catch (failure) {
      if (!mountedRef.current || deviceIdRef.current !== reqDeviceId) return;
      notify(errorMessage(failure), "error");
      await load();
    } finally {
      if (mountedRef.current) setSaving(false);
    }
  };

  return (
    <section className="edit-card panel macro-editor-card">
      <div className="edit-card-head">
        <span className="edit-card-icon"><Keyboard size={19} /></span>
        <div>
          <h3>板载宏</h3>
          <p>四个宏槽由整机共享，不随板载配置切换。支持官方式窗口录制键盘、鼠标键与滚轮，也可手工编辑键码、修饰键、延时和鼠标累积掩码；写入前自动备份旧宏与三档配置，写入后逐字节回读。</p>
        </div>
        <span className="soft-chip button-count-chip">槽位大小上限 1024 字节</span>
      </div>
      <div className="macro-slot-tabs" role="tablist" aria-label="宏槽位">
        {slots.map((slot) => (
          <button
            key={slot.slot}
            type="button"
            role="tab"
            aria-selected={slot.slot === selected}
            className={`macro-slot-tab ${slot.slot === selected ? "is-selected" : ""}`}
            onClick={() => selectSlot(slot)}
            disabled={saving || recording}
          >
            <b>宏 {slot.slot}</b>
            <small>{slot.size > 0 ? `${slot.name || "未命名"} · ${slot.size} 字节` : "空槽"}</small>
          </button>
        ))}
      </div>
      {loading ? (
        <div className="macro-empty">正在读取四个宏槽…</div>
      ) : error ? (
        <div className="editor-note warning"><span>读取宏槽失败：{error}</span><Button variant="secondary" size="sm" icon={<RotateCcw size={14} />} onClick={() => void load()}>重试</Button></div>
      ) : current && !current.editable ? (
        <div className="macro-preserved">
          <div className="editor-note warning"><span>宏 {selected}「{current.name || "未命名"}」包含本版本尚未支持的原始事件类型（{current.size} 字节）。为避免丢失，界面只读保留，不覆盖此槽。</span></div>
          <Button variant="ghost" size="sm" icon={<Trash2 size={14} />} onClick={() => setDeleteOpen(true)} disabled={saving || recording}>删除此宏</Button>
        </div>
      ) : (
        <div className="macro-editor-body">
          <div className={`macro-recorder-bar ${recording ? "is-recording" : ""}`} data-macro-recorder-control>
            <div className="macro-recorder-status">
              <span className="macro-record-dot" />
              <div>
                <b>{recording ? `正在录制 · ${steps.length} 个事件` : "宏录制"}</b>
                <small>{recording ? "请保持本窗口聚焦；键盘、鼠标键与滚轮会写入当前草稿，录制控制栏上的点击不会写入。" : "选择延迟策略后开始录制；停止后可删除步骤、编辑键码/延时，再保存到当前宏槽。"}</small>
              </div>
            </div>
            <div className="macro-recorder-controls">
              <label>
                <span>延迟方式</span>
                <select aria-label="录制延迟方式" value={recordDelayMode} onChange={(event) => { setRecordDelayMode(event.target.value as RecordDelayMode); setRecordWarning(null); }} disabled={recording || saving}>
                  <option value="actual">记录实际间隔</option>
                  <option value="fixed">固定延迟</option>
                  <option value="none">不记录延迟</option>
                </select>
              </label>
              {recordDelayMode === "fixed" && (
                <label>
                  <span>固定延迟 (ms)</span>
                  <input aria-label="录制固定延迟" type="number" min={1} max={60000} value={fixedRecordDelay} onChange={(event) => setFixedRecordDelay(Number(event.target.value))} disabled={recording || saving} />
                </label>
              )}
              <Button
                variant={recording ? "danger" : "primary"}
                size="sm"
                icon={recording ? <Square size={13} fill="currentColor" /> : <Circle size={13} fill="currentColor" />}
                onClick={recording ? finishRecording : startRecording}
                disabled={saving || !current?.editable}
              >
                {recording ? "停止录制" : "开始录制"}
              </Button>
              {recording && <Button variant="ghost" size="sm" icon={<X size={14} />} onClick={cancelRecording}>取消录制</Button>}
            </div>
            {recordWarning && <p className="macro-error macro-recorder-warning">{recordWarning}</p>}
          </div>
          <div className="macro-editor-top">
            <label className="macro-name-field">
              <span>宏名称</span>
              <input aria-label="宏名称" value={name} maxLength={24} placeholder={`例如：办公快捷宏 ${selected}`} onChange={(event) => { setName(event.target.value); setDirty(true); }} disabled={saving || recording} />
            </label>
            <div className="macro-size-chip"><b>{size}</b><span>/ 1024 字节</span></div>
          </div>
          {steps.length === 0 ? (
            <div className="macro-empty">宏 {selected} 是空槽。选择按键并添加“按下 + 松开”，或添加一个延时事件。</div>
          ) : (
            <div className="macro-step-list">
              {steps.map((step, index) => (
                <div className="macro-step-row" key={index} data-step-index={index + 1}>
                <span className={`macro-step-icon ${step.kind}`}>{step.kind === "delay" ? <Clock3 size={14} /> : step.kind === "scrollUp" || step.kind === "scrollDown" ? <ScrollWheelIcon direction={step.kind === "scrollUp" ? "up" : "down"} size={16} /> : step.kind === "mouseDown" || step.kind === "mouseUp" ? <MouseButtonIcon button={step.button} pressed={step.kind === "mouseDown"} size={17} /> : <Keyboard size={14} />}</span>
                  {step.kind === "delay" ? (
                    <>
                      <b>延时</b>
                      <input aria-label={`宏步骤 ${index + 1} 延时`} type="number" min={1} max={60000} value={step.ms} onChange={(event) => updateDelay(index, Number(event.target.value))} disabled={saving || recording} />
                      <span className="macro-step-unit">ms</span>
                    </>
                  ) : step.kind === "scrollUp" || step.kind === "scrollDown" ? (
                    <>
                      <b>{step.kind === "scrollUp" ? "滚轮上滚" : "滚轮下滚"}</b>
                      <span className="macro-step-unit">操作码 16 · 2 字节</span>
                    </>
                  ) : step.kind === "mouseDown" || step.kind === "mouseUp" ? (
                    <>
                      <b>{step.kind === "mouseDown" ? "鼠标按下" : "鼠标松开"} · {MOUSE_MACRO_LABELS[step.button]}</b>
                      <span className="macro-step-unit">操作码 1 · 累积按键掩码</span>
                    </>
                  ) : step.kind === "modifierDown" || step.kind === "modifierUp" ? (
                    <>
                      <b>{step.kind === "modifierDown" ? "修饰键按下" : "修饰键松开"} · {MODIFIER_LABELS[step.modifier] ?? `掩码 0x${step.modifier.toString(16).toUpperCase()}`}</b>
                      <span className="macro-step-unit">操作码 {step.kind === "modifierDown" ? "9" : "10"} · 掩码 {step.modifier}</span>
                    </>
                  ) : (
                    <>
                      <b>{step.kind === "keyDown" ? "按键按下" : "按键松开"}</b>
                      <select aria-label={`宏步骤 ${index + 1} 键码`} value={step.key} onChange={(event) => updateKey(index, Number(event.target.value))} disabled={saving || recording}>
                        {!KEY_OPTIONS.some(([value]) => value === step.key) && <option value={step.key}>HID 0x{step.key.toString(16).padStart(2, "0").toUpperCase()}</option>}
                        {KEY_OPTIONS.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
                      </select>
                    </>
                  )}
                  <button type="button" className="macro-remove-step" aria-label={`删除宏步骤 ${index + 1}`} onClick={() => removeStep(index)} disabled={saving || recording}><Trash2 size={14} /></button>
                </div>
              ))}
            </div>
          )}
          {stepError && <p className="macro-error">{stepError}</p>}
          <div className="macro-add-row">
            <label>
              <span>选择按键</span>
              <select aria-label="要添加的宏按键" value={newKey} onChange={(event) => setNewKey(Number(event.target.value))} disabled={saving || recording}>
                {KEY_OPTIONS.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
              </select>
            </label>
            <Button variant="secondary" size="sm" icon={<Plus size={14} />} onClick={addTap} disabled={saving || recording}>添加按键（按下 + 松开）</Button>
            <Button variant="secondary" size="sm" icon={<Clock3 size={14} />} onClick={addDelay} disabled={saving || recording}>添加延时 200 ms</Button>
            <Button variant="secondary" size="sm" icon={<ScrollWheelIcon direction="up" />} onClick={() => addScroll(true)} disabled={saving || recording}>添加滚轮上滚</Button>
            <Button variant="secondary" size="sm" icon={<ScrollWheelIcon direction="down" />} onClick={() => addScroll(false)} disabled={saving || recording}>添加滚轮下滚</Button>
            <label>
              <span>选择鼠标键</span>
              <select aria-label="要添加的宏鼠标键" value={newMouseButton} onChange={(event) => setNewMouseButton(event.target.value as MacroMouseButton)} disabled={saving || recording}>
                {(Object.keys(MOUSE_MACRO_LABELS) as MacroMouseButton[]).map((button) => <option key={button} value={button}>{MOUSE_MACRO_LABELS[button]}</option>)}
              </select>
            </label>
            <Button variant="secondary" size="sm" icon={<MouseButtonIcon button={newMouseButton} pressed size={17} />} onClick={() => addMouse(true)} disabled={saving || recording}>添加鼠标按下</Button>
            <Button variant="secondary" size="sm" icon={<MouseButtonIcon button={newMouseButton} pressed={false} size={17} />} onClick={() => addMouse(false)} disabled={saving || recording}>添加鼠标松开</Button>
            <label>
              <span>选择修饰键</span>
              <select aria-label="要添加的宏修饰键" value={newModifier} onChange={(event) => setNewModifier(Number(event.target.value))} disabled={saving || recording}>
                {MODIFIER_OPTIONS.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
              </select>
            </label>
            <Button variant="secondary" size="sm" icon={<Keyboard size={14} />} onClick={() => addModifier(true)} disabled={saving || recording}>按下修饰键</Button>
            <Button variant="secondary" size="sm" icon={<Keyboard size={14} />} onClick={() => addModifier(false)} disabled={saving || recording}>松开修饰键</Button>
          </div>
          <div className="macro-actions">
            <Button variant="ghost" size="sm" icon={<RotateCcw size={14} />} onClick={() => applySlot(current)} disabled={!dirty || saving || recording}>还原修改</Button>
            <Button variant="ghost" size="sm" icon={<Trash2 size={14} />} onClick={() => setDeleteOpen(true)} disabled={!current?.size || saving || recording}>删除宏</Button>
            <Button variant="primary" size="sm" icon={<Save size={14} />} onClick={() => void save()} loading={saving} disabled={!canSave}>保存宏</Button>
          </div>
        </div>
      )}
      <ConfirmDialog
        open={deleteOpen}
        title={`删除宏 ${selected}`}
        message={`确定删除宏 ${selected}${current?.name ? `「${current.name}」` : ""}吗？删除前会自动保存旧宏原始数据与三档配置，删除后会回读确认槽位为空。`}
        confirmLabel="删除宏"
        danger
        busy={saving}
        onClose={() => setDeleteOpen(false)}
        onConfirm={() => void remove()}
      />
    </section>
  );
}
