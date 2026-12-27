import { useEffect, useRef, useState } from "react";
import { Check, Plus, Trash2 } from "lucide-react";
import type { BeastXv2ProfileSettings } from "../types";
import { Button, Modal } from "./ui";

type Point = BeastXv2ProfileSettings["dynamicDpi"]["points"][number];

export function BeastXv2CurveDialog({
  open,
  curve,
  onClose,
  onApply,
}: {
  open: boolean;
  curve: BeastXv2ProfileSettings["dynamicDpi"];
  onClose: () => void;
  onApply: (points: Point[]) => void;
}) {
  const [rows, setRows] = useState<Array<{ speed: string; ratio: string }>>([]);
  const [error, setError] = useState<string | null>(null);
  const wasOpenRef = useRef(false);

  useEffect(() => {
    const opening = open && !wasOpenRef.current;
    wasOpenRef.current = open;
    if (!opening) return;
    setRows(curve.points.map((point) => ({ speed: String(point.speed), ratio: (point.ratioHundredths / 100).toFixed(2) })));
    setError(null);
  }, [open, curve]);

  const update = (index: number, part: { speed?: string; ratio?: string }) => {
    setRows((current) => current.map((row, rowIndex) => rowIndex === index ? { ...row, ...part } : row));
    setError(null);
  };

  const apply = () => {
    if (rows.length === 0 || rows.length > 12) {
      setError("动态 DPI 曲线须包含 1–12 个速度点");
      return;
    }
    const points: Point[] = [];
    for (let index = 0; index < rows.length; index += 1) {
      const speedText = rows[index].speed.trim();
      const ratioText = rows[index].ratio.trim();
      const speed = Number(speedText);
      const ratio = Number(ratioText);
      if (!/^\d+$/.test(speedText) || !Number.isInteger(speed) || speed < 0 || speed > 250) {
        setError(`第 ${index + 1} 点速度须为 0–250 的整数`);
        return;
      }
      const hundredths = Math.round(ratio * 100);
      if (!ratioText || !Number.isFinite(ratio) || ratio < 0.1 || ratio > 8 || Math.abs(ratio * 100 - hundredths) > 1e-6) {
        setError(`第 ${index + 1} 点倍率须为 0.10–8.00，最多两位小数`);
        return;
      }
      points.push({ speed, ratioHundredths: hundredths });
    }
    onApply(points);
    onClose();
  };

  return (
    <Modal
      open={open}
      title="动态 DPI 曲线"
      size="sm"
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>取消</Button>
          <Button variant="primary" icon={<Check size={16} />} onClick={apply}>应用曲线</Button>
        </>
      }
    >
      <div className="v2-curve-editor">
        <div className="v2-curve-head"><span>速度</span><span>倍率</span><span /></div>
        <div className="v2-curve-rows">
          {rows.map((row, index) => (
            <div className="v2-curve-row" key={index}>
              <input
                type="number"
                inputMode="numeric"
                min={0}
                max={250}
                step={1}
                value={row.speed}
                aria-label={`第 ${index + 1} 点速度`}
                onChange={(event) => update(index, { speed: event.target.value })}
              />
              <input
                type="number"
                inputMode="decimal"
                min={0.1}
                max={8}
                step={0.01}
                value={row.ratio}
                aria-label={`第 ${index + 1} 点倍率`}
                onChange={(event) => update(index, { ratio: event.target.value })}
              />
              <button
                type="button"
                aria-label={`删除第 ${index + 1} 点`}
                title="删除速度点"
                disabled={rows.length <= 1}
                onClick={() => { setRows((current) => current.filter((_, rowIndex) => rowIndex !== index)); setError(null); }}
              >
                <Trash2 size={15} />
              </button>
            </div>
          ))}
        </div>
        <Button
          variant="ghost"
          icon={<Plus size={15} />}
          disabled={rows.length >= 12}
          onClick={() => { setRows((current) => [...current, { speed: "0", ratio: "1.00" }]); setError(null); }}
        >
          添加速度点
        </Button>
        {error && <div className="v2-curve-error" role="alert">{error}</div>}
      </div>
    </Modal>
  );
}
