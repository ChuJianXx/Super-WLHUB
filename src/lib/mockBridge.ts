import type {
  AppRule,
  AppSettings,
  AutoRuntime,
  BackupInfo,
  BootstrapState,
  ButtonAction,
  DeviceInfo,
  DeviceRuntimeView,
  DeviceSnapshot,
  ExportResult,
  ForegroundApp,
  LastSwitch,
  LiveState,
  LocalProfile,
  MacroSlot,
  MacroStep,
  ModelCapabilities,
  ProfileMeta,
  ProfileSettings,
  ReceiverState,
  ReceiverImageInfo,
  ReceiverImagePreview,
  ReceiverImageApplyResult,
  ReceiverImageSelection,
  ReceiverImageExport,
  ReceiverImageWriteResult,
  SceneRule,
  TargetSpec,
} from "../types";
import {
  clone,
  defaultProfile,
  defaultProfileMeta,
  defaultSettings,
  defaultWheelEffect,
  emptyRuntime,
  parseTargetValue,
  targetLabel,
  targetValue,
  uid,
  wheelFromRaw,
} from "../types";

function nowIso() {
  return new Date().toISOString();
}

/* ------------------------------------------------------------------ */
/* Scyrox V6S mock (opt-in via globalThis.__WLHUB_V6S_DEMO__)          */
/* ------------------------------------------------------------------ */

const V6S_MOCK_ID = "scyrox-v6s-receiver";

type V6sMockMacroEvent = { code: number; state: number; delay: number };
type V6sMockMacro = { name: string; created: boolean; events: V6sMockMacroEvent[] };
type V6sMockMapping = { key: number; kind: string; action?: number; modifiers?: number; hidKey?: number; usage?: number; mode?: number; count?: number; slot?: number };
type V6sMockOverview = {
  role: "wiredMouse" | "receiver";
  productId: string;
  firmwareVersion: { major: number; minor: number } | null;
  editableFields: string[];
  mouseCard: { batteryPercent: number | null; charging: boolean | null; bodyColorIndex?: number | null };
  snapshot: {
    activeProfileIndex: number; activeDpiLevel: number; dpiStageCount: number; dpi: number[];
    pollingRateIndex: number; lodIndex: number; performanceMode: number; debounceRaw: number;
    sleepMs: number; motionSync: boolean; angleRaw: number; dynamicDpi: boolean;
    samplingMode: boolean; angleSnap: boolean; macros: V6sMockMacro[]; buttonMappings: V6sMockMapping[];
  };
};

function createV6sMockOverview(): V6sMockOverview {
  return {
    role: "receiver",
    productId: "395A:000C",
    firmwareVersion: { major: 21, minor: 21 },
    editableFields: ["pollingRateIndex", "lodIndex", "performanceMode", "debounceRaw", "sleepMs", "angleDegrees", "motionSync", "samplingMode", "angleSnap", "dynamicDpi"],
    mouseCard: { batteryPercent: 65, charging: false, bodyColorIndex: 8 },
    snapshot: {
      activeProfileIndex: 1,
      activeDpiLevel: 1,
      dpiStageCount: 2,
      dpi: [500, 1100, 100, 3200, 6400],
      pollingRateIndex: 3,
      lodIndex: 5,
      performanceMode: 2,
      debounceRaw: 20,
      sleepMs: 600000,
      motionSync: false,
      angleRaw: 0,
      dynamicDpi: false,
      samplingMode: true,
      angleSnap: false,
      macros: [0, 1, 2, 3].map(() => ({ name: "", created: false, events: [] as V6sMockMacroEvent[] })),
      buttonMappings: [0, 1, 2, 3, 4, 5].map((key) => ({ key, kind: "mouse", action: key })),
    },
  };
}

const v6sMock: { enabled: boolean; overview: V6sMockOverview } = {
  enabled: Boolean((globalThis as typeof globalThis & { __WLHUB_V6S_DEMO__?: boolean }).__WLHUB_V6S_DEMO__)
    || (typeof window !== "undefined" && new URLSearchParams(window.location.search).get("v6s") === "1"),
  overview: createV6sMockOverview(),
};

function v6sMockInfo(): DeviceInfo {
  const overview = v6sMock.overview;
  return {
    id: V6S_MOCK_ID,
    modelKey: "scyrox-v6s",
    modelName: "赛洛斯 V6S",
    modelNameEn: "Scyrox V6S",
    displayName: "赛洛斯 V6S",
    demo: true,
    supportLevel: "verified",
    uiFolder: "scyrox-v6s",
    capabilities: {
      profileCount: 4,
      dpiMin: 100,
      dpiMax: 50000,
      dpiStep: 1,
      dpiStages: 5,
      lodValues: [0.7, 0.8, 0.9, 1.0, 1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 1.7],
      pollingRatesWired: [125, 250, 500, 1000, 2000, 4000, 8000],
      pollingRatesWireless: [125, 250, 500, 1000, 2000, 4000, 8000],
      lightDeviceId: 0,
      lightEffects: [],
      keySequenceWired: [],
      keySequenceReceiver: [],
      receiverKeyDeviceId: 0,
      profileNames: false,
      dpiStageColors: false,
      dpiIndicator: false,
      buttonRemap: false,
      receiverState: false,
    },
    connected: true,
    sleeping: false,
    connectionLabel: "2.4GHz 无线接收器",
    firmware: `${overview.firmwareVersion?.major ?? 21}.${overview.firmwareVersion?.minor ?? 21}`,
    batteryPercent: overview.mouseCard.batteryPercent,
    charging: Boolean(overview.mouseCard.charging),
    activeProfile: overview.snapshot.activeProfileIndex + 1,
    profileCount: 4,
    fallback: { kind: "keep" },
    defaultTarget: { kind: "keep" },
    error: null,
    activeLocalProfileId: null,
  };
}

function v6sMockOutcome(success = true, message = "已写入并由设备独立回读确认（浏览器 Mock）") {
  return {
    success,
    changed: success,
    targetVerified: success,
    restoredOnFailure: null,
    message,
    overview: success ? clone(v6sMock.overview) : null,
  };
}

function scyroxOfflineOutcome() {
  return { success: false, changed: false, targetVerified: false, restoredOnFailure: null, message: "浏览器离线预览未连接真实赛洛斯 V6S 设备", overview: null };
}

function atSecondsAgo(seconds: number) {
  return new Date(Date.now() - seconds * 1000).toISOString();
}

function capsFor(modelKey: string): ModelCapabilities {
  const common: ModelCapabilities = {
    profileCount: 3,
    dpiMin: 50,
    dpiMax: 30000,
    dpiStep: 50,
    dpiStages: 6,
    lodValues: [0.7, 1, 2],
    pollingRatesWired: [125, 250, 500, 1000, 2000, 4000, 8000],
    pollingRatesWireless: [125, 250, 500, 1000, 2000, 4000, 8000],
    lightDeviceId: 2,
    lightEffects: [4, 5],
    keySequenceWired: [1, 4, 5, 2, 3],
    keySequenceReceiver: [],
    receiverKeyDeviceId: 1,
    profileNames: true,
    dpiStageColors: true,
    dpiIndicator: false,
    buttonRemap: true,
    receiverState: false,
  };
  if (modelKey === "ying") {
    return {
      ...common,
      pollingRatesWired: [125, 250, 500, 1000],
      lightDeviceId: 0,
      lightEffects: [1, 2, 4, 5],
      keySequenceReceiver: [3, 2, 1],
      receiverKeyDeviceId: 0,
    };
  }
  if (modelKey === "beast-x") {
    return {
      ...common,
      dpiMax: 26000,
      lodValues: [1, 2],
      pollingRatesWired: [125, 250, 500, 1000],
      lightDeviceId: 1,
    };
  }
  if (modelKey === "huan") return { ...common, receiverState: true };
  if (modelKey === "beast-x-v2") return { ...common, dpiMax: 50000, lightDeviceId: 2 };
  return common;
}

function makeProfiles(highRate = true): ProfileSettings[] {
  const spec = [
    [1, [800, 1600], 2, highRate ? 4000 : 1000, 2, "#00E0C6", 4, true],
    [2, [800, 1600, 2400], 2, 1000, 4, "#5B8CFF", 4, false],
    [3, [800, 1600, 3200], 2, 500, 6, "#FF8A65", 5, false],
  ] as const;
  return spec.map(([id, dpi, activeStage, polling, debounce, color, mode, high]) => {
    const profile = defaultProfile(id);
    const stages: { x: number; y: number }[] = dpi.map((v) => ({ x: v, y: v }));
    while (stages.length < 6) {
      const last = stages[stages.length - 1]!.x;
      const next = Math.min(26000, last * 2);
      stages.push({ x: next, y: next });
    }
    profile.dpiStageCount = dpi.length;
    profile.dpiStages = stages;
    profile.activeDpiStage = activeStage;
    profile.activeDpiX = stages[activeStage - 1]!.x;
    profile.activeDpiY = profile.activeDpiX;
    profile.pollingRate = polling;
    profile.debounceMs = debounce;
    profile.lighting = wheelFromRaw(defaultWheelEffect(mode, color, 4), 230);
    profile.hyperMode = high;
    profile.trackingMode = high;
    return profile;
  });
}

function makeSnapshot(
  model: string,
  productId: number,
  devicePid: number,
  battery: number,
  highRate: boolean,
): DeviceSnapshot {
  return {
    model,
    connection: "demo",
    connectionLabel: "本地演示设备",
    vendorId: 0x36a7,
    productId,
    devicePid,
    firmware: "0.2.0-demo",
    receiverFirmware: "0.2.0-demo",
    receiverAvailable: true,
    batteryPercent: battery,
    charging: false,
    activeProfile: 1,
    profileCount: 3,
    profiles: makeProfiles(highRate),
    connected: true,
    demo: true,
    readAt: nowIso(),
    warnings: [],
  };
}

interface MockDevice {
  id: string;
  modelKey: string;
  modelName: string;
  modelNameEn: string;
  displayName: string;
  fallback: TargetSpec;
  defaultTarget: TargetSpec;
  snapshot: DeviceSnapshot;
  software: { profileId: string; workspaceSlot: number; baseline: DeviceSnapshot } | null;
  autoOrigin: number | null;
  suppressedProcess: string | null;
  view: DeviceRuntimeView;
  candidateKey: string | null;
  candidateSince: number | null;
  candidateIso: string | null;
}

interface MockBackup {
  id: string;
  createdAt: string;
  reason: string;
  deviceId: string | null;
  snapshot: DeviceSnapshot;
}

interface MockState {
  settings: AppSettings;
  selectedDeviceId: string;
  devices: MockDevice[];
  deviceMeta: Record<string, ProfileMeta[]>;
  scenes: SceneRule[];
  localProfiles: LocalProfile[];
  activity: LiveState["activity"];
  backups: MockBackup[];
  demoForeground: ForegroundApp | null;
  /** Browser-only visual fixture; never read by the Tauri backend. */
  previewScenario: "none" | "disconnected" | "auto-error";
  runtime: AutoRuntime;
    macros: Record<string, MacroSlot[]>;
  receiver: { lcd: boolean; parameter: boolean; mic: boolean };
}

function initialView(id: string, displayName: string, modelKey: string, snapshot: DeviceSnapshot): DeviceRuntimeView {
  return {
    deviceId: id,
    displayName,
    modelKey,
    state: "observing",
    message: "等待自动引擎评估",
    matchedRuleId: null,
    target: null,
    targetLabel: "保持当前",
    activeProfile: snapshot.activeProfile,
    activeLocalProfileId: null,
    candidateSince: null,
    suppressedProcess: null,
    lastSwitch: null,
    connected: true,
    error: null,
  };
}

function localProfile(
  deviceId: string,
  id: string,
  name: string,
  dpi: number,
  polling: number,
  debounce: number,
  color: string,
): LocalProfile {
  const settings = clone(defaultProfile(1));
  settings.dpiStageCount = 2;
  settings.dpiStages = [
    { x: dpi, y: dpi },
    { x: Math.min(25600, dpi * 2), y: Math.min(25600, dpi * 2) },
    ...settings.dpiStages.slice(2),
  ];
  settings.activeDpiStage = 1;
  settings.activeDpiX = dpi;
  settings.activeDpiY = dpi;
  settings.pollingRate = polling;
  settings.debounceMs = debounce;
  settings.lighting = wheelFromRaw(defaultWheelEffect(4, color, 6), 230);
  return {
    id,
    deviceId,
    name,
    settings,
    createdAt: nowIso(),
    updatedAt: nowIso(),
  };
}

function deviceRecord(dev: MockDevice) {
  return {
    id: dev.id,
    modelKey: dev.modelKey,
    displayName: dev.displayName,
    demo: true,
    fallback: dev.fallback,
    preferredChannel: "demo",
    createdAt: nowIso(),
  };
}

function createInitialState(): MockState {
  const huan: MockDevice = {
    id: "demo-huan",
    modelKey: "huan",
    modelName: "幻",
    modelNameEn: "HUAN",
    displayName: "幻 HUAN 8K",
    fallback: { kind: "keep" },
    defaultTarget: { kind: "keep" },
    snapshot: makeSnapshot("HUAN 8K · 演示设备", 0xa863, 0xa864, 86, true),
    software: null,
    autoOrigin: null,
    suppressedProcess: null,
    view: initialView("demo-huan", "幻 HUAN 8K", "huan", makeSnapshot("HUAN 8K · 演示设备", 0xa863, 0xa864, 86, true)),
    candidateKey: null,
    candidateSince: null,
    candidateIso: null,
  };
  const ying: MockDevice = {
    id: "demo-ying",
    modelKey: "ying",
    modelName: "影",
    modelNameEn: "YING",
    displayName: "影 YING",
    fallback: { kind: "keep" },
    defaultTarget: { kind: "keep" },
    snapshot: makeSnapshot("影 / YING · 演示设备", 0xa874, 0xa875, 92, true),
    software: null,
    autoOrigin: null,
    suppressedProcess: null,
    view: initialView("demo-ying", "影 YING", "ying", makeSnapshot("影 / YING · 演示设备", 0xa874, 0xa875, 92, true)),
    candidateKey: null,
    candidateSince: null,
    candidateIso: null,
  };
  const beast: MockDevice = {
    id: "demo-beastx",
    modelKey: "beast-x",
    modelName: "花•兽 X",
    modelNameEn: "BEAST X",
    displayName: "花•兽 X",
    fallback: { kind: "keep" },
    defaultTarget: { kind: "keep" },
    snapshot: makeSnapshot("花•兽 X / BEAST X · 演示设备", 0xa883, 0xa884, 74, true),
    software: null,
    autoOrigin: null,
    suppressedProcess: null,
    view: initialView("demo-beastx", "花•兽 X", "beast-x", makeSnapshot("花•兽 X / BEAST X · 演示设备", 0xa883, 0xa884, 74, true)),
    candidateKey: null,
    candidateSince: null,
    candidateIso: null,
  };
  const devices: MockDevice[] = [huan, ying, beast];
  let v2Demo: MockDevice | null = null;
  if ((globalThis as typeof globalThis & { __WLHUB_V2_DEMO__?: boolean }).__WLHUB_V2_DEMO__) {
    const snapshot = makeSnapshot("BEAST X V2 · 演示设备", 0xa856, 0xa857, 81, true);
    snapshot.profiles = snapshot.profiles.map((profile, index) => ({
      ...profile,
      beastXv2: {
        lodTenths: [10, 13, 15][index],
        lodMode: index === 0 ? "precise" : "standard",
        bhop: { direction: index === 0 ? "up" : "off", windowMs: index === 0 ? 200 : 0 },
        sensorPosition: { x: index === 0 ? 1 : 0, y: index === 0 ? -1 : 0 },
        dynamicDpi: {
          enabled: index === 0,
          points: index === 0 ? [
            { speed: 0, ratioHundredths: 100 },
            { speed: 20, ratioHundredths: 262 },
            { speed: 40, ratioHundredths: 480 },
          ] : [{ speed: 0, ratioHundredths: 100 }],
        },
      },
    }));
    v2Demo = {
      id: "demo-v2",
      modelKey: "beast-x-v2",
      modelName: "BEAST X V2",
      modelNameEn: "BEAST X V2",
      displayName: "BEAST X V2",
      fallback: { kind: "keep" },
      defaultTarget: { kind: "keep" },
      snapshot,
      software: null,
      autoOrigin: null,
      suppressedProcess: null,
      view: initialView("demo-v2", "BEAST X V2", "beast-x-v2", clone(snapshot)),
      candidateKey: null,
      candidateSince: null,
      candidateIso: null,
    };
    devices.push(v2Demo);
  }
  const now = nowIso();
  const scenes: SceneRule[] = [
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
  const localProfiles = [
    localProfile("demo-huan", "local-demo-huan-focus", "专注 1600", 1600, 2000, 2, "#00E0C6"),
    localProfile("demo-ying", "local-demo-ying-movie", "影音柔光", 1600, 1000, 6, "#FF8A65"),
    localProfile("demo-beastx", "local-demo-beastx-aim", "精准瞄准", 1600, 1000, 2, "#FF3B30"),
    localProfile("demo-beastx", "local-demo-beastx-office", "办公低延迟", 1000, 500, 5, "#5B8CFF"),
  ];
  return {
    settings: { ...defaultSettings(true), debounceMs: 350 },
    selectedDeviceId: v6sMock.enabled ? V6S_MOCK_ID : "demo-huan",
    devices,
    deviceMeta: {
      "demo-huan": defaultProfileMeta(),
      "demo-ying": defaultProfileMeta(),
      "demo-beastx": defaultProfileMeta(),
      ...(v2Demo ? { "demo-v2": defaultProfileMeta() } : {}),
    },
    scenes,
    localProfiles,
    activity: [
      {
        id: "seed-3",
        timestamp: atSecondsAgo(24),
        kind: "device",
        title: "多设备演示已就绪",
        detail: "幻 HUAN 8K、影 YING、花•兽 X 上线；自动切换规则可为每台设备独立选择目标配置",
        profile: 1,
        process: null,
        source: "system",
      },
      {
        id: "seed-2",
        timestamp: atSecondsAgo(95),
        kind: "rule",
        title: "已载入三设备演示场景",
        detail: "同一前台应用：幻切板载、影切板载、花•兽 X 应用本地软件配置",
        profile: null,
        process: null,
        source: "system",
      },
      {
        id: "seed-1",
        timestamp: atSecondsAgo(210),
        kind: "settings",
        title: "自动切换引擎已启动",
        detail: "每设备独立防抖、手动保持、写入回读和失败重试",
        profile: null,
        process: null,
        source: "system",
      },
    ],
    backups: [],
    demoForeground: null,
    previewScenario: "none",
    runtime: emptyRuntime(true),
    macros: {},
  receiver: { lcd: true, parameter: true, mic: true },
  };
}

const state: MockState = createInitialState();

function macrosFor(deviceId: string): MacroSlot[] {
  if (!state.macros[deviceId]) {
    state.macros[deviceId] = [1, 2, 3, 4].map((slot) => ({ slot, name: "", size: 0, steps: [], raw: [], editable: true }));
  }
  return state.macros[deviceId];
}

function encodeMockMacro(steps: MacroStep[]): number[] {
  if (!steps.length) throw new Error("宏至少需要一个事件（按键或延时）");
  if (steps.length > 128) throw new Error("宏事件数量最多 128 条");
  const out: number[] = [];
  const mouseBits: Record<string, number> = { left: 1, right: 2, middle: 4, backward: 8, forward: 16 };
  let mouseMask = 0;
  for (const step of steps) {
    if (step.kind === "scrollUp" || step.kind === "scrollDown") {
      out.push(16, step.kind === "scrollUp" ? 1 : 0);
      continue;
    }
    if (step.kind === "mouseDown" || step.kind === "mouseUp") {
      const bit = mouseBits[step.button];
      if (!bit) throw new Error("宏鼠标事件包含未知按键");
      if (step.kind === "mouseDown") {
        if (mouseMask & bit) throw new Error("宏中同一鼠标按键在未松开前不能再次按下");
        mouseMask |= bit;
      } else {
        if (!(mouseMask & bit)) throw new Error("宏中鼠标按键未按下就出现松开事件");
        mouseMask &= ~bit;
      }
      out.push(1, mouseMask);
      continue;
    }
    if (step.kind === "keyDown" || step.kind === "keyUp") {
      if (!Number.isInteger(step.key) || step.key < 1 || step.key > 255) throw new Error("宏键盘事件缺少有效 HID 键码");
      out.push(step.kind === "keyDown" ? 2 : 3, step.key);
    } else if (step.kind === "modifierDown" || step.kind === "modifierUp") {
      if (![1, 2, 4, 8, 16, 32, 64, 128].includes(step.modifier)) throw new Error(`宏修饰键必须为单个官方掩码位：0x${step.modifier.toString(16)}`);
      out.push(step.kind === "modifierDown" ? 9 : 10, step.modifier);
    } else {
      if (!Number.isInteger(step.ms) || step.ms < 1 || step.ms > 60000) throw new Error("宏延时必须在 1..=60000 ms 之间");
      if (step.ms <= 0xff) out.push(32, step.ms);
      else out.push(33, (step.ms >> 8) & 0xff, step.ms & 0xff);
    }
  }
  if (mouseMask !== 0) throw new Error("宏结束时仍有未松开的鼠标按键，请补全松开事件");
  if (out.length > 1024) throw new Error("宏数据超过 1024 字节上限");
  return out;
}

function log(
  kind: string,
  title: string,
  detail: string,
  profile: number | null = null,
  process: string | null = null,
  source = "manual",
) {
  state.activity.unshift({
    id: uid("evt"),
    timestamp: nowIso(),
    kind,
    title,
    detail,
    profile,
    process,
    source,
  });
  state.activity = state.activity.slice(0, 200);
}

function modelDisplay(dev: MockDevice) {
  return dev.modelKey === "huan" ? "幻 HUAN 8K" : dev.modelKey === "ying" ? "影 YING" : "花•兽 X";
}

function validateForModel(dev: MockDevice, settings: ProfileSettings) {
  const caps = capsFor(dev.modelKey);
  if (![1, 2, 3].includes(settings.id)) throw new Error("配置槽位必须在 1..=3 之间");
  if (settings.dpiStages.length !== 6) throw new Error("DPI 阶段必须保留 6 个槽位");
  for (const stage of settings.dpiStages) {
    for (const value of [stage.x, stage.y]) {
      if (value < 50 || value > 50000 || value % 50 !== 0) {
        throw new Error("DPI 必须为 50 的倍数且在 50..=50000 之间");
      }
      if (value > caps.dpiMax) throw new Error(`${modelDisplay(dev)} 的 DPI 上限为 ${caps.dpiMax}`);
    }
  }
  if (!caps.lodValues.some((v) => Math.abs(v - settings.lodMm) < 0.005)) {
    throw new Error(`${modelDisplay(dev)} 不支持 ${settings.lodMm} mm 静默高度`);
  }
  const allowedRates = dev.snapshot.connection === "wired" ? caps.pollingRatesWired : caps.pollingRatesWireless;
  if (!allowedRates.includes(settings.pollingRate)) {
    throw new Error(`${modelDisplay(dev)} 不支持 ${settings.pollingRate} Hz 回报率`);
  }
    if (settings.lighting.mode !== 0 && !caps.lightEffects.includes(settings.lighting.mode)) throw new Error(`${modelDisplay(dev)} 不支持该灯效模式`);
  if (settings.debounceMs < 0 || settings.debounceMs > 15) throw new Error("按键消抖必须在 0..=15 ms 之间");
  if (Math.abs(settings.angleTuneDeg) > 30) throw new Error("角度调整必须在 -30°..=30° 之间");
  if (!Array.isArray(settings.dpiStageColors) || settings.dpiStageColors.length !== 6) {
    throw new Error("DPI 阶段指示灯色必须为 6 个颜色");
  }
  for (const color of settings.dpiStageColors) {
    if (!/^#[0-9a-fA-F]{6}$/.test(color)) throw new Error("DPI 阶段指示灯色格式无效");
  }
  if (settings.dpiIndicator && !caps.dpiIndicator) {
    throw new Error(`${modelDisplay(dev)} 未提供 DPI 指示灯，已阻止写入该开关`);
  }
  if (settings.beastXv2) {
    if (dev.modelKey !== "beast-x-v2") throw new Error(`${modelDisplay(dev)} 不支持写入 BEAST X V2 专属设置`);
    const v2 = settings.beastXv2;
    if (!Number.isInteger(v2.lodTenths) || v2.lodTenths < 7 || v2.lodTenths > 20 || !["standard", "precise"].includes(v2.lodMode)) throw new Error("V2 精确 LOD 无效");
    if (!["off", "both", "up", "down"].includes(v2.bhop.direction) || !Number.isInteger(v2.bhop.windowMs) || v2.bhop.windowMs < 0 || v2.bhop.windowMs > 750) throw new Error("V2 BHop 无效");
    for (const value of [v2.sensorPosition.x, v2.sensorPosition.y]) if (!Number.isInteger(value) || value < -5 || value > 5) throw new Error("V2 传感器位置无效");
    if (!v2.dynamicDpi.points.length || v2.dynamicDpi.points.length > 12 || v2.dynamicDpi.points.some((point) => !Number.isInteger(point.speed) || point.speed < 0 || point.speed > 250 || !Number.isInteger(point.ratioHundredths) || point.ratioHundredths < 10 || point.ratioHundredths > 800)) throw new Error("V2 动态 DPI 无效");
  }
  if (settings.buttons && settings.buttons.length > 0) {
    if (!caps.buttonRemap) throw new Error(`${modelDisplay(dev)} 的官方能力表未开放按键重映射`);
    const codes = settings.buttons.map((mapping) => mapping.buttonCode);
    if (codes.length !== 5 || codes.some((code, index) => code !== index + 1)) {
      throw new Error("按键映射必须完整覆盖物理按键槽位 1..=5 且不重复");
    }
    for (const mapping of settings.buttons) validateButtonAction(mapping.action);
    if (!settings.buttons.some((mapping) => mapping.action.kind === "mouseButton" && mapping.action.code === 1)) {
      throw new Error("至少保留一个左键，已阻止写入该按键方案");
    }
  }
}

function validateButtonAction(action: ButtonAction) {
  switch (action.kind) {
    case "disabled":
    case "unknown":
      return;
    case "mouseButton":
      if (![1, 2, 3, 4, 5, 6, 7, 8, 16, 17, 18, 19, 20, 21, 28, 29, 30, 31, 33, 34, 35, 36, 48, 49, 50].includes(action.code)) {
        throw new Error(`不支持的鼠标按键代码：${action.code}`);
      }
      return;
    case "keyboard":
      if (!Number.isInteger(action.key) || action.key < 0x04 || action.key > 0xe7) {
        throw new Error("键盘按键映射的 HID 键码无效");
      }
      if (!Number.isInteger(action.modifiers) || action.modifiers < 0 || action.modifiers > 15) {
        throw new Error("键盘修饰键掩码必须在 0..=15 之间");
      }
      return;
    case "consumer":
      if (!Number.isInteger(action.usage) || action.usage <= 0 || action.usage > 0xffff) {
        throw new Error("多媒体按键映射的用途码无效");
      }
      return;
    case "dpi":
      if (![1, 2, 5, 6, 7].includes(action.function)) throw new Error(`不支持的 DPI 按键功能：${action.function}`);
      if (action.function === 5 && !(action.stage && action.stage >= 1 && action.stage <= 6)) throw new Error("DPI 锁定阶段必须在 1..=6 之间");
      return;
    case "profile":
    case "pollingRate":
    case "lod":
      if (![1, 2, 3, 4].includes(action.direction)) throw new Error("方向功能必须在 1..=4 之间");
      return;
    case "macro":
      if (![1, 2, 3].includes(action.mode) || ![1, 2, 3, 4].includes(action.slot)) throw new Error("宏绑定模式或槽位无效");
      if (action.mode === 1 && (!Number.isInteger(action.repeats) || action.repeats < 1 || action.repeats > 255)) throw new Error("宏执行次数必须在 1..=255 之间");
      return;
  }
}

function sameProfile(a: ProfileSettings, b: ProfileSettings) {
  const n = Math.max(a.dpiStageCount, b.dpiStageCount);
  const stagesA = a.dpiStages.slice(0, n);
  const stagesB = b.dpiStages.slice(0, n);
  return (
    a.id === b.id &&
    a.dpiStageCount === b.dpiStageCount &&
    a.activeDpiStage === b.activeDpiStage &&
    a.independentXy === b.independentXy &&
    JSON.stringify(stagesA) === JSON.stringify(stagesB) &&
    a.pollingRate === b.pollingRate &&
    Math.abs(a.lodMm - b.lodMm) < 0.005 &&
    a.debounceMs === b.debounceMs &&
    a.sleepSeconds === b.sleepSeconds &&
    a.angleTuneDeg === b.angleTuneDeg &&
    a.angleSnap === b.angleSnap &&
    a.motionSync === b.motionSync &&
    a.buttonCombine === b.buttonCombine &&
    a.hyperMode === b.hyperMode &&
    a.rippleControl === b.rippleControl &&
    a.trackingMode === b.trackingMode &&
    JSON.stringify(a.dpiStageColors) === JSON.stringify(b.dpiStageColors) &&
    a.dpiIndicator === b.dpiIndicator &&
    JSON.stringify(a.buttons ?? []) === JSON.stringify(b.buttons ?? []) &&
    JSON.stringify(a.lighting) === JSON.stringify(b.lighting) &&
    JSON.stringify(a.beastXv2 ?? null) === JSON.stringify(b.beastXv2 ?? null)
  );
}

let backupSequence = 0;
let mockReceiverApplied: ReceiverImagePreview[] | null = null;
function backup(dev: MockDevice, reason: string) {
  const entry: MockBackup = {
    id: `backup-${Date.now()}-${++backupSequence}`,
    createdAt: nowIso(),
    reason,
    deviceId: dev.id,
    snapshot: clone(dev.snapshot),
  };
  state.backups.unshift(entry);
  const macro = reason.includes("宏");
  const siblings = state.backups.filter((item) => item.deviceId === dev.id && item.reason.includes("宏") === macro);
  const retained = new Set(siblings.slice(0, macro ? 40 : 3).map((item) => item.id));
  state.backups = state.backups.filter((item) => item.deviceId !== dev.id || item.reason.includes("宏") !== macro || retained.has(item.id));
  return entry;
}

function infoFor(dev: MockDevice): DeviceInfo {
  const caps = capsFor(dev.modelKey);
  return {
    id: dev.id,
    modelKey: dev.modelKey,
    modelName: dev.modelName,
    modelNameEn: dev.modelNameEn,
    displayName: dev.displayName,
    demo: true,
    supportLevel: dev.modelKey === "huan" ? "verified" : "protocol-ready",
    uiFolder: dev.modelKey === "huan" ? "WLX_HUAN" : dev.modelKey === "ying" ? "WL_YING" : "WLX_EID",
    capabilities: caps,
    connected: state.previewScenario !== "disconnected",
    sleeping: false,
    connectionLabel: "本地演示设备",
    firmware: dev.snapshot.firmware,
    batteryPercent: dev.snapshot.batteryPercent,
    charging: false,
    activeProfile: dev.snapshot.activeProfile,
    profileCount: 3,
    fallback: dev.fallback,
    defaultTarget: dev.defaultTarget,
    error: state.previewScenario === "disconnected" ? "设备离线" : null,
    activeLocalProfileId: dev.software?.profileId ?? null,
  };
}

function selectedDevice() {
  return state.devices.find((dev) => dev.id === state.selectedDeviceId) ?? state.devices[0]!;
}

function deviceById(id: string | null | undefined) {
  const found = id ? state.devices.find((dev) => dev.id === id) : selectedDevice();
  if (!found) throw new Error("找不到指定设备");
  return found;
}

function projectedRules(dev: MockDevice): AppRule[] {
  return state.scenes
    .filter((scene) => scene.enabled && (scene.scope === "all" || scene.deviceIds.includes(dev.id)))
    .flatMap((scene) => {
      const target =
        scene.targets[`device:${dev.id}`] ??
        scene.targets[`model:${dev.modelKey}`] ??
        scene.targets.default ??
        { kind: "keep" as const };
      if (target.kind !== "onboard") return [];
      return [
        {
          id: scene.id,
          processName: scene.processName,
          windowTitleContains: scene.windowTitleContains,
          profile: target.slot,
          enabled: scene.enabled,
          note: scene.note,
          createdAt: scene.createdAt,
        },
      ];
    });
}

function mirror(runtime: AutoRuntime, dev: MockDevice) {
  const view = dev.view;
  runtime.state = view.state;
  runtime.message = view.message;
  runtime.matchedRuleId = view.matchedRuleId;
  runtime.targetProfile = view.target?.kind === "onboard" ? view.target.slot : null;
  runtime.candidateSince = view.candidateSince;
  runtime.suppressedProcess = view.suppressedProcess;
  runtime.lastSwitch = view.lastSwitch;
  runtime.deviceConnected = true;
}

function liveState(): LiveState {
  tick();
  const sel = selectedDevice();
  const disconnected = state.previewScenario === "disconnected";
  const autoError = state.previewScenario === "auto-error";
  const runtime = clone(state.runtime);
  runtime.currentApp = state.demoForeground ? clone(state.demoForeground) : null;
  runtime.demoMode = true;
  runtime.devices = state.devices.map((dev) => {
    const view = clone(dev.view);
    if (disconnected) {
      view.connected = false;
      view.state = "error";
      view.error = `${dev.displayName} 恢复原选择配置失败，2192 ms 后重试`;
      view.message = view.error;
    } else if (autoError) {
      view.state = "error";
      view.error = `${dev.displayName} 恢复原选择配置失败，2192 ms 后重试`;
      view.message = view.error;
    }
    return view;
  });
  mirror(runtime, sel);
  if (disconnected || autoError) {
    runtime.state = "error";
    runtime.message = runtime.devices.find((view) => view.deviceId === sel.id)?.message ?? "";
    runtime.deviceConnected = !disconnected;
  }
  const selectedIsV6s = v6sMock.enabled && state.selectedDeviceId === V6S_MOCK_ID;
  return {
    device: disconnected || selectedIsV6s ? null : clone(sel.snapshot),
    runtime,
    activity: clone(state.activity.slice(0, 40)),
    settings: clone(state.settings),
    connected: !disconnected,
    deviceError: null,
    devices: v6sMock.enabled ? [...state.devices.map(infoFor), v6sMockInfo()] : state.devices.map(infoFor),
    selectedDeviceId: state.selectedDeviceId,
    scenes: clone(state.scenes),
    localProfiles: clone(state.localProfiles),
  };
}

function bootstrap(): BootstrapState {
  const live = liveState();
  return {
    appVersion: "0.27.2-mock",
    dataDir: "浏览器离线预览（不写入真实设备）",
    device: live.device,
    runtime: live.runtime,
    activity: clone(state.activity),
    rules: projectedRules(selectedDevice()),
    profileMeta: clone(state.deviceMeta[state.selectedDeviceId] ?? defaultProfileMeta()),
    settings: live.settings,
    backups: state.backups.map<BackupInfo>((entry) => ({
      id: entry.id,
      createdAt: entry.createdAt,
      reason: entry.reason,
      firmware: entry.snapshot.firmware,
      connection: entry.snapshot.connectionLabel,
      activeProfile: entry.snapshot.activeProfile,
      sizeBytes: JSON.stringify(entry).length,
      deviceId: entry.deviceId,
    })),
    connected: true,
    deviceError: null,
    platform: "Browser · mock device bridge",
    huanSupported: true,
    devices: live.devices,
    selectedDeviceId: live.selectedDeviceId,
    scenes: live.scenes,
    localProfiles: live.localProfiles,
    migratedFromV1: false,
    catalogVersion: "official-1.0.43",
  };
}

function resolveTarget(scene: SceneRule, dev: MockDevice): TargetSpec {
  return (
    scene.targets[`device:${dev.id}`] ??
    scene.targets[`model:${dev.modelKey}`] ??
    scene.targets.default ?? { kind: "keep" }
  );
}

function restoreBaseline(dev: MockDevice) {
  if (!dev.software) return false;
  dev.snapshot = clone(dev.software.baseline);
  dev.software = null;
  dev.autoOrigin = null;
  log(
    "auto-switch",
    `已恢复 ${dev.displayName} 的原始板载配置`,
    "退出本地软件配置，恢复首次应用前的完整快照",
    dev.snapshot.activeProfile,
    state.demoForeground?.processName ?? null,
    "auto",
  );
  return true;
}

function applyLocal(dev: MockDevice, profile: LocalProfile, appName: string, ruleId: string | null) {
  if (!dev.software) {
    backup(dev, "应用本地配置前自动备份");
    const baseline = clone(dev.snapshot);
    // A local target may directly replace an onboard target. The temporary
    // onboard slot must not become the baseline to restore on exit.
    if (dev.autoOrigin !== null) baseline.activeProfile = dev.autoOrigin;
    if (dev.autoOrigin === null) dev.autoOrigin = dev.snapshot.activeProfile;
    dev.software = {
      profileId: profile.id,
      workspaceSlot: dev.snapshot.activeProfile,
      baseline,
    };
  }
  const slot = dev.software.workspaceSlot;
  const target = clone(profile.settings);
  target.id = slot;
  validateForModel(dev, target);
  dev.snapshot.profiles[slot - 1] = target;
  dev.software.profileId = profile.id;
  dev.snapshot.readAt = nowIso();
  const last: LastSwitch = {
    timestamp: nowIso(),
    processName: appName,
    profile: slot,
    ruleId,
    source: "auto",
    success: true,
    message: `已为 ${appName} 在 ${dev.displayName} 上应用本地配置“${profile.name}”`,
  };
  dev.view.state = "switched";
  dev.view.message = last.message;
  dev.view.lastSwitch = last;
  dev.view.activeProfile = slot;
  dev.view.activeLocalProfileId = profile.id;
  log(
    "auto-switch",
    `自动应用本地配置 · ${dev.displayName} → “${profile.name}”`,
    `${appName}${ruleId ? ` 命中场景 ${ruleId}` : ""} · 写入配置 ${slot} 并回读校验`,
    slot,
    appName,
    "auto",
  );
}

function switchOnboard(dev: MockDevice, slot: number, appName: string, ruleId: string | null, source: string) {
  restoreBaseline(dev);
  const beforeProfile = dev.snapshot.activeProfile;
  dev.snapshot.activeProfile = slot;
  if (source === "auto") {
    const origin = dev.autoOrigin ?? beforeProfile;
    dev.autoOrigin = origin === slot ? null : origin;
  } else {
    // Manual choice becomes the new original; restore has consumed it.
    dev.autoOrigin = null;
  }
  dev.snapshot.readAt = nowIso();
  const last: LastSwitch = {
    timestamp: nowIso(),
    processName: appName,
    profile: slot,
    ruleId,
    source,
    success: true,
    message:
      source === "auto"
        ? `已为 ${appName} 将 ${dev.displayName} 切换到配置 ${slot}`
        : source === "restore"
          ? `${appName} 已不是自动切换目标，${dev.displayName} 已恢复原选择配置 ${slot}`
        : `已手动将 ${dev.displayName} 切换到配置 ${slot}`,
  };
  dev.view.activeProfile = slot;
  dev.view.activeLocalProfileId = null;
  dev.view.lastSwitch = last;
  dev.view.state = source === "manual" ? "manual_hold" : source === "restore" ? "restored" : "switched";
  dev.view.message = last.message;
  log(
    "auto-switch",
    `${source === "restore" ? "退出目标应用 · 恢复原配置" : source === "auto" ? "自动切换" : "手动切换"} · ${dev.displayName} → 配置 ${slot}`,
    source === "auto"
      ? `${appName}${ruleId ? ` 命中场景 ${ruleId}` : " 使用设备默认目标"}`
          : source === "restore"
            ? `已离开目标应用，立即恢复原选择配置 ${slot}`
            : `当前前台：${appName}（手动选择，成为新的原选择配置，离开后仍保持）`,
    slot,
    appName,
    source,
  );
}

function restoreAutoOverride(dev: MockDevice, appName: string | null, reason: string): boolean {
  if (!dev.software && dev.autoOrigin === null) return false;
  const process = appName ?? "当前前台";
  if (dev.software) {
    restoreBaseline(dev);
  } else {
    const slot = dev.autoOrigin!;
    if (dev.snapshot.activeProfile !== slot) {
      switchOnboard(dev, slot, process, null, "restore");
    } else {
      dev.autoOrigin = null;
    }
  }
  const profile = dev.snapshot.activeProfile;
  const message = `${process} ${reason}，${dev.displayName} 已恢复原选择配置 ${profile}`;
  const last: LastSwitch = {
    timestamp: nowIso(),
    processName: process,
    profile,
    ruleId: null,
    source: "auto",
    success: true,
    message,
  };
  dev.candidateKey = null;
  dev.candidateSince = null;
  dev.view.state = "restored";
  dev.view.message = message;
  dev.view.error = null;
  dev.view.lastSwitch = last;
  dev.view.target = { kind: "onboard", slot: profile };
  dev.view.targetLabel = `原配置 ${profile}`;
  dev.view.matchedRuleId = null;
  dev.view.candidateSince = null;
  dev.view.activeProfile = profile;
  dev.view.activeLocalProfileId = null;
  return true;
}

function tick() {
  const app = state.demoForeground;
  const processKey = app?.processName.toLowerCase() ?? "";
  for (const dev of state.devices) {
    dev.view.connected = true;
    dev.view.activeProfile = dev.snapshot.activeProfile;
    dev.view.activeLocalProfileId = dev.software?.profileId ?? null;
    dev.view.suppressedProcess = dev.suppressedProcess;
    if (!app) {
      dev.candidateKey = null;
      dev.candidateSince = null;
      const fallback = dev.defaultTarget;
      if (fallback.kind === "onboard") {
        if (dev.software || dev.snapshot.activeProfile !== fallback.slot) {
          switchOnboard(dev, fallback.slot, "当前前台", null, "auto");
        }
        dev.autoOrigin = null;
        dev.view.state = "restored";
        dev.view.message = `已恢复到默认配置 ${fallback.slot}`;
        dev.view.target = clone(fallback);
        dev.view.targetLabel = `默认配置 ${fallback.slot}`;
        dev.view.matchedRuleId = null;
        dev.view.candidateSince = null;
        continue;
      }
      if (restoreAutoOverride(dev, null, "已离开目标应用")) continue;
      dev.view.state = "observing";
      dev.view.message = "演示模式：选择模拟前台应用以验证规则引擎";
      dev.view.target = null;
      dev.view.targetLabel = "保持当前";
      dev.view.matchedRuleId = null;
      continue;
    }
    if (!state.settings.autoSwitchEnabled) {
      if (restoreAutoOverride(dev, app.processName, "自动切换已暂停")) continue;
      dev.view.state = "disabled";
      dev.view.message = "自动切换已暂停；仍可手动切换或编辑配置";
      dev.candidateKey = null;
      dev.candidateSince = null;
      continue;
    }
    if (dev.suppressedProcess && dev.suppressedProcess !== processKey) {
      dev.suppressedProcess = null;
      dev.view.suppressedProcess = null;
    }
    const scene = state.scenes.find(
      (item) =>
        item.enabled &&
        (item.scope === "all" || item.deviceIds.includes(dev.id)) &&
        item.processName.trim().toLowerCase() === processKey &&
        (!item.windowTitleContains.trim() ||
          app.windowTitle.toLowerCase().includes(item.windowTitleContains.trim().toLowerCase())),
    );
    const target: TargetSpec = scene ? resolveTarget(scene, dev) : clone(dev.defaultTarget);
    const usingDefault = !scene && target.kind !== "keep";
    const label = targetLabel(target, state.localProfiles, dev.id);
    dev.view.target = clone(target);
    dev.view.targetLabel = label;
    dev.view.matchedRuleId = scene?.id ?? null;
    if (dev.suppressedProcess === processKey) {
      dev.candidateKey = null;
      dev.candidateSince = null;
      dev.view.state = "manual_hold";
      dev.view.message = `已手动选择配置 ${dev.snapshot.activeProfile}，并作为 ${dev.displayName} 新的原选择配置；当前应用期间不再自动覆盖，离开后仍保持`;
      continue;
    }
    let action: "onboard" | "local" | null = null;
    let actingSlot = 0;
    let actingLocal: LocalProfile | null = null;
    let alreadyMessage = "";
    if (target.kind === "keep") {
      if (restoreAutoOverride(dev, app.processName, "不是自动切换目标")) continue;
      alreadyMessage = scene
        ? `${app.processName} 的目标为保持原配置，${dev.displayName} 保持配置 ${dev.snapshot.activeProfile}`
        : `${app.processName} 不是自动切换目标，${dev.displayName} 保持原选择配置 ${dev.snapshot.activeProfile}`;
    } else if (target.kind === "onboard") {
      actingSlot = target.slot;
      if (dev.software || dev.snapshot.activeProfile !== target.slot) action = "onboard";
      else {
        alreadyMessage = scene
          ? `${app.processName} 匹配 ${dev.displayName} → 配置 ${target.slot}，当前已生效`
          : `${app.processName} 使用 ${dev.displayName} 默认配置：配置 ${target.slot}，当前已生效`;
      }
    } else {
      const found = state.localProfiles.find((p) => p.deviceId === dev.id && p.id === target.profileId);
      if (!found) {
        dev.view.state = "error";
        dev.view.message = `场景目标引用的本地配置“${target.profileId}”不属于 ${dev.displayName}`;
        dev.view.error = dev.view.message;
        continue;
      }
      actingLocal = found;
      const desired = clone(found.settings);
      if (dev.software) {
        desired.id = dev.software.workspaceSlot;
        if (dev.software.profileId === found.id && sameProfile(desired, dev.snapshot.profiles[desired.id - 1]!)) {
          alreadyMessage = `${app.processName} 对 ${dev.displayName} 使用本地配置“${found.name}”，当前已生效`;
        } else action = "local";
      } else action = "local";
      actingSlot = dev.software?.workspaceSlot ?? dev.snapshot.activeProfile;
    }
    if (alreadyMessage) {
      dev.candidateKey = null;
      dev.candidateSince = null;
      dev.view.state = target.kind === "keep" ? "restored" : "observing";
      dev.view.message = alreadyMessage;
      dev.view.error = null;
      continue;
    }
    if (!action) continue;
    const actionKey = action === "onboard" ? `onboard:${actingSlot}` : `local:${actingLocal!.id}`;
    const key = `${processKey}|${actionKey}|${scene?.id ?? (usingDefault ? "default" : "fallback")}`;
    if (dev.candidateKey !== key) {
      dev.candidateKey = key;
      dev.candidateSince = Date.now();
      dev.candidateIso = nowIso();
    }
    const elapsed = Date.now() - (dev.candidateSince ?? Date.now());
    if (elapsed < state.settings.debounceMs) {
      dev.view.state = "candidate";
      dev.view.candidateSince = dev.candidateIso;
      dev.view.message = `检测到 ${app.processName}，${state.settings.debounceMs - elapsed} ms 后为 ${dev.displayName} 应用“${label}”`;
      continue;
    }
    try {
      if (action === "onboard") {
        switchOnboard(dev, actingSlot, app.processName, scene?.id ?? null, "auto");
      } else {
        applyLocal(dev, actingLocal!, app.processName, scene?.id ?? null);
      }
      if (dev.defaultTarget.kind !== "keep") dev.autoOrigin = null;
      dev.candidateKey = null;
      dev.candidateSince = null;
      dev.view.candidateSince = null;
      dev.view.target = clone(target);
      dev.view.targetLabel = label;
      dev.view.matchedRuleId = scene?.id ?? null;
      dev.view.error = null;
    } catch (error) {
      dev.view.state = "error";
      dev.view.message = `${dev.displayName} 自动切换失败：${error instanceof Error ? error.message : String(error)}`;
      dev.view.error = dev.view.message;
    }
  }
  state.runtime.devices = state.devices.map((dev) => clone(dev.view));
  state.runtime.currentApp = app ? clone(app) : null;
  state.runtime.demoMode = true;
  mirror(state.runtime, selectedDevice());
}

function upsertScene(scene: SceneRule): SceneRule[] {
  const next = clone(scene);
  next.processName = next.processName.trim();
  if (!next.processName) throw new Error("请填写可执行文件名，例如 game.exe");
  if (/[\\/]/.test(next.processName)) throw new Error("可执行文件名只填写文件名部分，例如 game.exe");
  if (!["all", "devices"].includes(next.scope)) throw new Error("场景作用域无效");
  if (next.scope === "devices" && next.deviceIds.length === 0) throw new Error("仅指定设备的场景至少选择一台设备");
  if (!next.id) next.id = uid("scene");
  for (const [key, target] of Object.entries(next.targets)) {
    if (key === "default" || key.startsWith("model:")) {
      if (target.kind === "local") throw new Error("默认或型号级目标不能直接引用设备专属的本地配置");
    } else if (key.startsWith("device:")) {
      const owner = key.slice("device:".length);
      if (!state.devices.some((d) => d.id === owner)) throw new Error(`场景目标引用了不存在的设备：${owner}`);
      if (target.kind === "local" && !state.localProfiles.some((p) => p.deviceId === owner && p.id === target.profileId)) {
        throw new Error(`场景目标引用的本地配置 ${target.profileId} 不属于设备 ${owner}`);
      }
    } else throw new Error(`场景目标键无效：${key}`);
  }
  const index = state.scenes.findIndex((item) => item.id === next.id);
  if (index >= 0) state.scenes[index] = next;
  else state.scenes.push(next);
  return clone(state.scenes);
}

function describeScene(scene: SceneRule) {
  return Object.entries(scene.targets)
    .map(([key, target]) => `${key} → ${targetLabel(target, state.localProfiles)}`)
    .join("；");
}

function exportConfig(): ExportResult {
  const fileName = `huan-hub-config-preview.json`;
  const json = JSON.stringify(
    {
      version: 2,
      exportedAt: nowIso(),
      appVersion: "0.27.2-mock",
      settings: clone(state.settings),
      rules: [],
      profileMeta: [],
      devices: state.devices.map(deviceRecord),
      selectedDeviceId: state.selectedDeviceId,
      scenes: clone(state.scenes),
      localProfiles: clone(state.localProfiles),
      deviceMeta: clone(state.deviceMeta),
    },
    null,
    2,
  );
  return { path: fileName, fileName, json };
}

function importConfig(json: string): SceneRule[] {
  let config: any;
  try {
    config = JSON.parse(json.replace(/^\uFEFF/, ""));
  } catch (error) {
    throw new Error(`配置 JSON 解析失败：${error instanceof Error ? error.message : String(error)}`);
  }
  if (config.version !== 2) throw new Error(`不支持的配置版本：${config.version}`);
  if (!Array.isArray(config.devices) || !Array.isArray(config.scenes) || !Array.isArray(config.localProfiles)) {
    throw new Error("配置文件缺少 v2 设备、场景或本地配置");
  }
  const known = new Set(state.devices.map((d) => d.id));
  if (!config.devices.some((d: any) => known.has(d.id))) throw new Error("导入配置不包含当前演示设备");
  for (const scene of config.scenes as any[]) {
    if (!scene || typeof scene.processName !== "string" || !scene.processName.trim()) {
      throw new Error("导入的场景缺少有效的可执行文件名");
    }
    if (!["all", "devices"].includes(scene.scope)) {
      throw new Error("导入的场景作用域无效");
    }
    if (!scene.targets || typeof scene.targets !== "object") {
      throw new Error("导入的场景缺少目标映射");
    }
  }
  if (config.settings) {
    const debounce = config.settings.debounceMs;
    if (debounce !== undefined && (!Number.isInteger(debounce) || debounce < 0 || debounce > 2000)) {
      throw new Error("导入的防抖时间超出有效范围（0..=2000 ms）");
    }
    if (
      config.settings.officialHubPath !== undefined &&
      config.settings.officialHubPath !== null &&
      typeof config.settings.officialHubPath !== "string"
    ) {
      throw new Error("导入的官方驱动路径格式无效");
    }
  }
  // Preview bridge keeps its built-in virtual hardware; it replaces scenes and
  // local profiles symmetrically once validation succeeds.
  const nextScenes = clone(config.scenes) as SceneRule[];
  const nextLocalProfiles = clone(config.localProfiles) as LocalProfile[];
  state.scenes = nextScenes;
  state.localProfiles = nextLocalProfiles;
  if (config.settings) {
    state.settings = { ...clone(config.settings), demoMode: true };
  }
  if (config.selectedDeviceId && known.has(config.selectedDeviceId)) state.selectedDeviceId = config.selectedDeviceId;
  log("settings", "已导入配置（浏览器离线预览）", `场景 ${state.scenes.length} 条 · 本地配置 ${state.localProfiles.length} 个`);
  return clone(state.scenes);
}

async function handleCommand(cmd: string, args: Record<string, any>): Promise<unknown> {
  switch (cmd) {
    case "cmd_bootstrap":
      return bootstrap();
    case "cmd_live_state":
      return liveState();
    case "cmd_refresh_device": {
      const live = liveState();
      log("device", "设备状态已刷新（演示）", `在线 ${live.devices.length} 台虚拟设备`);
      return liveState();
    }
    case "cmd_set_demo_mode":
      return liveState();
    case "cmd_select_device": {
      if (v6sMock.enabled && args.id === V6S_MOCK_ID) {
        state.selectedDeviceId = V6S_MOCK_ID;
        return liveState();
      }
      const dev = deviceById(args.id);
      state.selectedDeviceId = dev.id;
      return liveState();
    }
    case "cmd_set_demo_foreground": {
      state.demoForeground = args.processName
        ? {
            processName: String(args.processName),
            executablePath: "",
            windowTitle: args.windowTitle ? String(args.windowTitle) : "演示窗口",
            pid: 0,
          }
        : null;
      for (const dev of state.devices) {
        dev.candidateKey = null;
        dev.candidateSince = null;
      }
      return liveState();
    }
    case "cmd_switch_profile": {
      if (v6sMock.enabled && args.deviceId === V6S_MOCK_ID) {
        const slot = Number(args.profile);
        if (![1, 2, 3, 4].includes(slot)) throw new Error("配置槽位必须在 1..=4 之间");
        v6sMock.overview.snapshot.activeProfileIndex = slot - 1;
        return liveState();
      }
      const dev = deviceById(args.deviceId);
      const slot = Number(args.profile);
      if (![1, 2, 3].includes(slot)) throw new Error("配置槽位必须在 1..=3 之间");
      switchOnboard(dev, slot, state.demoForeground?.processName ?? "演示手动切换", null, "manual");
      dev.suppressedProcess = state.demoForeground?.processName.toLowerCase() ?? null;
      dev.view.state = "manual_hold";
      dev.view.suppressedProcess = dev.suppressedProcess;
      mirror(state.runtime, selectedDevice());
      return liveState();
    }
    case "cmd_apply_profile": {
      const dev = deviceById(args.deviceId);
      const draft = clone(args.profile) as ProfileSettings;
      validateForModel(dev, draft);
      if (dev.software) restoreBaseline(dev);
      const before = clone(dev.snapshot);
      const old = dev.snapshot.profiles[draft.id - 1];
      if (!old) throw new Error("找不到目标配置");
      if (!sameProfile(old, draft)) {
        backup(dev, "演示设备应用配置前自动备份");
        dev.snapshot.profiles[draft.id - 1] = { ...draft, deviceName: old.deviceName };
        dev.snapshot.readAt = nowIso();
        log(
          "settings",
          `已应用配置 ${draft.id}（${dev.displayName} · 演示设备）`,
          `修改项：${draft.id === old.id ? "配置参数" : ""} · 写入前快照 ${before.activeProfile}`,
          draft.id,
        );
      }
      return liveState();
    }
    case "cmd_rename_profile": {
      const dev = deviceById(args.deviceId);
      const name = String(args.name ?? "").trim();
      if (!name || name.length > 24) throw new Error("板载配置名称必须为 1–24 个字符");
      if (/[\u0000-\u001f\u007f]/.test(name)) throw new Error("板载配置名称不能包含控制字符");
      const slot = dev.snapshot.profiles[Number(args.profile) - 1];
      if (!slot) throw new Error("找不到目标配置槽位");
      backup(dev, "重命名板载配置前自动备份");
      slot.deviceName = name;
      dev.snapshot.readAt = nowIso();
      log("settings", `已重命名板载配置 ${slot.id}（${dev.displayName}）`, `新名称：“${name}” · 已回读校验`, slot.id);
      return liveState();
    }
    case "cmd_reset_profile": {
      const dev = deviceById(args.deviceId);
      const slot = Number(args.profile);
      if (![1, 2, 3].includes(slot)) throw new Error("配置槽位必须在 1..=3 之间");
      if (dev.software) restoreBaseline(dev);
      backup(dev, "恢复板载配置默认值前自动备份");
      const defaults = defaultProfile(slot);
      dev.snapshot.profiles[slot - 1] = defaults;
      dev.snapshot.readAt = nowIso();
      log("settings", `已恢复板载配置 ${slot} 默认值（${dev.displayName}）`, "设备默认值已回读确认", slot);
      return liveState();
    }
    case "cmd_read_macros": {
      const dev = deviceById(args.deviceId);
      return clone(macrosFor(dev.id));
    }
    case "cmd_write_macro": {
      const dev = deviceById(args.deviceId);
      const slot = Number(args.slot);
      if (![1, 2, 3, 4].includes(slot)) throw new Error("宏槽位必须在 1..=4 之间");
      const name = String(args.name ?? "").trim();
      if (!name || name.length > 24) throw new Error("宏名称必须为 1–24 个字符");
      if (/[\u0000-\u001f\u007f]/.test(name)) throw new Error("宏名称不能包含控制字符");
      const steps = clone(args.steps) as MacroStep[];
      const raw = encodeMockMacro(steps);
      backup(dev, "写入宏前自动备份");
      const slots = macrosFor(dev.id);
      slots[slot - 1] = { slot, name, size: raw.length, steps, raw, editable: true };
      log("settings", `已写入宏 ${slot}（${dev.displayName}）`, `名称：“${name}” · ${raw.length} 字节 · 回读校验通过`);
      return clone(slots);
    }
    case "cmd_delete_macro": {
      const dev = deviceById(args.deviceId);
      const slot = Number(args.slot);
      if (![1, 2, 3, 4].includes(slot)) throw new Error("宏槽位必须在 1..=4 之间");
      backup(dev, "删除宏前自动备份");
      const slots = macrosFor(dev.id);
      slots[slot - 1] = { slot, name: "", size: 0, steps: [], raw: [], editable: true };
      log("settings", `已删除宏 ${slot}（${dev.displayName}）`, "回读确认槽位为空");
      return clone(slots);
    }
    case "cmd_update_settings": {
      const next = clone(args.settings) as AppSettings;
      if (next.debounceMs < 0 || next.debounceMs > 3000) throw new Error("切换防抖必须在 0..=3000 ms 之间");
      if (next.officialHubPath !== null && next.officialHubPath !== undefined) {
        const officialPath = String(next.officialHubPath).trim();
        if (!officialPath) next.officialHubPath = null;
        else if (!/^[A-Za-z]:\\/.test(officialPath) || !officialPath.toLowerCase().endsWith(".exe")) throw new Error("官方 HUB 路径必须是绝对 .exe 文件路径");
        else next.officialHubPath = officialPath;
      } else {
        next.officialHubPath = null;
      }
      state.settings = { ...next, demoMode: true };
      log("settings", "设置已更新", `防抖 ${state.settings.debounceMs} ms · 自动切换${state.settings.autoSwitchEnabled ? "开启" : "暂停"}`);
      return liveState();
    }
    case "cmd_detect_official_hub":
      return "C:\\Program Files\\HUAN-HUB\\HUAN-HUB.exe";
    case "cmd_launch_official_hub": {
      const raw = String(args.path ?? state.settings.officialHubPath ?? "").trim();
      if (!raw || !/^[A-Za-z]:\\/.test(raw) || !raw.toLowerCase().endsWith(".exe")) throw new Error("官方 HUB 路径必须是绝对 .exe 文件路径");
      log("settings", "已启动官方 HUB / 固件升级入口（演示）", `官方程序：${raw} · 本程序未执行任何固件刷写`);
      return `已启动官方 HUB：${raw}`;
    }
    case "cmd_read_receiver_state": {
      const dev = deviceById(args.deviceId);
      if (!capsFor(dev.modelKey).receiverState) return { supported: false, connection: "demo", lcdEnabled: null, parameterEnabled: null, micEnabled: null } satisfies ReceiverState;
      return { supported: true, connection: "demo", lcdEnabled: state.receiver.lcd, parameterEnabled: state.receiver.parameter, micEnabled: state.receiver.mic } satisfies ReceiverState;
    }
    case "cmd_set_receiver_state": {
      const dev = deviceById(args.deviceId);
      if (!capsFor(dev.modelKey).receiverState) throw new Error(`${dev.displayName} 的官方能力表未开放接收器 LCD/麦克风状态`);
      const kind = String(args.kind);
      if (kind !== "lcd" && kind !== "parameter" && kind !== "mic") throw new Error(`未知的接收器状态类型：${kind}`);
      const enabled = Boolean(args.enabled);
      const previous = kind === "lcd" ? state.receiver.lcd : kind === "parameter" ? state.receiver.parameter : state.receiver.mic;
      state.receiver[kind] = enabled;
      log("settings", `已${enabled ? "开启" : "关闭"}${kind === "lcd" ? "接收器 LCD 状态" : kind === "parameter" ? "接收器参数显示状态" : "接收器麦克风状态"}（${dev.displayName}）`, `原值：${previous ? "开启" : "关闭"} · 新值：${enabled ? "开启" : "关闭"} · 已回读确认`);
      return { supported: true, connection: "demo", lcdEnabled: state.receiver.lcd, parameterEnabled: state.receiver.parameter, micEnabled: state.receiver.mic } satisfies ReceiverState;
    }
    case "cmd_read_receiver_images": {
      const dev = deviceById(args.deviceId);
      if (!capsFor(dev.modelKey).receiverState) return [] satisfies ReceiverImageInfo[];
      return [
        { index: 1, size: 259200, width: 360, height: 360, kind: 1 },
        { index: 2, size: 76872, width: 224, height: 224, kind: 4 },
      ] satisfies ReceiverImageInfo[];
    }
    case "cmd_read_receiver_image_previews": {
      const dev = deviceById(args.deviceId);
      if (!capsFor(dev.modelKey).receiverState) return [] satisfies ReceiverImagePreview[];
      const testWindow = globalThis as typeof globalThis & { __WLHUB_PREVIEW_DELAY__?: number; __WLHUB_POST_APPLY_READ_FAILURES__?: number };
      if (Number(testWindow.__WLHUB_POST_APPLY_READ_FAILURES__) > 0) {
        testWindow.__WLHUB_POST_APPLY_READ_FAILURES__ = Number(testWindow.__WLHUB_POST_APPLY_READ_FAILURES__) - 1;
        throw new Error("接收器图片读取暂时不可用（演示 A3）");
      }
      if (Number(testWindow.__WLHUB_PREVIEW_DELAY__) > 0) {
        await new Promise((resolve) => setTimeout(resolve, Number(testWindow.__WLHUB_PREVIEW_DELAY__)));
      }
      return mockReceiverApplied ?? [
        { index: 1, size: 259200, width: 360, height: 360, kind: 1, mime: "image/png", dataUrl: "/receiver-presets/WL24.png" },
        { index: 2, size: 76872, width: 224, height: 224, kind: 4, mime: "image/gif", dataUrl: "/receiver-presets/WL18.gif" },
      ] satisfies ReceiverImagePreview[];
    }
    case "cmd_apply_receiver_image_set": {
      const dev = deviceById(args.deviceId);
      if (!capsFor(dev.modelKey).receiverState) throw new Error("当前设备不支持写入接收器屏幕图片");
      const images = (Array.isArray(args.images) ? args.images : []) as ReceiverImageSelection[];
      if (images.length < 1 || images.length > 8) throw new Error("请至少保留一张主图，最多可写入 8 张图片");
      const previous = mockReceiverApplied ?? [
        { index: 1, size: 259200, width: 360, height: 360, kind: 1, mime: "image/png", dataUrl: "/receiver-presets/WL24.png" },
        { index: 2, size: 76872, width: 224, height: 224, kind: 4, mime: "image/gif", dataUrl: "/receiver-presets/WL18.gif" },
      ];
      const next: ReceiverImagePreview[] = images.map((item, index) => {
        if (item.keepIndex !== null) {
          const kept = previous.find((entry) => entry.index === item.keepIndex);
          if (!kept) throw new Error(`原图片槽 ${item.keepIndex} 不存在`);
          return { ...kept, index: index + 1 };
        }
        const kind = item.mime === "image/gif" ? 4 : 1;
        const size = item.bytes.length;
        let dataUrl = `/receiver-presets/${item.name}`;
        if (!item.name.startsWith("WL")) {
          const blob = new Blob([new Uint8Array(item.bytes)], { type: item.mime });
          dataUrl = typeof URL.createObjectURL === "function" ? URL.createObjectURL(blob) : "";
        }
        return { index: index + 1, size, width: kind === 4 ? 224 : 360, height: kind === 4 ? 224 : 360, kind, mime: item.mime, dataUrl };
      });
      if (typeof URL.revokeObjectURL === "function") {
        const retained = new Set(next.map((entry) => entry.dataUrl));
        for (const entry of previous) {
          if (entry.dataUrl.startsWith("blob:") && !retained.has(entry.dataUrl)) {
            URL.revokeObjectURL(entry.dataUrl);
          }
        }
      }
      mockReceiverApplied = next;
      const totalBytes = images.reduce((sum, item) => sum + item.bytes.length, 0);
      log("settings", `已应用接收器屏幕图片 ${next.length} 张（${dev.displayName} · 演示）`, "逐字节回读一致 · 写入前备份：演示模拟目录");
      return { count: next.length, totalBytes, backupDir: "D:\\HUAN-HUB-Local-Data\\receiver-images\\apply-demo" } satisfies ReceiverImageApplyResult;
    }
    case "cmd_export_receiver_images": {
      const dev = deviceById(args.deviceId);
      if (!capsFor(dev.modelKey).receiverState) return [] satisfies ReceiverImageExport[];
      log("settings", "已只读导出接收器图片 2 张（演示）", "原始字节保存到模拟备份目录 · 未向接收器写入/删除任何图片");
      return [
        { index: 1, size: 259200, width: 360, height: 360, kind: 1, path: "D:\\HUAN-HUB-Local-Data\\receiver-images\\export-demo\\image-1-1.raw", pngPath: "D:\\HUAN-HUB-Local-Data\\receiver-images\\export-demo\\image-1-1.png" },
        { index: 2, size: 76872, width: 224, height: 224, kind: 4, path: "D:\\HUAN-HUB-Local-Data\\receiver-images\\export-demo\\image-2-4.raw", pngPath: null },
      ] satisfies ReceiverImageExport[];
    }
    case "cmd_replace_receiver_main_image": {
      const dev = deviceById(args.deviceId);
      if (!capsFor(dev.modelKey).receiverState) throw new Error(`${dev.displayName} 的官方能力表未开放接收器 LCD 图片写入`);
      const png = Array.isArray(args.png) ? args.png : [];
      if (png.length < 8 || png[0] !== 0x89 || png[1] !== 0x50 || png[2] !== 0x4e || png[3] !== 0x47) throw new Error("PNG 解码失败：文件头无效");
      log("settings", `已替换并回读验证接收器主图（${dev.displayName} · 演示）`, "新主图 360x360 RGB565 · 演示成功结果，不写真实硬件");
      return { index: 1, size: 259200, width: 360, height: 360, backupPath: "D:\\HUAN-HUB-Local-Data\\receiver-images\\pre-write-demo\\image-1-1-before.raw", readbackVerified: true } satisfies ReceiverImageWriteResult;
    }
    case "cmd_pair_huan_receiver": {
      const dev = deviceById(args.deviceId);
      if (dev.modelKey !== "huan") throw new Error("RF 自动配对当前只对幻 HUAN 8K 开放；其他型号请自行适配");
      log("settings", "已执行 HUAN 8K 接收器 RF 配对流程（演示）", "按官方顺序写入 RF 地址与 VID/PID 并切换接收器类型");
      return "已按官方流程完成 RF 配对请求；请确认鼠标无线连接恢复后重新读取设备状态";
    }
    case "cmd_restore_receiver_images_from_latest_export": {
      const dev = deviceById(args.deviceId);
      if (dev.modelKey !== "huan") throw new Error("全图备份恢复当前只对真实 HUAN 8K 开放");
      log("settings", "已从导出备份恢复全部接收器图片并逐张回读（演示）", "来源 export-demo · 恢复前原图备份 pre-restore-demo");
      return "已恢复并回读验证 2 张图片；恢复前原图备份：D:\\HUAN-HUB-Local-Data\\receiver-images\\pre-restore-demo";
    }
    case "cmd_clear_receiver_image_expressions": {
      const dev = deviceById(args.deviceId);
      if (dev.modelKey !== "huan") throw new Error("主/随机表情逻辑清除当前只对幻 HUAN 8K 开放");
      log("settings", "已清除主/随机表情关联（演示 · 官方逻辑删除）", "发送官方 cmd0x09 data[02] 并回显 [02] · 原始图片槽仍保留，不模拟物理擦除");
      return "已清除主/随机表情关联（官方逻辑删除）；接收器回显 [02]。原始图片槽未被擦除，仍可导出。";
    }
    case "cmd_upsert_scene": {
      const incoming = { ...(args.scene as SceneRule) };
      if (!incoming.id) incoming.id = uid("scene");
      const scenes = upsertScene(incoming);
      const scene = scenes.find((s) => s.id === incoming.id);
      if (scene) {
        log("rule", "已保存应用场景", `${scene.processName} · ${describeScene(scene)}`, null, scene.processName);
      }
      return scenes;
    }
    case "cmd_delete_scene": {
      state.scenes = state.scenes.filter((s) => s.id !== args.id);
      log("rule", "已删除应用场景", `场景 ${args.id} 已移除`);
      return clone(state.scenes);
    }
    case "cmd_reorder_scenes": {
      const ids = Array.isArray(args.ids) ? (args.ids as string[]) : [];
      const seen = new Set<string>();
      const ordered: SceneRule[] = [];
      for (const id of ids) {
        const hit = state.scenes.find((s) => s.id === id);
        if (hit && !seen.has(hit.id)) {
          ordered.push(hit);
          seen.add(hit.id);
        }
      }
      for (const scene of state.scenes) {
        if (!seen.has(scene.id)) ordered.push(scene);
      }
      state.scenes = ordered;
      log("rule", "已调整场景优先级", `新的匹配顺序已保存（${state.scenes.length} 条）`);
      return clone(state.scenes);
    }
    case "cmd_set_device_fallback": {
      const dev = deviceById(args.deviceId);
      const target = clone(args.target) as TargetSpec;
      if (target.kind === "local" && !state.localProfiles.some((p) => p.deviceId === dev.id && p.id === target.profileId)) {
        throw new Error("未命中目标引用的本地配置不属于该设备");
      }
      dev.fallback = target;
      dev.candidateKey = null;
      log("rule", `已更新 ${dev.displayName} 的默认目标`, `未命中场景时：${targetLabel(target, state.localProfiles, dev.id)}`);
      return liveState();
    }
    case "cmd_set_device_default": {
      const dev = deviceById(args.deviceId);
      const target = clone(args.target) as TargetSpec;
      if (target.kind === "local") throw new Error("默认配置仅支持板载配置");
      if (target.kind === "onboard" && !(target.slot >= 1 && target.slot <= dev.snapshot.profileCount)) {
        throw new Error(`该设备仅支持板载配置 1..=${dev.snapshot.profileCount}`);
      }
      dev.defaultTarget = target;
      dev.autoOrigin = null;
      dev.candidateKey = null;
      dev.candidateSince = null;
      log(
        "rule",
        `已更新 ${dev.displayName} 默认配置`,
        target.kind === "onboard" ? `未命中应用时切换到板载配置 ${target.slot}` : "保持当前",
        target.kind === "onboard" ? target.slot : null,
      );
      return liveState();
    }
    case "cmd_upsert_local_profile": {
      const incoming = clone(args.profile) as LocalProfile;
      incoming.name = incoming.name.trim();
      if (!incoming.name) throw new Error("本地配置名称不能为空");
      const dev = deviceById(incoming.deviceId);
      validateForModel(dev, incoming.settings);
      if (!incoming.id) incoming.id = uid("local");
      incoming.updatedAt = nowIso();
      const index = state.localProfiles.findIndex((p) => p.id === incoming.id);
      if (index >= 0) state.localProfiles[index] = incoming;
      else state.localProfiles.push(incoming);
      log("settings", `已保存本地配置“${incoming.name}”`, `设备 ${dev.displayName} · 自动切换时写入板载工作槽`);
      return clone(incoming);
    }
    case "cmd_delete_local_profile": {
      const referenced = state.scenes.some(
        (scene) =>
          scene.targets[`device:${args.deviceId}`]?.kind === "local" &&
          (scene.targets[`device:${args.deviceId}`] as { kind: "local"; profileId: string }).profileId === args.id,
      );
      if (referenced) throw new Error("该本地配置仍被场景规则引用，请先调整规则目标");
      const before = state.localProfiles.length;
      state.localProfiles = state.localProfiles.filter((p) => !(p.deviceId === args.deviceId && p.id === args.id));
      if (before === state.localProfiles.length) throw new Error("找不到指定的本地配置");
      log("settings", "已删除本地配置", `设备 ${args.deviceId} · 配置 ${args.id}`);
      return undefined;
    }
    case "cmd_running_apps": {
      const base: ForegroundApp[] = [
        { processName: "HuanDemo-Game.exe", executablePath: "", windowTitle: "HuanDemo-Game · 演示游戏", pid: 0 },
        { processName: "HuanDemo-Work.exe", executablePath: "", windowTitle: "HuanDemo-Work · 工作计划", pid: 0 },
        { processName: "HuanDemo-Music.exe", executablePath: "", windowTitle: "HuanDemo-Music · 影音播放", pid: 0 },
      ];
      for (const scene of state.scenes) {
        if (!base.some((item) => item.processName.toLowerCase() === scene.processName.toLowerCase())) {
          base.push({ processName: scene.processName, executablePath: "", windowTitle: scene.windowTitleContains || "已登记应用", pid: 0 });
        }
      }
      return base;
    }
    case "cmd_update_profile_meta": {
      state.deviceMeta[state.selectedDeviceId] = clone(args.profileMeta) as ProfileMeta[];
      log("settings", "已更新配置展示信息", "本地别名、主题色与图标已保存（不会改写设备配置）");
      return clone(state.deviceMeta[state.selectedDeviceId]);
    }
    case "cmd_list_backups":
      return state.backups.map<BackupInfo>((entry) => ({
        id: entry.id,
        createdAt: entry.createdAt,
        reason: entry.reason,
        firmware: entry.snapshot.firmware,
        connection: entry.snapshot.connectionLabel,
        activeProfile: entry.snapshot.activeProfile,
        sizeBytes: JSON.stringify(entry).length,
        deviceId: entry.deviceId,
      }));
    case "cmd_restore_backup": {
      const entry = state.backups.find((b) => b.id === args.id);
      if (!entry) throw new Error("找不到指定的备份文件");
      const dev = deviceById(entry.deviceId);
      backup(dev, "恢复备份前自动备份");
      dev.snapshot = clone(entry.snapshot);
      dev.software = null;
      dev.autoOrigin = null;
      dev.view.activeProfile = dev.snapshot.activeProfile;
      dev.view.activeLocalProfileId = null;
      log("settings", "已恢复演示设备备份", `备份 ${entry.id} · 创建于 ${entry.createdAt}`, dev.snapshot.activeProfile);
      return liveState();
    }
    case "cmd_export_config": {
      const result = exportConfig();
      log("settings", "已导出配置（浏览器预览）", result.fileName);
      return result;
    }
    case "cmd_import_config":
      return importConfig(String(args.json));
    case "cmd_clear_activity":
      state.activity = [];
      return undefined;
    case "cmd_open_scyrox_official_config":
    case "cmd_open_data_dir":
    case "cmd_window_minimize":
    case "cmd_window_toggle_maximize":
    case "cmd_window_close":
    case "cmd_quit_app":
      return undefined;
    case "cmd_cached_scyrox_v6s":
    case "cmd_read_scyrox_v6s":
      return v6sMock.enabled ? clone(v6sMock.overview) : null;
    case "cmd_write_scyrox_v6s": {
      if (!v6sMock.enabled) return scyroxOfflineOutcome();
      const setting = args.setting as { field?: string; value?: unknown };
      const snapshot = v6sMock.overview.snapshot as unknown as Record<string, unknown>;
      if (setting?.field) {
        snapshot[setting.field === "angleDegrees" ? "angleRaw" : setting.field] = setting.value;
      }
      return v6sMockOutcome();
    }
    case "cmd_write_scyrox_v6s_dpi": {
      if (!v6sMock.enabled) return scyroxOfflineOutcome();
      const snapshot = v6sMock.overview.snapshot;
      const index = Number(args.index);
      const value = Number(args.value);
      // PAWNext1-class sensor: 100..=50000 DPI with a 1 DPI step.
      if (!Number.isInteger(value) || value < 100 || value > 50000) {
        return { success: false, changed: false, targetVerified: false, restoredOnFailure: null, message: "DPI 必须是 100–50000 的整数", overview: null };
      }
      if (!Number.isInteger(index) || index < 0 || index >= snapshot.dpi.length) {
        return { success: false, changed: false, targetVerified: false, restoredOnFailure: null, message: "DPI 档位无效", overview: null };
      }
      snapshot.dpi[index] = value;
      return v6sMockOutcome();
    }
    case "cmd_select_scyrox_v6s_dpi_stage": {
      if (!v6sMock.enabled) return scyroxOfflineOutcome();
      const snapshot = v6sMock.overview.snapshot;
      const level = Number(args.level);
      if (!Number.isInteger(level) || level < 0 || level >= snapshot.dpi.length) {
        return { success: false, changed: false, targetVerified: false, restoredOnFailure: null, message: "DPI 档位无效", overview: null };
      }
      snapshot.activeDpiLevel = level;
      snapshot.dpiStageCount = Math.max(snapshot.dpiStageCount, level + 1);
      return v6sMockOutcome();
    }
    case "cmd_set_scyrox_v6s_dpi_count": {
      if (!v6sMock.enabled) return scyroxOfflineOutcome();
      const snapshot = v6sMock.overview.snapshot;
      const count = Number(args.count);
      if (!Number.isInteger(count) || count < 1 || count > snapshot.dpi.length) {
        return { success: false, changed: false, targetVerified: false, restoredOnFailure: null, message: "DPI 启用档数必须在 1–5 之间", overview: null };
      }
      snapshot.dpiStageCount = count;
      snapshot.activeDpiLevel = Math.min(snapshot.activeDpiLevel, count - 1);
      return v6sMockOutcome();
    }
    case "cmd_write_scyrox_v6s_button_action": {
      if (!v6sMock.enabled) return scyroxOfflineOutcome();
      const snapshot = v6sMock.overview.snapshot;
      const key = Number(args.key);
      const action = args.action as { kind?: string; action?: number } | undefined;
      const actionIndex = Number(action?.action);
      const mapping = snapshot.buttonMappings.find((item) => item.key === key);
      if (!mapping || action?.kind !== "mouse" || !Number.isInteger(actionIndex) || actionIndex < 0 || actionIndex > 5) {
        return { success: false, changed: false, targetVerified: false, restoredOnFailure: null, message: "改键参数无效（浏览器 Mock）", overview: null };
      }
      mapping.kind = "mouse";
      mapping.action = actionIndex;
      delete mapping.slot;
      delete mapping.mode;
      delete mapping.count;
      return v6sMockOutcome(true, "改键已写入并回读确认（浏览器 Mock）");
    }
    case "cmd_write_scyrox_v6s_macro_binding": {
      if (!v6sMock.enabled) return scyroxOfflineOutcome();
      const snapshot = v6sMock.overview.snapshot;
      const key = Number(args.key);
      const slot = Number(args.slot);
      const mode = Number(args.mode);
      const count = Number(args.count);
      const mapping = snapshot.buttonMappings.find((item) => item.key === key);
      if (!mapping || key < 1 || key > 5 || !Number.isInteger(slot) || slot < 0 || slot > 3 || !snapshot.macros[slot]?.events.length || ![1, 2, 3, 4].includes(mode) || !Number.isInteger(count) || count < 1 || count > 255) {
        return { success: false, changed: false, targetVerified: false, restoredOnFailure: null, message: "宏绑定参数无效（浏览器 Mock）", overview: null };
      }
      mapping.kind = "macro";
      mapping.slot = slot;
      mapping.mode = mode;
      mapping.count = count;
      delete mapping.action;
      return v6sMockOutcome(true, "宏已绑定并回读确认（浏览器 Mock）");
    }
    case "cmd_create_scyrox_v6s_macro":
    case "cmd_replace_scyrox_v6s_macro": {
      if (!v6sMock.enabled) return scyroxOfflineOutcome();
      const snapshot = v6sMock.overview.snapshot;
      const slot = Number(args.slot);
      const events = Array.isArray(args.events) ? clone(args.events) as V6sMockMacroEvent[] : [];
      if (!Number.isInteger(slot) || slot < 0 || slot > 3 || events.length < 1 || events.length > 64) {
        return { success: false, changed: false, targetVerified: false, restoredOnFailure: null, message: "宏参数无效（浏览器 Mock）", overview: null };
      }
      snapshot.macros[slot] = { name: String(args.name ?? "").trim(), created: true, events };
      return v6sMockOutcome(true, "宏已保存并回读确认（浏览器 Mock）");
    }
    case "cmd_delete_scyrox_v6s_macro": {
      if (!v6sMock.enabled) return scyroxOfflineOutcome();
      const snapshot = v6sMock.overview.snapshot;
      const slot = Number(args.slot);
      if (!Number.isInteger(slot) || slot < 0 || slot > 3) {
        return { success: false, changed: false, targetVerified: false, restoredOnFailure: null, message: "宏槽位无效（浏览器 Mock）", overview: null };
      }
      snapshot.macros[slot] = { name: "", created: false, events: [] };
      for (const mapping of snapshot.buttonMappings) {
        if (mapping.kind === "macro" && mapping.slot === slot) {
          mapping.kind = "mouse";
          mapping.action = mapping.key;
          delete mapping.slot;
          delete mapping.mode;
          delete mapping.count;
        }
      }
      return v6sMockOutcome(true, "宏已删除并回读确认（浏览器 Mock）");
    }
    case "cmd_write_scyrox_v6s_mouse_mapping":
      return v6sMock.enabled ? v6sMockOutcome(true, "命令已接受（浏览器 Mock）") : scyroxOfflineOutcome();
    // v1 compatibility commands used by older components.
    case "cmd_upsert_rule": {
      const rule = args.rule as AppRule;
      const dev = selectedDevice();
      const existing = state.scenes.find((s) => s.id === rule.id);
      const scene: SceneRule = {
        id: rule.id || uid("scene"),
        processName: rule.processName,
        windowTitleContains: rule.windowTitleContains,
        enabled: rule.enabled,
        scope: "devices",
        deviceIds: [dev.id],
        targets: { [`device:${dev.id}`]: { kind: "onboard", slot: rule.profile } },
        note: rule.note,
        createdAt: existing?.createdAt ?? rule.createdAt ?? nowIso(),
      };
      upsertScene(scene);
      return projectedRules(dev);
    }
    case "cmd_delete_rule":
      state.scenes = state.scenes.filter((s) => s.id !== args.id);
      return projectedRules(selectedDevice());
    case "cmd_reorder_rules":
      return projectedRules(selectedDevice());
    default:
      throw new Error(`mockBridge 未实现命令：${cmd}`);
  }
}

export async function mockInvoke<T>(cmd: string, args: Record<string, unknown>): Promise<T> {
  // Keep API async and give React a tick between rapid state transitions.
  await Promise.resolve();
  return await handleCommand(cmd, args ?? {}) as T;
}

// Export for unit-style diagnostics in browser devtools without affecting runtime.
export const __mockPreview = { state, parseTargetValue, targetValue };
