export type PageKey = "device" | "auto" | "profiles" | "activity" | "settings";
export type Theme = "light" | "dark";
export type ProfileIconKey =
  | "gamepad"
  | "briefcase"
  | "music"
  | "code"
  | "browser"
  | "sparkles"
  | "palette"
  | "plane";

export interface DpiStage {
  x: number;
  y: number;
}

export interface WheelLighting {
  mode: number;
  color: string;
  brightness: number;
  speed: number;
  rawEffect: number[];
}

export type ButtonAction =
  | { kind: "disabled" }
  | { kind: "mouseButton"; code: number }
  | { kind: "keyboard"; modifiers: number; key: number }
  | { kind: "consumer"; usage: number }
  | { kind: "dpi"; function: number; stage: number | null }
  | { kind: "profile"; direction: number }
  | { kind: "pollingRate"; direction: number }
  | { kind: "lod"; direction: number }
  | { kind: "macro"; mode: number; slot: number; repeats: number }
  | { kind: "unknown"; typeCode: number; payload: number[] };

export interface ButtonMapping {
  buttonCode: number;
  action: ButtonAction;
}

export type MacroMouseButton = "left" | "right" | "middle" | "backward" | "forward";

export type MacroStep =
  | { kind: "keyDown"; key: number }
  | { kind: "keyUp"; key: number }
  | { kind: "modifierDown"; modifier: number }
  | { kind: "modifierUp"; modifier: number }
  | { kind: "delay"; ms: number }
  | { kind: "scrollUp" }
  | { kind: "scrollDown" }
  | { kind: "mouseDown"; button: MacroMouseButton }
  | { kind: "mouseUp"; button: MacroMouseButton };

export interface MacroSlot {
  slot: number;
  name: string;
  size: number;
  steps: MacroStep[];
  raw: number[];
  editable: boolean;
}

export interface BeastXv2ProfileSettings {
  lodTenths: number;
  lodMode: "standard" | "precise";
  bhop: { direction: "off" | "both" | "up" | "down"; windowMs: number };
  sensorPosition: { x: number; y: number };
  dynamicDpi: { enabled: boolean; points: Array<{ speed: number; ratioHundredths: number }> };
}

export interface ProfileSettings {
  id: number;
  deviceName: string;
  dpiStageCount: number;
  dpiStages: DpiStage[];
  activeDpiStage: number;
  activeDpiX: number;
  activeDpiY: number;
  independentXy: boolean;
  specialDpiActive: boolean;
  pollingRate: number;
  lodMm: number;
  debounceMs: number;
  sleepSeconds: number;
  angleTuneDeg: number;
  angleSnap: boolean;
  motionSync: boolean;
  buttonCombine: boolean;
  hyperMode: boolean;
  rippleControl: boolean;
  trackingMode: boolean;
  dpiStageColors: string[];
  dpiIndicator: boolean;
  buttons: ButtonMapping[];
  lighting: WheelLighting;
  beastXv2?: BeastXv2ProfileSettings | null;
}

export interface DeviceSnapshot {
  model: string;
  connection: "wired" | "receiver" | "demo" | string;
  connectionLabel: string;
  vendorId: number;
  productId: number;
  devicePid: number;
  firmware: string;
  receiverFirmware: string | null;
  receiverAvailable: boolean;
  batteryPercent: number | null;
  charging: boolean;
  activeProfile: number;
  profileCount: number;
  profiles: ProfileSettings[];
  connected: boolean;
  demo: boolean;
  readAt: string;
  warnings: string[];
}

export interface AppRule {
  id: string;
  processName: string;
  windowTitleContains: string;
  profile: number;
  enabled: boolean;
  note: string;
  createdAt: string;
}

export type TargetSpec =
  | { kind: "onboard"; slot: number }
  | { kind: "local"; profileId: string }
  | { kind: "keep" };

export interface ModelCapabilities {
  profileCount: number;
  dpiMin: number;
  dpiMax: number;
  dpiStep: number;
  dpiStages: number;
  lodValues: number[];
  pollingRatesWired: number[];
  pollingRatesWireless: number[];
  lightDeviceId: number;
  lightEffects: number[];
  keySequenceWired: number[];
  keySequenceReceiver: number[];
  receiverKeyDeviceId: number;
  profileNames: boolean;
  dpiStageColors: boolean;
  dpiIndicator: boolean;
  buttonRemap: boolean;
  receiverState: boolean;
}

export interface DeviceInfo {
  id: string;
  modelKey: string;
  modelName: string;
  modelNameEn: string;
  displayName: string;
  demo: boolean;
  supportLevel: string;
  uiFolder: string;
  capabilities: ModelCapabilities;
  connected: boolean;
  sleeping: boolean;
  connectionLabel: string;
  firmware: string;
  batteryPercent: number | null;
  charging: boolean;
  activeProfile: number;
  profileCount: number;
  fallback: TargetSpec;
  defaultTarget: TargetSpec;
  error: string | null;
  activeLocalProfileId: string | null;
}

export interface SceneRule {
  id: string;
  processName: string;
  windowTitleContains: string;
  enabled: boolean;
  scope: "all" | "devices" | string;
  deviceIds: string[];
  targets: Record<string, TargetSpec>;
  note: string;
  createdAt: string;
}

export interface LocalProfile {
  id: string;
  deviceId: string;
  name: string;
  settings: ProfileSettings;
  createdAt: string;
  updatedAt: string;
}

export interface DeviceRuntimeView {
  deviceId: string;
  displayName: string;
  modelKey: string;
  state: RuntimeState | string;
  message: string;
  matchedRuleId: string | null;
  target: TargetSpec | null;
  targetLabel: string;
  activeProfile: number;
  activeLocalProfileId: string | null;
  candidateSince: string | null;
  suppressedProcess: string | null;
  lastSwitch: LastSwitch | null;
  connected: boolean;
  error: string | null;
}

export interface ProfileMeta {
  slot: number;
  alias: string;
  color: string;
  icon: ProfileIconKey | string;
  note: string;
}

export interface AppSettings {
  autoSwitchEnabled: boolean;
  debounceMs: number;
  fallbackProfile: number | null;
  startOnLogin: boolean;
  startMinimized: boolean;
  theme: Theme | string;
  demoMode: boolean;
  minimizeToTray: boolean;
  officialHubPath: string | null;
}

export interface ReceiverState {
  supported: boolean;
  connection: string;
  lcdEnabled: boolean | null;
  parameterEnabled: boolean | null;
  micEnabled: boolean | null;
}

export interface ReceiverImageInfo {
  index: number;
  size: number;
  width: number;
  height: number;
  kind: number;
}

export interface ReceiverImagePreview {
  index: number;
  size: number;
  width: number;
  height: number;
  kind: number;
  mime: string;
  dataUrl: string;
}

export interface ReceiverImageSelection {
  keepIndex: number | null;
  name: string;
  mime: string;
  bytes: number[];
}

export interface ReceiverImageApplyResult {
  count: number;
  totalBytes: number;
  backupDir: string;
}

export interface ReceiverImageExport extends ReceiverImageInfo {
  path: string;
  pngPath: string | null;
}

export interface ReceiverImageWriteResult {
  index: number;
  size: number;
  width: number;
  height: number;
  backupPath: string;
  readbackVerified: boolean;
}

export interface ActivityEvent {
  id: string;
  timestamp: string;
  kind: string;
  title: string;
  detail: string;
  profile?: number | null;
  process?: string | null;
  source: "auto" | "manual" | "system" | string;
}

export interface ForegroundApp {
  processName: string;
  executablePath: string;
  windowTitle: string;
  pid: number;
}

export interface LastSwitch {
  timestamp: string;
  processName: string;
  profile: number;
  ruleId: string | null;
  source: string;
  success: boolean;
  message: string;
}

export type RuntimeState =
  | "idle"
  | "disabled"
  | "observing"
  | "candidate"
  | "switched"
  | "no_device"
  | "manual_hold"
  | "error";

export interface AutoRuntime {
  state: RuntimeState | string;
  message: string;
  currentApp: ForegroundApp | null;
  matchedRuleId: string | null;
  targetProfile: number | null;
  candidateSince: string | null;
  lastSwitch: LastSwitch | null;
  suppressedProcess: string | null;
  deviceConnected: boolean;
  demoMode: boolean;
  devices: DeviceRuntimeView[];
}

export interface LiveState {
  device: DeviceSnapshot | null;
  runtime: AutoRuntime;
  activity: ActivityEvent[];
  settings: AppSettings;
  connected: boolean;
  deviceError: string | null;
  devices: DeviceInfo[];
  selectedDeviceId: string | null;
  scenes: SceneRule[];
  localProfiles: LocalProfile[];
}

export interface BackupInfo {
  id: string;
  createdAt: string;
  reason: string;
  firmware: string;
  connection: string;
  activeProfile: number;
  sizeBytes: number;
  deviceId?: string | null;
}

export interface BootstrapState {
  appVersion: string;
  dataDir: string;
  device: DeviceSnapshot | null;
  runtime: AutoRuntime;
  activity: ActivityEvent[];
  rules: AppRule[];
  profileMeta: ProfileMeta[];
  settings: AppSettings;
  backups: BackupInfo[];
  connected: boolean;
  deviceError: string | null;
  platform: string;
  huanSupported: boolean;
  devices: DeviceInfo[];
  selectedDeviceId: string | null;
  scenes: SceneRule[];
  localProfiles: LocalProfile[];
  migratedFromV1: boolean;
  catalogVersion: string;
}

export interface ExportResult {
  path: string;
  fileName: string;
  json: string;
}

export const POLLING_RATES = [125, 250, 500, 1000, 2000, 4000, 8000];
export const LOD_VALUES = [0.7, 1.0, 2.0];
export const SLEEP_DISABLED = 65535;
export const PROFILE_COUNT = 3;
export const DPI_STAGE_COLORS = [
  "#FF0000",
  "#0000FF",
  "#00FF00",
  "#FFFF00",
  "#00FFFF",
  "#FF00FF",
];
export const STANDARD_BUTTON_CODES = [1, 2, 3, 4, 5];
export const PROFILE_COLORS = [
  "#2AC8A5",
  "#5B8CFF",
  "#F08A5D",
  "#B084FF",
  "#E5B454",
  "#EE7DA5",
];
export const LIGHT_COLORS = [
  "#FF0000",
  "#FF8000",
  "#FFEA00",
  "#6FFF00",
  "#00FFB7",
  "#0077FF",
  "#2F00FF",
  "#FF00D0",
  "#151515",
  "#FFFFFF",
];
export const PROFILE_ICONS: { key: ProfileIconKey; label: string }[] = [
  { key: "gamepad", label: "游戏" },
  { key: "briefcase", label: "办公" },
  { key: "music", label: "影音" },
  { key: "code", label: "开发" },
  { key: "browser", label: "浏览" },
  { key: "sparkles", label: "创作" },
  { key: "palette", label: "设计" },
  { key: "plane", label: "出行" },
];

export function clamp(value: number, min: number, max: number) {
  return Math.min(max, Math.max(min, value));
}

export function clone<T>(value: T): T {
  return structuredClone(value);
}

export function normalizeHex(value: string): string {
  const clean = value.trim().replace(/^#/, "");
  if (/^[0-9a-fA-F]{6}$/.test(clean)) return `#${clean.toUpperCase()}`;
  if (/^[0-9a-fA-F]{3}$/.test(clean)) {
    return `#${clean
      .split("")
      .map((ch) => ch + ch)
      .join("")
      .toUpperCase()}`;
  }
  return "#FFFFFF";
}

export function hexToRgb(hex: string): [number, number, number] {
  const normalized = normalizeHex(hex).slice(1);
  return [
    parseInt(normalized.slice(0, 2), 16),
    parseInt(normalized.slice(2, 4), 16),
    parseInt(normalized.slice(4, 6), 16),
  ];
}

export function rgbToHex(r: number, g: number, b: number) {
  const part = (v: number) => clamp(Math.round(v), 0, 255).toString(16).padStart(2, "0").toUpperCase();
  return `#${part(r)}${part(g)}${part(b)}`;
}

export function withAlpha(hex: string, alpha: number) {
  const [r, g, b] = hexToRgb(hex);
  return `rgba(${r}, ${g}, ${b}, ${alpha})`;
}

export function defaultWheelEffect(mode = 4, color = "#00FFB7", speed = 6) {
  const [r, g, b] = hexToRgb(color);
  const raw = new Array<number>(24).fill(0);
  raw[0] = mode;
  raw[1] = 0;
  raw[2] = speed;
  raw[3] = r;
  raw[4] = g;
  raw[5] = b;
  return raw;
}

export function wheelFromRaw(raw: number[], brightness = 255): WheelLighting {
  const safe = raw.length === 24 ? raw : defaultWheelEffect();
  return {
    mode: safe[0] ?? 0,
    color: rgbToHex(safe[3] ?? 255, safe[4] ?? 255, safe[5] ?? 255),
    brightness,
    speed: safe[2] ?? 6,
    rawEffect: [...safe],
  };
}

export function normalizeLighting(lighting: WheelLighting): WheelLighting {
  const next = clone(lighting);
  next.color = normalizeHex(next.color);
  if (next.mode === 5 && next.speed === 0) next.speed = 6;
  const [r, g, b] = hexToRgb(next.color);
  const raw = next.rawEffect.length === 24 ? [...next.rawEffect] : defaultWheelEffect();
  raw[0] = next.mode;
  raw[1] = raw[1] ?? 0;
  raw[2] = next.speed;
  raw[3] = r;
  raw[4] = g;
  raw[5] = b;
  next.rawEffect = raw;
  return next;
}

export function defaultProfile(id: number): ProfileSettings {
  const dpi = [800, 1600, 3200, 6400, 12000, 24000];
  return {
    id,
    deviceName: `配置 ${id}`,
    dpiStageCount: 2,
    dpiStages: dpi.map((v) => ({ x: v, y: v })),
    activeDpiStage: 1,
    activeDpiX: 800,
    activeDpiY: 800,
    independentXy: false,
    specialDpiActive: false,
    pollingRate: 1000,
    lodMm: 1,
    debounceMs: 4,
    sleepSeconds: 300,
    angleTuneDeg: 0,
    angleSnap: false,
    motionSync: true,
    buttonCombine: true,
    hyperMode: true,
    rippleControl: false,
    trackingMode: true,
    dpiStageColors: [...DPI_STAGE_COLORS],
    dpiIndicator: false,
    buttons: STANDARD_BUTTON_CODES.map((code) => ({
      buttonCode: code,
      action: { kind: "mouseButton", code },
    })),
    lighting: wheelFromRaw(defaultWheelEffect(4, "#FFFFFF", 6), 255),
  };
}

export function demoProfiles(): ProfileSettings[] {
  const spec = [
    { id: 1, dpi: [800, 1600], active: 2, rate: 4000, debounce: 2, color: "#00E0C6", mode: 4, hyper: true, track: true },
    { id: 2, dpi: [800, 1600, 2400], active: 2, rate: 1000, debounce: 4, color: "#5B8CFF", mode: 4, hyper: false, track: false },
    { id: 3, dpi: [800, 1600, 3200], active: 2, rate: 500, debounce: 6, color: "#FF8A65", mode: 5, hyper: false, track: false },
  ];
  return spec.map((item) => {
    const profile = defaultProfile(item.id);
    const stages = [...item.dpi];
    while (stages.length < 6) {
      stages.push(Math.min(30000, (stages[stages.length - 1] ?? 800) * 2));
    }
    profile.dpiStageCount = item.dpi.length;
    profile.dpiStages = stages.map((v) => ({ x: v, y: v }));
    profile.activeDpiStage = item.active;
    profile.activeDpiX = profile.dpiStages[item.active - 1].x;
    profile.activeDpiY = profile.activeDpiX;
    profile.pollingRate = item.rate;
    profile.debounceMs = item.debounce;
    profile.hyperMode = item.hyper;
    profile.trackingMode = item.track;
    profile.motionSync = true;
    profile.buttonCombine = true;
    profile.lighting = wheelFromRaw(defaultWheelEffect(item.mode, item.color, 4), 230);
    return profile;
  });
}

export function defaultProfileMeta(): ProfileMeta[] {
  return [
    { slot: 1, alias: "配置 1", color: "#2AC8A5", icon: "gamepad", note: "日常与竞技" },
    { slot: 2, alias: "配置 2", color: "#5B8CFF", icon: "briefcase", note: "办公与创作" },
    { slot: 3, alias: "配置 3", color: "#F08A5D", icon: "music", note: "影音与休闲" },
  ];
}

export function demoRules(): AppRule[] {
  const now = new Date().toISOString();
  return [
    {
      id: "demo-game",
      processName: "HuanDemo-Game.exe",
      windowTitleContains: "",
      profile: 1,
      enabled: true,
      note: "演示：竞技游戏 → 高回报率配置",
      createdAt: now,
    },
    {
      id: "demo-work",
      processName: "HuanDemo-Work.exe",
      windowTitleContains: "",
      profile: 2,
      enabled: true,
      note: "演示：办公创作 → 稳定配置",
      createdAt: now,
    },
    {
      id: "demo-music",
      processName: "HuanDemo-Music.exe",
      windowTitleContains: "",
      profile: 3,
      enabled: true,
      note: "演示：影音休闲 → 柔和灯效配置",
      createdAt: now,
    },
  ];
}

export function mockDevice(): DeviceSnapshot {
  return {
    model: "HUAN 8K · 演示设备",
    connection: "demo",
    connectionLabel: "本地演示设备",
    vendorId: 0x36a7,
    productId: 0xa863,
    devicePid: 0xa864,
    firmware: "0.1.1.4-demo",
    receiverFirmware: "0.1.1.4-demo",
    receiverAvailable: true,
    batteryPercent: 86,
    charging: false,
    activeProfile: 1,
    profileCount: 3,
    profiles: demoProfiles(),
    connected: true,
    demo: true,
    readAt: new Date().toISOString(),
    warnings: [],
  };
}

export function defaultSettings(demoMode = false): AppSettings {
  return {
    autoSwitchEnabled: true,
    debounceMs: 600,
    fallbackProfile: null,
    startOnLogin: false,
    startMinimized: false,
    theme: "light",
    demoMode,
    minimizeToTray: true,
    officialHubPath: null,
  };
}

export function emptyRuntime(demoMode = false): AutoRuntime {
  return {
    state: "idle",
    message: "正在初始化前台应用监听",
    currentApp: null,
    matchedRuleId: null,
    targetProfile: null,
    candidateSince: null,
    lastSwitch: null,
    suppressedProcess: null,
    deviceConnected: false,
    demoMode,
    devices: [],
  };
}

export function sleepLabel(seconds: number) {
  if (seconds === 0 || seconds === SLEEP_DISABLED) return "关闭";
  return `${Math.round(seconds / 60)} 分钟`;
}

export function formatPolling(rate: number) {
  return rate >= 1000 ? `${rate / 1000}K Hz` : `${rate} Hz`;
}

export function uid(prefix: string) {
  const random =
    typeof crypto !== "undefined" && "randomUUID" in crypto
      ? crypto.randomUUID().slice(0, 8)
      : Math.random().toString(36).slice(2, 10);
  return `${prefix}-${random}`;
}

export function keepTarget(): TargetSpec {
  return { kind: "keep" };
}

export function targetLabel(
  target: TargetSpec | null | undefined,
  profiles: LocalProfile[],
  deviceId?: string | null,
): string {
  if (!target || target.kind === "keep") return "保持当前";
  if (target.kind === "onboard") return `配置 ${target.slot}`;
  const found = profiles.find(
    (profile) =>
      profile.id === target.profileId && (!deviceId || profile.deviceId === deviceId),
  );
  return found ? `本地配置 · ${found.name}` : `本地配置（缺失 ${target.profileId}）`;
}

export function targetValue(target: TargetSpec | undefined): string {
  if (!target || target.kind === "keep") return "keep";
  if (target.kind === "onboard") return `onboard:${target.slot}`;
  return `local:${target.profileId}`;
}

export function parseTargetValue(value: string): TargetSpec {
  if (value.startsWith("onboard:")) {
    return { kind: "onboard", slot: Number(value.slice("onboard:".length)) };
  }
  if (value.startsWith("local:")) {
    return { kind: "local", profileId: value.slice("local:".length) };
  }
  return { kind: "keep" };
}

export function defaultDemoScenes(): SceneRule[] {
  const now = new Date().toISOString();
  return [
    {
      id: "demo-game",
      processName: "HuanDemo-Game.exe",
      windowTitleContains: "",
      enabled: true,
      scope: "all",
      deviceIds: [],
      targets: {
        "device:demo-huan": { kind: "onboard", slot: 1 },
        "device:demo-ying": { kind: "onboard", slot: 3 },
        "device:demo-beastx": { kind: "local", profileId: "local-demo-beastx-aim" },
        default: { kind: "keep" },
      },
      note: "演示：幻切板载 1、影切板载 3、花•兽 X 应用本地“精准瞄准”",
      createdAt: now,
    },
    {
      id: "demo-work",
      processName: "HuanDemo-Work.exe",
      windowTitleContains: "",
      enabled: true,
      scope: "all",
      deviceIds: [],
      targets: {
        "device:demo-huan": { kind: "onboard", slot: 2 },
        "device:demo-ying": { kind: "onboard", slot: 3 },
        "device:demo-beastx": { kind: "local", profileId: "local-demo-beastx-office" },
        default: { kind: "keep" },
      },
      note: "演示：幻→配置 2、影→配置 3；花•兽 X 应用本地“办公低延迟”",
      createdAt: now,
    },
    {
      id: "demo-music",
      processName: "HuanDemo-Music.exe",
      windowTitleContains: "",
      enabled: true,
      scope: "all",
      deviceIds: [],
      targets: {
        "device:demo-huan": { kind: "onboard", slot: 3 },
        "device:demo-ying": { kind: "local", profileId: "local-demo-ying-movie" },
        "device:demo-beastx": { kind: "onboard", slot: 3 },
        default: { kind: "keep" },
      },
      note: "演示：影应用本地“影音柔光”，其余设备使用各自板载配置",
      createdAt: now,
    },
  ];
}
