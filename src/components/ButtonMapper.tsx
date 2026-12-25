import { Ban, Check, ChevronLeft, ChevronRight, Keyboard, MousePointer2, SlidersHorizontal } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { ButtonAction, ButtonMapping } from "../types";
import { MouseButtonIcon, type MouseButtonIconName } from "./MouseButtonIcon";
import { Button, Modal } from "./ui";

const BUTTON_LABELS: Record<number, string> = {
  1: "左键",
  2: "右键",
  3: "中键（滚轮按下）",
  4: "前进侧键",
  5: "后退侧键",
};

const MOUSE_CODES: [number, string][] = [
  [1, "左键"], [2, "右键"], [3, "中键"], [4, "前进键"], [5, "后退键"],
  [6, "按键 6"], [7, "按键 7"], [8, "按键 8"],
  [16, "滚轮上滚"], [17, "滚轮下滚"], [18, "DPI +"], [19, "DPI −"],
  [20, "DPI 循环上"], [21, "DPI 循环下"],
  [28, "回报率循环上"], [29, "回报率循环下"], [30, "回报率 +"], [31, "回报率 −"],
  [33, "LOD +"], [34, "LOD −"], [35, "LOD 循环上"], [36, "LOD 循环下"],
  [48, "接收器 DPI 键"], [49, "接收器回报率键"], [50, "接收器 LOD 键"],
];

export const KEY_OPTIONS: [number, string][] = [
  ...Array.from({ length: 26 }, (_, index) => [0x04 + index, String.fromCharCode(65 + index)] as [number, string]),
  ...Array.from({ length: 9 }, (_, index) => [0x1e + index, String(1 + index)] as [number, string]),
  [0x27, "0"], [0x28, "Enter"], [0x29, "Esc"], [0x2a, "Backspace"], [0x2b, "Tab"], [0x2c, "Space"],
  [0x2d, "- / _"], [0x2e, "= / +"], [0x2f, "[ / {"], [0x30, "] / }"], [0x31, "\\ / |"],
  [0x33, "; / :"], [0x34, "' / \""], [0x35, "` / ~"], [0x36, ", / <"], [0x37, ". / >"], [0x38, "/ / ?"],
  [0x39, "Caps Lock"],
  ...Array.from({ length: 12 }, (_, index) => [0x3a + index, `F${1 + index}`] as [number, string]),
  ...Array.from({ length: 12 }, (_, index) => [0x68 + index, `F${13 + index}`] as [number, string]),
  [0x46, "Print Screen"], [0x47, "Scroll Lock"], [0x48, "Pause"], [0x49, "Insert"], [0x4a, "Home"],
  [0x4b, "Page Up"], [0x4c, "Delete"], [0x4d, "End"], [0x4e, "Page Down"],
  [0x4f, "右方向键"], [0x50, "左方向键"], [0x51, "下方向键"], [0x52, "上方向键"],
  [0x53, "Num Lock"], [0x54, "小键盘 /"], [0x55, "小键盘 *"], [0x56, "小键盘 -"], [0x57, "小键盘 +"],
  [0x58, "小键盘 Enter"], [0x59, "小键盘 1"], [0x5a, "小键盘 2"], [0x5b, "小键盘 3"], [0x5c, "小键盘 4"],
  [0x5d, "小键盘 5"], [0x5e, "小键盘 6"], [0x5f, "小键盘 7"], [0x60, "小键盘 8"], [0x61, "小键盘 9"],
  [0x62, "小键盘 0"], [0x63, "小键盘 ."], [0x64, "ISO \\ / |"], [0x65, "菜单键"], [0x67, "小键盘 ="],
];

const CONSUMER_OPTIONS: [number, string][] = [
  [205, "播放 / 暂停"], [181, "下一曲"], [182, "上一曲"], [183, "停止"], [184, "弹出"],
  [233, "音量 +"], [234, "音量 −"], [226, "静音"],
  [402, "计算器"], [404, "我的电脑"], [394, "邮件"], [406, "浏览器"], [547, "浏览器主页"], [551, "刷新"],
  [419, "应用切换"], [539, "复制"], [540, "剪切"], [541, "粘贴"],
];

const DPI_FUNCTIONS: [number, string][] = [
  [1, "DPI +"], [2, "DPI −"], [6, "DPI 循环上"], [7, "DPI 循环下"], [5, "锁定到指定 DPI 阶段"],
];

const PROFILE_DIRECTIONS: [number, string][] = [
  [1, "上一档"], [2, "下一档"], [3, "循环上"], [4, "循环下"],
];

const BASIC_MOUSE_CODES = MOUSE_CODES.filter(([code]) => code <= 5);
const EXTRA_MOUSE_CODES = MOUSE_CODES.filter(([code]) => code > 5);
const LEFT_BUTTONS = [1, 4, 5];
const RIGHT_BUTTONS = [3, 2];
const EDITABLE_KINDS = new Set(["mouseButton", "keyboard", "consumer", "dpi", "profile", "macro", "disabled"]);

const MODIFIERS: [number, string][] = [[1, "Ctrl"], [2, "Shift"], [4, "Alt"], [8, "Win"]];

type KeyboardAction = Extract<ButtonAction, { kind: "keyboard" }>;
type KeyEditorState = { code: number; draft: KeyboardAction };

/** Browser physical-key codes → USB HID keyboard usage IDs. */
const HID_USAGE_BY_CODE: Record<string, number> = {
  ...Object.fromEntries(Array.from({ length: 26 }, (_, index) => [`Key${String.fromCharCode(65 + index)}`, 0x04 + index])),
  ...Object.fromEntries(Array.from({ length: 9 }, (_, index) => [`Digit${index + 1}`, 0x1e + index])),
  Digit0: 0x27,
  Enter: 0x28, Escape: 0x29, Backspace: 0x2a, Tab: 0x2b, Space: 0x2c,
  Minus: 0x2d, Equal: 0x2e, BracketLeft: 0x2f, BracketRight: 0x30, Backslash: 0x31,
  Semicolon: 0x33, Quote: 0x34, Backquote: 0x35, Comma: 0x36, Period: 0x37, Slash: 0x38,
  CapsLock: 0x39,
  ...Object.fromEntries(Array.from({ length: 12 }, (_, index) => [`F${index + 1}`, 0x3a + index])),
  ...Object.fromEntries(Array.from({ length: 12 }, (_, index) => [`F${index + 13}`, 0x68 + index])),
  PrintScreen: 0x46, ScrollLock: 0x47, Pause: 0x48, Insert: 0x49, Home: 0x4a,
  PageUp: 0x4b, Delete: 0x4c, End: 0x4d, PageDown: 0x4e,
  ArrowRight: 0x4f, ArrowLeft: 0x50, ArrowDown: 0x51, ArrowUp: 0x52,
  NumLock: 0x53, NumpadDivide: 0x54, NumpadMultiply: 0x55, NumpadSubtract: 0x56, NumpadAdd: 0x57,
  NumpadEnter: 0x58, Numpad1: 0x59, Numpad2: 0x5a, Numpad3: 0x5b, Numpad4: 0x5c, Numpad5: 0x5d,
  Numpad6: 0x5e, Numpad7: 0x5f, Numpad8: 0x60, Numpad9: 0x61, Numpad0: 0x62, NumpadDecimal: 0x63,
  IntlBackslash: 0x64, ContextMenu: 0x65, NumpadEqual: 0x67,
};

const MODIFIER_KEY_BITS: Record<string, number> = {
  ControlLeft: 1, ControlRight: 1, ShiftLeft: 2, ShiftRight: 2,
  AltLeft: 4, AltRight: 4, MetaLeft: 8, MetaRight: 8,
};

function keyboardKeyLabel(usage: number) {
  return KEY_OPTIONS.find(([value]) => value === usage)?.[1] ?? `HID 0x${usage.toString(16).padStart(2, "0").toUpperCase()}`;
}

function keyboardBindingLabel(action: KeyboardAction) {
  const parts = MODIFIERS.filter(([bit]) => (action.modifiers & bit) !== 0).map(([, label]) => label);
  parts.push(keyboardKeyLabel(action.key));
  return parts.join(" + ");
}

function eventModifierBits(event: React.KeyboardEvent<HTMLInputElement>) {
  return (event.ctrlKey ? 1 : 0) | (event.shiftKey ? 2 : 0) | (event.altKey ? 4 : 0) | (event.metaKey ? 8 : 0);
}

export function validateButtonMappings(buttons: ButtonMapping[]): string | null {
  if (!buttons || buttons.length === 0) return null;
  const codes = buttons.map((mapping) => mapping.buttonCode).sort((a, b) => a - b);
  if (codes.length !== 5 || codes.some((code, index) => code !== index + 1)) return "按键映射必须完整覆盖 1..=5 且不重复";
  if (!buttons.some((mapping) => mapping.action.kind === "mouseButton" && mapping.action.code === 1)) return "至少保留一个左键";
  for (const mapping of buttons) {
    const action = mapping.action;
    if (action.kind === "mouseButton" && !MOUSE_CODES.some(([code]) => code === action.code)) return `按键 ${mapping.buttonCode} 的鼠标功能代码无效`;
    if (action.kind === "keyboard") {
      if (!Number.isInteger(action.key) || !KEY_OPTIONS.some(([code]) => code === action.key)) return `按键 ${mapping.buttonCode} 的键盘键码无效`;
      if (!Number.isInteger(action.modifiers) || action.modifiers < 0 || action.modifiers > 15) return `按键 ${mapping.buttonCode} 的修饰键掩码无效`;
    }
    if (action.kind === "consumer" && !CONSUMER_OPTIONS.some(([usage]) => usage === action.usage)) return `按键 ${mapping.buttonCode} 的多媒体用途码无效`;
    if (action.kind === "dpi") {
      if (!DPI_FUNCTIONS.some(([fn]) => fn === action.function)) return `按键 ${mapping.buttonCode} 的 DPI 功能无效`;
      if (action.function === 5 && !(action.stage && action.stage >= 1 && action.stage <= 6)) return `按键 ${mapping.buttonCode} 需要选择 1–6 的锁定阶段`;
    }
    if (action.kind === "profile" && !PROFILE_DIRECTIONS.some(([direction]) => direction === action.direction)) return `按键 ${mapping.buttonCode} 的配置切换方向无效`;
    if (action.kind === "macro") {
      if (![1, 2, 3].includes(action.mode) || ![1, 2, 3, 4].includes(action.slot)) return `按键 ${mapping.buttonCode} 的宏绑定模式或槽位无效`;
      if (action.mode === 1 && (!Number.isInteger(action.repeats) || action.repeats < 1 || action.repeats > 255)) return `按键 ${mapping.buttonCode} 的宏执行次数必须在 1..=255`;
    }
  }
  return null;
}

function defaultAction(kind: string, mouseCode: number): ButtonAction {
  switch (kind) {
    case "mouseButton": return { kind, code: mouseCode };
    case "keyboard": return { kind, modifiers: 0, key: 0x04 };
    case "consumer": return { kind, usage: 233 };
    case "dpi": return { kind, function: 6, stage: null };
    case "profile": return { kind, direction: 3 };
    case "macro": return { kind, mode: 1, slot: 1, repeats: 1 };
    default: return { kind: "disabled" };
  }
}

function actionKindLabel(action: ButtonAction): string {
  if (action.kind === "macro") return `槽位 ${action.slot}（执行方式 ${action.mode}）`;
  if (action.kind === "unknown") return `固件原始动作：类型 0x${action.typeCode.toString(16).padStart(2, "0").toUpperCase()}`;
  if (action.kind === "pollingRate") return `回报率功能：方向 ${action.direction}`;
  if (action.kind === "lod") return `LOD 功能：方向 ${action.direction}`;
  return "";
}

export function actionSummary(action: ButtonAction): string {
  switch (action.kind) {
    case "mouseButton":
      return MOUSE_CODES.find(([code]) => code === action.code)?.[1] ?? `鼠标代码 ${action.code}`;
    case "keyboard":
      return keyboardBindingLabel(action);
    case "consumer":
      return CONSUMER_OPTIONS.find(([usage]) => usage === action.usage)?.[1] ?? `快捷功能 0x${action.usage.toString(16).padStart(4, "0").toUpperCase()}`;
    case "dpi": {
      const label = DPI_FUNCTIONS.find(([fn]) => fn === action.function)?.[1] ?? `DPI 功能 ${action.function}`;
      return action.function === 5 ? `${label} · 阶段 ${action.stage ?? 1}` : label;
    }
    case "profile":
      return `配置切换 · ${PROFILE_DIRECTIONS.find(([direction]) => direction === action.direction)?.[1] ?? `方向 ${action.direction}`}`;
    case "macro": {
      const behavior = action.mode === 1 ? `执行 ${action.repeats} 次` : action.mode === 2 ? "按住重复" : action.mode === 3 ? "再次按下停止" : `模式 ${action.mode}`;
      return `宏 · ${behavior} · 槽 ${action.slot}`;
    }
    case "pollingRate":
      return `回报率功能 · 方向 ${action.direction}`;
    case "lod":
      return `LOD 功能 · 方向 ${action.direction}`;
    case "unknown":
      return `固件原始动作 · 0x${action.typeCode.toString(16).padStart(2, "0").toUpperCase()}`;
    default:
      return "禁用";
  }
}

type PickerView = "root" | "mouseMore" | "consumer" | "dpi" | "profile" | "macro";
type PickerState = { code: number; view: PickerView; draft?: ButtonAction; macroCountText?: string };

function mouseGlyphForCode(code: number): MouseButtonIconName | null {
  switch (code) {
    case 1: return "left";
    case 2: return "right";
    case 3: return "middle";
    case 4: return "forward";
    case 5: return "backward";
    default: return null;
  }
}

export function ButtonMapper({ buttons, onChange, disabled = false }: { buttons: ButtonMapping[]; onChange: (buttons: ButtonMapping[]) => void; disabled?: boolean }) {
  const [keyEditor, setKeyEditor] = useState<KeyEditorState | null>(null);
  const [picker, setPicker] = useState<PickerState | null>(null);
  const keyCaptureRef = useRef<HTMLInputElement>(null);
  const update = (buttonCode: number, action: ButtonAction) => {
    onChange(buttons.map((mapping) => (mapping.buttonCode === buttonCode ? { ...mapping, action } : mapping)));
  };
  const pickerMapping = picker ? buttons.find((mapping) => mapping.buttonCode === picker.code) : undefined;
  const macroCountValid = picker?.draft?.kind !== "macro"
    || picker.draft.mode !== 1
    || (Number.isInteger(picker.draft.repeats) && picker.draft.repeats >= 1 && picker.draft.repeats <= 255);
  const openPicker = (code: number) => {
    if (disabled) return;
    setPicker({ code, view: "root" });
  };
  const closePicker = () => setPicker(null);
  const chooseDirect = (action: ButtonAction) => {
    if (!picker) return;
    update(picker.code, action);
    closePicker();
  };
  const openDraftView = (view: Exclude<PickerView, "root" | "mouseMore">, fallback: ButtonAction, matching: ButtonAction["kind"]) => {
    if (!picker || !pickerMapping) return;
    const draft = pickerMapping.action.kind === matching ? { ...pickerMapping.action } : fallback;
    setPicker({ ...picker, view, draft, macroCountText: view === "macro" && draft.kind === "macro" ? String(draft.repeats) : undefined });
  };
  const confirmDraft = () => {
    if (!picker?.draft) return;
    if (picker.draft.kind === "macro") {
      if (picker.draft.mode === 1 && (!Number.isInteger(picker.draft.repeats) || picker.draft.repeats < 1 || picker.draft.repeats > 255)) return;
      // The firmware uses type 0x10 only for a fixed count. Hold/release and
      // press-again are governed by types 0x11/0x12 and carry no count byte.
      chooseDirect({ ...picker.draft, repeats: picker.draft.mode === 1 ? picker.draft.repeats : 1 });
      return;
    }
    chooseDirect(picker.draft);
  };
  const closeKeyEditor = () => setKeyEditor(null);
  const openKeyEditor = (buttonCode: number, existing?: KeyboardAction) => {
    if (disabled) return;
    setKeyEditor({
      code: buttonCode,
      draft: existing ? { ...existing } : { kind: "keyboard", modifiers: 0, key: 0x04 },
    });
  };
  const confirmKeyEditor = () => {
    if (!keyEditor) return;
    update(keyEditor.code, keyEditor.draft);
    closeKeyEditor();
  };
  useEffect(() => {
    if (disabled) {
      closeKeyEditor();
      closePicker();
    }
  }, [disabled]);
  useEffect(() => {
    if (!keyEditor) return;
    const frame = window.requestAnimationFrame(() => keyCaptureRef.current?.focus());
    return () => window.cancelAnimationFrame(frame);
  }, [keyEditor !== null]);
  const renderCurrentButton = (code: number) => {
    const mapping = buttons.find((entry) => entry.buttonCode === code);
    if (!mapping) return null;
    const summary = actionSummary(mapping.action);
    const side = LEFT_BUTTONS.includes(code) ? "is-left" : "is-right";
    const preserved = !EDITABLE_KINDS.has(mapping.action.kind);
    return (
      <button
        key={code}
        type="button"
        className={`button-current-row button-current-${code} ${side} ${preserved ? "is-preserved" : ""}`}
        data-button-code={code}
        data-action-kind={mapping.action.kind}
        title={`${BUTTON_LABELS[code] ?? `按键 ${code}`}：${summary}`}
        aria-label={`更改按键 ${code} ${BUTTON_LABELS[code] ?? ""}，当前映射：${summary}`}
        disabled={disabled}
        onClick={() => openPicker(code)}
      >
        <span className="button-current-number">{code}</span>
        <span className="button-current-copy">
          <small>{BUTTON_LABELS[code] ?? `按键 ${code}`}</small>
          <b>{summary}</b>
        </span>
        <ChevronRight className="button-current-chevron" size={14} aria-hidden="true" />
      </button>
    );
  };

  return (
    <section className="edit-card panel button-map-card">
      <div className="edit-card-head">
        <span className="edit-card-icon"><MousePointer2 size={19} /></span>
        <div>
          <h3>按键映射</h3>
          <p></p>
        </div>
        <span className="soft-chip button-count-chip">{buttons.length} 个按键</span>
      </div>
      {buttons.length === 0 ? (
        <div className="editor-note"><span>此配置暂无按键映射</span></div>
      ) : (
        <div className="button-map-stage">
          <div className="button-mouse-diagram">
            <span className="button-mouse-halo" />
            <img src="/brand/huan-hero.png" alt="" aria-hidden="true" />
            {[1, 2, 3, 4, 5].map((code) => (
              <button
                key={code}
                type="button"
                className={`button-hotspot hotspot-${code}`}
                aria-label={`更改按键 ${code} ${BUTTON_LABELS[code] ?? ""}`}
                disabled={disabled}
                onClick={() => openPicker(code)}
              >
                {code}
              </button>
            ))}
          </div>
          <div className="button-current-left" aria-label="鼠标左侧按键映射">
            {LEFT_BUTTONS.map(renderCurrentButton)}
          </div>
          <div className="button-current-right" aria-label="鼠标右侧按键映射">
            {RIGHT_BUTTONS.map(renderCurrentButton)}
          </div>
        </div>
      )}

      <Modal
        open={picker !== null}
        title="更改按键映射"
        size="md"
        onClose={closePicker}
        footer={picker ? (
          picker.view === "root" || picker.view === "mouseMore" ? (
            <Button variant="secondary" onClick={closePicker}>{picker.view === "mouseMore" ? "返回" : "取消"}</Button>
          ) : (
            <>
              <Button variant="secondary" icon={<ChevronLeft size={15} />} onClick={() => setPicker({ code: picker.code, view: "root" })}>返回</Button>
              <Button variant="primary" icon={<Check size={15} />} onClick={confirmDraft} disabled={!macroCountValid}>确认</Button>
            </>
          )
        ) : undefined}
      >
        {picker && pickerMapping && (
          <div className="button-picker">
            <div className="button-picker-current">
              <span className="button-current-number">{picker.code}</span>
              <div>
                <small>{BUTTON_LABELS[picker.code] ?? `按键 ${picker.code}`} · 当前映射</small>
                <strong>{actionSummary(pickerMapping.action)}</strong>
              </div>
              {!EDITABLE_KINDS.has(pickerMapping.action.kind) && <em>只读保留</em>}
            </div>

            {picker.view === "root" && (
              <>
                <div className="button-picker-section">
                  <div className="button-picker-heading">
                    <b>鼠标按键</b>
                    <small>点击直接更改</small>
                  </div>
                  <div className="button-target-grid button-target-grid-mouse">
                    {BASIC_MOUSE_CODES.map(([value, label]) => {
                      const selected = pickerMapping.action.kind === "mouseButton" && pickerMapping.action.code === value;
                      return (
                        <button
                          key={value}
                          type="button"
                          className={`button-target-card ${selected ? "is-current" : ""}`}
                          aria-pressed={selected}
                          onClick={() => chooseDirect({ kind: "mouseButton", code: value })}
                        >
                          {mouseGlyphForCode(value)
                            ? <MouseButtonIcon button={mouseGlyphForCode(value)!} size={23} />
                            : <MousePointer2 size={18} />}
                          <span>{label}</span>
                          {selected && <Check size={13} />}
                        </button>
                      );
                    })}
                  </div>
                  <button type="button" className="button-target-row" onClick={() => setPicker({ ...picker, view: "mouseMore" })}>
                    <span className="button-target-icon"><SlidersHorizontal size={17} /></span>
                    <span><b>滚动、DPI 等鼠标功能</b><small>滚轮、DPI、回报率、LOD 与扩展按键</small></span>
                    <ChevronRight size={15} />
                  </button>
                </div>

                <div className="button-picker-section">
                  <div className="button-picker-heading"><b>更多按键</b></div>
                  <div className="button-target-list">
                    <button
                      type="button"
                      className={`button-target-row ${pickerMapping.action.kind === "keyboard" ? "is-current" : ""}`}
                      onClick={() => {
                        const code = picker.code;
                        const existing = pickerMapping.action.kind === "keyboard" ? pickerMapping.action : undefined;
                        setPicker(null);
                        openKeyEditor(code, existing);
                      }}
                    >
                      <span className="button-target-icon"><Keyboard size={17} /></span>
                      <span><b>键盘按键</b><small>打开键码编辑，直接按下组合键</small></span>
                      <ChevronRight size={15} />
                    </button>
                    <button
                      type="button"
                      className={`button-target-row ${pickerMapping.action.kind === "consumer" ? "is-current" : ""}`}
                      onClick={() => openDraftView("consumer", defaultAction("consumer", picker.code), "consumer")}
                    >
                      <span className="button-target-icon"><SlidersHorizontal size={17} /></span>
                      <span><b>多媒体与快捷功能</b><small>音量、播放控制、浏览器与系统快捷操作</small></span>
                      <ChevronRight size={15} />
                    </button>
                    <button
                      type="button"
                      className={`button-target-row ${pickerMapping.action.kind === "dpi" ? "is-current" : ""}`}
                      onClick={() => openDraftView("dpi", defaultAction("dpi", picker.code), "dpi")}
                    >
                      <span className="button-target-icon"><SlidersHorizontal size={17} /></span>
                      <span><b>DPI 功能</b><small>增减 DPI、切换阶段或锁定到指定阶段</small></span>
                      <ChevronRight size={15} />
                    </button>
                    <button
                      type="button"
                      className={`button-target-row ${pickerMapping.action.kind === "profile" ? "is-current" : ""}`}
                      onClick={() => openDraftView("profile", defaultAction("profile", picker.code), "profile")}
                    >
                      <span className="button-target-icon"><SlidersHorizontal size={17} /></span>
                      <span><b>板载配置切换</b><small>切换上一档、下一档或循环切换</small></span>
                      <ChevronRight size={15} />
                    </button>
                    <button
                      type="button"
                      className={`button-target-row ${pickerMapping.action.kind === "macro" ? "is-current" : ""}`}
                      onClick={() => openDraftView("macro", defaultAction("macro", picker.code), "macro")}
                    >
                      <span className="button-target-icon"><SlidersHorizontal size={17} /></span>
                      <span><b>宏绑定</b><small>固定次数、按住重复或再次按下停止</small></span>
                      <ChevronRight size={15} />
                    </button>
                    <button
                      type="button"
                      className={`button-target-row ${pickerMapping.action.kind === "disabled" ? "is-current" : ""}`}
                      onClick={() => chooseDirect({ kind: "disabled" })}
                    >
                      <span className="button-target-icon"><Ban size={17} /></span>
                      <span><b>禁用按键</b><small>按下该物理按键时不执行任何动作</small></span>
                      {pickerMapping.action.kind === "disabled" ? <Check size={15} /> : <ChevronRight size={15} />}
                    </button>
                  </div>
                </div>
                {!EDITABLE_KINDS.has(pickerMapping.action.kind) && (
                  <div className="button-picker-note">当前动作按固件原始数据只读保留；选择其它目标并确认后才会替换。</div>
                )}
              </>
            )}

            {picker.view === "mouseMore" && (
              <div className="button-picker-section">
                <div className="button-picker-heading">
                  <b>滚动、DPI 等鼠标功能</b>
                  <small>点击直接更改</small>
                </div>
                <div className="button-picker-options">
                  {EXTRA_MOUSE_CODES.map(([value, label]) => {
                    const selected = pickerMapping.action.kind === "mouseButton" && pickerMapping.action.code === value;
                    return (
                      <button
                        key={value}
                        type="button"
                        className={`button-picker-option ${selected ? "is-current" : ""}`}
                        aria-pressed={selected}
                        onClick={() => chooseDirect({ kind: "mouseButton", code: value })}
                      >
                        <span>{label}</span>
                        {selected && <Check size={14} />}
                      </button>
                    );
                  })}
                </div>
              </div>
            )}

            {picker.view === "consumer" && picker.draft?.kind === "consumer" && (
              <div className="button-picker-section">
                <div className="button-picker-heading">
                  <b>多媒体与快捷功能</b>
                  <small>选择后按确认写入</small>
                </div>
                <div className="button-picker-options button-picker-options-two">
                  {CONSUMER_OPTIONS.map(([usage, label]) => (
                    <button
                      key={usage}
                      type="button"
                      className={`button-picker-option ${picker.draft?.kind === "consumer" && picker.draft.usage === usage ? "is-picked" : ""}`}
                      aria-pressed={picker.draft?.kind === "consumer" && picker.draft.usage === usage}
                      onClick={() => setPicker({ ...picker, draft: { kind: "consumer", usage } })}
                    >
                      <span>{label}</span>
                      {picker.draft?.kind === "consumer" && picker.draft.usage === usage && <Check size={14} />}
                    </button>
                  ))}
                </div>
              </div>
            )}

            {picker.view === "dpi" && picker.draft?.kind === "dpi" && (
              <div className="button-picker-section">
                <div className="button-picker-heading">
                  <b>DPI 功能</b>
                  <small>选择功能与参数</small>
                </div>
                <div className="button-picker-options button-picker-options-two">
                  {DPI_FUNCTIONS.map(([fn, label]) => (
                    <button
                      key={fn}
                      type="button"
                      className={`button-picker-option ${picker.draft?.kind === "dpi" && picker.draft.function === fn ? "is-picked" : ""}`}
                      aria-pressed={picker.draft?.kind === "dpi" && picker.draft.function === fn}
                      onClick={() => setPicker({ ...picker, draft: { kind: "dpi", function: fn, stage: fn === 5 ? (picker.draft?.kind === "dpi" ? picker.draft.stage ?? 1 : 1) : null } })}
                    >
                      <span>{label}</span>
                      {picker.draft?.kind === "dpi" && picker.draft.function === fn && <Check size={14} />}
                    </button>
                  ))}
                </div>
                {picker.draft.function === 5 && (
                  <div className="button-picker-parameter">
                    <span>锁定阶段</span>
                    <div className="button-stage-choices">
                      {[1, 2, 3, 4, 5, 6].map((stage) => (
                        <button
                          key={stage}
                          type="button"
                          className={picker.draft?.kind === "dpi" && picker.draft.stage === stage ? "is-picked" : ""}
                          aria-label={`锁定 DPI 阶段 ${stage}`}
                          aria-pressed={picker.draft?.kind === "dpi" && picker.draft.stage === stage}
                          onClick={() => setPicker({ ...picker, draft: { kind: "dpi", function: 5, stage } })}
                        >
                          {stage}
                        </button>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            )}

            {picker.view === "profile" && picker.draft?.kind === "profile" && (
              <div className="button-picker-section">
                <div className="button-picker-heading">
                  <b>板载配置切换</b>
                  <small>选择切换方向</small>
                </div>
                <div className="button-picker-options button-picker-options-two">
                  {PROFILE_DIRECTIONS.map(([direction, label]) => (
                    <button
                      key={direction}
                      type="button"
                      className={`button-picker-option ${picker.draft?.kind === "profile" && picker.draft.direction === direction ? "is-picked" : ""}`}
                      aria-pressed={picker.draft?.kind === "profile" && picker.draft.direction === direction}
                      onClick={() => setPicker({ ...picker, draft: { kind: "profile", direction } })}
                    >
                      <span>{label}</span>
                      {picker.draft?.kind === "profile" && picker.draft.direction === direction && <Check size={14} />}
                    </button>
                  ))}
                </div>
              </div>
            )}

            {picker.view === "macro" && picker.draft?.kind === "macro" && (
              <div className="button-picker-section button-macro-picker">
                <div className="button-picker-heading">
                  <b>宏指令</b>
                  <small>执行方式、宏槽位与次数</small>
                </div>
                <label className="button-picker-field">
                  <span>执行方式</span>
                  <select
                    aria-label="宏绑定模式"
                    value={picker.draft.mode}
                    onChange={(event) => {
                      if (picker.draft?.kind !== "macro") return;
                      const mode = Number(event.target.value);
                      setPicker({ ...picker, macroCountText: picker.macroCountText ?? String(picker.draft.repeats), draft: { ...picker.draft, mode } });
                    }}
                  >
                    <option value={1}>宏执行N次</option>
                    <option value={2}>宏执行直至按键释放</option>
                    <option value={3}>宏执行直至按键再次被按下</option>
                  </select>
                </label>
                <label className="button-picker-field">
                  <span>宏槽位</span>
                  <select
                    aria-label="宏槽位"
                    value={picker.draft.slot}
                    onChange={(event) => {
                      if (picker.draft?.kind !== "macro") return;
                      setPicker({ ...picker, draft: { ...picker.draft, slot: Number(event.target.value) } });
                    }}
                  >
                    {[1, 2, 3, 4].map((slot) => <option key={slot} value={slot}>宏槽 {slot}</option>)}
                  </select>
                </label>
                <label className={`button-picker-field ${picker.draft.mode !== 1 ? "is-disabled" : ""}`}>
                  <span>宏执行次数</span>
                  <input
                    type="text"
                    inputMode="numeric"
                    pattern="[0-9]*"
                    maxLength={3}
                    aria-label="宏执行次数"
                    aria-invalid={picker.draft.mode === 1 && !macroCountValid}
                    value={picker.macroCountText ?? String(picker.draft.repeats)}
                    disabled={picker.draft.mode !== 1}
                    onChange={(event) => {
                      if (picker.draft?.kind !== "macro") return;
                      const digits = event.target.value.replace(/\D/g, "").slice(0, 3);
                      setPicker({ ...picker, macroCountText: digits, draft: { ...picker.draft, repeats: digits === "" ? 0 : Number(digits) } });
                    }}
                  />
                </label>
                {picker.draft.mode === 1 && !macroCountValid && (
                  <p className="button-picker-error" role="alert">请输入 1–255 的整数作为宏执行次数。</p>
                )}
                {picker.draft.mode !== 1 && (
                  <p className="button-picker-note">
                    {picker.draft.mode === 2
                      ? "按住按键期间重复执行，松开按键即停止；固件使用类型 0x11，不写入次数。"
                      : "第一次按下开始执行，再次按下同一按键停止；固件使用类型 0x12，不写入次数。"}
                  </p>
                )}
              </div>
            )}
          </div>
        )}
      </Modal>

      <Modal
        open={keyEditor !== null}
        title="键码编辑"
        size="sm"
        onClose={closeKeyEditor}
        footer={(
          <>
            <Button variant="secondary" onClick={closeKeyEditor}>取消</Button>
            <Button variant="primary" onClick={confirmKeyEditor}>确认</Button>
          </>
        )}
      >
        {keyEditor && (
          <div className="key-editor-dialog">
            <label className="key-capture-field">
              <span>键码输入</span>
              <input
                ref={keyCaptureRef}
                className="key-capture-input"
                aria-label="键码编辑输入"
                value={keyboardKeyLabel(keyEditor.draft.key)}
                readOnly
                onKeyDown={(event) => {
                  if (event.key === "Escape") return;
                  const modifierBit = MODIFIER_KEY_BITS[event.code];
                  if (modifierBit) {
                    event.preventDefault();
                    setKeyEditor((current) => current ? { ...current, draft: { ...current.draft, modifiers: current.draft.modifiers | modifierBit } } : current);
                    return;
                  }
                  const usage = HID_USAGE_BY_CODE[event.code];
                  if (usage === undefined) return;
                  event.preventDefault();
                  event.stopPropagation();
                  const heldModifiers = eventModifierBits(event);
                  setKeyEditor((current) => current ? { ...current, draft: { ...current.draft, key: usage, modifiers: current.draft.modifiers | heldModifiers } } : current);
                }}
              />
              <small>点击输入框后直接按下键盘按键，修饰键会自动勾选；也可以手动选择。</small>
            </label>
            <div className="key-modifier-list" role="group" aria-label="键码编辑修饰键">
              {MODIFIERS.map(([bit, label]) => (
                <label key={bit} className="key-modifier-option">
                  <input
                    type="checkbox"
                    aria-label={`按键 ${keyEditor.code} 修饰键 ${label}`}
                    checked={(keyEditor.draft.modifiers & bit) !== 0}
                    onChange={(event) => {
                      const checked = event.target.checked;
                      setKeyEditor((current) => current ? { ...current, draft: { ...current.draft, modifiers: checked ? current.draft.modifiers | bit : current.draft.modifiers & ~bit } } : current);
                    }}
                  />
                  <span>{label.toUpperCase()}</span>
                </label>
              ))}
            </div>
            <label className="key-code-fallback">
              <span>键码选择</span>
              <select
                aria-label={`按键 ${keyEditor.code} 键盘键码`}
                value={keyEditor.draft.key}
                onChange={(event) => setKeyEditor((current) => current ? { ...current, draft: { ...current.draft, key: Number(event.target.value) } } : current)}
              >
                {!KEY_OPTIONS.some(([value]) => value === keyEditor.draft.key) && <option value={keyEditor.draft.key}>{keyboardKeyLabel(keyEditor.draft.key)}</option>}
                {KEY_OPTIONS.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
              </select>
            </label>
          </div>
        )}
      </Modal>
    </section>
  );
}
