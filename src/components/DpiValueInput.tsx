import { useEffect, useRef, useState } from "react";
import { useToast } from "./ui";

/** Keep incomplete typing outside the profile that other controls auto-save. */
export function DpiValueInput({
  value,
  disabled,
  label,
  maxDpi = 30000,
  onCommit,
}: {
  value: number;
  disabled: boolean;
  label: string;
  maxDpi?: number;
  onCommit: (value: number) => void;
}) {
  const { notify } = useToast();
  const [text, setText] = useState(String(value));
  const [invalid, setInvalid] = useState(false);
  const editing = useRef(false);
  const hint = "输入完成后按回车或离开输入框保存，Esc 取消";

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
    if (!/^\d+$/.test(trimmed) || !Number.isInteger(entered) || entered < 1 || entered > maxDpi) {
      setInvalid(true);
      if (!invalid) notify(`${label} 请输入 1–${maxDpi} 之间的整数`, "error");
      return;
    }
    const steppedMax = Math.max(50, Math.floor(maxDpi / 50) * 50);
    const next = Math.min(steppedMax, Math.max(50, Math.round(entered / 50) * 50));
    editing.current = false;
    setText(String(next));
    setInvalid(false);
    if (next !== value) onCommit(next);
  };

  return (
    <input
      type="number"
      inputMode="numeric"
      min={1}
      max={maxDpi}
      step={1}
      disabled={disabled}
      value={text}
      aria-label={label}
      aria-invalid={invalid || undefined}
      title={invalid ? `请输入 1–${maxDpi} 之间的整数` : `${hint}，提交时按设备的 50 步进取值`}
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
