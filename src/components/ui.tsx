import {
  Activity,
  AlertTriangle,
  BrainCircuit,
  BriefcaseBusiness,
  Check,
  CircleHelp,
  CircleDot,
  Code2,
  Gamepad2,
  Globe2,
  Info,
  Minus,
  Monitor,
  Moon,
  Music2,
  Palette,
  Plane,
  Power,
  RefreshCw,
  Settings2,
  Sparkles,
  Square,
  Sun,
  X,
  Zap,
  type LucideIcon,
} from "lucide-react";
import {
  createContext,
  useContext,
  useEffect,
  useId,
  useRef,
  useState,
  type ButtonHTMLAttributes,
  type ReactNode,
} from "react";
import { api } from "../lib/api";
import { createPortal } from "react-dom";
import type { ActivityEvent, LiveState, PageKey, ProfileIconKey, Theme } from "../types";
import { withAlpha } from "../types";

/* ------------------------------------------------------------------ */
/* Toasts                                                              */
/* ------------------------------------------------------------------ */

type ToastKind = "success" | "error" | "info";
interface ToastItem {
  id: number;
  kind: ToastKind;
  message: string;
  closing?: boolean;
}
interface ToastContextValue {
  notify: (message: string, kind?: ToastKind) => void;
}
const ToastContext = createContext<ToastContextValue>({ notify: () => undefined });

export function useToast() {
  return useContext(ToastContext);
}

export function ToastProvider({ children }: { children: ReactNode }) {
  const [items, setItems] = useState<ToastItem[]>([]);
  const sequence = useRef(1);
  const dismiss = (id: number) => {
    setItems((current) =>
      current.map((item) => (item.id === id ? { ...item, closing: true } : item)),
    );
    window.setTimeout(() => {
      setItems((current) => current.filter((item) => item.id !== id));
    }, 190);
  };
  const notify = (message: string, kind: ToastKind = "success") => {
    const id = sequence.current++;
    setItems((current) => [...current, { id, kind, message }].slice(-4));
    window.setTimeout(() => dismiss(id), kind === "error" ? 5600 : 3800);
  };
  return (
    <ToastContext.Provider value={{ notify }}>
      {children}
      <div className="toast-stack" aria-live="polite">
        {items.map((item) => {
          const Icon = item.kind === "success" ? Check : item.kind === "error" ? AlertTriangle : Info;
          return (
            <div key={item.id} className={`toast toast-${item.kind}${item.closing ? " is-closing" : ""}`} role="status">
              <span className="toast-icon">
                <Icon size={17} strokeWidth={2.4} />
              </span>
              <span>{item.message}</span>
              <button
                type="button"
                className="toast-close"
                aria-label="关闭提示"
                disabled={item.closing}
                onClick={() => dismiss(item.id)}
              >
                <X size={14} />
              </button>
            </div>
          );
        })}
      </div>
    </ToastContext.Provider>
  );
}

/* ------------------------------------------------------------------ */
/* Basic controls                                                      */
/* ------------------------------------------------------------------ */

export function Switch({
  checked,
  onChange,
  disabled = false,
  label,
  size = "md",
}: {
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
  label?: string;
  size?: "sm" | "md" | "lg";
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      className={`switch switch-${size} ${checked ? "is-on" : ""}`}
      onClick={() => onChange(!checked)}
    >
      <span className="switch-knob" />
    </button>
  );
}

interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: "primary" | "secondary" | "ghost" | "danger" | "mint";
  size?: "sm" | "md" | "lg";
  icon?: ReactNode;
  loading?: boolean;
}

export function Button({
  variant = "secondary",
  size = "md",
  icon,
  loading = false,
  className = "",
  children,
  disabled,
  ...rest
}: ButtonProps) {
  return (
    <button
      type="button"
      className={`btn btn-${variant} btn-${size} ${className}`}
      disabled={disabled || loading}
      {...rest}
    >
      {loading ? <RefreshCw size={16} className="spin" /> : icon}
      {children != null && <span>{children}</span>}
    </button>
  );
}

export function IconButton({
  title,
  onClick,
  children,
  className = "",
  disabled = false,
  active = false,
}: {
  title: string;
  onClick?: () => void;
  children: ReactNode;
  className?: string;
  disabled?: boolean;
  active?: boolean;
}) {
  return (
    <button
      type="button"
      className={`icon-btn ${active ? "is-active" : ""} ${className}`}
      title={title}
      aria-label={title}
      onClick={onClick}
      disabled={disabled}
    >
      {children}
    </button>
  );
}

export interface SegmentOption<T extends string | number> {
  label: string;
  value: T;
  hint?: string;
}

export function Segmented<T extends string | number>({
  options,
  value,
  onChange,
  size = "md",
  stretch = false,
  ariaLabel,
  className = "",
  disabled = false,
}: {
  options: SegmentOption<T>[];
  value: T;
  onChange: (value: T) => void;
  size?: "sm" | "md";
  stretch?: boolean;
  ariaLabel?: string;
  className?: string;
  disabled?: boolean;
}) {
  return (
    <div
      role="radiogroup"
      aria-label={ariaLabel}
      aria-disabled={disabled || undefined}
      className={`segmented segmented-${size} ${stretch ? "segmented-stretch" : ""} ${className}`}
    >
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          role="radio"
          aria-checked={option.value === value}
          disabled={disabled}
          className={`segment ${option.value === value ? "is-active" : ""}`}
          onClick={() => onChange(option.value)}
        >
          <span>{option.label}</span>
          {option.hint && <small>{option.hint}</small>}
        </button>
      ))}
    </div>
  );
}

export function Modal({
  open,
  title,
  subtitle,
  onClose,
  children,
  footer,
  size = "md",
  closeDisabled = false,
  exitAnimation = true,
}: {
  open: boolean;
  title: string;
  subtitle?: string;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
  size?: "sm" | "md" | "lg" | "xl";
  closeDisabled?: boolean;
  exitAnimation?: boolean;
}) {
  const [visible, setVisible] = useState(open);
  const [closing, setClosing] = useState(false);
  const shown = open || visible;
  useEffect(() => {
    if (open) {
      setVisible(true);
      setClosing(false);
      return;
    }
    if (!exitAnimation || !visible) {
      setVisible(false);
      setClosing(false);
      return;
    }
    setClosing(true);
    const timer = window.setTimeout(() => {
      setVisible(false);
      setClosing(false);
    }, 160);
    return () => window.clearTimeout(timer);
  }, [open, exitAnimation, visible]);
  useEffect(() => {
    if (!visible || closing) return;
    const handler = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !closeDisabled) onClose();
    };
    window.addEventListener("keydown", handler);
    const previous = document.body.style.overflow;
    document.body.style.overflow = "hidden";
    return () => {
      window.removeEventListener("keydown", handler);
      document.body.style.overflow = previous;
    };
  }, [visible, closing, onClose, closeDisabled]);
  if (!shown) return null;
  return createPortal(
    <div
      className={`modal-overlay ${closing ? "is-closing" : ""}`}
      onMouseDown={(event) => {
        if (!closeDisabled && !closing && event.button === 0 && event.target === event.currentTarget) onClose();
      }}
    >
      <div className={`modal-card modal-${size} ${closing ? "is-closing" : ""}`} role="dialog" aria-modal="true" aria-label={title}>
        <header className="modal-head">
          <div>
            <h2>{title}</h2>
            {subtitle && <p>{subtitle}</p>}
          </div>
          <IconButton title="关闭" onClick={onClose} disabled={closeDisabled || closing}>
            <X size={18} />
          </IconButton>
        </header>
        <div className="modal-body">{children}</div>
        {footer && <footer className="modal-foot">{footer}</footer>}
      </div>
    </div>,
    document.body,
  );
}

export function ConfirmDialog({
  open,
  title,
  message,
  confirmLabel = "确认",
  cancelLabel = "取消",
  danger = false,
  busy = false,
  onConfirm,
  onClose,
}: {
  open: boolean;
  title: string;
  message: string;
  confirmLabel?: string;
  cancelLabel?: string;
  danger?: boolean;
  busy?: boolean;
  onConfirm: () => void;
  onClose: () => void;
}) {
  return (
    <Modal
      open={open}
      title={title}
      onClose={onClose}
      closeDisabled={busy}
      size="sm"
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={busy}>
            {cancelLabel}
          </Button>
          <Button variant={danger ? "danger" : "primary"} onClick={onConfirm} loading={busy}>
            {confirmLabel}
          </Button>
        </>
      }
    >
      <p className="confirm-message">{message}</p>
    </Modal>
  );
}

export function StatusDot({ tone = "mint", pulse = false }: { tone?: "mint" | "amber" | "red" | "muted"; pulse?: boolean }) {
  return <span className={`status-dot dot-${tone} ${pulse ? "dot-pulse" : ""}`} />;
}

export function ToggleTile({
  title,
  description,
  checked,
  onChange,
  icon,
  disabled = false,
}: {
  title: string;
  description: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  icon?: ReactNode;
  disabled?: boolean;
}) {
  const [helpOpen, setHelpOpen] = useState(false);
  const helpId = useId();
  return (
    <div className={`toggle-tile ${checked ? "is-on" : ""} ${disabled ? "is-disabled" : ""}`}>
      <div className="toggle-tile-copy">
        <div className="toggle-tile-title">
          {icon}
          <span>{title}</span>
          <span
            className={`toggle-help ${helpOpen ? "is-open" : ""}`}
            onMouseEnter={() => setHelpOpen(true)}
            onMouseLeave={() => setHelpOpen(false)}
          >
            <button
              type="button"
              className="toggle-help-trigger"
              aria-label={`${title}功能说明`}
              aria-describedby={helpOpen ? helpId : undefined}
              onFocus={() => setHelpOpen(true)}
              onBlur={() => setHelpOpen(false)}
            >
              <CircleHelp size={14} aria-hidden="true" />
            </button>
            <span
              id={helpId}
              role="tooltip"
              className="toggle-help-bubble"
              aria-hidden={!helpOpen}
            >
              {description}
            </span>
          </span>
        </div>
        <p>{description}</p>
      </div>
      <Switch checked={checked} onChange={onChange} label={title} disabled={disabled} />
    </div>
  );
}

/* ------------------------------------------------------------------ */
/* Icon mappings                                                       */
/* ------------------------------------------------------------------ */

const PROFILE_ICON_MAP: Record<string, LucideIcon> = {
  gamepad: Gamepad2,
  briefcase: BriefcaseBusiness,
  music: Music2,
  code: Code2,
  browser: Globe2,
  sparkles: Sparkles,
  palette: Palette,
  plane: Plane,
};

export function profileIcon(icon: string): LucideIcon {
  return PROFILE_ICON_MAP[icon] ?? Sparkles;
}

export function ProfileIcon({
  icon,
  size = 18,
  color,
}: {
  icon: string;
  size?: number;
  color?: string;
}) {
  const Icon = profileIcon(icon);
  return <Icon size={size} color={color} strokeWidth={2.1} />;
}

export function activityVisual(kind: string): { icon: LucideIcon; tone: string } {
  switch (kind) {
    case "auto-switch":
    case "manual":
      return { icon: Zap, tone: "mint" };
    case "rule":
      return { icon: BrainCircuit, tone: "blue" };
    case "settings":
      return { icon: Settings2, tone: "violet" };
    case "device":
      return { icon: Monitor, tone: "teal" };
    case "error":
      return { icon: AlertTriangle, tone: "red" };
    default:
      return { icon: Activity, tone: "gray" };
  }
}

export function activityFilterGroup(event: ActivityEvent) {
  if (event.kind === "auto-switch" || event.kind === "manual") return "switch";
  if (event.kind === "rule" || event.kind === "settings") return "rules";
  if (event.kind === "device") return "device";
  if (event.kind === "error") return "errors";
  return "system";
}

/* ------------------------------------------------------------------ */
/* Window chrome and app header                                        */
/* ------------------------------------------------------------------ */

export function TitleBar({ statusText, statusTone }: { statusText: string; statusTone: "mint" | "amber" | "red" | "muted" }) {
  return (
    <div className="titlebar" data-tauri-drag-region onDoubleClick={() => void api.windowToggleMaximize()}>
      <div className="titlebar-brand" data-tauri-drag-region>
        <img src="/brand/app-icon.png" alt="" className="titlebar-icon" draggable={false} />
        <span data-tauri-drag-region className="super-title-name">Super WLHUB</span>
        <small data-tauri-drag-region>LOCAL</small>
      </div>
      <div className="titlebar-status" data-tauri-drag-region>
        <StatusDot tone={statusTone} pulse={statusTone === "mint"} />
        <span data-tauri-drag-region>{statusText}</span>
      </div>
      <div className="window-controls">
        <button type="button" aria-label="最小化" title="最小化" onClick={() => void api.windowMinimize()}>
          <Minus size={16} />
        </button>
        <button type="button" aria-label="最大化" title="最大化 / 还原" onClick={() => void api.windowToggleMaximize()}>
          <Square size={12} />
        </button>
        <button type="button" className="window-close" aria-label="关闭" title="关闭到托盘" onClick={() => void api.windowClose()}>
          <X size={16} />
        </button>
      </div>
    </div>
  );
}

const NAV_ITEMS: { key: PageKey; label: string }[] = [
  { key: "device", label: "设备" },
  { key: "auto", label: "自动切换" },
  { key: "profiles", label: "配置" },
  { key: "activity", label: "活动" },
  { key: "settings", label: "设置" },
];

export function AppHeader({
  page,
  onNavigate,
  live,
  onRefresh,
  refreshing,
  onToggleTheme,
}: {
  page: PageKey;
  onNavigate: (page: PageKey) => void;
  live: LiveState | null;
  onRefresh: () => void;
  refreshing: boolean;
  onToggleTheme: () => void;
}) {
  const connected = Boolean(live?.connected);
  const demo = Boolean(live?.settings.demoMode);
  const selectedInfo = live?.devices.find((item) => item.id === live.selectedDeviceId);
  const sleeping = Boolean(selectedInfo?.sleeping);
  const theme = (live?.settings.theme ?? "light") as Theme;
  const statusText = demo ? "演示设备" : sleeping ? "设备睡眠中" : connected ? (live?.device?.connection === "receiver" ? "接收器在线" : "有线在线") : "等待设备";
  const tone = demo || sleeping ? "amber" : connected ? "mint" : "muted";
  return (
    <header className="app-header">
      <button type="button" className="brand-lockup" onClick={() => onNavigate("device")} title="返回设备">
        <span className="super-brandmark" aria-label="Super WLHUB"><em>Super</em><b>WLHUB</b></span>
        <span className="brand-divider" />
        <span className="brand-local">LOCAL</span>
      </button>
      <nav className="main-nav" aria-label="主导航">
        {NAV_ITEMS.map((item) => (
          <button
            key={item.key}
            type="button"
            className={`nav-item ${page === item.key ? "is-active" : ""}`}
            onClick={() => onNavigate(item.key)}
          >
            {item.label}
          </button>
        ))}
      </nav>
      <div className="header-tools">
        <div className={`connection-pill connection-${tone}`}>
          <StatusDot tone={tone} pulse={(connected && !sleeping) || demo} />
          <span>{statusText}</span>
        </div>
        <IconButton title="重新读取设备状态" onClick={onRefresh} disabled={refreshing}>
          <RefreshCw size={18} className={refreshing ? "spin" : ""} />
        </IconButton>
        <IconButton title={theme === "light" ? "切换到深色主题" : "切换到浅色主题"} onClick={onToggleTheme}>
          {theme === "light" ? <Moon size={18} /> : <Sun size={18} />}
        </IconButton>
      </div>
    </header>
  );
}

export function PageHeader({
  eyebrow,
  title,
  subtitle,
  actions,
}: {
  eyebrow?: string;
  title: string;
  subtitle: string;
  actions?: ReactNode;
}) {
  return (
    <div className="page-header">
      <div>
        {eyebrow && <span className="eyebrow">{eyebrow}</span>}
        <h1>{title}</h1>
        <p>{subtitle}</p>
      </div>
      {actions && <div className="page-actions">{actions}</div>}
    </div>
  );
}

export function ProfilePill({
  meta,
  active = false,
  compact = false,
  onClick,
  suffix,
}: {
  meta: { alias: string; color: string; icon: string };
  active?: boolean;
  compact?: boolean;
  onClick?: () => void;
  suffix?: ReactNode;
}) {
  const Tag = onClick ? "button" : "div";
  return (
    <Tag
      {...(onClick ? { type: "button" as const, onClick } : {})}
      className={`profile-pill ${active ? "is-active" : ""} ${compact ? "is-compact" : ""}`}
      style={{ ["--pill-color" as string]: meta.color, background: withAlpha(meta.color, 0.12) }}
    >
      <span className="profile-pill-icon" style={{ background: meta.color }}>
        <ProfileIcon icon={meta.icon} size={compact ? 14 : 16} color="#ffffff" />
      </span>
      <span className="profile-pill-label">{meta.alias}</span>
      {suffix}
    </Tag>
  );
}

export function SectionLabel({ children, action }: { children: ReactNode; action?: ReactNode }) {
  return (
    <div className="section-label">
      <span>{children}</span>
      {action}
    </div>
  );
}

export function SpinBox({ children }: { children: ReactNode }) {
  return <span className="spin-box">{children}</span>;
}

export const commonIcons = { CircleDot, Power, Sun, Moon, RefreshCw };
