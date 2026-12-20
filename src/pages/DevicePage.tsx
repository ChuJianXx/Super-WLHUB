import {
  Activity,
  AppWindow,
  ArrowRight,
  BatteryCharging,
  BatteryMedium,
  CheckCircle2,
  ChevronRight,
  Cpu,
  FlaskConical,
  Gauge,
  HardDriveDownload,
  Layers3,
  MousePointer2,
  Radio,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  SlidersHorizontal,
  Usb,
  Wifi,
  Zap,
} from "lucide-react";
import { useState } from "react";
import { api, errorMessage } from "../lib/api";
import { formatConnectTime, formatDateTime, formatPolling, relativeTime, truncate } from "../lib/format";
import type { ActivityEvent, AutoRuntime, LiveState, PageKey, ProfileMeta } from "../types";
import { withAlpha } from "../types";
import {
  Button,
  IconButton,
  PageHeader,
  ProfileIcon,
  ProfilePill,
  StatusDot,
  Switch,
  activityVisual,
  useToast,
} from "../components/ui";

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
      return "等待设备连接";
    case "error":
      return "切换需要处理";
    case "observing":
      return runtime.targetProfile ? "目标应用的临时配置生效中" : "保持原选择配置";
    default:
      return "自动切换引擎";
  }
}

function runtimeTone(runtime: AutoRuntime): "mint" | "amber" | "red" | "muted" {
  if (runtime.state === "error" || runtime.state === "no_device") return "red";
  if (runtime.state === "disabled" || runtime.state === "manual_hold" || runtime.state === "candidate") return "amber";
  if (runtime.state === "idle") return "muted";
  return "mint";
}

export function DevicePage({
  live,
  profileMeta,
  activity,
  backupsCount,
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
  const [switching, setSwitching] = useState<number | null>(null);
  const [enablingDemo, setEnablingDemo] = useState(false);
  const device = live.device;
  const demo = live.settings.demoMode;
  const selectedInfo = live.devices.find((item) => item.id === live.selectedDeviceId) ?? live.devices[0];

  const toggleAuto = async (enabled: boolean) => {
    try {
      const next = await api.updateSettings({ ...live.settings, autoSwitchEnabled: enabled });
      onLive(next);
      notify(enabled ? "自动切换已开启" : "自动切换已暂停", enabled ? "success" : "info");
    } catch (error) {
      notify(errorMessage(error), "error");
    }
  };

  const switchProfile = async (profile: number) => {
    if (!device) return;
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

  const enableDemo = async () => {
    setEnablingDemo(true);
    try {
      await api.setDemoMode(true);
      await onRefreshAll();
      notify("演示模式已开启，可体验完整自动切换流程");
    } catch (error) {
      notify(errorMessage(error), "error");
    } finally {
      setEnablingDemo(false);
    }
  };

  if (!device) {
    return (
      <div className="page page-device">
        <PageHeader
          eyebrow="MY DEVICE"
          title="我的设备"
      subtitle="本机 HID 读取，按设备场景切换与配置保存全部在本机完成。"
          actions={
            <>
              <Button variant="secondary" icon={<RefreshCw size={16} className={refreshing ? "spin" : ""} />} onClick={() => void onRefreshAll()} disabled={refreshing}>
                重新扫描
              </Button>
              <Button variant="primary" icon={<FlaskConical size={16} />} onClick={() => void enableDemo()} loading={enablingDemo}>
                开启演示模式
              </Button>
            </>
          }
        />
        <section className="disconnect-card panel">
          <div className="disconnect-visual">
            <div className="disconnect-halo halo-one" />
            <div className="disconnect-halo halo-two" />
            <img src="/brand/receiver.png" alt="万灵 8K 接收器" />
            <span className="disconnect-status">
              <StatusDot tone="amber" pulse />
              正在等待设备
            </span>
          </div>
          <div className="disconnect-copy">
            <span className="eyebrow">DEVICE STANDBY</span>
          <h2>连接你的万灵设备</h2>
            <p className="disconnect-message">
              {live.deviceError ?? "请使用数据线直连鼠标，或插入已配对的 8K 接收器并打开鼠标电源。"}
            </p>
            <div className="connect-steps">
              <div className="connect-step">
                <span>01</span>
                <div>
                  <b>退出其他鼠标驱动</b>
                  <p>关闭原厂 HUB、网页驱动与其他鼠标配置工具，避免 HID 接口占用。</p>
                </div>
              </div>
              <div className="connect-step">
                <span>02</span>
                <div>
                  <b>数据线直连或使用 8K 接收器</b>
                  <p>支持 36A7:A864 有线，以及配对 HUAN 的 36A7:A863 接收器。</p>
                </div>
              </div>
              <div className="connect-step">
                <span>03</span>
                <div>
                  <b>重新扫描并选择配置</b>
                  <p>识别后将读回三档板载配置，再设置前台应用自动切换规则。</p>
                </div>
              </div>
            </div>
            <div className="disconnect-actions">
              <Button variant="primary" icon={<RefreshCw size={16} />} onClick={() => void onRefreshAll()} loading={refreshing}>
                重新扫描设备
              </Button>
              <Button variant="secondary" icon={<FlaskConical size={16} />} onClick={() => void enableDemo()} loading={enablingDemo}>
                无设备体验演示模式
              </Button>
              <span className="subtle-note">
                <ShieldCheck size={15} /> 本地通信 · 无云端依赖
              </span>
            </div>
          </div>
        </section>
        <div className="disconnect-feature-grid">
          <div className="mini-feature panel">
            <span className="mini-feature-icon"><AppWindow size={20} /></span>
            <div><b>按应用自动切换</b><p>仅在目标应用位于前台时临时切换；退出目标应用后恢复原选择配置。</p></div>
          </div>
          <div className="mini-feature panel">
            <span className="mini-feature-icon"><SlidersHorizontal size={20} /></span>
            <div><b>本地配置编辑</b><p>DPI、回报率、消抖、休眠、追踪与滚轮灯效统一管理。</p></div>
          </div>
          <div className="mini-feature panel">
            <span className="mini-feature-icon"><RotateCcw size={20} /></span>
            <div><b>写入前备份，写入后回读</b><p>每次保存前自动留存设备快照，异常时可一键恢复。</p></div>
          </div>
        </div>
      </div>
    );
  }

  const activeProfile = device.profiles.find((item) => item.id === device.activeProfile) ?? device.profiles[0];
  const activeMeta = profileMeta.find((item) => item.slot === device.activeProfile) ?? profileMeta[0];
  const targetMeta = live.runtime.targetProfile ? profileMeta.find((item) => item.slot === live.runtime.targetProfile) : null;
  const tone = runtimeTone(live.runtime);
  const ConnIcon = demo ? FlaskConical : device.connection === "receiver" ? Wifi : Usb;
  const batteryPercent = device.batteryPercent;
  const recentActivity = activity.slice(0, 3);

  return (
    <div className="page page-device">
      <PageHeader
        eyebrow="MY DEVICE"
        title="我的设备"
      subtitle={`最近读取于 ${formatConnectTime(device.readAt)} · ${selectedInfo?.connectionLabel ?? "本地 HID"} · 三档板载配置`}
        actions={
          <>
            {demo && (
              <span className="demo-ribbon">
                <FlaskConical size={15} /> 演示模式 · 操作仅作用于虚拟设备
              </span>
            )}
            <Button variant="secondary" icon={<RefreshCw size={16} className={refreshing ? "spin" : ""} />} onClick={() => void onRefreshAll()} disabled={refreshing}>
              刷新设备
            </Button>
          </>
        }
      />

      <section className="device-hero panel" style={{ ["--device-accent" as string]: activeMeta?.color ?? "#2AC8A5" }}>
        <div className="device-visual">
          <div className="hero-orbit orbit-one" />
          <div className="hero-orbit orbit-two" />
          <div className="hero-glow" style={{ background: `radial-gradient(circle, ${withAlpha(activeMeta?.color ?? "#2AC8A5", 0.28)}, transparent 68%)` }} />
          <div className="hero-topline">
            <span className="hero-connection"><ConnIcon size={15} /> {device.connectionLabel}</span>
            <span className="hero-profile-badge"><span style={{ background: activeMeta?.color }} />配置 {device.activeProfile} · 使用中</span>
          </div>
          <img className="hero-mouse" src="/brand/huan-hero.png" alt={selectedInfo ? `${selectedInfo.displayName} 演示外观` : "万灵鼠标"} draggable={false} />
          <div className="profile-dock" role="tablist" aria-label="板载配置">
            {profileMeta.map((meta) => {
              const active = meta.slot === device.activeProfile;
              return (
                <button
                  key={meta.slot}
                  type="button"
                  className={`dock-slot ${active ? "is-active" : ""}`}
                  style={{ ["--slot-color" as string]: meta.color }}
                  onClick={() => void switchProfile(meta.slot)}
                  disabled={switching !== null}
                  title={active ? "当前配置，点击进入编辑" : `切换到 ${meta.alias}`}
                >
                  <span className="dock-slot-icon" style={{ background: active ? meta.color : withAlpha(meta.color, 0.14), color: active ? "#fff" : meta.color }}>
                    {switching === meta.slot ? <RefreshCw size={16} className="spin" /> : <ProfileIcon icon={meta.icon} size={16} color={active ? "#fff" : meta.color} />}
                  </span>
                  <span className="dock-slot-copy">
                    <b>{meta.alias}</b>
                    <small>{active ? "当前使用" : `配置 ${meta.slot}`}</small>
                  </span>
                </button>
              );
            })}
          </div>
        </div>

        <div className="device-info-card">
          <div className="di-top">
            <div>
              <div className="di-title-row">
                <h2>{selectedInfo ? `${selectedInfo.modelName} · ${selectedInfo.modelNameEn}` : "万灵设备"}</h2>
                <span className="soft-chip">{device.connection === "receiver" ? "2.4GHz 无线" : device.connection === "demo" ? "演示设备" : "USB 有线"}</span>
              </div>
              <p>{selectedInfo?.demo ? "本地虚拟设备" : "万灵板载配置"} · 当前固件 v{device.firmware}</p>
            </div>
            <div className="di-connection-mark" title={device.connectionLabel}>
              <ConnIcon size={24} />
              <span>{device.connected ? "在线" : "离线"}</span>
            </div>
          </div>

          <div className="stat-grid">
            <div className="stat-tile">
              <span className="stat-icon"><Gauge size={17} /></span>
              <span className="stat-copy"><small>当前 DPI</small><b>{activeProfile.specialDpiActive ? "音频 DPI" : activeProfile.activeDpiX === activeProfile.activeDpiY ? activeProfile.activeDpiX : `${activeProfile.activeDpiX} × ${activeProfile.activeDpiY}`}</b></span>
            </div>
            <div className="stat-tile">
              <span className="stat-icon"><Radio size={17} /></span>
              <span className="stat-copy"><small>回报率</small><b>{formatPolling(activeProfile.pollingRate)}</b></span>
            </div>
            <div className={`stat-tile ${batteryPercent != null ? "is-battery" : ""}`}>
            <span className="stat-icon">{batteryPercent != null ? (device.charging ? <BatteryCharging size={17} /> : <BatteryMedium size={17} />) : device.connection === "receiver" ? <Wifi size={17} /> : <Usb size={17} />}</span>
              <span className="stat-copy">
                <small>电量</small>
              <b>{batteryPercent != null ? `${device.charging ? "充电中 · " : ""}${batteryPercent}%` : device.connection === "receiver" ? "无线连接 · 电量待读取" : "有线供电"}</b>
              </span>
            </div>
            <div className="stat-tile">
              <span className="stat-icon"><Layers3 size={17} /></span>
              <span className="stat-copy"><small>静默高度</small><b>{activeProfile.lodMm.toFixed(activeProfile.lodMm === 0.7 ? 1 : 0)} mm</b></span>
            </div>
            <div className="stat-tile">
              <span className="stat-icon"><Cpu size={17} /></span>
              <span className="stat-copy"><small>鼠标固件</small><b>{device.firmware}</b></span>
            </div>
            <div className="stat-tile">
              <span className="stat-icon"><Radio size={17} /></span>
              <span className="stat-copy"><small>{device.receiverFirmware ? "接收器固件" : "接收器"}</small><b>{device.receiverFirmware ?? (device.connection === "receiver" ? device.firmware : "未检测到")}</b></span>
            </div>
          </div>

          {device.warnings.length > 0 && (
            <div className="inline-warning">
              <span>读取提示</span>
              <p>{device.warnings.slice(0, 2).join("；")}</p>
            </div>
          )}

          <div className="di-actions">
            <Button variant="primary" icon={<SlidersHorizontal size={16} />} onClick={() => onNavigate("profiles")}>
              编辑当前配置
            </Button>
            <Button variant="secondary" icon={<Zap size={16} />} onClick={() => onNavigate("auto")}>
              自动切换规则
            </Button>
            <span className="di-updated"><StatusDot tone="mint" /> {relativeTime(device.readAt)}读取</span>
          </div>
        </div>
      </section>

      <div className="device-lower-grid">
        <section className="auto-status-card panel">
          <div className="card-heading-row">
            <div>
              <span className="card-kicker"><span className={`pulse-ring tone-${tone}`} /> AUTO SWITCH</span>
              <h2>{runtimeHeadline(live.runtime)}</h2>
            </div>
            <div className="auto-toggle-wrap">
              <span>{live.settings.autoSwitchEnabled ? "已开启" : "已暂停"}</span>
              <Switch checked={live.settings.autoSwitchEnabled} onChange={(checked) => void toggleAuto(checked)} label="自动切换" />
            </div>
          </div>
          <p className="runtime-message">{live.runtime.message}</p>
          <div className="runtime-flow">
            <div className="flow-app">
              <span className="flow-icon"><AppWindow size={17} /></span>
              <div>
                <small>当前前台</small>
                <b>{live.runtime.currentApp?.processName ?? "等待窗口切换"}</b>
                <span>{live.runtime.currentApp ? truncate(live.runtime.currentApp.windowTitle, 26) : "规则引擎每秒检查前台窗口"}</span>
              </div>
            </div>
            <ArrowRight size={18} className="flow-arrow" />
            {targetMeta ? (
              <ProfilePill meta={targetMeta} active compact />
            ) : (
              <div className="flow-keep"><span>原选择配置生效</span><small>非目标应用 / 未指定切换</small></div>
            )}
          </div>
          <button type="button" className="text-link" onClick={() => onNavigate("auto")}>
            管理 {profileMeta.length ? "应用规则与恢复行为" : "自动切换"} <ChevronRight size={15} />
          </button>
        </section>

        <section className="quick-profiles panel">
          <div className="card-heading-row">
            <div>
              <span className="card-kicker">ONBOARD PROFILES</span>
              <h2>三档板载配置</h2>
            </div>
            <button type="button" className="text-link compact" onClick={() => onNavigate("profiles")}>
              打开配置中心 <ChevronRight size={15} />
            </button>
          </div>
          <div className="quick-profile-grid">
            {profileMeta.map((meta) => {
              const profile = device.profiles.find((item) => item.id === meta.slot);
              if (!profile) return null;
              const active = meta.slot === device.activeProfile;
              return (
                <button
                  key={meta.slot}
                  type="button"
                  className={`quick-profile-card ${active ? "is-active" : ""}`}
                  style={{ ["--qp-color" as string]: meta.color }}
                  onClick={() => void switchProfile(meta.slot)}
                  disabled={switching !== null}
                >
                  <div className="qp-top">
                    <span className="qp-icon" style={{ background: withAlpha(meta.color, 0.14), color: meta.color }}>
                      <ProfileIcon icon={meta.icon} size={19} />
                    </span>
                    {active ? <span className="active-chip"><StatusDot tone="mint" /> 使用中</span> : <span className="qp-swap">切换 <ArrowRight size={13} /></span>}
                  </div>
                  <b className="qp-name">{meta.alias}</b>
                  <p>{meta.note || `板载配置 ${meta.slot}`}</p>
                  <div className="qp-specs">
                    <span><Gauge size={13} /> {profile.activeDpiX} DPI</span>
                    <span><Radio size={13} /> {formatPolling(profile.pollingRate)}</span>
                  </div>
                  <div className="qp-light">
                    <span className="qp-light-dot" style={{ background: profile.lighting.mode === 0 ? "transparent" : profile.lighting.color, borderColor: meta.color, boxShadow: profile.lighting.mode === 0 ? "none" : `0 0 10px ${withAlpha(profile.lighting.color, 0.55)}` }} />
                    {profile.lighting.mode === 0 ? "滚轮灯效关闭" : `滚轮 · ${profile.lighting.mode === 5 ? "呼吸" : "常亮"}`}
                  </div>
                </button>
              );
            })}
          </div>
        </section>
      </div>

      <div className="device-bottom-grid">
        <section className="recent-card panel">
          <div className="card-heading-row">
            <div>
              <span className="card-kicker">RECENT ACTIVITY</span>
              <h2>最近动态</h2>
            </div>
            <button type="button" className="text-link compact" onClick={() => onNavigate("activity")}>
              全部记录 <ChevronRight size={15} />
            </button>
          </div>
          <div className="recent-list">
            {recentActivity.length === 0 ? (
              <div className="recent-empty"><Activity size={18} /> 暂无动态，应用切换与配置保存会记录在这里。</div>
            ) : (
              recentActivity.map((event) => {
                const visual = activityVisual(event.kind);
                const Icon = visual.icon;
                return (
                  <div className="recent-item" key={event.id}>
                    <span className={`recent-icon tone-bg-${visual.tone}`}><Icon size={16} /></span>
                    <div className="recent-copy">
                      <b>{event.title}</b>
                      <p>{truncate(event.detail, 50)}</p>
                    </div>
                    <time title={formatDateTime(event.timestamp)}>{relativeTime(event.timestamp)}</time>
                  </div>
                );
              })
            )}
          </div>
        </section>

        <section className="safeguards-card panel">
          <div className="card-heading-row">
            <div>
              <span className="card-kicker">LOCAL BY DESIGN</span>
              <h2>本地保障</h2>
            </div>
            <span className="backup-count"><HardDriveDownload size={15} /> {backupsCount} 份备份</span>
          </div>
          <div className="safeguard-list">
            <div className="safeguard-item">
              <span className="safeguard-icon"><ShieldCheck size={17} /></span>
              <div><b>写入前自动备份</b><p>每次保存配置前先保存三档设备快照，可随时在设置中恢复。</p></div>
            </div>
            <div className="safeguard-item">
              <span className="safeguard-icon"><CheckCircle2 size={17} /></span>
              <div><b>写入后逐项回读校验</b><p>回报率、DPI、传感器与滚轮灯效均以设备回读结果为准。</p></div>
            </div>
            <div className="safeguard-item">
              <span className="safeguard-icon"><MousePointer2 size={17} /></span>
              <div><b>保留原始灯效色表</b><p>只修改滚轮灯区 0，其余 18 字节原厂色表原样写回。</p></div>
            </div>
          </div>
        </section>
      </div>
    </div>
  );
}
