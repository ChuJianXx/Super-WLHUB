import { Check, RotateCcw } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api, errorMessage } from "../lib/api";
import type { ProfileMeta, ProfileIconKey } from "../types";
import { PROFILE_COLORS, PROFILE_COUNT, PROFILE_ICONS, clone, normalizeHex, withAlpha } from "../types";
import { Button, Modal, ProfileIcon, Segmented, useToast } from "./ui";

export function ProfileMetaDialog({
  open,
  metas,
  initialSlot,
  onClose,
  onSaved,
  onSave,
  footnote,
}: {
  open: boolean;
  metas: ProfileMeta[];
  initialSlot: number;
  onClose: () => void;
  onSaved: (metas: ProfileMeta[]) => void;
  /** Optional local persistence adapter (used by providers without backend meta commands). */
  onSave?: (metas: ProfileMeta[]) => Promise<ProfileMeta[] | void> | ProfileMeta[] | void;
  footnote?: string;
}) {
  const { notify } = useToast();
  const [draft, setDraft] = useState<ProfileMeta[]>([]);
  const [slot, setSlot] = useState(1);
  const [saving, setSaving] = useState(false);
  const wasOpenRef = useRef(false);

  useEffect(() => {
    const opening = open && !wasOpenRef.current;
    wasOpenRef.current = open;
    if (!opening) return;
    setDraft(clone(metas));
    setSlot(initialSlot);
    setSaving(false);
  }, [open, metas, initialSlot]);

  const current = draft.find((item) => item.slot === slot);
  if (!open || !current) return null;

  const update = (patch: Partial<ProfileMeta>) => {
    setDraft((items) => items.map((item) => (item.slot === slot ? { ...item, ...patch } : item)));
  };

  const save = async () => {
    setSaving(true);
    try {
      const next = draft.map((item, index) => ({
        ...item,
        slot: index + 1,
        alias: item.alias.trim() || `配置 ${index + 1}`,
        color: normalizeHex(item.color),
        note: item.note.trim(),
      }));
      let saved: ProfileMeta[];
      if (onSave) {
        const result = await onSave(next);
        saved = Array.isArray(result) ? result : next;
      } else {
        saved = await api.updateProfileMeta(next);
      }
      notify("配置名称与外观已更新");
      onSaved(saved);
      onClose();
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      title="配置展示外观"
      subtitle="这些别名、颜色和图标只保存在本机，便于快速辨认；不会改写鼠标里的配置。"
      onClose={onClose}
      closeDisabled={saving}
      size="lg"
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={saving}>
            取消
          </Button>
          <Button variant="primary" icon={<Check size={16} />} onClick={() => void save()} loading={saving}>
            保存外观
          </Button>
        </>
      }
    >
      <div className="meta-dialog">
        <div
          className="meta-tabs"
          style={draft.length > 3 ? { gridTemplateColumns: `repeat(${draft.length}, minmax(0, 1fr))` } : undefined}
        >
          {draft.map((meta) => (
            <button
              key={meta.slot}
              type="button"
              className={`meta-tab ${meta.slot === slot ? "is-active" : ""}`}
              onClick={() => setSlot(meta.slot)}
              style={{ ["--meta-color" as string]: meta.color }}
            >
              <span style={{ background: meta.color }}>
                <ProfileIcon icon={meta.icon} size={16} color="#fff" />
              </span>
              <span>
                <b>{meta.alias || `配置 ${meta.slot}`}</b>
                <small>配置 {meta.slot}</small>
              </span>
            </button>
          ))}
        </div>

        <div className="meta-preview-row">
          <div
            className="meta-preview-card"
            style={{
              background: `linear-gradient(135deg, ${withAlpha(current.color, 0.22)}, ${withAlpha(current.color, 0.06)})`,
              borderColor: withAlpha(current.color, 0.3),
            }}
          >
            <span className="meta-preview-icon" style={{ background: current.color, boxShadow: `0 10px 22px ${withAlpha(current.color, 0.35)}` }}>
              <ProfileIcon icon={current.icon} size={27} color="#ffffff" />
            </span>
            <div>
              <span className="meta-preview-kicker">板载配置 {slot} · 本地预览</span>
              <h3>{current.alias || `配置 ${slot}`}</h3>
              <p>{current.note || "还没有填写配置说明"}</p>
            </div>
          </div>

          <div className="form-field">
            <label htmlFor="meta-alias">显示名称</label>
            <input
              id="meta-alias"
              className="text-input"
              value={current.alias}
              maxLength={14}
              onChange={(event) => update({ alias: event.target.value })}
              placeholder={`配置 ${slot}`}
            />
            <label htmlFor="meta-note" className="field-gap">
              配置说明
            </label>
            <input
              id="meta-note"
              className="text-input"
              value={current.note}
              maxLength={60}
              onChange={(event) => update({ note: event.target.value })}
              placeholder="例如：高回报率 · 敏捷追踪"
            />
          </div>
        </div>

        <div className="meta-section">
          <div>
            <strong>主题色</strong>
            <small>用于配置标签、规则与状态提示</small>
          </div>
          <div className="meta-colors">
            {PROFILE_COLORS.map((color) => (
              <button
                key={color}
                type="button"
                aria-label={`选择颜色 ${color}`}
                className={`color-dot ${normalizeHex(current.color) === color ? "is-selected" : ""}`}
                style={{ background: color }}
                onClick={() => update({ color })}
              >
                {normalizeHex(current.color) === color && <Check size={14} color="#fff" />}
              </button>
            ))}
            <label className="color-custom" title="自定义颜色">
              <input
                type="color"
                value={normalizeHex(current.color)}
                onChange={(event) => update({ color: event.target.value.toUpperCase() })}
              />
              <span>自定义</span>
            </label>
          </div>
        </div>

        <div className="meta-section">
          <div>
            <strong>图标</strong>
            <small>按使用场景选择</small>
          </div>
          <div className="meta-icons">
            {PROFILE_ICONS.map((item) => (
              <button
                key={item.key}
                type="button"
                title={item.label}
                aria-label={item.label}
                className={`meta-icon-option ${current.icon === item.key ? "is-active" : ""}`}
                onClick={() => update({ icon: item.key as ProfileIconKey })}
                style={
                  current.icon === item.key
                    ? { background: withAlpha(current.color, 0.15), borderColor: current.color, color: current.color }
                    : undefined
                }
              >
                <ProfileIcon icon={item.key} size={20} />
                <span>{item.label}</span>
              </button>
            ))}
          </div>
        </div>

        <div className="meta-dialog-footnote">
          <RotateCcw size={14} />
          <span>{footnote ?? "同一套配色会同步应用到首页配置胶囊、自动切换目标以及配置中心。"}</span>
        </div>
      </div>
    </Modal>
  );
}
