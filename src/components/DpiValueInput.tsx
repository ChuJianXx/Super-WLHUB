import { useEffect, useRef, useState } from "react";
import { useToast } from "./ui";

/** Keep incomplete typing outside the profile that other controls auto-save. */
export function DpiValueInput({
  value,
  disabled,
  label,
  minDpi = 50,
  maxDpi = 30000,
  dpiStep = 50,
  clampBelowMin = true,
  onCommit,
}: {
  value: number;
  disabled: boolean;
  label: string;
  minDpi?: number;
  maxDpi?: number;
  dpiStep?: number;
  /** WLMouse models accept 1..maxDpi and round up to the model floor; models
   *  with an explicit floor (Scyrox V6S 100..50000, step 1) reject below-min. */
  clampBelowMin?: boolean;
  onCommit: (value: number) => void;
}) {
  const { notify } = useToast();
  const [text, setText] = useState(String(value));
  const [invalid, setInvalid] = useState(false);
  const editing = useRef(false);
  const hint = "输入完成后按回车或离开输入框保存，Esc 取消";
  const lowerBound = clampBelowMin ? 1 : minDpi;

  useEffect(() => {
    if (!editing.current) {
      setText(String(value));
      setInvalid(false);
    }
  }, [value]);

  const cancel = () => {
    editing.current = false;
    setText(String(value));
    setInvalid(false);
  };

  const commit = () => {
    if (disabled) {
      cancel();
      return;
    }
    const trimmed = text.trim();
    const entered = Number(trimmed);
    if (!/^\d+$/.test(trimmed) || !Number.isInteger(entered) || entered < lowerBound || entered > maxDpi) {
      setInvalid(true);
      if (!invalid) notify(`${label} 请输入 ${lowerBound}–${maxDpi} 之间的整数`, "error");
      return;
    }
    const steppedMax = minDpi + Math.floor((maxDpi - minDpi) / dpiStep) * dpiStep;
    const next = Math.min(steppedMax, Math.max(minDpi, minDpi + Math.round((entered - minDpi) / dpiStep) * dpiStep));
    editing.current = false;
    setText(String(next));
    setInvalid(false);
    if (next !== value) onCommit(next);
  };

  return (
    <input
      type="number"
      inputMode="numeric"
      min={minDpi}
      max={maxDpi}
      step={dpiStep}
      disabled={disabled}
      value={text}
      aria-label={label}
      aria-invalid={invalid || undefined}
      title={invalid ? `请输入 ${lowerBound}–${maxDpi} 之间的整数` : `${hint}，提交时按设备的 ${dpiStep} DPI 步进取值`}
      onFocus={() => { editing.current = true; }}
      onChange={(event) => {
        editing.current = true;
        setText(event.target.value);
        setInvalid(false);
      }}
      onBlur={commit}
      onKeyDown={(event) => {
        if (event.nativeEvent.isComposing) return;
        if (event.key === "Escape") {
          event.preventDefault();
          event.stopPropagation();
          cancel();
          return;
        }
        if (event.key !== "Enter") return;
        event.preventDefault();
        if (event.repeat || disabled) return;
        commit();
      }}
    />
  );
}
