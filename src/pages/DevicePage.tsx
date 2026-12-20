import "../styles/user-device.css";
import {
  ArrowRight,
  BatteryCharging,
  BatteryMedium,
  ChevronRight,
  Gauge,
  Layers3,
  Moon,
  Pencil,
  Radio,
  RefreshCw,
  SlidersHorizontal,
  Usb,
  Wifi,
} from "lucide-react";
import { useState } from "react";
import { ProfileMetaDialog } from "../components/ProfileMetaDialog";
import { ReceiverControls } from "../components/ReceiverControls";
import {
  Button,
  PageHeader,
  ProfileIcon,
  StatusDot,
  Switch,
  useToast,
} from "../components/ui";
import { api, errorMessage } from "../lib/api";
import { formatConnectTime, formatPolling } from "../lib/format";
import type { ActivityEvent, AutoRuntime, DeviceInfo, LiveState, PageKey, ProfileMeta } from "../types";
import { withAlpha } from "../types";

export interface DeviceAppearance {
  id: string;
  label: string;
  src: string;
}

/** 机型外观扩展点：仅 huan 提供专属素材，其余机型自动回落为通用矢量外观。 */
export const DEVICE_APPEARANCES: Record<string, readonly DeviceAppearance[]> = {
  huan: [
    { id: "pink", label: "粉白", src: "/brand/huan-hero.png" },
    { id: "black", label: "曜黑", src: "/brand/huan-black.png" },
  ],
};

const APPEARANCE_STORAGE_KEY = "huan-hub:device-appearance";

function readStoredAppearance() {
  if (typeof window === "undefined") return "";
  try {
    return window.localStorage.getItem(APPEARANCE_STORAGE_KEY) ?? "";
  } catch {
    return "";
  }
}

function GenericDeviceArt({ name, mark }: { name: string; mark: string }) {
  return (
    <div className="ud-generic" role="img" aria-label={`${name} 通用外观`}>
      <svg viewBox="0 0 220 320" aria-hidden="true" focusable="false">
        <defs>
          <linearGradient id="ud-generic-shell" x1="22" y1="18" x2="198" y2="305" gradientUnits="userSpaceOnUse">
            <stop offset="0" stopColor="var(--surface)" />
            <stop offset="0.55" stopColor="var(--surface-soft)" />
            <stop offset="1" stopColor="var(--device-accent, var(--mint))" stopOpacity="0.32" />
          </linearGradient>
        </defs>
        <ellipse className="ud-generic-shadow" cx="110" cy="298" rx="66" ry="12" />
        <path
          className="ud-generic-body"
          d="M110 20 C153 20 184 52 188 104 L191 202 C191 263 158 300 110 300 C62 300 29 263 29 202 L32 104 C36 52 67 20 110 20 Z"
          fill="url(#ud-generic-shell)"
        />
        <path className="ud-generic-seam" d="M110 29 L110 112" />
        <path className="ud-generic-split" d="M32 122 C68 102 152 102 188 122" />
        <rect className="ud-generic-wheel" x="100" y="52" width="20" height="43" rx="9" />
        <rect className="ud-generic-wheel-core" x="104" y="59" width="12" height="29" rx="6" />
        <circle className="ud-generic-sensor" cx="110" cy="206" r="15" />
        <circle className="ud-generic-sensor-dot" cx="110" cy="206" r="4" />
      </svg>
      {mark && <span className="ud-generic-mark">{mark}</span>}
    </div>
  );
}

function runtimeHeadline(runtime: AutoRuntime) {
  switch (runtime.state) {
    case "disabled":
      return "自动切换已暂停";
    case "manual_hold":
      return "手动选择已生效";
    case "candidate":
      return "准备切换配置";
    case "switched":
      return "已自动切换配置";
    case "restored":
      return "已恢复原选择配置";
    case "no_device":
    case "offline":
      return "等待设备连接";
    case "error":
      return "自动切换需要处理";
    case "observing":
      return runtime.targetProfile ? "专属配置生效中" : "保持原选择配置";
    case "sleeping":
      return "设备睡眠中";
    case "idle":
      return "自动切换待命";
    default:
      return "自动切换";
  }
}

function runtimeTone(runtime: AutoRuntime): "mint" | "amber" | "red" | "muted" {
  if (runtime.state === "error" || runtime.state === "no_device" || runtime.state === "offline") return "red";
  if (runtime.state === "disabled" || runtime.state === "manual_hold" || runtime.state === "candidate" || runtime.state === "sleeping") {
    return "amber";
  }
  if (runtime.state === "idle") return "muted";
  return "mint";
}

function runtimeSummary(runtime: AutoRuntime) {
  switch (runtime.state) {
    case "disabled":
      return "自动切换已暂停，仍可手动切换配置。";
    case "manual_hold":
      return "当前应用期间保持手动选择。";
    case "candidate":
      return "即将切换到适合当前应用的配置。";
    case "switched":
      return "已为当前应用切换到对应配置。";
    case "restored":
      return "已恢复原选择配置。";
    case "no_device":
    case "offline":
      return "等待设备连接。";
    case "error":
      return "自动切换遇到问题，请前往管理规则查看。";
    case "observing":
      return runtime.targetProfile ? "当前应用正在使用匹配的配置。" : "保持原选择配置，等待应用切换。";
    case "idle":
      return "正在监听前台应用。";
    case "sleeping":
      return "移动鼠标唤醒后，自动切换将恢复工作。";
    default:
      return "自动切换运行中。";
  }
}

export function DevicePage({
  live,
  profileMeta,
  onLive,
  onNavigate,
  onRefreshAll,
  refreshing,
}: {
  live: LiveState;
  profileMeta: ProfileMeta[];
  activity: ActivityEvent[];
  backupsCount: number;
  onLive: (live: LiveState) => void;
  onNavigate: (page: PageKey) => void;
  onRefreshAll: () => Promise<void>;
  refreshing: boolean;
}) {
  const { notify } = useToast();
  const [appearanceId, setAppearanceId] = useState<string>(() => readStoredAppearance());
  const [switching, setSwitching] = useState<number | null>(null);
  const [togglingAuto, setTogglingAuto] = useState(false);
  const [metaDialogSlot, setMetaDialogSlot] = useState<number | null>(null);
  const device = live.device;
  const selectedInfo: DeviceInfo | undefined =
    live.devices.find((item) => item.id === live.selectedDeviceId) ?? live.devices[0];
  const sleeping = Boolean(selectedInfo?.sleeping);
  const appearanceOptions = DEVICE_APPEARANCES[selectedInfo?.modelKey ?? ""] ?? [];
  const activeAppearance = appearanceOptions.find((item) => item.id === appearanceId) ?? appearanceOptions[0];

  const selectAppearance = (nextId: string) => {
    setAppearanceId(nextId);
    try {
      window.localStorage.setItem(APPEARANCE_STORAGE_KEY, nextId);
    } catch {
      // 本地存储不可用时仅保留本次会话的外观选择。
    }
  };

  const cycleAppearance = () => {
    if (!activeAppearance || appearanceOptions.length < 2) return;
    const currentIndex = appearanceOptions.findIndex((item) => item.id === activeAppearance.id);
    const next = appearanceOptions[(currentIndex + 1) % appearanceOptions.length];
    selectAppearance(next.id);
  };

  const toggleAuto = async (enabled: boolean) => {
    if (sleeping || togglingAuto) return;
    setTogglingAuto(true);
    try {
      const next = await api.updateSettings({ ...live.settings, autoSwitchEnabled: enabled });
      onLive(next);
      notify(enabled ? "自动切换已开启" : "自动切换已暂停", enabled ? "success" : "info");
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setTogglingAuto(false);
    }
  };

  const switchProfile = async (profile: number) => {
    if (!device || sleeping || switching !== null) return;
    if (profile === device.activeProfile) {
      onNavigate("profiles");
      return;
    }
    setSwitching(profile);
    try {
      const next = await api.switchProfile(profile);
      onLive(next);
      const meta = profileMeta.find((item) => item.slot === profile);
      notify(`已切换到「${meta?.alias ?? `配置 ${profile}`}」`, "success");
      void onRefreshAll();
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setSwitching(null);
    }
  };

  if (!device) {
    return (
      <div className="page page-device ud-no-device">
        <PageHeader
          title="我的设备"
          subtitle="连接后管理当前配置与设备状态"
          actions={
            <Button
              variant="secondary"
              size="sm"
              icon={<RefreshCw size={15} />}
              onClick={() => void onRefreshAll()}
              loading={refreshing}
            >
              刷新设备
            </Button>
          }
        />
        <section className="disconnect-card panel ud-disconnect">
          <div className="disconnect-visual">
            <span className="disconnect-halo halo-one" />
            <span className="disconnect-halo halo-two" />
            <img src="/brand/receiver.png" alt="8K 接收器" draggable={false} />
            <span className="disconnect-status">
              <StatusDot tone="amber" pulse />
              等待连接
            </span>
          </div>
          <div className="disconnect-copy">
            <span className="ud-connect-kicker">
              <Usb size={14} />
              设备未连接
            </span>
            <h2>连接你的万灵设备</h2>
            <p className="disconnect-message">
              {live.deviceError ?? "使用数据线直连，或开启已配对的 8K 接收器。"}
            </p>
            <div className="connect-steps">
              <div className="connect-step">
                <span>1</span>
                <p>数据线直连鼠标，或打开鼠标电源与接收器</p>
              </div>
              <div className="connect-step">
                <span>2</span>
                <p>关闭其他鼠标驱动后重新扫描</p>
              </div>
            </div>
            <div className="disconnect-actions">
              <Button
                variant="primary"
                icon={<RefreshCw size={16} />}
                onClick={() => void onRefreshAll()}
                loading={refreshing}
              >
                重新扫描设备
              </Button>
            </div>
          </div>
        </section>
      </div>
    );
  }

  const activeProfile = device.profiles.find((item) => item.id === device.activeProfile) ?? device.profiles[0];
  const activeMeta = profileMeta.find((item) => item.slot === device.activeProfile);
  const accent = activeMeta?.color ?? "#23CAA6";
  const activeAlias = activeMeta?.alias ?? `配置 ${device.activeProfile}`;
  const deviceName = selectedInfo?.displayName ?? device.model ?? "万灵设备";
  const deviceMark = selectedInfo?.modelNameEn ?? selectedInfo?.modelName ?? "DEVICE";
  const batteryPercent = device.batteryPercent;
  const BatteryIcon =
    batteryPercent != null
      ? device.charging
        ? BatteryCharging
        : BatteryMedium
      : device.connection === "receiver"
        ? Wifi
        : Usb;
  const batteryLabel =
    batteryPercent != null
      ? `${device.charging ? "充电中 · " : ""}电量 ${batteryPercent}%`
      : device.connection === "receiver"
        ? "电量待读取"
        : "有线供电";
  const connectionLabel =
    device.connection === "receiver"
      ? "接收器在线"
      : device.connection === "wired"
        ? "USB 有线连接"
        : device.connected
          ? "设备在线"
          : "设备离线";
  const activeTone = sleeping ? "amber" : runtimeTone(live.runtime);
  const headline = sleeping ? "设备睡眠中" : runtimeHeadline(live.runtime);
  const autoSummary = sleeping
    ? live.settings.autoSwitchEnabled
      ? "移动鼠标唤醒后，自动切换将恢复工作。"
      : "自动切换保持暂停，唤醒设备后可重新开启。"
    : runtimeSummary(live.runtime);
  const dpiLabel = activeProfile.specialDpiActive
    ? "音频 DPI"
    : activeProfile.activeDpiX === activeProfile.activeDpiY
      ? `${activeProfile.activeDpiX}`
      : `${activeProfile.activeDpiX} × ${activeProfile.activeDpiY}`;
  const lodLabel = `${activeProfile.lodMm.toFixed(activeProfile.lodMm === 0.7 ? 1 : 0)} mm`;
  const profileActionsDisabled = sleeping || switching !== null;
  const appearancePickerVisible = appearanceOptions.length > 0;

  return (
    <div className={`page page-device ${sleeping ? "is-sleeping" : ""}`}>
      <PageHeader
        title="我的设备"
        subtitle={sleeping ? "设备睡眠中，已保留最后状态" : `上次读取 ${formatConnectTime(device.readAt)}`}
        actions={
          <Button
            variant="secondary"
            size="sm"
            icon={<RefreshCw size={15} />}
            onClick={() => void onRefreshAll()}
            loading={refreshing}
          >
            刷新设备
          </Button>
        }
      />

      <section className="device-hero panel" style={{ ["--device-accent" as string]: accent }}>
        <div
          className={`device-visual ud-stage ${appearancePickerVisible ? "" : "is-generic"}`}
          data-appearance={activeAppearance?.id ?? "generic"}
        >
          <div className="ud-hero-status">
            {sleeping ? (
              <span className="ud-status-primary is-sleeping" role="status">
                <Moon size={14} strokeWidth={2.2} />
                睡眠中 · 移动鼠标唤醒
              </span>
            ) : (
              <span className="ud-status-primary">
                <span className={`ud-status-dot ${device.connected ? "" : "is-offline"}`} />
                {connectionLabel}
              </span>
            )}
            <span className="ud-status-battery">
              <BatteryIcon size={15} strokeWidth={2.1} />
              {batteryLabel}
            </span>
          </div>

          {activeAppearance ? (
            <button
              type="button"
              className="hero-appearance-toggle"
              onClick={cycleAppearance}
              aria-label={
                appearanceOptions.length > 1
                  ? `当前${activeAppearance.label}外观，点击切换为${appearanceOptions.find((item) => item.id !== activeAppearance.id)?.label ?? "下一款"}外观`
                  : `当前${activeAppearance.label}外观`
              }
              title={appearanceOptions.length > 1 ? "点击切换外观" : activeAppearance.label}
            >
              <img
                key={activeAppearance.id}
                className="hero-mouse"
                src={activeAppearance.src}
                alt={`${deviceName} ${activeAppearance.label}外观`}
                draggable={false}
              />
            </button>
          ) : (
            <div className="ud-placeholder-frame">
              <GenericDeviceArt name={deviceName} mark={deviceMark} />
            </div>
          )}

          {appearancePickerVisible && (
            <div className="ud-appearance-picker" role="group" aria-label="设备外观">
              {appearanceOptions.map((option) => {
                const selected = option.id === activeAppearance?.id;
                return (
                  <button
                    key={option.id}
                    type="button"
                    className={`ud-appearance-option ${selected ? "is-active" : ""}`}
                    aria-pressed={selected}
                    aria-label={`${option.label}外观`}
                    title={`切换为${option.label}外观`}
                    onClick={() => selectAppearance(option.id)}
                  >
                    <span className="ud-appearance-swatch">
                      <img src={option.src} alt="" draggable={false} />
                    </span>
                    <span>{option.label}</span>
                  </button>
                );
              })}
            </div>
          )}
        </div>

        <div className="device-info-card ud-info">
          <div className="di-top">
            <div className="ud-info-copy">
              <div className="di-title-row">
                <h2>{deviceName}</h2>
                <span
                  className="hero-profile-badge"
                  style={{ ["--pill-color" as string]: accent, background: withAlpha(accent, 0.12) }}
                >
                  当前配置 · {activeAlias}
                </span>
              </div>
              <p className="ud-firmware">固件 {device.firmware}</p>
            </div>
          </div>

          <div className="stat-grid">
            <div className="stat-tile">
              <span className="stat-icon">
                <Gauge size={17} />
              </span>
              <span className="stat-copy">
                <small>当前 DPI</small>
                <b>{dpiLabel}</b>
              </span>
            </div>
            <div className="stat-tile">
              <span className="stat-icon">
                <Radio size={17} />
              </span>
              <span className="stat-copy">
                <small>回报率</small>
                <b>{formatPolling(activeProfile.pollingRate)}</b>
              </span>
            </div>
            <div className="stat-tile">
              <span className="stat-icon">
                <Layers3 size={17} />
              </span>
              <span className="stat-copy">
                <small>静默高度</small>
                <b>{lodLabel}</b>
              </span>
            </div>
          </div>

          <div className="di-actions">
            <Button
              variant="primary"
              icon={<SlidersHorizontal size={16} />}
              onClick={() => onNavigate("profiles")}
              disabled={sleeping}
              title={sleeping ? "设备睡眠中，移动鼠标唤醒后可编辑" : undefined}
            >
              编辑当前配置
            </Button>
          </div>
        </div>
      </section>

      <div className="device-lower-grid">
        <section className="quick-profiles panel">
          <div className="card-heading-row ud-section-head">
            <h2>三档板载配置</h2>
            <button type="button" className="text-link compact" onClick={() => onNavigate("profiles")}>
              配置中心 <ChevronRight size={15} />
            </button>
          </div>
          <div className="quick-profile-grid">
            {profileMeta.map((meta) => {
              const profile = device.profiles.find((item) => item.id === meta.slot);
              if (!profile) return null;
              const active = meta.slot === device.activeProfile;
              const busy = switching === meta.slot;
              const cardDisabled = profileActionsDisabled;
              const cardLabel = active
                ? `当前配置「${meta.alias}」，点击进入编辑`
                : `切换到「${meta.alias}」`;
              return (
                <div
                  key={meta.slot}
                  className={`quick-profile-card dock-slot ${active ? "is-active" : ""} ${cardDisabled ? "is-disabled" : ""}`}
                  style={{ ["--qp-color" as string]: meta.color, ["--slot-color" as string]: meta.color }}
                  role="button"
                  tabIndex={cardDisabled ? -1 : 0}
                  aria-label={cardDisabled ? `${cardLabel}${sleeping ? "（设备睡眠中）" : ""}` : cardLabel}
                  aria-pressed={active}
                  aria-disabled={cardDisabled || undefined}
                  aria-busy={busy || undefined}
                  onClick={() => void switchProfile(meta.slot)}
                  onKeyDown={(event) => {
                    if (event.target !== event.currentTarget) return;
                    if (event.key === "Enter" || event.key === " ") {
                      event.preventDefault();
                      if (!cardDisabled) void switchProfile(meta.slot);
                    }
                  }}
                >
                  <div className="qp-top">
                    <button
                      type="button"
                      className="qp-icon qp-icon-button"
                      style={{ background: withAlpha(meta.color, 0.14), color: meta.color }}
                      onClick={(event) => {
                        event.stopPropagation();
                        setMetaDialogSlot(meta.slot);
                      }}
                      onKeyDown={(event) => event.stopPropagation()}
                      disabled={cardDisabled || metaDialogSlot !== null}
                      aria-label={`自定义「${meta.alias}」的图标与外观`}
                      aria-haspopup="dialog"
                      title="自定义图标与外观"
                    >
                      {busy ? (
                        <RefreshCw size={18} className="spin" />
                      ) : (
                        <ProfileIcon icon={meta.icon} size={20} />
                      )}
                      {!busy && (
                        <span className="qp-icon-edit-mark" aria-hidden="true">
                          <Pencil size={10} strokeWidth={2.3} />
                        </span>
                      )}
                    </button>
                    {active ? (
                      <span className="active-chip">
                        <span className="qp-active-dot" style={{ background: meta.color }} />
                        使用中
                      </span>
                    ) : (
                      <span className="qp-swap">
                        切换 <ArrowRight size={13} />
                      </span>
                    )}
                  </div>
                  <b className="qp-name">{meta.alias}</b>
                  <div className="qp-specs">
                    <span>
                      <Gauge size={13} /> {profile.activeDpiX} DPI
                    </span>
                    <span>
                      <Radio size={13} /> {formatPolling(profile.pollingRate)}
                    </span>
                  </div>
                  <div className="qp-light">
                    <span
                      className="qp-light-dot"
                      style={{
                        background: profile.lighting.mode === 0 ? "transparent" : profile.lighting.color,
                        borderColor: meta.color,
                        boxShadow:
                          profile.lighting.mode === 0 ? "none" : `0 0 10px ${withAlpha(profile.lighting.color, 0.55)}`,
                      }}
                    />
                    {profile.lighting.mode === 0
                      ? "灯效关闭"
                      : profile.lighting.mode === 5
                        ? "滚轮呼吸"
                        : "滚轮常亮"}
                  </div>
                </div>
              );
            })}
          </div>
        </section>

        <div className="ud-side-stack">
          <section className={`auto-status-card panel ${sleeping ? "is-sleeping" : ""}`}>
            <div className="card-heading-row">
              <div>
                <span className="card-kicker">
                  <span className={`pulse-ring tone-${activeTone}`} /> 自动切换
                </span>
                <h2>{headline}</h2>
              </div>
              <div className="auto-toggle-wrap">
                <span>{sleeping ? "睡眠中" : live.settings.autoSwitchEnabled ? "已开启" : "已暂停"}</span>
                <Switch
                  checked={live.settings.autoSwitchEnabled}
                  onChange={(checked) => void toggleAuto(checked)}
                  disabled={sleeping || togglingAuto}
                  label="自动切换"
                  size="sm"
                />
              </div>
            </div>
            <p className="runtime-message">{autoSummary}</p>
            <div className="ud-auto-foot">
              <button type="button" className="text-link" onClick={() => onNavigate("auto")}>
                管理规则 <ChevronRight size={15} />
              </button>
            </div>
          </section>

          <div className="ud-receiver-slot">
            <ReceiverControls live={live} />
          </div>
        </div>
      </div>

      <ProfileMetaDialog
        open={metaDialogSlot !== null}
        metas={profileMeta}
        initialSlot={metaDialogSlot ?? device.activeProfile}
        onClose={() => setMetaDialogSlot(null)}
        onSaved={onRefreshAll}
      />
    </div>
  );
}
