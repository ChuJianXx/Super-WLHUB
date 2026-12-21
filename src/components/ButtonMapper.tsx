import { ChevronDown, Keyboard, MousePointer2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { ButtonAction, ButtonMapping } from "../types";
import { Button, Modal } from "./ui";

const BUTTON_LABELS: Record<number, string> = {
  1: "左键",
  2: "右键",
  3: "中键（滚轮按下）",
  4: "后退侧键",
  5: "前进侧键",
};

const MOUSE_CODES: [number, string][] = [
  [1, "左键"], [2, "右键"], [3, "中键"], [4, "后退"], [5, "前进"],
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

const MAIN_KINDS: [string, string][] = [
  ["mouseButton", "鼠标按键"],
  ["keyboard", "键盘按键"],
  ["consumer", "快捷功能"],
  ["dpi", "DPI 功能"],
  ["profile", "板载配置切换"],
  ["macro", "宏绑定"],
  ["disabled", "禁用按键"],
];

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
    if (action.kind === "keyboard" && !action.key) return `按键 ${mapping.buttonCode} 缺少键盘键码`;
    if (action.kind === "consumer" && !CONSUMER_OPTIONS.some(([usage]) => usage === action.usage)) return `按键 ${mapping.buttonCode} 的多媒体用途码无效`;
    if (action.kind === "dpi") {
      if (!DPI_FUNCTIONS.some(([fn]) => fn === action.function)) return `按键 ${mapping.buttonCode} 的 DPI 功能无效`;
      if (action.function === 5 && !(action.stage && action.stage >= 1 && action.stage <= 6)) return `按键 ${mapping.buttonCode} 需要选择 1–6 的锁定阶段`;
    }
    if (action.kind === "profile" && !PROFILE_DIRECTIONS.some(([direction]) => direction === action.direction)) return `按键 ${mapping.buttonCode} 的配置切换方向无效`;
    if (action.kind === "macro") {
      if (![1, 2, 3].includes(action.mode) || ![1, 2, 3, 4].includes(action.slot)) return `按键 ${mapping.buttonCode} 的宏绑定模式或槽位无效`;
      if (action.mode === 1 && (!Number.isInteger(action.repeats) || action.repeats < 1 || action.repeats > 255)) return `按键 ${mapping.buttonCode} 的宏循环次数必须在 1..=255`;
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
  if (action.kind === "macro") return `宏绑定：槽位 ${action.slot}（模式 ${action.mode}）`;
  if (action.kind === "unknown") return `固件原始动作：类型 0x${action.typeCode.toString(16).padStart(2, "0").toUpperCase()}`;
  if (action.kind === "pollingRate") return `回报率功能：方向 ${action.direction}`;
  if (action.kind === "lod") return `LOD 功能：方向 ${action.direction}`;
  return "";
}

export function ButtonMapper({ buttons, onChange, disabled = false }: { buttons: ButtonMapping[]; onChange: (buttons: ButtonMapping[]) => void; disabled?: boolean }) {
  const [keyEditor, setKeyEditor] = useState<KeyEditorState | null>(null);
  const keyCaptureRef = useRef<HTMLInputElement>(null);
  const update = (buttonCode: number, action: ButtonAction) => {
    onChange(buttons.map((mapping) => (mapping.buttonCode === buttonCode ? { ...mapping, action } : mapping)));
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
    if (disabled) closeKeyEditor();
  }, [disabled]);
  useEffect(() => {
    if (!keyEditor) return;
    const frame = window.requestAnimationFrame(() => keyCaptureRef.current?.focus());
    return () => window.cancelAnimationFrame(frame);
  }, [keyEditor !== null]);
  return (
    <section className="edit-card panel button-map-card">
      <div className="edit-card-head">
        <span className="edit-card-icon"><MousePointer2 size={19} /></span>
        <div>
          <h3>按键映射</h3>
          <p>点击对应按键设置功能</p>
        </div>
        <span className="soft-chip button-count-chip">{buttons.length} 个按键</span>
      </div>
      {buttons.length === 0 ? (
        <div className="editor-note"><span>此配置暂无按键映射</span></div>
      ) : (
        <div className="button-map-stage">
          <div className="button-mouse-diagram" aria-hidden="true">
            <span className="button-mouse-halo" />
            <img src="/brand/huan-hero.png" alt="" />
            <span className="button-hotspot hotspot-1">1</span>
            <span className="button-hotspot hotspot-2">2</span>
            <span className="button-hotspot hotspot-3">3</span>
            <span className="button-hotspot hotspot-4">4</span>
            <span className="button-hotspot hotspot-5">5</span>
          </div>
          <div className="button-map-list">
          {buttons.map((mapping) => {
            const { action } = mapping;
            const code = mapping.buttonCode;
            const isOriginalOnly = !MAIN_KINDS.some(([kind]) => kind === action.kind);
            const mouseCode = action.kind === "mouseButton" ? action.code : code;
            return (
              <div className="button-map-row" key={code} data-button-code={code}>
                <div className="button-map-name">
                  <b>{BUTTON_LABELS[code] ?? `按键 ${code}`}</b>
                  <small>按键 {code}</small>
                </div>
                <div className="button-map-fields">
                  <label className="button-field">
                    <span>动作</span>
                    <select
                      aria-label={`按键 ${code} 功能类型`}
                      value={action.kind}
                      disabled={disabled}
                      onChange={(event) => {
                        const kind = event.target.value;
                        if (kind === "keyboard") {
                          openKeyEditor(code, action.kind === "keyboard" ? action : undefined);
                          return;
                        }
                        update(code, defaultAction(kind, mouseCode));
                      }}
                    >
                      {isOriginalOnly && <option value={action.kind}>{actionKindLabel(action)}</option>}
                      {MAIN_KINDS.map(([kind, label]) => <option key={kind} value={kind}>{label}</option>)}
                    </select>
                  </label>
                  {action.kind === "mouseButton" && (
                    <label className="button-field">
                      <span>鼠标功能</span>
                      <select aria-label={`按键 ${code} 鼠标功能`} value={action.code} disabled={disabled} onChange={(event) => update(code, { kind: "mouseButton", code: Number(event.target.value) })}>
                        {MOUSE_CODES.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
                      </select>
                    </label>
                  )}
                  {action.kind === "keyboard" && (
                    <div className="button-field">
                      <span>键盘组合</span>
                      <button
                        type="button"
                        className="button-key-picker"
                        aria-label={`编辑按键 ${code} 键盘组合`}
                        disabled={disabled}
                        onClick={() => openKeyEditor(code, action)}
                      >
                        <Keyboard size={13} />
                        <b>{keyboardBindingLabel(action)}</b>
                        <ChevronDown size={12} />
                      </button>
                    </div>
                  )}
                  {action.kind === "consumer" && (
                    <label className="button-field">
                      <span>快捷功能</span>
                      <select aria-label={`按键 ${code} 多媒体功能`} value={action.usage} disabled={disabled} onChange={(event) => update(code, { kind: "consumer", usage: Number(event.target.value) })}>
                        {!CONSUMER_OPTIONS.some(([value]) => value === action.usage) && <option value={action.usage}>用途 0x{action.usage.toString(16).padStart(4, "0").toUpperCase()}</option>}
                        {CONSUMER_OPTIONS.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
                      </select>
                    </label>
                  )}
                  {action.kind === "dpi" && (
                    <>
                      <label className="button-field">
                        <span>DPI 功能</span>
                        <select
                          aria-label={`按键 ${code} DPI 功能`}
                          value={action.function}
                          disabled={disabled}
                          onChange={(event) => {
                            const fn = Number(event.target.value);
                            update(code, { kind: "dpi", function: fn, stage: fn === 5 ? action.stage ?? 1 : null });
                          }}
                        >
                          {DPI_FUNCTIONS.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
                        </select>
                      </label>
                      {action.function === 5 && (
                        <label className="button-field">
                          <span>锁定阶段</span>
                          <select aria-label={`按键 ${code} 锁定 DPI 阶段`} value={action.stage ?? 1} disabled={disabled} onChange={(event) => update(code, { ...action, stage: Number(event.target.value) })}>
                            {[1, 2, 3, 4, 5, 6].map((stage) => <option key={stage} value={stage}>阶段 {stage}</option>)}
                          </select>
                        </label>
                      )}
                    </>
                  )}
                  {action.kind === "profile" && (
                    <label className="button-field">
                      <span>配置切换</span>
                      <select aria-label={`按键 ${code} 配置切换方向`} value={action.direction} disabled={disabled} onChange={(event) => update(code, { kind: "profile", direction: Number(event.target.value) })}>
                        {PROFILE_DIRECTIONS.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
                      </select>
                    </label>
                  )}
                  {action.kind === "macro" && (
                    <>
                      <label className="button-field">
                        <span>宏绑定模式</span>
                        <select
                          aria-label={`按键 ${code} 宏绑定模式`}
                          value={action.mode}
                          disabled={disabled}
                          onChange={(event) => {
                            const mode = Number(event.target.value);
                            update(code, { kind: "macro", mode, slot: action.slot, repeats: mode === 1 ? Math.max(1, action.repeats) : 1 });
                          }}
                        >
                          <option value={1}>宏 I（可设循环次数）</option>
                          <option value={2}>宏 II（单次播放）</option>
                          <option value={3}>宏 III（单次播放）</option>
                        </select>
                      </label>
                      <label className="button-field">
                        <span>宏槽位</span>
                        <select aria-label={`按键 ${code} 宏槽位`} value={action.slot} disabled={disabled} onChange={(event) => update(code, { ...action, slot: Number(event.target.value) })}>
                          {[1, 2, 3, 4].map((slot) => <option key={slot} value={slot}>宏槽 {slot}</option>)}
                        </select>
                      </label>
                      {action.mode === 1 && (
                        <label className="button-field">
                          <span>循环次数</span>
                          <select aria-label={`按键 ${code} 宏循环次数`} value={action.repeats} disabled={disabled} onChange={(event) => update(code, { ...action, repeats: Number(event.target.value) })}>
                            {[1, 2, 3, 4, 5, 8, 10, 16, 32].map((count) => <option key={count} value={count}>{count} 次</option>)}
                            {![1, 2, 3, 4, 5, 8, 10, 16, 32].includes(action.repeats) && <option value={action.repeats}>{action.repeats} 次</option>}
                          </select>
                        </label>
                      )}
                    </>
                  )}
                  {action.kind === "disabled" && <span className="button-map-summary">此物理按键不执行任何操作</span>}
                  {isOriginalOnly && <span className="button-map-summary is-preserved">当前动作只读保留；切换到其他动作前不会写回原始数据。</span>}
                </div>
              </div>
            );
          })}
          </div>
        </div>
      )}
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
