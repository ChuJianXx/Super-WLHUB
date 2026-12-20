import { Clock3, Keyboard, MousePointer2, Plus, RotateCcw, Save, Trash2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { api, errorMessage } from "../lib/api";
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

  const applySlot = (slot: MacroSlot | undefined) => {
    setSelected(slot?.slot ?? 1);
    setName(slot?.name ?? "");
    setSteps(slot?.steps ?? []);
    setDirty(false);
  };

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const result = await api.readMacros(deviceId);
      setSlots(result);
      setError(null);
      const slot = result.find((entry) => entry.slot === selected) ?? result[0];
      setSelected(slot?.slot ?? 1);
      setName(slot?.name ?? "");
      setSteps(slot?.steps ?? []);
      setDirty(false);
    } catch (failure) {
      setError(errorMessage(failure));
    } finally {
      setLoading(false);
    }
  }, [deviceId]);

  useEffect(() => {
    void load();
  }, [load]);

  const current = slots.find((entry) => entry.slot === selected);
  const size = estimateSize(steps);
  const stepError = dirty ? validateSteps(steps) : null;
  const canSave = Boolean(current?.editable) && dirty && !saving && !stepError && name.trim().length > 0;

  const selectSlot = (slot: MacroSlot) => {
    if (saving) return;
    applySlot(slot);
  };

  const addTap = () => {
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
    const invalid = validateSteps(steps);
    if (invalid) { notify(invalid, "error"); return; }
    if (!name.trim()) { notify("宏名称不能为空", "error"); return; }
    setSaving(true);
    try {
      const result = await api.writeMacro(selected, name.trim(), steps, deviceId);
      setSlots(result);
      applySlot(result.find((entry) => entry.slot === selected));
      notify(`宏 ${selected}「${name.trim()}」已保存并通过回读校验`);
      onChanged?.();
    } catch (failure) {
      notify(errorMessage(failure), "error");
      await load();
    } finally {
      setSaving(false);
    }
  };

  const remove = async () => {
    setSaving(true);
    try {
      const result = await api.deleteMacro(selected, deviceId);
      setSlots(result);
      applySlot(result.find((entry) => entry.slot === selected));
      setDeleteOpen(false);
      notify(`宏 ${selected} 已删除，槽位回读为空`);
      onChanged?.();
    } catch (failure) {
      notify(errorMessage(failure), "error");
      await load();
    } finally {
      setSaving(false);
    }
  };

  return (
    <section className="edit-card panel macro-editor-card">
      <div className="edit-card-head">
        <span className="edit-card-icon"><Keyboard size={19} /></span>
        <div>
          <h3>板载宏</h3>
          <p>四个宏槽由整机共享，不随板载配置切换。当前版本支持键盘按下/松开与延时事件；写入前自动备份旧宏与三档配置，写入后逐字节回读。</p>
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
            disabled={saving}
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
          <Button variant="ghost" size="sm" icon={<Trash2 size={14} />} onClick={() => setDeleteOpen(true)} disabled={saving}>删除此宏</Button>
        </div>
      ) : (
        <div className="macro-editor-body">
          <div className="macro-editor-top">
            <label className="macro-name-field">
              <span>宏名称</span>
              <input aria-label="宏名称" value={name} maxLength={24} placeholder={`例如：办公快捷宏 ${selected}`} onChange={(event) => { setName(event.target.value); setDirty(true); }} disabled={saving} />
            </label>
            <div className="macro-size-chip"><b>{size}</b><span>/ 1024 字节</span></div>
          </div>
          {steps.length === 0 ? (
            <div className="macro-empty">宏 {selected} 是空槽。选择按键并添加“按下 + 松开”，或添加一个延时事件。</div>
          ) : (
            <div className="macro-step-list">
              {steps.map((step, index) => (
                <div className="macro-step-row" key={index} data-step-index={index + 1}>
                <span className={`macro-step-icon ${step.kind}`}>{step.kind === "delay" ? <Clock3 size={14} /> : step.kind === "scrollUp" || step.kind === "scrollDown" || step.kind === "mouseDown" || step.kind === "mouseUp" ? <MousePointer2 size={14} /> : <Keyboard size={14} />}</span>
                  {step.kind === "delay" ? (
                    <>
                      <b>延时</b>
                      <input aria-label={`宏步骤 ${index + 1} 延时`} type="number" min={1} max={60000} value={step.ms} onChange={(event) => updateDelay(index, Number(event.target.value))} disabled={saving} />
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
                      <select aria-label={`宏步骤 ${index + 1} 键码`} value={step.key} onChange={(event) => updateKey(index, Number(event.target.value))} disabled={saving}>
                        {!KEY_OPTIONS.some(([value]) => value === step.key) && <option value={step.key}>HID 0x{step.key.toString(16).padStart(2, "0").toUpperCase()}</option>}
                        {KEY_OPTIONS.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
                      </select>
                    </>
                  )}
                  <button type="button" className="macro-remove-step" aria-label={`删除宏步骤 ${index + 1}`} onClick={() => removeStep(index)} disabled={saving}><Trash2 size={14} /></button>
                </div>
              ))}
            </div>
          )}
          {stepError && <p className="macro-error">{stepError}</p>}
          <div className="macro-add-row">
            <label>
              <span>选择按键</span>
              <select aria-label="要添加的宏按键" value={newKey} onChange={(event) => setNewKey(Number(event.target.value))} disabled={saving}>
                {KEY_OPTIONS.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
              </select>
            </label>
            <Button variant="secondary" size="sm" icon={<Plus size={14} />} onClick={addTap} disabled={saving}>添加按键（按下 + 松开）</Button>
            <Button variant="secondary" size="sm" icon={<Clock3 size={14} />} onClick={addDelay} disabled={saving}>添加延时 200 ms</Button>
            <Button variant="secondary" size="sm" icon={<MousePointer2 size={14} />} onClick={() => addScroll(true)} disabled={saving}>添加滚轮上滚</Button>
            <Button variant="secondary" size="sm" icon={<MousePointer2 size={14} />} onClick={() => addScroll(false)} disabled={saving}>添加滚轮下滚</Button>
            <label>
              <span>选择鼠标键</span>
              <select aria-label="要添加的宏鼠标键" value={newMouseButton} onChange={(event) => setNewMouseButton(event.target.value as MacroMouseButton)} disabled={saving}>
                {(Object.keys(MOUSE_MACRO_LABELS) as MacroMouseButton[]).map((button) => <option key={button} value={button}>{MOUSE_MACRO_LABELS[button]}</option>)}
              </select>
            </label>
            <Button variant="secondary" size="sm" icon={<MousePointer2 size={14} />} onClick={() => addMouse(true)} disabled={saving}>添加鼠标按下</Button>
            <Button variant="secondary" size="sm" icon={<MousePointer2 size={14} />} onClick={() => addMouse(false)} disabled={saving}>添加鼠标松开</Button>
            <label>
              <span>选择修饰键</span>
              <select aria-label="要添加的宏修饰键" value={newModifier} onChange={(event) => setNewModifier(Number(event.target.value))} disabled={saving}>
                {MODIFIER_OPTIONS.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
              </select>
            </label>
            <Button variant="secondary" size="sm" icon={<Keyboard size={14} />} onClick={() => addModifier(true)} disabled={saving}>按下修饰键</Button>
            <Button variant="secondary" size="sm" icon={<Keyboard size={14} />} onClick={() => addModifier(false)} disabled={saving}>松开修饰键</Button>
          </div>
          <div className="macro-actions">
            <Button variant="ghost" size="sm" icon={<RotateCcw size={14} />} onClick={() => applySlot(current)} disabled={!dirty || saving}>还原修改</Button>
            <Button variant="ghost" size="sm" icon={<Trash2 size={14} />} onClick={() => setDeleteOpen(true)} disabled={!current?.size || saving}>删除宏</Button>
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
