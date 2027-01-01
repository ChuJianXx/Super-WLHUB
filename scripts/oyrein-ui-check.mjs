/* Offline browser UI acceptance for the Oyrein PONG ZERO provider page.
 *
 * FIXTURE ONLY: a real Chromium/Edge engine plus a fake host invoke
 * (window.__TAURI_INTERNALS__.invoke) and fake HID frames. No Tauri runtime,
 * no real exe, no HID hardware and no device write is involved. Every device
 * reply below is fixture data, not a real PONG ZERO answer.
 *
 * Writes only to scripts/oyrein-ui-check.mjs (this file) and to the evidence
 * directory outside the repository.
 */
import { chromium } from "playwright-core";
import { spawn } from "node:child_process";
import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const EVIDENCE = process.env.OYREIN_EVIDENCE_DIR || "E:\\DSHP\\逆向分析类\\oyrein-artifacts\\evidence\\ui";
const PORT = Number(process.env.OYREIN_UI_PORT || 1437);
const BASE = `http://127.0.0.1:${PORT}`;
const EDGE = process.env.HUAN_EDGE || "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";

const checks = [];
const failures = [];
const logs = [];
function check(name, ok, detail = "") {
  const row = { name, ok: Boolean(ok), detail: typeof detail === "string" ? detail : JSON.stringify(detail) };
  checks.push(row);
  if (!row.ok) failures.push(`${name}${row.detail ? `: ${row.detail}` : ""}`);
  return row.ok;
}
const log = (line) => { logs.push(line); };

await mkdir(EVIDENCE, { recursive: true });

/* ------------------------------ dev server ------------------------------ */
let vite = null;
let viteExit = null;
async function startVite() {
  const entry = path.join(REPO, "node_modules", "vite", "bin", "vite.js");
  vite = spawn(process.execPath, [entry, "--port", String(PORT), "--strictPort"], {
    cwd: REPO,
    stdio: ["ignore", "pipe", "pipe"],
    windowsHide: true,
  });
  vite.stdout.on("data", (chunk) => log(`[vite] ${String(chunk).trimEnd()}`));
  vite.stderr.on("data", (chunk) => log(`[vite!] ${String(chunk).trimEnd()}`));
  vite.on("exit", (code) => { viteExit = code; });
  const deadline = Date.now() + 60000;
  while (Date.now() < deadline) {
    try {
      const res = await fetch(BASE, { redirect: "manual" });
      if (res.ok) return true;
    } catch { /* not up yet */ }
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  return false;
}

async function stopVite() {
  if (!vite || viteExit !== null) return;
  const pid = vite.pid;
  await new Promise((resolve) => {
    try {
      const killer = spawn("taskkill", ["/pid", String(pid), "/T", "/F"], { windowsHide: true, stdio: "ignore" });
      killer.on("exit", () => resolve());
      killer.on("error", () => resolve());
    } catch { resolve(); }
    setTimeout(resolve, 4000);
  });
  viteExit = -1;
}

/* ------------------------------ fixture host ---------------------------- */
function fixtureInitScript() {
  // Runs in every frame. Error capture everywhere; fake host only in the top frame.
  const captured = [];
  window.__CAPTURED_ERRORS__ = captured;
  window.addEventListener("error", (event) => {
    captured.push({ kind: "error", message: String(event.message ?? ""), source: String(event.filename ?? "") });
  });
  window.addEventListener("unhandledrejection", (event) => {
    const reason = event.reason;
    captured.push({
      kind: "unhandledrejection",
      message: reason instanceof Error ? reason.message : String(reason),
      source: "",
    });
  });
  if (window.top !== window) return;

  const F = {
    calls: [],
    interfaces: [
      { id: "fixture-373e-0085-mouse", vendorId: 0x373e, productId: 0x0085, endpoint: "mouse" },
    ],
    slot: 1,
    switchMode: "ok",
    queue: [],
    tokens: new Map(),
    tokenSeq: 100,
    selectedDeviceId: "oyrein-pong-zero",
    settings: {
      autoSwitchEnabled: true,
      debounceMs: 600,
      fallbackProfile: null,
      startOnLogin: false,
      startMinimized: false,
      theme: "light",
      demoMode: false,
      minimizeToTray: true,
      officialHubPath: null,
    },
    scenes: [],
    activity: [],
    types: null,
    devices: [
      {
        id: "oyrein-pong-zero",
        modelKey: "oyrein-pong-zero",
        modelName: "由刃 PONG ZERO",
        modelNameEn: "PONG ZERO",
        displayName: "由刃 PONG ZERO",
        supportLevel: "verified",
        uiFolder: "oyrein",
        connectionLabel: "USB 有线直连",
        firmware: "0.0.4.0-fixture",
        batteryPercent: 87,
        activeProfile: 1,
        profileCount: 3,
      },
      {
        id: "demo-huan",
        modelKey: "huan",
        modelName: "幻",
        modelNameEn: "HUAN",
        displayName: "幻 HUAN 8K",
        supportLevel: "verified",
        uiFolder: "WLX_HUAN",
        connectionLabel: "本地演示设备",
        firmware: "0.2.0-fixture",
        batteryPercent: 86,
        activeProfile: 1,
        profileCount: 3,
      },
    ],
    localProfiles: [],
  };
  window.__FIXTURE__ = F;

  const types = () => (F.types ??= import("/src/types.ts"));

  function caps() {
    return {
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
      profileNames: false,
      dpiStageColors: true,
      dpiIndicator: false,
      buttonRemap: true,
      receiverState: false,
    };
  }

  function snapshot(dev, T) {
    return {
      model: `${dev.displayName} · fixture`,
      connection: "wired",
      connectionLabel: dev.connectionLabel,
      vendorId: dev.modelKey === "oyrein-pong-zero" ? 0x373e : 0x36a7,
      productId: dev.modelKey === "oyrein-pong-zero" ? 0x0085 : 0xa863,
      devicePid: dev.modelKey === "oyrein-pong-zero" ? 0x0085 : 0xa864,
      firmware: dev.firmware,
      receiverFirmware: null,
      receiverAvailable: false,
      batteryPercent: dev.batteryPercent,
      charging: false,
      activeProfile: dev.activeProfile,
      profileCount: dev.profileCount,
      profiles: [1, 2, 3].map((id) => T.defaultProfile(id)),
      connected: true,
      demo: false,
      readAt: new Date().toISOString(),
      warnings: [],
    };
  }

  function live(T) {
    const sel = F.devices.find((item) => item.id === F.selectedDeviceId) ?? F.devices[0];
    return {
      device: snapshot(sel, T),
      runtime: {
        state: "observing",
        message: "等待自动引擎评估",
        currentApp: null,
        matchedRuleId: null,
        targetProfile: null,
        candidateSince: null,
        lastSwitch: null,
        suppressedProcess: null,
        deviceConnected: true,
        demoMode: false,
        devices: F.devices.map((dev) => ({
          deviceId: dev.id,
          displayName: dev.displayName,
          modelKey: dev.modelKey,
          state: "observing",
          message: "等待自动引擎评估",
          matchedRuleId: null,
          target: null,
          targetLabel: "保持当前",
          activeProfile: dev.activeProfile,
          activeLocalProfileId: null,
          candidateSince: null,
          suppressedProcess: null,
          lastSwitch: null,
          connected: true,
          error: null,
        })),
      },
      activity: F.activity.slice(0, 40),
      settings: { ...F.settings },
      connected: true,
      deviceError: null,
      devices: F.devices.map((dev) => ({
        id: dev.id,
        modelKey: dev.modelKey,
        modelName: dev.modelName,
        modelNameEn: dev.modelNameEn,
        displayName: dev.displayName,
        demo: false,
        supportLevel: dev.supportLevel,
        uiFolder: dev.uiFolder,
        capabilities: caps(),
        connected: true,
        sleeping: false,
        connectionLabel: dev.connectionLabel,
        firmware: dev.firmware,
        batteryPercent: dev.batteryPercent,
        charging: false,
        activeProfile: dev.activeProfile,
        profileCount: dev.profileCount,
        fallback: { kind: "keep" },
        error: null,
        activeLocalProfileId: null,
      })),
      selectedDeviceId: sel.id,
      scenes: F.scenes.slice(),
      localProfiles: F.localProfiles.slice(),
    };
  }

  function bootstrap(T) {
    const state = live(T);
    return {
      appVersion: "0.9.9-fixture",
      dataDir: "浏览器假宿主 fixture（不写入真实设备）",
      device: state.device,
      runtime: state.runtime,
      activity: F.activity.slice(),
      rules: [],
      profileMeta: T.defaultProfileMeta(),
      settings: state.settings,
      backups: [],
      connected: true,
      deviceError: null,
      platform: "Browser · 假宿主 fixture",
      huanSupported: false,
      devices: state.devices,
      selectedDeviceId: state.selectedDeviceId,
      scenes: state.scenes,
      localProfiles: state.localProfiles,
      migratedFromV1: false,
      catalogVersion: "fixture",
    };
  }

  /* ---- fake PONG ZERO Feature report transport (fixture data only) ---- */
  function frame(status, target, group, command, payload) {
    const out = new Array(64).fill(0);
    out[0] = status & 0xff;
    out[1] = 0;
    out[2] = target & 0xff;
    out[3] = Math.min(58, payload.length);
    out[4] = group & 0xff;
    out[5] = command & 0xff;
    for (let i = 0; i < payload.length && 6 + i < 64; i += 1) out[6 + i] = payload[i] & 0xff;
    return out;
  }

  function buildReply(report) {
    const target = report[2] & 0xff;
    const declared = report[3] & 0xff;
    const group = report[4] & 0xff;
    const command = report[5] & 0xff;
    const payload = report.slice(6, 6 + declared);
    const profile = payload[0] ?? 0;
    let status = 0xa1;
    let outCommand = command;
    let outPayload = payload.slice();

    if (group === 0 && command === 0x05) {
      // profile write: acknowledged by a 0x85 active-profile readback
      const slot = payload[0] ?? 1;
      F.slot = slot;
      outCommand = 0x85;
      outPayload = [slot];
    } else if (group === 0 && command === 0x81) {
      outPayload = target === 2 ? [1, 2, 3, 4, 0x00, 0x86, 0] : [1, 2, 3, 4, 0x00, 0x85];
    } else if (group === 0 && command === 0x82) {
      if (declared >= 20) {
        const serial = Array.from("PZ-FIXTURE-00001").map((ch) => ch.charCodeAt(0));
        outPayload = [1, 0, ...serial, 0, 0, 0, 0];
      } else {
        outPayload = [1];
      }
    } else if (group === 0 && command === 0x83) {
      outPayload = [0, 87];
    } else if (group === 0 && command === 0x85) {
      outPayload = [F.slot];
    } else if (group === 0 && command === 0x86) {
      outPayload = [3];
    } else if (group === 0 && command === 0x8a) {
      // serial number: ASCII payload
      outPayload = Array.from("PZ-FIXTURE-00001").map((ch) => ch.charCodeAt(0));
    } else if (group === 0 && command === 0x87) {
      outPayload = [profile, 0x01, 0x2c];
    } else if (group === 0 && command === 0x88) {
      outPayload = [profile, 4];
    } else if (group === 0 && command === 0x8b) {
      outPayload = [2, 1, 0x37, 0x3e, 0x00, 0x85];
    } else if (group === 0 && command === 0x98) {
      outPayload = [profile, 0, 0, 0];
    } else if (group === 1 && command === 0x80) {
      outPayload = [profile, 1];
    } else if (group === 1 && command === 0x81) {
      const stages = [800, 1600, 3200];
      outPayload = [profile, stages.length];
      for (const value of stages) {
        outPayload.push((value >> 8) & 0xff, value & 0xff, (value >> 8) & 0xff, value & 0xff);
      }
    } else if (group === 1 && command === 0x82) {
      outPayload = [profile, 2];
    } else if (group === 1 && command === 0x84) {
      outPayload = [profile, 0];
    } else if (group === 1 && command === 0x88) {
      outPayload = [profile, 1];
    } else if (group === 1 && command === 0x89) {
      outPayload = [profile, 1];
    } else if (group === 1 && command === 0x8a) {
      outPayload = [profile, 0];
    } else if (group === 1 && command === 0x8b) {
      outPayload = [profile, 1];
    } else if (group === 1 && command === 0x8d) {
      outPayload = [profile, 0];
    } else if (group === 1 && command === 0x93) {
      outPayload = [profile, 1];
    } else if (group === 1 && command === 0x94) {
      outPayload = [profile, 0];
    } else if (group === 1 && command === 0x95) {
      outPayload = [profile, 0, 0];
    } else if (group === 1 && command === 150) {
      const op = payload[1] ?? 0;
      if (op === 0) {
        outPayload = [83, 76, 90, 49, 1, 0, 0, 3, 0x75, 0x30, 0, 1];
      } else {
        status = 0xa3;
        outPayload = [profile, op];
      }
    } else if (group === 1 && command === 22) {
      status = 0xa3;
      outPayload = payload.slice(0, 2);
    } else if (group === 2 && command === 0x81) {
      const colors = [[255, 0, 0], [0, 0, 255], [0, 255, 0], [255, 255, 0], [0, 255, 255], [255, 0, 255]];
      outPayload = [profile];
      for (const color of colors) outPayload.push(...color);
    } else if (group === 3 && command === 0x80) {
      const button = payload[1] ?? 1;
      outPayload = [profile, button, 0, 1, 1, button];
    } else if (group === 3 && command === 0x84) {
      outPayload = [profile, 0];
    } else if (group === 4 && command === 0x85) {
      outPayload = [0, 0, 0, 0];
    }
    return frame(status, target, group, outCommand, outPayload);
  }

  async function invoke(command, args) {
    const safeArgs = args && typeof args === "object" ? JSON.parse(JSON.stringify(args)) : {};
    F.calls.push({ command, args: safeArgs, t: Date.now() });
    const T = await types();
    switch (command) {
      case "cmd_bootstrap": return bootstrap(T);
      case "cmd_live_state": return live(T);
      case "cmd_refresh_device": return live(T);
      case "cmd_set_demo_mode": return live(T);
      case "cmd_set_demo_foreground": return live(T);
      case "cmd_select_device": {
        if (F.devices.some((item) => item.id === safeArgs.id)) F.selectedDeviceId = safeArgs.id;
        return live(T);
      }
      case "cmd_switch_profile": {
        const dev = F.devices.find((item) => item.id === (safeArgs.deviceId ?? F.selectedDeviceId));
        if (!dev) throw new Error("fixture：找不到指定设备");
        if (F.switchMode === "fail") {
          throw new Error("fixture：切换指令已发送一次，但未确认生效");
        }
        dev.activeProfile = Number(safeArgs.profile);
        return live(T);
      }
      case "cmd_update_settings": {
        F.settings = { ...F.settings, ...(safeArgs.settings ?? {}) };
        return live(T);
      }
      case "cmd_set_device_fallback": return live(T);
      case "cmd_running_apps": return [];
      case "cmd_upsert_scene": {
        const scene = safeArgs.scene;
        F.scenes = [...F.scenes.filter((item) => item.id !== scene.id), scene];
        return F.scenes.slice();
      }
      case "cmd_delete_scene": {
        F.scenes = F.scenes.filter((item) => item.id !== safeArgs.id);
        return F.scenes.slice();
      }
      case "cmd_reorder_scenes": return F.scenes.slice();
      case "cmd_upsert_rule": return [];
      case "cmd_delete_rule": return [];
      case "cmd_reorder_rules": return [];
      case "cmd_upsert_local_profile": {
        const profile = safeArgs.profile;
        F.localProfiles = [...F.localProfiles.filter((item) => item.id !== profile.id), profile];
        return profile;
      }
      case "cmd_delete_local_profile": {
        F.localProfiles = F.localProfiles.filter((item) => item.id !== safeArgs.id);
        return null;
      }
      case "cmd_update_profile_meta": return safeArgs.profileMeta ?? [];
      case "cmd_read_macros": return [];
      case "cmd_write_macro": return [];
      case "cmd_delete_macro": return [];
      case "cmd_list_backups": return [];
      case "cmd_restore_backup": return live(T);
      case "cmd_export_config": return { path: "fixture", fileName: "fixture.json", json: "{}" };
      case "cmd_import_config": return F.scenes.slice();
      case "cmd_clear_activity": { F.activity = []; return null; }
      case "cmd_open_data_dir": return null;
      case "cmd_detect_official_hub": return null;
      case "cmd_launch_official_hub": return "fixture";
      case "cmd_read_receiver_state":
        return { supported: false, connection: "fixture", lcdEnabled: null, parameterEnabled: null, micEnabled: null };
      case "cmd_set_receiver_state":
        return { supported: false, connection: "fixture", lcdEnabled: null, parameterEnabled: null, micEnabled: null };
      case "cmd_read_receiver_images": return [];
      case "cmd_read_receiver_image_previews": return [];
      case "cmd_export_receiver_images": return [];
      case "cmd_window_minimize": return null;
      case "cmd_window_toggle_maximize": return null;
      case "cmd_window_close": return null;
      case "cmd_quit_app": return null;
      case "cmd_oyrein_interfaces": return F.interfaces.map((item) => ({ ...item }));
      case "cmd_oyrein_page_active": return null;
      case "cmd_oyrein_window_visible_state": return F.windowVisible !== false;
      case "cmd_oyrein_window_visible": {
        F.windowVisible = safeArgs.visible === true;
        return null;
      }
      case "cmd_oyrein_page_reset": return null;
      case "cmd_oyrein_open_external": {
        F.openedExternal = [...(F.openedExternal ?? []), safeArgs.url];
        return null;
      }
      case "cmd_oyrein_open": {
        const id = safeArgs.id;
        if (!F.interfaces.some((item) => item.id === id)) throw new Error(`fixture：接口不存在 ${id}`);
        const token = ++F.tokenSeq;
        F.tokens.set(token, id);
        return token;
      }
      case "cmd_oyrein_close": { F.tokens.delete(safeArgs.token); return null; }
      case "cmd_oyrein_send": {
        if (!Array.isArray(safeArgs.report) || safeArgs.report.length !== 64) {
          throw new Error("fixture：report 必须是 64 字节");
        }
        if (F.oyreinDelayMs) await new Promise((resolve) => setTimeout(resolve, F.oyreinDelayMs));
        F.queue.push(buildReply(safeArgs.report));
        return null;
      }
      case "cmd_oyrein_receive": {
        if (F.oyreinDelayMs) await new Promise((resolve) => setTimeout(resolve, F.oyreinDelayMs));
        return F.queue.length ? F.queue.shift() : new Array(64).fill(0);
      }
      default:
        throw new Error(`fixture 未实现命令: ${command}`);
    }
  }

  window.__TAURI_INTERNALS__ = { invoke };
}

/* --------------------------------- run --------------------------------- */
let browser = null;
let exitCode = 0;
const result = { base: BASE, evidenceDir: EVIDENCE, screenshots: [], frames: {} };

try {
  const up = await startVite();
  check("隔离端口 Vite dev 启动成功", up, `port=${PORT}`);
  if (!up) throw new Error("Vite dev server did not start");

  browser = await chromium.launch({
    executablePath: EDGE,
    headless: true,
    args: ["--disable-gpu", "--no-sandbox", "--font-render-hinting=none"],
  });
  const context = await browser.newContext({ viewport: { width: 1428, height: 932 }, deviceScaleFactor: 1, locale: "zh-CN" });
  const page = await context.newPage();
  const consoleErrors = [];
  page.on("console", (message) => {
    if (message.type() === "error") {
      consoleErrors.push({ text: message.text(), url: message.location()?.url ?? "" });
    }
  });
  page.on("pageerror", (error) => consoleErrors.push({ text: `pageerror: ${error.message}`, url: "" }));

  await page.addInitScript(fixtureInitScript);
  await page.goto(BASE, { waitUntil: "networkidle" });
  await page.waitForSelector(".app-shell", { timeout: 20000 });

  const frameOf = () => page.frames().find((item) => item.url().includes("/oyrein/index.html"));
  const calls = () => page.evaluate(() => window.__FIXTURE__.calls.map((item) => ({ command: item.command, args: item.args, t: item.t })));
  const oyreinCalls = (rows) => rows.filter((row) => row.command.startsWith("cmd_oyrein_"));

  // (1) minimal real load through the React shell
  await page.waitForSelector(".oyrein-provider-page iframe", { timeout: 15000 });
  let frame = null;
  for (let i = 0; i < 80; i += 1) {
    frame = frameOf();
    if (frame) {
      const ready = await frame.evaluate(() => {
        const app = document.querySelector("#app");
        return Boolean(app && app.children.length > 0);
      }).catch(() => false);
      if (ready) break;
    }
    await page.waitForTimeout(250);
  }
  check("壳选中由刃后原站 iframe 由父壳真实加载（非顶层直接打开）", Boolean(frame), frame ? frame.url() : "no frame");
  if (!frame) throw new Error("oyrein iframe never appeared");

  const embedFacts = await frame.evaluate(() => ({
    embedded: window.top !== window,
    href: location.href,
    parentHref: window.parent === window ? null : document.referrer,
    hasLocalManager: Boolean(window.__OYREIN_LOCAL_HID_MANAGER__),
    hidIsLocal: window.navigator.hid === window.__OYREIN_LOCAL_HID_MANAGER__,
  }));
  check("iframe 内 bridge.js 接管 WebHID（navigator.hid 指向本地管理器）", embedFacts.embedded && embedFacts.hasLocalManager && embedFacts.hidIsLocal, embedFacts);

  await page.waitForTimeout(2500);
  const chain = await page.evaluate(() => ({
    hostMessages: window.__FIXTURE__.calls.filter((row) => row.command.startsWith("cmd_oyrein_")).length,
    all: window.__FIXTURE__.calls.length,
  }));
  const rows1 = await calls();
  const seq1 = oyreinCalls(rows1).map((row) => row.command);
  const unique = [...new Set(seq1)];
  check("父侧收到 iframe 的 ready/init/RPC 全链路（interfaces+open+send+receive 均出现）",
    ["cmd_oyrein_interfaces", "cmd_oyrein_open", "cmd_oyrein_send", "cmd_oyrein_receive"].every((name) => unique.includes(name)),
    { unique, total: seq1.length, chain });

  const frameErrors = await frame.evaluate(() => window.__CAPTURED_ERRORS__ ?? []);
  const topErrors = await page.evaluate(() => window.__CAPTURED_ERRORS__ ?? []);
  result.frames.errors = { iframe: frameErrors, top: topErrors, console: consoleErrors };
  check("iframe 内无 pageerror / console error", frameErrors.length === 0 && consoleErrors.filter((row) => row.url.includes("/oyrein/")).length === 0,
    { iframe: frameErrors, console: consoleErrors.filter((row) => row.url.includes("/oyrein/")) });

  // mark the iframe window so a rebuild/reload is detectable
  await frame.evaluate(() => { window.__OYREIN_FIXTURE_MARK__ = "alive"; });
  // The original page starts on a device chooser. Enter the wired device so
  // the functional checks below run against the feature navigation, and keep
  // a mark to detect session rebuilds across page switches.
  await frame.locator("button", { hasText: "USB 有线" }).first().click({ timeout: 10000 });
  await frame.waitForFunction(
    () => typeof document !== "undefined" && [...document.querySelectorAll("button")].some((b) => /灵敏度|按键映射/.test(b.textContent || "")),
    null,
    { timeout: 12000 },
  );
  await frame.evaluate(() => { window.__OYREIN_FIXTURE_ENTERED__ = "alive"; });

  // (2) screenshots + layout metrics
  const measure = () => page.evaluate(async () => {
    const frameEl = document.querySelector(".oyrein-provider-page iframe");
    const retained = document.querySelector(".retained-oyrein-page");
    const main = document.querySelector(".app-main");
    const rect = (el) => {
      if (!el) return null;
      const r = el.getBoundingClientRect();
      return { x: r.x, y: r.y, width: r.width, height: r.height, right: r.right, bottom: r.bottom };
    };
    const w = frameEl.contentWindow;
    const d = frameEl.contentDocument;
    const visible = (el) => {
      if (!el) return false;
      const style = w.getComputedStyle(el);
      const r = el.getBoundingClientRect();
      return style.display !== "none" && style.visibility !== "hidden" && Number(style.opacity) > 0 && r.width > 0 && r.height > 0;
    };
    const textNodes = [...d.querySelectorAll("body *")].filter(visible);
    const texts = textNodes.map((el) => (el.textContent || "").trim()).filter((value) => value && value.length <= 40);
    const brandHits = [...new Set(texts.filter((value) => /超级由刃|破荒|PONG ZERO|SuperOyrein/i.test(value)))].slice(0, 12);
    const menuLabels = ["按键映射", "灵敏度", "性能调校", "宏编辑器", "设备信息", "连接设备"];
    const menuHits = menuLabels.map((label) => {
      const el = textNodes.find((node) => (node.textContent || "").trim() === label);
      return { label, found: Boolean(el), rect: el ? (() => { const r = el.getBoundingClientRect(); return { x: r.x, y: r.y, width: r.width, height: r.height }; })() : null };
    });
    const images = [...d.images].map((img) => ({
      src: (img.currentSrc || img.src || "").replace(location.origin, ""),
      complete: img.complete,
      naturalWidth: img.naturalWidth,
      naturalHeight: img.naturalHeight,
      rect: { width: img.getBoundingClientRect().width, height: img.getBoundingClientRect().height },
    }));
    await d.fonts.ready;
    const fonts = [...d.fonts].map((font) => ({ family: font.family, status: font.status }));
    return {
      iframe: rect(frameEl),
      retained: { rect: rect(retained), display: retained ? getComputedStyle(retained).display : null, ariaHidden: retained?.getAttribute("aria-hidden") },
      host: {
        appMain: main ? { scrollHeight: main.scrollHeight, clientHeight: main.clientHeight, scrollTop: main.scrollTop, scrollWidth: main.scrollWidth, clientWidth: main.clientWidth } : null,
        document: { scrollHeight: document.documentElement.scrollHeight, clientHeight: document.documentElement.clientHeight, scrollTop: document.documentElement.scrollTop },
      },
      inner: {
        bodyScrollHeight: d.body.scrollHeight,
        bodyClientHeight: d.body.clientHeight,
        docScrollHeight: d.documentElement.scrollHeight,
        docClientHeight: d.documentElement.clientHeight,
        docScrollTop: d.documentElement.scrollTop,
        innerHeight: w.innerHeight,
        innerWidth: w.innerWidth,
        hasFocus: d.hasFocus(),
      },
      brandHits,
      menuHits,
      images,
      fonts,
      textSample: [...new Set(texts)].slice(0, 60),
      profileTextHits: [...new Set(texts.filter((value) => /配置\s*[123]|板载|切换配置|档位/.test(value)))].slice(0, 20),
    };
  });

  for (const [width, height] of [[1428, 932], [1120, 720]]) {
    await page.setViewportSize({ width, height });
    await page.waitForTimeout(900);
    const metrics = await measure();
    const file = path.join(EVIDENCE, `oyrein-device-${width}x${height}.png`);
    await page.screenshot({ path: file });
    result.screenshots.push(file);
    const brokenImages = metrics.images.filter((img) => img.src && (!img.complete || img.naturalWidth === 0));
    const loadedFonts = metrics.fonts.filter((font) => font.status === "loaded").length;
    const hostScrolls = Boolean(metrics.host.appMain && metrics.host.appMain.scrollHeight > metrics.host.appMain.clientHeight + 1);
    const innerScrolls = metrics.inner.bodyScrollHeight > metrics.inner.docClientHeight + 1;
    check(`${width}x${height} 原站品牌/主菜单可见`, metrics.brandHits.length > 0 && metrics.menuHits.filter((hit) => hit.found).length >= 3,
      { brand: metrics.brandHits, menu: metrics.menuHits });
    check(`${width}x${height} 字体与图片实际加载`, loadedFonts > 0 && brokenImages.length === 0,
      { fontsLoaded: loadedFonts, fontsTotal: metrics.fonts.length, brokenImages, images: metrics.images.length });
    check(`${width}x${height} 无宿主/iframe 双层滚动错位`, !hostScrolls && !innerScrolls,
      {
        iframe: metrics.iframe,
        hostAppMain: metrics.host.appMain,
        inner: metrics.inner,
        note: "hostScrolls = .app-main scrollHeight>clientHeight; innerScrolls = iframe body scrollHeight>documentElement clientHeight",
      });
    result.frames[`${width}x${height}`] = metrics;
  }
  await page.setViewportSize({ width: 1428, height: 932 });
  await page.waitForTimeout(600);

  // (3) menu switching inside the original page
  const clickInFrame = async (label) => frame.evaluate((wanted) => {
    const candidates = [...document.querySelectorAll("button, a, [role=button], [role=tab], li, span, div")]
      .filter((el) => (el.textContent || "").trim() === wanted);
    const visible = candidates.find((el) => {
      const style = getComputedStyle(el);
      const r = el.getBoundingClientRect();
      return style.display !== "none" && style.visibility !== "hidden" && r.width > 0 && r.height > 0;
    });
    if (!visible) return false;
    (visible.closest("button, a, [role=button], [role=tab]") ?? visible).click();
    return true;
  }, label);

  const openBefore = (await calls()).filter((row) => row.command === "cmd_oyrein_open").length;
  const menuPlan = [];
  for (const label of ["灵敏度", "性能调校", "按键映射"]) {
    const clicked = await clickInFrame(label).catch(() => false);
    await page.waitForTimeout(900);
    const after = await frame.evaluate(() => ({
      text: [...new Set([...document.querySelectorAll("body *")]
        .filter((el) => { const r = el.getBoundingClientRect(); return r.width > 0 && r.height > 0; })
        .map((el) => (el.textContent || "").trim())
        .filter((value) => value && value.length <= 24))].slice(0, 40),
    }));
    menuPlan.push({ label, clicked, textSample: after.text.slice(0, 12) });
  }
  const openAfter = (await calls()).filter((row) => row.command === "cmd_oyrein_open").length;
  const markStillThere = await frame.evaluate(() => window.__OYREIN_FIXTURE_MARK__);
  check("原站内切换至少两个菜单再切回，页面保持且 session 不重建",
    menuPlan.filter((item) => item.clicked).length >= 2 && markStillThere === "alive" && openAfter === openBefore,
    { menuPlan, openBefore, openAfter, markStillThere });

  const profileUi = await frame.evaluate(() => {
    const visibleTexts = [...new Set([...document.querySelectorAll("body *")]
      .filter((el) => { const r = el.getBoundingClientRect(); return r.width > 0 && r.height > 0; })
      .map((el) => (el.textContent || "").trim())
      .filter((value) => value && value.length <= 30))];
    const bodyText = document.querySelector("#app")?.innerText ?? "";
    const controlNames = [...document.querySelectorAll("button, [role=button]")]
      .map((el) => (el.getAttribute("aria-label") || el.getAttribute("title") || el.textContent || "").trim());
    return {
      hits: visibleTexts.filter((value) => /配置\s*0?[123]|板载|切换配置|档位|切换至|01 \/ 04/.test(value)).slice(0, 20),
      hasProfile01: /配置\s*01/.test(bodyText),
      hasSwitchLabel: controlNames.some((name) => name.includes("切换配置")),
      pagination: (bodyText.match(/\d{2} \/ \d{2}/g) ?? []).slice(0, 4),
      all: visibleTexts.slice(0, 80),
    };
  });
  check("原站 DOM 中可见当前配置 01 与配置切换入口", profileUi.hasProfile01 && profileUi.hasSwitchLabel, profileUi);

  // (3b) optimistic profile label. Delaying fake HID replies emulates the
  // real ~1 s full load so we can prove the footer switches to the target
  // right after the SET/ack while the original busy/inert write gate stays
  // in force until the full load completes. Fixture-only, no real hardware.
  let optimistic = { covered: false };
  try {
    await frame.evaluate(() => {
      const F = window.parent.__FIXTURE__;
      F.oyreinDelayMs = 15;
      window.__FIXTURE_PROFILE_TEST__ = (async () => {
        const t0 = performance.now();
        const control = () => document.querySelector('[aria-label="切换配置"]');
        const labelText = () => {
          const el = control();
          return el ? (el.textContent || el.value || "").replace(/\s+/g, " ").trim() : "";
        };
        const ctrl = control();
        if (!ctrl) return { error: "no profile control" };
        const startLabel = labelText();
        if (ctrl.tagName === "SELECT") {
          ctrl.value = "2";
          ctrl.dispatchEvent(new Event("change", { bubbles: true }));
        } else {
          ctrl.click();
          await new Promise((resolve) => setTimeout(resolve, 60));
          const list = [...document.querySelectorAll(".dropdown-list button")];
          const opt = list.find((button) => (button.textContent || "").includes("配置 02"));
          if (!opt) return { error: "no option 02", options: list.map((button) => button.textContent) };
          opt.click();
        }
        let labelT = null;
        let idleT = null;
        let sawBusy = false;
        let busyWhileNew = false;
        for (let i = 0; i < 900; i += 1) {
          await new Promise((resolve) => setTimeout(resolve, 10));
          const now = performance.now() - t0;
          const deviceEl = document.querySelector("footer .device");
          const busy = Boolean(deviceEl && deviceEl.hasAttribute("inert"));
          if (busy) sawBusy = true;
          const label = labelText();
          if (labelT === null && /配置\s*0?2/.test(label)) labelT = now;
          if (labelT !== null && busy) busyWhileNew = true;
          if (labelT !== null && !busy) {
            idleT = now;
            break;
          }
        }
        F.oyreinDelayMs = 0;
        return { startLabel, endLabel: labelText(), labelT, idleT, sawBusy, busyWhileNew };
      })();
    });
    optimistic = await frame.evaluate(() => window.__FIXTURE_PROFILE_TEST__);
    check("原站配置切换：点击后立即乐观显示目标标签，SET/全量 load 期间保持 busy/inert，完成后才释放",
      !optimistic.error
        && /配置\s*0?1/.test(optimistic.startLabel || "")
        && /配置\s*0?2/.test(optimistic.endLabel || "")
        && optimistic.labelT !== null
        && optimistic.idleT !== null
        && optimistic.idleT - optimistic.labelT >= 150
        && optimistic.busyWhileNew === true,
      optimistic);
  } catch (error) {
    optimistic = { error: String(error) };
    check("原站配置切换：点击后立即乐观显示目标标签，SET/全量 load 期间保持 busy/inert，完成后才释放", false, String(error));
  }
  result.frames.optimisticSwitch = optimistic;

  // (4) auto page sidebar
  const nav = async (label) => {
    await page.locator(".main-nav .nav-item", { hasText: label }).click();
    await page.waitForTimeout(500);
  };
  await nav("自动切换");
  await page.waitForSelector(".v2-auto-page", { timeout: 8000 });
  const side = await page.evaluate(() => {
    const aside = document.querySelector(".v2-auto-side");
    const text = aside ? aside.innerText : "";
    const rows = [...document.querySelectorAll(".v2-auto-side .v2-local-row")].map((row) => ({
      text: row.innerText.replace(/\s+/g, " ").trim(),
      button: row.querySelector("button")?.textContent?.trim() ?? null,
    }));
    return {
      sideText: text.replace(/\s+/g, " ").trim(),
      rows,
      hasManualTitle: text.includes("手动选择板载配置"),
      hasLocalPanel: text.includes("本地软件配置"),
      hasCreateLocal: text.includes("存当前配置") || text.includes("本地配置名称"),
      autoPageText: document.querySelector(".v2-auto-page")?.innerText ?? "",
    };
  });
  check("自动切换页由刃侧栏出现「手动选择板载配置」与三档控件", side.hasManualTitle && side.rows.length === 3, side);
  check("由刃侧栏没有「本地软件配置」/创建本地配置入口", !side.hasLocalPanel && !side.hasCreateLocal,
    { sideText: side.sideText, hasLocalPanel: side.hasLocalPanel, hasCreateLocal: side.hasCreateLocal });

  const switchCount = (rows) => rows.filter((row) => row.command === "cmd_switch_profile").length;
  const before = await calls();
  const beforeSwitch = switchCount(before);
  await page.locator(".v2-auto-side .v2-local-row", { hasText: "配置 2" }).locator("button").click();
  await page.waitForTimeout(900);
  const afterOk = await calls();
  const okCalls = afterOk.filter((row) => row.command === "cmd_switch_profile").slice(beforeSwitch);
  const toastOk = await page.evaluate(() => document.body.innerText.includes("已切换到配置 2"));
  check("一次切换只触发 1 次 cmd_switch_profile（带 slot 与 deviceId）并出现成功提示",
    okCalls.length === 1 && okCalls[0]?.args?.profile === 2 && okCalls[0]?.args?.deviceId === "oyrein-pong-zero" && toastOk,
    { calls: okCalls, toastOk });

  await page.evaluate(() => { window.__FIXTURE__.switchMode = "fail"; });
  const beforeFail = switchCount(await calls());
  await page.locator(".v2-auto-side .v2-local-row", { hasText: "配置 3" }).locator("button").click();
  await page.waitForTimeout(2000);
  const afterFail = await calls();
  const failCalls = afterFail.filter((row) => row.command === "cmd_switch_profile").slice(beforeFail);
  const toastFail = await page.evaluate(() => document.body.innerText.includes("未确认生效"));
  check("失败模式下 cmd_switch_profile 不自动重发（仅 1 次）并给出错误提示",
    failCalls.length === 1 && toastFail, { calls: failCalls, toastFail });
  await page.evaluate(() => { window.__FIXTURE__.switchMode = "ok"; });

  // (5) RuleDialog target select
  let ruleDetail = { covered: false };
  try {
    await page.locator(".v2-auto-page .page-actions button", { hasText: "新增场景" }).first().click();
    await page.waitForSelector(".modal-card", { timeout: 6000 });
    ruleDetail = await page.evaluate(() => {
      const rows = [...document.querySelectorAll(".scene-target-row")];
      const out = rows.map((row) => {
        const name = row.querySelector(".scene-target-device strong")?.textContent?.trim() ?? "";
        const select = row.querySelector("select");
        return {
          name,
          aria: select?.getAttribute("aria-label") ?? null,
          value: select?.value ?? null,
          options: [...(select?.options ?? [])].map((option) => ({ value: option.value, text: option.textContent?.trim() ?? "" })),
        };
      });
      const defaults = [...document.querySelectorAll(".rule-default-target select option")].map((option) => option.value);
      return { rows: out, defaults };
    });
    const oyreinRow = ruleDetail.rows.find((row) => row.name.includes("由刃"));
    const allowed = oyreinRow ? ["", "keep", "onboard:1", "onboard:2", "onboard:3"] : [];
    const values = oyreinRow ? oyreinRow.options.map((option) => option.value) : [];
    const bad = values.filter((value) => !allowed.includes(value));
    check("RuleDialog 由刃行目标下拉只允许「保持」+ 板载 1..3（无本地配置、无配置 4）",
      Boolean(oyreinRow) && bad.length === 0 && !values.some((value) => value.startsWith("local:")) && !values.includes("onboard:4"),
      { oyreinRow, bad, defaults: ruleDetail.defaults });
    await page.keyboard.press("Escape").catch(() => {});
    await page.evaluate(() => {
      const close = document.querySelector(".modal-card button[aria-label='关闭'], .modal-close, .modal-card .icon-mini");
      close?.click();
    });
    await page.waitForTimeout(400);
  } catch (error) {
    check("RuleDialog 由刃行目标下拉只允许「保持」+ 板载 1..3（无本地配置、无配置 4）", false, String(error));
  }

  // (6) hidden pause / resume
  await nav("设备");
  await page.waitForTimeout(1200);
  const beforeHide = await page.evaluate(() => ({
    interfaces: window.__FIXTURE__.calls.filter((row) => row.command === "cmd_oyrein_interfaces").length,
    opens: window.__FIXTURE__.calls.filter((row) => row.command === "cmd_oyrein_open").length,
  }));
  const textBefore = await frame.evaluate(() => (document.querySelector("#app")?.innerText ?? "").slice(0, 400));
  await nav("自动切换");
  await page.waitForTimeout(300);
  const hidden = await page.evaluate(async () => {
    const frameEl = document.querySelector(".oyrein-provider-page iframe");
    const w = frameEl.contentWindow;
    const start = window.__FIXTURE__.calls.filter((row) => row.command === "cmd_oyrein_interfaces").length;
    await new Promise((resolve) => setTimeout(resolve, 1500));
    const end = window.__FIXTURE__.calls.filter((row) => row.command === "cmd_oyrein_interfaces").length;
    const devices = await w.navigator.hid.getDevices();
    return {
      retainedDisplay: getComputedStyle(document.querySelector(".retained-oyrein-page")).display,
      ariaHidden: document.querySelector(".retained-oyrein-page")?.getAttribute("aria-hidden"),
      interfacesDuring: end - start,
      hasFocus: w.document.hasFocus(),
      devices: devices.length,
    };
  });
  check("导航离开后父壳发 active:false：>1s 内无 cmd_oyrein_interfaces、hasFocus=false、getDevices() 为空",
    hidden.interfacesDuring === 0 && hidden.hasFocus === false && hidden.devices === 0 && hidden.ariaHidden === "true",
    hidden);

  await nav("活动");
  await page.waitForTimeout(500);
  await nav("设置");
  await page.waitForTimeout(500);
  await nav("设备");
  await page.waitForTimeout(1500);
  const resumed = await page.evaluate(async () => {
    const frameEl = document.querySelector(".oyrein-provider-page iframe");
    const w = frameEl.contentWindow;
    const devices = await w.navigator.hid.getDevices();
    return {
      retainedDisplay: getComputedStyle(document.querySelector(".retained-oyrein-page")).display,
      mark: w.__OYREIN_FIXTURE_MARK__ ?? null,
      sameWindow: w === frameEl.contentWindow,
      hasFocus: w.document.hasFocus(),
      devices: devices.length,
      interfaces: window.__FIXTURE__.calls.filter((row) => row.command === "cmd_oyrein_interfaces").length,
      opens: window.__FIXTURE__.calls.filter((row) => row.command === "cmd_oyrein_open").length,
      text: (frameEl.contentDocument.querySelector("#app")?.innerText ?? "").slice(0, 400),
    };
  });
  check("回到设备页后原站 DOM 状态恢复且 iframe 未重建（窗口标记仍在）",
    resumed.retainedDisplay === "block" && resumed.mark === "alive" && resumed.hasFocus === true && resumed.devices >= 1,
    { resumed, beforeHide, textBefore: textBefore.slice(0, 120) });
  result.frames.resume = { beforeHide, hidden, resumed };

  // (7) optional dual-interface chooser
  let chooser = { covered: false };
  try {
    // The functional section above is inside the wired device detail. Return
    // to the original page's device list so its own "authorize new device"
    // entry exists, then advertise both interfaces and exercise that entry.
    await page.evaluate(() => {
      window.__FIXTURE__.interfaces = [
        { id: "fixture-373e-0085-mouse", vendorId: 0x373e, productId: 0x0085, endpoint: "mouse" },
        { id: "fixture-373e-0086-receiver", vendorId: 0x373e, productId: 0x0086, endpoint: "receiver" },
      ];
    });
    // Let the original page finish its one-time reconnect/reconciliation for
    // the already-authorized mouse before opening the chooser. The chooser
    // assertion then covers only the interface accepted by the user.
    await page.waitForTimeout(1500);
    await frame.getByRole("button", { name: "返回设备列表" }).first().click({ timeout: 6000 });
    await frame.waitForFunction(
      () => [...document.querySelectorAll("button")].some((b) => ((b.getAttribute("aria-label") || b.getAttribute("title") || b.textContent || "")).includes("授权新设备")),
      null,
      { timeout: 8000 },
    );
    const authorize = frame.getByRole("button", { name: "授权新设备" }).first();
    await authorize.click({ timeout: 6000 });
    const clicked = "授权新设备";
    await page.waitForSelector(".oyrein-provider-choice", { timeout: 8000 });
    // The pinned page independently re-scans authorized interfaces 750 ms
    // after a connect event. Let that background discovery probe settle so
    // this check observes only the open resulting from accepting the choice.
    await page.waitForTimeout(1800);
    const modal = await page.evaluate(() => {
      const box = document.querySelector(".oyrein-provider-choice");
      return box ? { text: box.innerText, buttons: [...box.querySelectorAll("button")].map((b) => b.textContent?.trim() ?? "") } : null;
    });
    // The pinned page's own device discovery independently re-opens
    // authorized interfaces after an authorization completes. This check
    // therefore verifies the chooser contract at the observable boundary:
    // both interfaces are offered, the receiver is picked, and the selected
    // receiver interface is subsequently opened (unrelated discovery opens
    // of the already-authorized mouse are allowed).
    const beforePick = (await calls()).filter((row) => row.command === "cmd_oyrein_open").length;
    let picked = null;
    if (modal) {
      const target = modal.buttons.find((label) => /Receiver|接收器|2\.4/i.test(label)) ?? modal.buttons[0];
      await page.locator(".oyrein-provider-choice button", { hasText: target }).first().click();
      picked = target;
      await page.waitForTimeout(1200);
    }
    const opens = (await calls()).filter((row) => row.command === "cmd_oyrein_open").slice(beforePick);
    const selectedOpens = opens.filter((row) => row.args?.id === "fixture-373e-0086-receiver");
    const unexpectedOpens = opens.filter((row) => !["fixture-373e-0085-mouse", "fixture-373e-0086-receiver"].includes(row.args?.id));
    chooser = { covered: Boolean(modal), clicked, modal, picked, opens, selectedOpens, unexpectedOpens };
    check("双接口时父壳模态出现，选择后原站打开所选接收器接口",
      Boolean(modal) && picked === "PONG ZERO 2.4GHz Receiver" && selectedOpens.length >= 1 && unexpectedOpens.length === 0,
      chooser);
  } catch (error) {
    check("双接口时父壳模态出现且只 open 被选中的 id", false, `未覆盖：${String(error)}`);
  }
  result.frames.chooser = chooser;

  result.checks = checks;
  result.failures = failures;
  result.invokeSequence = (await calls()).filter((row) => row.command.startsWith("cmd_oyrein_")).slice(0, 120);
  result.fixtureNote = "浏览器假宿主 fixture：fake window.__TAURI_INTERNALS__.invoke + fake HID 帧，非真机/Tauri 验证";
} catch (error) {
  check("脚本主流程异常", false, error instanceof Error ? `${error.message}\n${error.stack}` : String(error));
  result.checks = checks;
  result.failures = failures;
} finally {
  if (browser) await browser.close().catch(() => {});
  await stopVite();
  result.logs = logs.slice(-200);
  await writeFile(path.join(EVIDENCE, "oyrein-ui-checks.json"), JSON.stringify(result, null, 2), "utf8");
  await writeFile(path.join(EVIDENCE, "oyrein-ui-run.log"), logs.join("\n"), "utf8");
  console.log(JSON.stringify({ checks, failures, screenshots: result.screenshots }, null, 2));
  exitCode = failures.length ? 1 : 0;
}

process.exit(exitCode);
