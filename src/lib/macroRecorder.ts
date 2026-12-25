import type { MacroMouseButton, MacroStep } from "../types";

export type RecordDelayMode = "actual" | "fixed" | "none";

export type RecordedKey =
  | { kind: "key"; key: number }
  | { kind: "modifier"; modifier: number };

/** Browser KeyboardEvent.code -> HUAN HID keyboard usage or modifier mask. */
const HID_BY_CODE: Record<string, number> = {
  ...Object.fromEntries(Array.from({ length: 26 }, (_, index) => [`Key${String.fromCharCode(65 + index)}`, 0x04 + index])),
  Digit1: 0x1e, Digit2: 0x1f, Digit3: 0x20, Digit4: 0x21, Digit5: 0x22,
  Digit6: 0x23, Digit7: 0x24, Digit8: 0x25, Digit9: 0x26, Digit0: 0x27,
  Enter: 0x28, Escape: 0x29, Backspace: 0x2a, Tab: 0x2b, Space: 0x2c,
  Minus: 0x2d, Equal: 0x2e, BracketLeft: 0x2f, BracketRight: 0x30, Backslash: 0x31,
  Semicolon: 0x33, Quote: 0x34, Backquote: 0x35, Comma: 0x36, Period: 0x37, Slash: 0x38,
  CapsLock: 0x39,
  ...Object.fromEntries(Array.from({ length: 12 }, (_, index) => [`F${index + 1}`, 0x3a + index])),
  ...Object.fromEntries(Array.from({ length: 12 }, (_, index) => [`F${index + 13}`, 0x68 + index])),
  PrintScreen: 0x46, ScrollLock: 0x47, Pause: 0x48, Insert: 0x49, Home: 0x4a,
  PageUp: 0x4b, Delete: 0x4c, End: 0x4d, PageDown: 0x4e,
  ArrowRight: 0x4f, ArrowLeft: 0x50, ArrowDown: 0x51, ArrowUp: 0x52,
  NumLock: 0x53, NumpadDivide: 0x54, NumpadMultiply: 0x55, NumpadSubtract: 0x56,
  NumpadAdd: 0x57, NumpadEnter: 0x58,
  Numpad1: 0x59, Numpad2: 0x5a, Numpad3: 0x5b, Numpad4: 0x5c, Numpad5: 0x5d,
  Numpad6: 0x5e, Numpad7: 0x5f, Numpad8: 0x60, Numpad9: 0x61, Numpad0: 0x62,
  NumpadDecimal: 0x63, IntlBackslash: 0x64, ContextMenu: 0x65, NumpadEqual: 0x67,
};

/** Official left/right modifier mask values used by macro opcodes 9/10. */
const MODIFIER_BY_CODE: Record<string, number> = {
  ControlLeft: 1, ShiftLeft: 2, AltLeft: 4, MetaLeft: 8, OSLeft: 8,
  ControlRight: 16, ShiftRight: 32, AltRight: 64, MetaRight: 128, OSRight: 128,
};

export function keyEventToMacro(code: string): RecordedKey | null {
  const modifier = MODIFIER_BY_CODE[code];
  if (modifier) return { kind: "modifier", modifier };
  const key = HID_BY_CODE[code];
  return key ? { kind: "key", key } : null;
}

/** Browser MouseEvent.button values 0..4 -> official macro mouse buttons. */
export function mouseButtonToMacro(button: number): MacroMouseButton | null {
  if (button === 0) return "left";
  if (button === 1) return "middle";
  if (button === 2) return "right";
  if (button === 3) return "backward";
  if (button === 4) return "forward";
  return null;
}

/** Official "record delay / fixed delay / no delay" strategy for a gap. */
export function recordingDelay(mode: RecordDelayMode, elapsedMs: number, fixedMs: number): MacroStep | null {
  if (mode === "none") return null;
  const raw = mode === "fixed" ? fixedMs : elapsedMs;
  if (!Number.isFinite(raw)) return { kind: "delay", ms: 1 };
  return { kind: "delay", ms: Math.min(60_000, Math.max(1, Math.round(raw))) };
}
