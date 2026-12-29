import { Check, ChevronLeft, ChevronRight, SlidersHorizontal } from "lucide-react";
import { useEffect, useState } from "react";
import { MouseButtonIcon, type MouseButtonIconName } from "./MouseButtonIcon";
import { Button, Modal } from "./ui";

export type V6sMapping = {
  key: number;
  kind: string;
  action?: number;
  modifiers?: number;
  hidKey?: number;
  usage?: number;
  mode?: number;
  count?: number;
  slot?: number;
};

export type V6sMacroSummary = { name: string; events: unknown[] };

export const V6S_MOUSE_ACTIONS = ["左键", "右键", "中键", "后退", "前进", "DPI"];
export const V6S_MACRO_MODES = [
  { value: 4, label: "宏执行指定次数" },
  { value: 2, label: "宏执行 N 次" },
  { value: 1, label: "宏执行直至按键释放" },
  { value: 3, label: "宏执行直至按键再次被按下" },
];

type ButtonSpec = {
  code: number;
  key: number;
  label: string;
  side: "left" | "right";
  icon: MouseButtonIconName | null;
};

const BUTTON_SPECS: ButtonSpec[] = [
  { code: 1, key: 0, label: "左键", side: "left", icon: "left" },
  { code: 2, key: 1, label: "右键", side: "right", icon: "right" },
  { code: 3, key: 2, label: "中键", side: "right", icon: "middle" },
  { code: 4, key: 4, label: "前进侧键", side: "left", icon: "forward" },
  { code: 5, key: 3, label: "后退侧键", side: "left", icon: "backward" },
  { code: 6, key: 5, label: "DPI 键", side: "right", icon: null },
];

const LEFT_CODES = [1, 4, 5];
const RIGHT_CODES = [2, 3, 6];

export function v6sMacroModeShort(mode: number | undefined, count: number | undefined): string {
  const times = count ?? 1;
  if (mode === 4) return `执行 ${times} 次`;
  if (mode === 2) return `宏执行 ${times} 次`;
  if (mode === 1) return "直至按键释放";
  if (mode === 3) return "直至再次按下";
  return `模式 ${mode ?? "—"} ×${times}`;
}

export function v6sMappingSummary(mapping: V6sMapping | undefined): string {
  if (!mapping) return "未读取";
  if (mapping.kind === "mouse") return V6S_MOUSE_ACTIONS[mapping.action ?? -1] ?? `鼠标动作 ${mapping.action ?? "—"}`;
  if (mapping.kind === "macro") return `宏 ${(mapping.slot ?? 0) + 1} · ${v6sMacroModeShort(mapping.mode, mapping.count)}`;
  if (mapping.kind === "keyboard") return `键盘 ${mapping.modifiers ?? 0}/${mapping.hidKey ?? 0}`;
  return `动作 ${mapping.usage ?? mapping.action ?? "—"}`;
}

function mappingEditable(mapping: V6sMapping | undefined, key: number): boolean {
  return Boolean(mapping && key !== 0 && (mapping.kind === "mouse" || mapping.kind === "macro"));
}

type PickerState = {
  key: number;
  view: "root" | "macro";
  mode: number;
  slot: number;
  countText: string;
};

export function V6sButtonMap({
  mappings,
  macros,
  mouseImage,
  disabled = false,
  recording = false,
  onMouseAction,
  onMacroBinding,
}: {
  mappings: V6sMapping[];
  macros: V6sMacroSummary[];
  mouseImage: string;
  disabled?: boolean;
  recording?: boolean;
  onMouseAction: (key: number, action: number) => Promise<void>;
  onMacroBinding: (key: number, slot: number, mode: number, count: number) => Promise<void>;
}) {
  const [picker, setPicker] = useState<PickerState | null>(null);
  const [pending, setPending] = useState(false);

  useEffect(() => {
    if (!disabled && !recording) return;
    setPicker(null);
  }, [disabled, recording]);

  const currentSpec = picker ? BUTTON_SPECS.find((item) => item.key === picker.key) : undefined;
  const currentMapping = picker ? mappings.find((item) => item.key === picker.key) : undefined;
  const locked = disabled || recording || pending;

  const availableMacros = macros
    .map((macro, index) => ({ macro, index }))
    .filter((item) => item.macro.events.length > 0);

  const openPicker = (key: number) => {
    if (locked) return;
    const mapping = mappings.find((item) => item.key === key);
    if (!mappingEditable(mapping, key)) return;
    const saved = availableMacros[0]?.index ?? 0;
    const isMacro = mapping?.kind === "macro";
    const slot = isMacro && mapping?.slot !== undefined && availableMacros.some((item) => item.index === mapping.slot) ? mapping.slot : saved;
    setPicker({
      key,
      view: "root",
      mode: isMacro && mapping?.mode ? mapping.mode : 4,
      slot,
      countText: String(isMacro ? mapping?.count ?? 1 : 1),
    });
  };

  const closePicker = () => {
    if (pending) return;
    setPicker(null);
  };

  const chooseMouseAction = async (key: number, action: number) => {
    if (locked) return;
    setPending(true);
    try {
      await onMouseAction(key, action);
      setPicker(null);
    } finally {
      setPending(false);
    }
  };

  const macroCountModes = picker ? picker.mode === 4 || picker.mode === 2 : false;
  const macroCount = picker ? Number(picker.countText) : NaN;
  const macroCountValid = !macroCountModes || (/^\d+$/.test(picker?.countText ?? "") && Number.isInteger(macroCount) && macroCount >= 1 && macroCount <= 255);
  const macroReady = availableMacros.length > 0 && macroCountValid;

  const confirmMacro = async () => {
    if (!picker || !macroReady || locked) return;
    const slot = availableMacros.some((item) => item.index === picker.slot) ? picker.slot : availableMacros[0].index;
    const count = macroCountModes ? macroCount : 1;
    setPending(true);
    try {
      await onMacroBinding(picker.key, slot, picker.mode, count);
      setPicker(null);
    } finally {
      setPending(false);
    }
  };

  const renderButton = (code: number) => {
    const spec = BUTTON_SPECS.find((item) => item.code === code);
    if (!spec) return null;
    const mapping = mappings.find((item) => item.key === spec.key);
    const summary = v6sMappingSummary(mapping);
    const editable = mappingEditable(mapping, spec.key);
    const rowDisabled = disabled || recording || !editable;
    const showPhysicalLabel = summary !== spec.label;
    return (
      <button
        key={spec.code}
        type="button"
        className={`button-current-row button-current-${spec.code} ${spec.side === "left" ? "is-left" : "is-right"} ${editable ? "" : "is-preserved"}`}
        data-button-code={spec.code}
        data-v6s-key={spec.key}
        title={editable ? `${spec.label}：${summary}` : `${spec.label}：${summary}（只读保留）`}
        aria-label={`更改按键 ${spec.code} ${spec.label}，当前映射：${summary}`}
        disabled={rowDisabled}
        onClick={() => openPicker(spec.key)}
      >
        <span className="button-current-number">{spec.code}</span>
        <span className="button-current-copy">
          {showPhysicalLabel && <small>{spec.label}</small>}
          <b>{summary}</b>
        </span>
        <ChevronRight className="button-current-chevron" size={14} aria-hidden="true" />
      </button>
    );
  };

  return (
    <section className="edit-card panel button-map-card">
      <div className="edit-card-head">
        <span className="edit-card-icon"><SlidersHorizontal size={19} /></span>
        <div><h3>按键映射</h3></div>
        <span className="soft-chip button-count-chip">{BUTTON_SPECS.length} 个按键</span>
      </div>
      <div className="button-map-stage v6s-button-map-stage">
        <div className="button-mouse-diagram v6s-button-diagram">
          <span className="button-mouse-halo" />
          <img src={mouseImage} alt="" aria-hidden="true" />
          {BUTTON_SPECS.map((spec) => {
            const mapping = mappings.find((item) => item.key === spec.key);
            const editable = mappingEditable(mapping, spec.key);
            return (
              <button
                key={spec.code}
                type="button"
                className={`button-hotspot hotspot-${spec.code}`}
                aria-label={`更改按键 ${spec.code} ${spec.label}`}
                disabled={disabled || recording || !editable}
                onClick={() => openPicker(spec.key)}
              >
                {spec.code}
              </button>
            );
          })}
        </div>
        <div className="button-current-left" aria-label="鼠标左侧按键映射">
          {LEFT_CODES.map(renderButton)}
        </div>
        <div className="button-current-right" aria-label="鼠标右侧按键映射">
          {RIGHT_CODES.map(renderButton)}
        </div>
      </div>

      <Modal
        open={picker !== null}
        title="更改按键映射"
        size="md"
        onClose={closePicker}
        closeDisabled={pending}
        exitAnimation
        footer={picker ? (
          picker.view === "root" ? (
            <Button variant="secondary" onClick={closePicker} disabled={pending}>取消</Button>
          ) : (
            <>
              <Button variant="secondary" icon={<ChevronLeft size={15} />} onClick={() => setPicker({ ...picker, view: "root" })} disabled={pending}>返回</Button>
              <Button variant="primary" icon={<Check size={15} />} onClick={() => void confirmMacro()} disabled={locked || !macroReady} loading={pending}>确认</Button>
            </>
          )
        ) : undefined}
      >
        {picker && currentSpec && (
          <div className="button-picker">
            <div className="button-picker-current">
              <span className="button-current-number">{currentSpec.code}</span>
              <div>
                <small>{currentSpec.label} · 当前映射</small>
                <strong>{v6sMappingSummary(currentMapping)}</strong>
              </div>
              {!mappingEditable(currentMapping, picker.key) && <em>只读保留</em>}
            </div>

            {picker.view === "root" && (
              <>
                <div className="button-picker-section">
                  <div className="button-picker-heading"><b>鼠标按键</b></div>
                  <div className="button-target-grid button-target-grid-mouse v6s-button-target-grid">
                    {V6S_MOUSE_ACTIONS.map((label, action) => {
                      const selected = currentMapping?.kind === "mouse" && currentMapping.action === action;
                      return (
                        <button
                          key={action}
                          type="button"
                          className={`button-target-card ${selected ? "is-current" : ""}`}
                          aria-pressed={selected}
                          disabled={locked}
                          onClick={() => void chooseMouseAction(picker.key, action)}
                        >
                          {action < 5
                            ? <MouseButtonIcon button={(["left", "right", "middle", "backward", "forward"] as MouseButtonIconName[])[action]} size={23} />
                            : <SlidersHorizontal size={19} />}
                          <span>{label}</span>
                          {selected && <Check size={13} />}
                        </button>
                      );
                    })}
                  </div>
                </div>

                <div className="button-picker-section">
                  <div className="button-picker-heading"><b>更多按键</b></div>
                  <div className="button-target-list">
                    <button
                      type="button"
                      className={`button-target-row ${currentMapping?.kind === "macro" ? "is-current" : ""}`}
                      disabled={locked}
                      onClick={() => setPicker({ ...picker, view: "macro" })}
                    >
                      <span className="button-target-icon"><SlidersHorizontal size={17} /></span>
                      <span><b>宏绑定</b></span>
                      <ChevronRight size={15} />
                    </button>
                  </div>
                </div>
              </>
            )}

            {picker.view === "macro" && (
              <div className="button-picker-section button-macro-picker">
                <div className="button-picker-heading"><b>宏指令</b></div>
                <label className="button-picker-field">
                  <span>执行方式</span>
                  <select
                    aria-label="宏绑定模式"
                    value={picker.mode}
                    disabled={pending}
                    onChange={(event) => setPicker({ ...picker, mode: Number(event.target.value) })}
                  >
                    {V6S_MACRO_MODES.map((mode) => <option key={mode.value} value={mode.value}>{mode.label}</option>)}
                  </select>
                </label>
                <label className="button-picker-field">
                  <span>宏槽位</span>
                  <select
                    aria-label="宏槽位"
                    value={availableMacros.some((item) => item.index === picker.slot) ? picker.slot : availableMacros[0]?.index ?? 0}
                    disabled={availableMacros.length === 0 || pending}
                    onChange={(event) => setPicker({ ...picker, slot: Number(event.target.value) })}
                  >
                    {availableMacros.length === 0 && <option value={0}>暂无已保存的宏</option>}
                    {availableMacros.map(({ macro, index }) => (
                      <option key={index} value={index}>{`宏 ${index + 1} · ${macro.name.trim() || "未命名"}`}</option>
                    ))}
                  </select>
                </label>
                <label className={`button-picker-field ${macroCountModes ? "" : "is-disabled"}`}>
                  <span>宏执行次数</span>
                  <input
                    type="text"
                    inputMode="numeric"
                    pattern="[0-9]*"
                    maxLength={3}
                    aria-label="宏执行次数"
                    aria-invalid={macroCountModes && !macroCountValid}
                    value={picker.countText}
                    disabled={!macroCountModes || pending}
                    onChange={(event) => {
                      const digits = event.target.value.replace(/\D/g, "").slice(0, 3);
                      setPicker({ ...picker, countText: digits });
                    }}
                  />
                </label>
                {macroCountModes && !macroCountValid && (
                  <p className="button-picker-error" role="alert">请输入 1–255 的整数作为宏执行次数。</p>
                )}
                {availableMacros.length === 0 && (
                  <p className="button-picker-note">当前没有已保存的宏。请先在「板载宏」中保存宏，再绑定到按键。</p>
                )}
              </div>
            )}
          </div>
        )}
      </Modal>
    </section>
  );
}
