// Auto-switch without a connected mouse mirrors the configuration empty state.
// Also proves raw restore/retry diagnostics never reach any rendered UI slot.
// Browser Mock only (fresh Vite on 1421); the previewScenario field is a UI fixture.
import { chromium } from "playwright-core";
import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";

const base = process.env.HUAN_UI_URL || "http://127.0.0.1:1421";
const edge = process.env.HUAN_EDGE || "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const output = path.resolve("screenshots/ui-auto-disconnected");
await mkdir(output, { recursive: true });
const browser = await chromium.launch({ executablePath: edge, headless: true, args: ["--disable-gpu", "--no-sandbox"] });
const page = await browser.newPage({ viewport: { width: 1428, height: 932 }, locale: "zh-CN" });
const errors = [];
const checks = [];
page.on("pageerror", (error) => errors.push(error.message));
page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
const check = (name, ok, detail = "") => checks.push({ name, ok: Boolean(ok), detail: typeof detail === "string" ? detail : JSON.stringify(detail) });
const shot = (name) => page.screenshot({ path: path.join(output, `${name}.png`) });
const nav = async (name) => {
  await page.locator(".main-nav .nav-item", { hasText: name }).click();
  await page.waitForTimeout(180);
};
const setScenario = (previewScenario) => page.evaluate(async (value) => {
  const { __mockPreview } = await import("/src/lib/mockBridge.ts");
  __mockPreview.state.previewScenario = value;
}, previewScenario);
const mockLive = () => page.evaluate(async () => {
  const { api } = await import("/src/lib/api.ts");
  return api.liveState();
});
const inspectEmpty = (selector = ".auto-disconnected-empty") => page.evaluate((selector) => {
  const empty = document.querySelector(selector);
  const box = (element) => { if (!element) return null; const r = element.getBoundingClientRect(); return { x: r.x, y: r.y, width: r.width, height: r.height, right: r.right, bottom: r.bottom }; };
  const style = empty ? getComputedStyle(empty) : null;
  const icon = empty?.querySelector(".profiles-empty-icon");
  const button = empty?.querySelector("button");
  const heading = empty?.querySelector("h2");
  const is = icon ? getComputedStyle(icon) : null;
  const hs = heading ? getComputedStyle(heading) : null;
  const bs = button ? getComputedStyle(button) : null;
  const root = document.querySelector(".auto-disconnected-page");
  const visibleText = root?.innerText ?? "";
  return {
    pageText: visibleText,
    bodyText: document.body.innerText,
    heading: heading?.textContent ?? "",
    pageTitle: root?.querySelector(".page-header h1")?.textContent,
    empty: box(empty), icon: box(icon), headingBox: box(heading), button: box(button),
    buttonText: button?.innerText.trim() ?? "",
    style: style ? { display: style.display, direction: style.flexDirection, align: style.alignItems, textAlign: style.textAlign, padding: style.padding, radius: style.borderRadius, background: style.backgroundImage } : null,
    iconStyle: is ? { width: is.width, height: is.height, radius: is.borderRadius, color: is.color, background: is.backgroundColor, svg: box(icon.querySelector("svg")) } : null,
    headingStyle: hs ? { fontSize: hs.fontSize, fontWeight: hs.fontWeight, margin: hs.margin, color: hs.color } : null,
    buttonStyle: bs ? { height: bs.height, radius: bs.borderRadius, background: bs.backgroundColor, color: bs.color, fontWeight: bs.fontWeight, gap: bs.gap, padding: bs.padding } : null,
    oldChrome: { pill: document.querySelectorAll(".v2-auto-page .ua-auto-pill").length, quick: document.querySelectorAll(".v2-auto-page .ua-quick-trigger").length, add: [...document.querySelectorAll(".v2-auto-page .page-actions button")].filter((item) => item.textContent.includes("新增场景")).length, hero: document.querySelectorAll(".v2-auto-page .v2-auto-hero, .v2-auto-page .v2-runtime-section, .v2-auto-page .v2-scenes-panel, .v2-auto-page .v2-local-panel, .v2-auto-page .v2-demo-console, .v2-auto-page .v2-auto-columns").length, switches: document.querySelectorAll('.v2-auto-page [role="switch"]').length },
    messageSlots: [...document.querySelectorAll(".ua-status-message, .v2-runtime-message")].length,
    forbiddenText: ["恢复原选择配置失败", "后重试", "2192 ms", "已开启", "已暂停", "切换需要处理", "设备运行状态"].filter((text) => visibleText.includes(text)),
  };
}, selector);

try {
  await page.goto(base, { waitUntil: "networkidle" });
  await page.waitForSelector(".app-shell", { timeout: 15000 });
  check("仅使用内存 Browser Mock，不访问真实设备或设置", await page.evaluate(() => !window.__TAURI_INTERNALS__));
  await nav("自动切换");
  await page.waitForSelector(".v2-auto-hero");
  const online = await page.evaluate(() => ({ cards: document.querySelectorAll(".v2-runtime-card").length, empty: document.querySelectorAll(".auto-disconnected-empty").length, pill: document.querySelector(".ua-auto-pill")?.textContent?.trim(), master: document.querySelector('[role="switch"][aria-label="自动切换总开关"]')?.getAttribute("aria-checked") }));
  check("有在线设备时仍展示原自动切换页、运行卡与总开关", online.cards === 3 && online.empty === 0 && online.pill === "已开启" && online.master === "true", online);

  await setScenario("disconnected");
  await page.waitForSelector(".auto-disconnected-empty", { timeout: 4000 });
  const rawOffline = await mockLive();
  check("断连夹具确实模拟了零在线设备、空设备快照和底层重试错误", rawOffline.connected === false && rawOffline.device === null && rawOffline.devices.length === 3 && rawOffline.devices.every((device) => device.connected === false) && rawOffline.runtime.deviceConnected === false && rawOffline.runtime.message.includes("恢复原选择配置失败") && rawOffline.runtime.message.includes("2192 ms 后重试") && rawOffline.settings.autoSwitchEnabled === true, { connected: rawOffline.connected, devices: rawOffline.devices.map((device) => device.connected), runtimeMessage: rawOffline.runtime.message, enabled: rawOffline.settings.autoSwitchEnabled });
  const offline = await inspectEmpty();
  check("没有设备连接时自动切换页只保留标题、空状态图标、引导句和前往设备按钮", offline.pageTitle === "自动切换" && offline.heading === "连接设备后即可使用自动切换" && offline.buttonText === "前往我的设备" && offline.pageText.trim().split(/\n+/).filter(Boolean).join("|") === "自动切换|连接设备后即可使用自动切换|前往我的设备", { pageTitle: offline.pageTitle, heading: offline.heading, buttonText: offline.buttonText, lines: offline.pageText.trim().split(/\n+/).filter(Boolean) });
  check("空状态不渲染已开启/已暂停徽章、快速开关、新增场景、总开关、运行卡、场景区、本地配置区或演示控制台", Object.values(offline.oldChrome).every((count) => count === 0), offline.oldChrome);
  check("底层即便仍返回恢复失败和2192ms重试，页面与DOM均不出现圈选小字或任何旧详情槽", offline.messageSlots === 0 && offline.forbiddenText.length === 0 && !offline.bodyText.includes("后重试") && !offline.bodyText.includes("恢复原选择配置失败"), { messageSlots: offline.messageSlots, forbiddenText: offline.forbiddenText });
  check("断连仅改变展示，不清除用户持久化的自动切换启用意图，也无需等待启停延迟", rawOffline.settings.autoSwitchEnabled === true && offline.pageText.includes("连接设备后即可使用自动切换"), { enabled: rawOffline.settings.autoSwitchEnabled });
  await shot("auto-disconnected-light-1428");

  await page.getByRole("button", { name: "前往我的设备", exact: true }).click();
  await page.waitForTimeout(250);
  const arrivedDevice = await page.locator(".page-device h1").innerText().catch(() => "");
  check("空状态的主按钮进入“我的设备”并由设备页展示连接引导", arrivedDevice.includes("我的设备"), arrivedDevice);
  await nav("配置");
  await page.waitForSelector(".profiles-empty:not(.auto-disconnected-empty)");
  const configEmpty = await inspectEmpty(".profiles-empty:not(.auto-disconnected-empty)");
  const autoBox = offline.empty, configBox = configEmpty.empty;
  check("自动切换空状态与配置页空状态使用同一面板：宽高、位置、圆角、内边距、背景与居中排版一致", Boolean(autoBox && configBox && Math.abs(autoBox.width - configBox.width) < 0.6 && Math.abs(autoBox.height - configBox.height) < 0.6 && Math.abs(autoBox.x - configBox.x) < 0.6 && Math.abs(autoBox.y - configBox.y) < 0.6 && JSON.stringify(offline.style) === JSON.stringify(configEmpty.style)), { auto: { box: autoBox, style: offline.style }, config: { box: configBox, style: configEmpty.style } });
  const iconLook = (style) => style && { width: style.width, height: style.height, radius: style.radius, color: style.color, background: style.background, svgWidth: style.svg?.width, svgHeight: style.svg?.height };
  check("两张空状态的66px圆角图标底座、21px标题与主按钮规格一致", Boolean(offline.iconStyle && configEmpty.iconStyle && JSON.stringify(iconLook(offline.iconStyle)) === JSON.stringify(iconLook(configEmpty.iconStyle)) && offline.iconStyle.width === "66px" && JSON.stringify(offline.headingStyle) === JSON.stringify(configEmpty.headingStyle) && offline.headingStyle.fontSize === "21px" && JSON.stringify(offline.buttonStyle) === JSON.stringify(configEmpty.buttonStyle)), { autoIcon: iconLook(offline.iconStyle), configIcon: iconLook(configEmpty.iconStyle), autoHeading: offline.headingStyle, configHeading: configEmpty.headingStyle, autoButton: offline.buttonStyle, configButton: configEmpty.buttonStyle });
  await shot("config-disconnected-light-1428");

  await nav("自动切换");
  await page.waitForSelector(".auto-disconnected-empty");
  await page.getByRole("button", { name: "切换到深色主题", exact: true }).click();
  await page.waitForTimeout(260);
  const darkEmpty = await inspectEmpty();
  check("深色主题沿用同一空状态且不出现运行或重试文字", darkEmpty.empty && darkEmpty.empty.height > 200 && darkEmpty.style.background !== offline.style.background && darkEmpty.forbiddenText.length === 0 && darkEmpty.messageSlots === 0, { background: darkEmpty.style?.background, forbidden: darkEmpty.forbiddenText });
  await shot("auto-disconnected-dark-1428");
  await page.getByRole("button", { name: "切换到浅色主题", exact: true }).click();
  await page.waitForTimeout(220);

  const widths = [];
  for (const width of [1428, 1120, 980, 760]) {
    await page.setViewportSize({ width, height: 932 });
    await page.waitForTimeout(220);
    const state = await inspectEmpty();
    const overflow = await page.evaluate(() => { const main = document.querySelector(".app-main"); return document.documentElement.scrollWidth > innerWidth + 1 || main.scrollWidth > main.clientWidth + 1; });
    widths.push({ width, overflow, panel: state.empty, heading: state.headingBox, button: state.button });
    check(`${width}px 无设备空状态完整可见、按钮不裁切且无横向溢出`, !overflow && state.empty && state.empty.width > 500 && state.empty.height > 200 && state.headingBox?.width > 0 && state.button?.width > 80 && state.button.right <= state.empty.right, widths[widths.length - 1]);
  }
  await page.setViewportSize({ width: 1428, height: 932 });
  await page.waitForTimeout(220);
  await shot("auto-disconnected-light-1428-final");

  await setScenario("none");
  await page.waitForSelector(".v2-auto-hero", { timeout: 4000 });
  const reconnected = await page.evaluate(() => ({ cards: document.querySelectorAll(".v2-runtime-card").length, empty: document.querySelectorAll(".auto-disconnected-empty").length, pill: document.querySelector(".ua-auto-pill")?.textContent?.trim(), master: document.querySelector('[role="switch"][aria-label="自动切换总开关"]')?.getAttribute("aria-checked"), title: document.querySelector(".ua-status-copy h2")?.textContent }));
  check("重新连接后立即恢复原页、三张运行卡和已开启总开关，无需重新设置", reconnected.cards === 3 && reconnected.empty === 0 && reconnected.pill === "已开启" && reconnected.master === "true" && reconnected.title === "自动切换正在守护", reconnected);

  await setScenario("auto-error");
  await page.waitForFunction(() => document.querySelector(".ua-status-copy h2")?.textContent === "切换需要处理", null, { timeout: 4000 });
  const rawError = await mockLive();
  const connectedError = await page.evaluate(() => ({
    heroTitle: document.querySelector(".ua-status-copy h2")?.textContent?.trim(),
    badges: [...document.querySelectorAll(".v2-runtime-badge")].map((item) => item.textContent.trim()),
    heroText: document.querySelector(".v2-auto-status")?.innerText ?? "",
    cardTexts: [...document.querySelectorAll(".v2-runtime-card")].map((item) => item.innerText),
    messageSlots: document.querySelectorAll(".ua-status-message, .v2-runtime-message").length,
    redTones: document.querySelectorAll(".v2-auto-page .tone-red").length,
  }));
  const paragraphs = [...connectedError.heroText.split("\n"), ...connectedError.cardTexts.flatMap((text) => text.split("\n"))];
  check("真实恢复错误场景仍可给出短标题“切换需要处理”，三张设备卡同步简洁状态", rawError.runtime.message.includes("2192 ms 后重试") && connectedError.heroTitle === "切换需要处理" && connectedError.badges.length === 3 && connectedError.badges.every((text) => text === "切换需要处理") && connectedError.redTones >= 4 && paragraphs.includes("切换需要处理"), { raw: rawError.runtime.message, visible: connectedError });
  check("即使设备在线且底层错误持续存在，含名称、原因和毫秒重试的小字也不出现在任何页面段落或提示属性中", connectedError.messageSlots === 0 && !connectedError.heroText.includes("恢复原选择配置失败") && !connectedError.heroText.includes("后重试") && connectedError.cardTexts.every((text) => !text.includes("恢复原选择配置失败") && !text.includes("后重试") && !text.includes("2192 ms")) && await page.locator('[title*="恢复原选择配置失败"], [title*="后重试"]').count() === 0, { hero: connectedError.heroText, cards: connectedError.cardTexts, slots: connectedError.messageSlots });
  await shot("auto-connected-error-concise");

  await setScenario("none");
  await page.waitForFunction(() => document.querySelector(".ua-status-copy h2")?.textContent === "自动切换正在守护", null, { timeout: 4000 });
  check("移除故障后回到正常守护状态，文案与运行卡恢复且没有残留重试句", await page.locator(".v2-runtime-card").count() === 3 && await page.locator(".ua-status-message, .v2-runtime-message").count() === 0 && !(await page.locator(".v2-auto-page").innerText()).includes("后重试"));
} catch (error) {
  await shot("failure").catch(() => {});
  errors.push(String(error?.stack || error));
} finally {
  await page.evaluate(async () => { const { __mockPreview } = await import("/src/lib/mockBridge.ts"); __mockPreview.state.previewScenario = "none"; }).catch(() => {});
}

const passed = checks.filter((item) => item.ok).length;
const report = { base, mockOnly: true, checks, errors, passed, total: checks.length, ok: errors.length === 0 && passed === checks.length };
await writeFile(path.join(output, "report.json"), JSON.stringify(report, null, 2));
console.log(JSON.stringify(report, null, 2));
await browser.close();
if (!report.ok) process.exitCode = 1;
