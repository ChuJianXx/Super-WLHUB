// Focused browser-Mock regression for two App.tsx changes:
//   1. the app-wide contextmenu suppression (shell + portal modals), which must
//      not disturb left clicks or the real right-button mouse events;
//   2. selectDevice waiting for the registered profile-save flush before it
//      switches devices, and aborting the switch when that save fails.
// Mock only: never starts Tauri, HID or the official HUB.
//
// Run: node scripts/context-menu-check.mjs   (needs a dev server, default 127.0.0.1:1421)
// Env: HUAN_UI_URL, HUAN_EDGE
import { chromium } from "playwright-core";
import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";

const base = process.env.HUAN_UI_URL || "http://127.0.0.1:1421";
const output = path.resolve("screenshots/context-menu-check");
await mkdir(output, { recursive: true });

const browser = await chromium.launch({
  executablePath: process.env.HUAN_EDGE || "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
  headless: true,
});
const page = await browser.newPage({ viewport: { width: 1428, height: 932 }, locale: "zh-CN" });
// A thrown assertion must not leave a headless Edge behind for the next run.
for (const signal of ["uncaughtException", "unhandledRejection"]) {
  process.on(signal, (error) => {
    console.error(error);
    void browser.close().finally(() => process.exit(1));
  });
}
const errors = [];
const checks = [];
page.on("pageerror", (error) => errors.push(error.message));
page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
const check = (name, ok, detail) => checks.push({ name, ok: Boolean(ok), detail: detail === undefined ? "" : detail });
const shot = (name) => page.screenshot({ path: path.join(output, `${name}.png`) });
const nav = async (label) => {
  await page.locator(".main-nav .nav-item", { hasText: label }).click();
  await page.locator(".app-main").evaluate((element) => { element.scrollTop = 0; });
  await page.waitForTimeout(320);
};
async function waitFor(predicate, attempts = 30, interval = 100) {
  for (let i = 0; i < attempts; i++) {
    if (await predicate()) return true;
    await page.waitForTimeout(interval);
  }
  return predicate();
}

// Record every mouse event at the earliest capture point (window, registered
// before the app boots). The macro recorder stops propagation in its own
// window-capture listener, so a bubble listener would miss the physical right
// button while recording. defaultPrevented is read back on a zero-delay timer,
// i.e. after the whole dispatch finished, so it reflects what the app decided.
await page.addInitScript(() => {
  window.__cmEvents = [];
  const record = (event) => {
    const entry = {
      type: event.type,
      button: event.button,
      defaultPrevented: false,
      cancelable: event.cancelable,
      target: event.target instanceof Element ? event.target.tagName.toLowerCase() : String(event.target),
    };
    window.__cmEvents.push(entry);
    window.setTimeout(() => { entry.defaultPrevented = event.defaultPrevented; }, 0);
  };
  for (const type of ["contextmenu", "mousedown", "mouseup", "click"]) {
    window.addEventListener(type, record, true);
  }
});
await page.goto(base, { waitUntil: "networkidle" });
await page.waitForSelector(".app-shell", { timeout: 15000 });
await page.waitForTimeout(600);
check("浏览器 Mock（无 Tauri runtime）", await page.evaluate(() => !window.__TAURI_INTERNALS__));
check("初始选中幻 HUAN 8K", (await page.locator(".device-switch-pill.is-active").innerText()).includes("幻 HUAN 8K"));

const clearEvents = () => page.evaluate(() => { window.__cmEvents = []; });
const readEvents = () => page.evaluate(() => window.__cmEvents.slice());
const rightClickOn = async (selector, offset) => {
  const box = await page.locator(selector).first().boundingBox();
  if (!box) throw new Error(`找不到元素 ${selector}`);
  const x = Math.round(box.x + (offset?.x ?? box.width / 2));
  const y = Math.round(box.y + (offset?.y ?? box.height / 2));
  await page.mouse.move(x, y);
  await page.mouse.down({ button: "right" });
  await page.mouse.up({ button: "right" });
  await page.waitForTimeout(120);
};
const contextEvents = (events) => events.filter((event) => event.type === "contextmenu");
const allSuppressed = (events) => {
  const menu = contextEvents(events);
  return menu.length > 0 && menu.every((event) => event.defaultPrevented && event.cancelable);
};
const summarize = (events) => JSON.stringify(contextEvents(events).map((event) => ({ target: event.target, prevented: event.defaultPrevented })));

/* ---------------------------------------------------------------- */
/* 1. contextmenu is cancelled across the rendered app              */
/* ---------------------------------------------------------------- */
await clearEvents();
await rightClickOn(".titlebar");
await rightClickOn(".app-header");
await rightClickOn(".page-device .device-visual");
await rightClickOn(".app-main");
const shellEvents = await readEvents();
const shellMenu = contextEvents(shellEvents);
check("标题栏/导航/设备主卡/主区域各自派发 contextmenu", shellMenu.length === 4, String(shellMenu.length));
check("全应用渲染区域取消浏览器右键菜单", allSuppressed(shellEvents), summarize(shellEvents));
check(
  "右键仍投递真实 mousedown/mouseup(button=2)",
  shellEvents.filter((event) => event.type === "mousedown" && event.button === 2).length === 4
    && shellEvents.filter((event) => event.type === "mouseup" && event.button === 2).length === 4,
  shellEvents.filter((event) => event.type !== "contextmenu").map((event) => `${event.type}:${event.button}`).join(","),
);

// Left click must stay untouched: navigation still happens and click still fires.
await clearEvents();
await page.locator(".main-nav .nav-item", { hasText: "活动" }).click();
await page.waitForTimeout(320);
const leftEvents = await readEvents();
check(
  "左键点击仍正常派发 click 且导航生效",
  leftEvents.some((event) => event.type === "click" && event.button === 0)
    && leftEvents.filter((event) => event.type === "contextmenu").length === 0
    && (await page.locator(".page-activity").count()) === 1,
  leftEvents.map((event) => `${event.type}:${event.button}`).join(","),
);

// The keyboard menu key (Shift+F10 / ContextMenu) is the same event and must be
// cancelled too, otherwise the shell would still open a native menu.
await clearEvents();
await page.locator(".page-activity .activity-panel").click({ position: { x: 24, y: 24 } });
await page.keyboard.press("Shift+F10");
await page.waitForTimeout(250);
await page.keyboard.press("ContextMenu");
await page.waitForTimeout(250);
const keyboardEvents = await readEvents();
check(
  "键盘 Shift+F10 与菜单键唤起的右键菜单同样被取消",
  contextEvents(keyboardEvents).length === 2 && allSuppressed(keyboardEvents),
  summarize(keyboardEvents),
);
await nav("设备");

/* ---------------------------------------------------------------- */
/* 2. right-button mapping options are still intact                 */
/* ---------------------------------------------------------------- */
await nav("配置");
await page.waitForSelector(".button-map-card");
const mouseSelect = page.locator('[aria-label="按键 2 鼠标功能"]');
const rightMapping = page.locator('.button-current-row[data-button-code="2"]');
const rightSummary = () => rightMapping.locator(".button-current-copy b").innerText();
check(
  "按键 2 第一层仍映射为鼠标右键且只显示当前值",
  (await rightMapping.getAttribute("data-action-kind")) === "mouseButton"
    && (await rightSummary()) === "右键"
    && (await page.locator(".button-map-card select").count()) === 0,
  `${await rightMapping.getAttribute("data-action-kind")} / ${await rightSummary()}`,
);

await clearEvents();
await rightClickOn('.button-current-row[data-button-code="2"]');
const mapEvents = await readEvents();
check("右键当前映射按钮上的 contextmenu 也被取消", allSuppressed(mapEvents), summarize(mapEvents));
check(
  "右键映射按钮不触发更改、不打开弹窗且当前值不变",
  (await rightSummary()) === "右键" && (await page.locator(".modal-card").count()) === 0,
  `${await rightSummary()} / dialogs=${await page.locator(".modal-card").count()}`,
);
// The same mapping button still opens the two-level chooser with a left click.
const mappingDialog = page.locator('.modal-card[aria-label="更改按键映射"]');
await rightMapping.click();
await mappingDialog.waitFor();
await mappingDialog.locator(".button-target-card", { hasText: "后退键" }).click();
await mappingDialog.waitFor({ state: "detached" });
check("左键点击当前映射可在第二层改成后退键", (await rightSummary()) === "后退键" && (await rightMapping.getAttribute("data-action-kind")) === "mouseButton");
await rightMapping.click();
await mappingDialog.waitFor();
await mappingDialog.locator(".button-target-card", { hasText: "右键" }).click();
await mappingDialog.waitFor({ state: "detached" });
check("再次通过第二层可选择右键恢复原映射", (await rightSummary()) === "右键");
await page.waitForTimeout(700);
await page.locator(".button-map-card").scrollIntoViewIfNeeded();
await page.waitForTimeout(200);
await shot("mapping-right-button");

// The macro recorder must still see the physical right button while recording.
await page.locator(".macro-editor-card").scrollIntoViewIfNeeded();
await page.locator(".macro-slot-tab", { hasText: "宏 2" }).click();
await page.locator(".macro-recorder-controls .btn", { hasText: "开始录制" }).click();
await page.waitForTimeout(150);
await clearEvents();
await rightClickOn(".macro-editor-card .edit-card-head");
await page.waitForTimeout(150);
const recordEvents = await readEvents();
await page.locator(".macro-recorder-controls .btn", { hasText: "停止录制" }).click();
await page.waitForTimeout(300);
const recordedTexts = await page.locator(".macro-step-row").allInnerTexts();
check(
  "录制期间右键菜单被取消但右键事件仍被记录",
  allSuppressed(recordEvents)
    && recordEvents.some((event) => event.type === "mousedown" && event.button === 2)
    && recordedTexts.some((text) => text.includes("鼠标按下 · 右键")),
  `${recordEvents.filter((event) => event.type !== "contextmenu").map((event) => `${event.type}:${event.button}`).join(",")} | ${recordedTexts.join(" / ")}`,
);
await page.locator(".macro-actions .btn", { hasText: "还原修改" }).click();
await page.waitForTimeout(250);

/* ---------------------------------------------------------------- */
/* 3. portal modal (document.body) also suppresses the menu         */
/* ---------------------------------------------------------------- */
await page.locator(".editor-toolbar-actions .btn", { hasText: "恢复默认" }).click();
await page.waitForSelector(".modal-card");
await page.waitForTimeout(280);
check("确认弹窗通过 portal 挂到 body", await page.evaluate(() => document.querySelector(".modal-overlay")?.parentElement === document.body));
await clearEvents();
await rightClickOn(".modal-card");
await rightClickOn(".modal-card .confirm-message");
const modalEvents = await readEvents();
check("portal 弹窗内右键菜单同样被取消", allSuppressed(modalEvents), summarize(modalEvents));
check("右键弹窗内容不会关闭弹窗", (await page.locator(".modal-card").count()) === 1);
await shot("modal-right-click");
// Only a primary-button click outside the card dismisses a modal.
await rightClickOn(".modal-overlay", { x: 12, y: 12 });
await page.waitForTimeout(250);
check(
  "遮罩层右键 mousedown 不再误关弹窗",
  (await page.locator(".modal-card").count()) === 1,
  String(await page.locator(".modal-card").count()),
);
const overlayBox = await page.locator(".modal-overlay").boundingBox();
await page.mouse.click(Math.round(overlayBox.x + 12), Math.round(overlayBox.y + 12), { button: "left" });
await page.waitForTimeout(250);
check(
  "遮罩层左键 mousedown 仍可关闭弹窗",
  (await page.locator(".modal-card").count()) === 0,
  String(await page.locator(".modal-card").count()),
);

/* ---------------------------------------------------------------- */
/* 4. selectDevice waits for the profile-save flush                 */
/* ---------------------------------------------------------------- */
await page.waitForSelector(".page-profiles");
await page.evaluate(async () => {
  const { api } = await import("/src/lib/api.ts");
  window.__race = { calls: [], failApply: 0 };
  const apply = api.applyProfile.bind(api);
  const rename = api.renameProfile.bind(api);
  const select = api.selectDevice.bind(api);
  api.applyProfile = async (profile, deviceId) => {
    window.__race.calls.push({ kind: "applyProfile", deviceId: deviceId ?? null, slot: profile.id });
    if (window.__race.failApply > 0) {
      window.__race.failApply -= 1;
      throw new Error("模拟写入失败");
    }
    const result = await apply(profile, deviceId);
    window.__race.calls.push({ kind: "applyProfileDone", deviceId: deviceId ?? null, slot: profile.id });
    return result;
  };
  api.renameProfile = async (profile, name, deviceId) => {
    window.__race.calls.push({ kind: "renameProfile", deviceId: deviceId ?? null, slot: profile });
    return rename(profile, name, deviceId);
  };
  api.selectDevice = async (id) => {
    window.__race.calls.push({ kind: "selectDevice", deviceId: id });
    return select(id);
  };
});
const raceCalls = () => page.evaluate(() => window.__race.calls.slice());
const nameInput = page.locator('input[aria-label="板载配置名称"]');
const deviceIds = await page.evaluate(async () => {
  const { api } = await import("/src/lib/api.ts");
  const state = await api.bootstrap();
  return { huan: state.devices[0].id, ying: state.devices[1].id };
});
// bootstrap() only carries the selected device snapshot, so names are read
// per device by switching and reading state.device.profiles.
const selectedProfileNames = () => page.evaluate(async () => {
  const { api } = await import("/src/lib/api.ts");
  const state = await api.bootstrap();
  return { deviceId: state.selectedDeviceId, names: state.device.profiles.map((profile) => profile.deviceName) };
});

const huanName = "竞态检查保存";
await nameInput.fill(huanName);
// Click the other device immediately: the 280 ms name debounce is still pending.
await page.locator(".device-switch-pill", { hasText: "影 YING" }).click();
const switched = await waitFor(async () => (await page.locator(".device-switch-pill.is-active").innerText()).includes("影 YING"), 40, 100);
const callsAfterSwitch = await raceCalls();
const writeCalls = callsAfterSwitch.filter((call) => call.kind === "renameProfile" || call.kind === "applyProfile");
const selectIndex = callsAfterSwitch.findIndex((call) => call.kind === "selectDevice" && call.deviceId === deviceIds.ying);
check("切换到影 YING 生效", switched, await page.locator(".device-switch-pill.is-active").innerText());
check(
  "切换设备前先完成旧设备保存（写入调用早于 selectDevice）",
  selectIndex > 0 && writeCalls.length > 0 && callsAfterSwitch.indexOf(writeCalls[writeCalls.length - 1]) < selectIndex,
  JSON.stringify(callsAfterSwitch),
);
check(
  "待保存写入只落在旧设备",
  writeCalls.length > 0 && writeCalls.every((call) => call.deviceId === deviceIds.huan),
  JSON.stringify(writeCalls),
);
const yingNames = await selectedProfileNames();
check(
  "新设备没有被旧设备草稿覆盖",
  yingNames.deviceId === deviceIds.ying && yingNames.names.every((name) => name !== huanName),
  JSON.stringify(yingNames),
);
// Switch back: the flush-then-switch path must have persisted the old edit.
await page.locator(".device-switch-pill", { hasText: "幻 HUAN 8K" }).click();
await waitFor(async () => (await page.locator(".device-switch-pill.is-active").innerText()).includes("幻 HUAN 8K"), 40, 100);
await page.waitForTimeout(300);
const huanNames = await selectedProfileNames();
check(
  "旧设备保存内容已落库",
  huanNames.deviceId === deviceIds.huan && huanNames.names[0] === huanName,
  JSON.stringify(huanNames),
);
await shot("switch-after-flush");

/* ---------------------------------------------------------------- */
/* 4b. the blur-committed DPI of the latest input convention is      */
/*     flushed before the switch, and stays on the old device        */
/* ---------------------------------------------------------------- */
// Latest convention: typing keeps a local string only; Enter or blur commits,
// Esc cancels; 1..30000 is accepted and normalized to the nearest 50 step
// (minimum 50) at commit time. Clicking another device blurs the input, so the
// flush has to persist that normalized value before api.selectDevice runs.
const dpiInput = page.getByLabel("第 1 阶段 DPI", { exact: true });
const dpiProbe = await page.evaluate(async () => {
  const { api } = await import("/src/lib/api.ts");
  const state = await api.bootstrap();
  return { deviceId: state.selectedDeviceId, x: state.device.profiles[0].dpiStages[0].x };
});
await page.evaluate(() => { window.__race.calls = []; });
await dpiInput.fill("1125");
await page.waitForTimeout(650);
const duringTyping = await page.evaluate(async () => {
  const { api } = await import("/src/lib/api.ts");
  const state = await api.bootstrap();
  return state.device.profiles[0].dpiStages[0].x;
});
check(
  "输入 1125 期间不写入配置（局部字符串）",
  (await dpiInput.inputValue()) === "1125" && duringTyping === dpiProbe.x,
  `${await dpiInput.inputValue()} / stored=${duringTyping}`,
);
await page.locator(".device-switch-pill", { hasText: "影 YING" }).click();
const dpiSwitched = await waitFor(async () => (await page.locator(".device-switch-pill.is-active").innerText()).includes("影 YING"), 40, 100);
const dpiCalls = await raceCalls();
const lastWriteIndex = dpiCalls.reduce((last, call, index) => (call.kind === "applyProfile" || call.kind === "renameProfile" ? index : last), -1);
const dpiSelectIndex = dpiCalls.findIndex((call) => call.kind === "selectDevice" && call.deviceId === deviceIds.ying);
check("输入未提交 DPI 后切换设备成功", dpiSwitched, await page.locator(".device-switch-pill.is-active").innerText());
check(
  "失焦提交的 DPI 在 selectDevice 之前完成写入",
  lastWriteIndex >= 0 && dpiSelectIndex > lastWriteIndex,
  JSON.stringify(dpiCalls),
);
const dpiAfterSwitch = await page.evaluate(async () => {
  const { api } = await import("/src/lib/api.ts");
  const state = await api.bootstrap();
  return { deviceId: state.selectedDeviceId, x: state.device.profiles[0].dpiStages[0].x };
});
check(
  "规范化后的 1150 落在旧设备而非新设备",
  dpiAfterSwitch.deviceId === deviceIds.ying && dpiAfterSwitch.x === dpiProbe.x,
  JSON.stringify(dpiAfterSwitch),
);
await page.locator(".device-switch-pill", { hasText: "幻 HUAN 8K" }).click();
await waitFor(async () => (await page.locator(".device-switch-pill.is-active").innerText()).includes("幻 HUAN 8K"), 40, 100);
await page.waitForTimeout(400);
const dpiBackHome = await page.evaluate(async () => {
  const { api } = await import("/src/lib/api.ts");
  const state = await api.bootstrap();
  return { deviceId: state.selectedDeviceId, x: state.device.profiles[0].dpiStages[0].x };
});
check(
  "旧设备按 50 步进保存为 1150",
  dpiBackHome.deviceId === deviceIds.huan && dpiBackHome.x === 1150,
  JSON.stringify(dpiBackHome),
);
check(
  "提交后的输入框显示规范化值",
  (await dpiInput.inputValue()) === "1150",
  await dpiInput.inputValue(),
);

// Boundary, recorded as the current convention rather than a defect: an
// invalid draft is never written, so the flush sees nothing to save and the
// switch proceeds while the bad text is discarded.
await page.evaluate(() => { window.__race.calls = []; });
await dpiInput.fill("0");
await page.locator(".device-switch-pill", { hasText: "影 YING" }).click();
await page.waitForTimeout(1000);
const invalidCalls = await raceCalls();
check(
  "记录现状：非法 DPI 草稿不落盘，切设备仍按“无待保存内容”放行",
  invalidCalls.some((call) => call.kind === "selectDevice" && call.deviceId === deviceIds.ying)
    && !invalidCalls.some((call) => call.kind === "applyProfile"),
  JSON.stringify(invalidCalls),
);
await page.locator(".device-switch-pill", { hasText: "幻 HUAN 8K" }).click();
await waitFor(async () => (await page.locator(".device-switch-pill.is-active").innerText()).includes("幻 HUAN 8K"), 40, 100);
await page.waitForTimeout(400);

/* ---------------------------------------------------------------- */
/* 5. a failed flush aborts the device switch                       */
/* ---------------------------------------------------------------- */
await page.evaluate(() => { window.__race.calls = []; window.__race.failApply = 1; });
await nameInput.fill("失败不应切换");
await page.locator(".device-switch-pill", { hasText: "影 YING" }).click();
await page.waitForTimeout(1000);
const failCalls = await raceCalls();
check(
  "保存失败时不调用 selectDevice",
  failCalls.some((call) => call.kind === "applyProfile") && !failCalls.some((call) => call.kind === "selectDevice"),
  JSON.stringify(failCalls),
);
check(
  "保存失败时停留在幻 HUAN 8K",
  (await page.locator(".device-switch-pill.is-active").innerText()).includes("幻 HUAN 8K"),
  await page.locator(".device-switch-pill.is-active").innerText(),
);
check(
  "保存失败时给出取消切换的错误提示",
  (await page.locator(".toast").allInnerTexts()).join(" ").includes("已取消切换设备"),
  (await page.locator(".toast").allInnerTexts()).join(" | "),
);
check(
  "保存失败后进入错误态并提供重试入口",
  (await page.locator(".profile-save-status.state-error").count()) === 1
    || (await page.locator(".editor-toolbar-actions .btn", { hasText: "重试保存" }).count()) === 1,
  await page.locator(".profile-save-status").innerText().catch(() => "no status"),
);
await shot("switch-aborted-on-save-error");

/* ---------------------------------------------------------------- */
/* 6. the existing navigate rule still blocks a failed flush        */
/* ---------------------------------------------------------------- */
await page.evaluate(() => { window.__race.calls = []; window.__race.failApply = 1; });
await nameInput.fill("失败不应离开");
await page.locator(".main-nav .nav-item", { hasText: "设备" }).click();
await page.waitForTimeout(1000);
check(
  "保存失败时离开配置页仍被拦截（原有 navigate 规则）",
  (await page.locator(".page-profiles").count()) === 1,
  String(await page.locator(".page-profiles").count()),
);
await page.evaluate(() => { window.__race.failApply = 0; });
await nameInput.fill("恢复可用");
await page.waitForTimeout(800);
await nav("设备");
check("错误恢复后仍可正常离开配置页", (await page.locator(".page-device").count()) === 1);
await nav("配置");
check(
  "重试保存成功后错误态清除",
  (await page.locator(".profile-save-status.state-error").count()) === 0,
  await page.locator(".profile-save-status").innerText().catch(() => ""),
);

const report = { base, mockOnly: true, checks, errors, passed: errors.length === 0 && checks.every((item) => item.ok) };
await writeFile(path.join(output, "report.json"), JSON.stringify(report, null, 2));
console.log(JSON.stringify(report, null, 2));
await browser.close();
if (!report.passed) process.exitCode = 1;
