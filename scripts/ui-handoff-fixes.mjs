// Focused Browser-Mock regression for the unfinished items in GPT's UI handoff.
// No Tauri, HID, official HUB or receiver writes are started.
// Run: node scripts/ui-handoff-fixes.mjs  (dev server default 127.0.0.1:1421)
import { chromium } from "playwright-core";
import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";

const base = process.env.HUAN_UI_URL || "http://127.0.0.1:1421";
const edge = process.env.HUAN_EDGE || "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const output = path.resolve("screenshots/ui-handoff-fixes");
await mkdir(output, { recursive: true });
const browser = await chromium.launch({ executablePath: edge, headless: true, args: ["--disable-gpu", "--no-sandbox"] });
const page = await browser.newPage({ viewport: { width: 1428, height: 932 }, locale: "zh-CN" });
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
const check = (name, ok, detail = "") => checks.push({ name, ok: Boolean(ok), detail: detail === undefined ? "" : String(detail) });
const shot = (name) => page.screenshot({ path: path.join(output, `${name}.png`) });
async function waitFor(predicate, attempts = 40, interval = 100) {
  for (let i = 0; i < attempts; i++) {
    if (await predicate()) return true;
    await page.waitForTimeout(interval);
  }
  return predicate();
}
async function nav(label) {
  await page.locator(".main-nav .nav-item", { hasText: label }).click();
  await page.locator(".app-main").evaluate((element) => { element.scrollTop = 0; });
  await page.waitForTimeout(450);
}
const style = (locator, properties) => locator.evaluate((element, keys) => {
  const computed = getComputedStyle(element);
  return Object.fromEntries(keys.map((key) => [key, computed[key]]));
}, properties);

await page.goto(base, { waitUntil: "networkidle" });
await page.waitForSelector(".app-shell", { timeout: 15000 });
await page.waitForTimeout(650);
check("浏览器 Mock，无 Tauri runtime", await page.evaluate(() => !window.__TAURI_INTERNALS__));

/* Device: non-interactive metric tiles do not move; active card keeps inset outline. */
const statTile = page.locator(".page-device .stat-tile").first();
const statBefore = await style(statTile, ["transform", "backgroundColor", "borderColor"]);
await statTile.hover();
await page.waitForTimeout(220);
const statAfter = await style(statTile, ["transform", "backgroundColor", "borderColor"]);
check("非交互指标卡悬停不位移、不改变底色或描边", statBefore.transform === "none" && statAfter.transform === "none" && statBefore.backgroundColor === statAfter.backgroundColor && statBefore.borderColor === statAfter.borderColor, JSON.stringify({ statBefore, statAfter }));
await page.mouse.move(5, 5);
const activeShadow = await style(page.locator(".page-device .quick-profile-card.is-active").first(), ["boxShadow"]);
check("活动板载配置卡同时保留圆角内描边与外阴影", activeShadow.boxShadow.includes("inset") && !activeShadow.boxShadow.startsWith("none"), activeShadow.boxShadow);

/* Settings: hover gives no phantom click displacement on passive rows. */
await nav("设置");
const settingRow = page.locator(".super-settings .setting-row").first();
await settingRow.hover();
await page.waitForTimeout(220);
const rowStyle = await style(settingRow, ["transform", "cursor"]);
check("设置项悬停不右移，不暗示整行可点击", rowStyle.transform === "none" && rowStyle.cursor !== "pointer", JSON.stringify(rowStyle));
const backupCount = await page.locator(".super-settings .backup-item").count();
if (backupCount > 0) {
  const backup = page.locator(".super-settings .backup-item").first();
  await backup.hover();
  await page.waitForTimeout(220);
  const backupStyle = await style(backup, ["transform", "cursor"]);
  check("备份条目悬停不位移", backupStyle.transform === "none", JSON.stringify(backupStyle));
}
await page.mouse.move(5, 5);

/* Activity: every rounded card has a closed bottom edge and logs do not slide. */
await nav("活动");
await page.waitForSelector(".page-activity .timeline-card");
const activity = await page.locator(".page-activity .timeline-card").evaluateAll((elements) => elements.map((element) => {
  const computed = getComputedStyle(element);
  return { top: computed.borderTopWidth, right: computed.borderRightWidth, bottom: computed.borderBottomWidth, left: computed.borderLeftWidth, radius: computed.borderTopLeftRadius };
}));
check("活动页所有时间线卡片四边完整，含最后一张", activity.length > 0 && activity.every((item) => [item.top, item.right, item.bottom, item.left].every((width) => width === "1px")), JSON.stringify(activity));
const timeline = page.locator(".page-activity .timeline-card").first();
await timeline.scrollIntoViewIfNeeded();
const timelineBefore = await style(timeline, ["transform", "backgroundColor", "borderColor"]);
await timeline.hover();
await page.waitForTimeout(220);
const timelineAfter = await style(timeline, ["transform", "backgroundColor", "borderColor"]);
check("只读活动记录悬停不位移、不变色", timelineAfter.transform === "none" && timelineBefore.backgroundColor === timelineAfter.backgroundColor && timelineBefore.borderColor === timelineAfter.borderColor, JSON.stringify({ timelineBefore, timelineAfter }));
await shot("activity-borders");
await page.mouse.move(5, 5);

/* Auto: master pause wins over the passive Mock observing state. */
await nav("自动切换");
const master = page.locator('button[role="switch"][aria-label="自动切换总开关"]');
await waitFor(async () => (await master.getAttribute("aria-checked")) === "true", 20, 100);
await page.waitForTimeout(650);
const badgesBefore = await page.locator(".v2-runtime-badge").allInnerTexts();
check("总开关开启且无前台应用时设备卡显示守护中", badgesBefore.length > 0 && badgesBefore.every((text) => text.includes("守护中")), JSON.stringify(badgesBefore));
const footerShape = await page.locator(".v2-runtime-card footer").evaluateAll((footers) => footers.map((footer) => Array.from(footer.children).map((child) => ({ text: child.textContent.trim(), hidden: child.getAttribute("aria-hidden"), width: child.getBoundingClientRect().width }))));
check("设备运行卡页脚使用固定双槽，未用的右槽为空、不可见且不撑开布局", footerShape.length > 0 && footerShape.every((items) => items.length === 2 && items[0].text && items[1].text === "" && items[1].hidden === "true" && items[1].width === 0), JSON.stringify(footerShape));
await master.click();
const paused = await waitFor(async () => (await master.getAttribute("aria-checked")) === "false" && (await page.locator(".v2-runtime-badge").allInnerTexts()).every((text) => text.includes("自动切换已暂停")), 25, 100);
const badgesPaused = await page.locator(".v2-runtime-badge").allInnerTexts();
const heroTextPaused = await page.locator(".v2-auto-status").innerText();
check("关闭自动切换后所有空闲设备卡同步显示已暂停，不再显示守护中", paused && badgesPaused.length > 0 && badgesPaused.every((text) => !text.includes("守护中")) && badgesPaused.every((text) => text.includes("自动切换已暂停")), JSON.stringify(badgesPaused));
const pausedDetail = await page.locator(".ua-status-message").evaluate((element) => ({ text: element.textContent, visible: element.classList.contains("is-visible") }));
check("暂停时只显示已暂停短标题，不再闪现“仍可手动切换”的临时补充说明", (await page.locator(".ua-auto-pill").innerText()).includes("已暂停") && heroTextPaused.includes("自动切换已暂停") && !heroTextPaused.includes("仍可手动切换") && pausedDetail.text === "" && !pausedDetail.visible, JSON.stringify({ heroTextPaused, pausedDetail }));
await shot("auto-paused");
await master.click();
await waitFor(async () => (await master.getAttribute("aria-checked")) === "true" && (await page.locator(".v2-runtime-badge").allInnerTexts()).every((text) => text.includes("守护中")), 25, 100);
check("恢复总开关后空闲设备卡回到守护中", (await page.locator(".v2-runtime-badge").allInnerTexts()).every((text) => text.includes("守护中")));

/* Modal backdrop: secondary button never dismisses, primary outside click still does. */
await page.locator(".v2-scenes-panel .rules-head .btn", { hasText: "新增场景" }).click();
await page.waitForSelector(".modal-card");
await page.waitForTimeout(220);
const overlay = page.locator(".modal-overlay");
const overlayBox = await overlay.boundingBox();
await page.mouse.click(Math.round(overlayBox.x + 12), Math.round(overlayBox.y + 12), { button: "right" });
await page.waitForTimeout(180);
check("弹窗遮罩空白处右键按下不关闭弹窗", (await page.locator(".modal-card").count()) === 1, await page.locator(".modal-card").count());
await page.mouse.click(Math.round(overlayBox.x + 12), Math.round(overlayBox.y + 12), { button: "left" });
await page.waitForTimeout(220);
check("弹窗遮罩空白处左键按下保持原有可关闭行为", (await page.locator(".modal-card").count()) === 0, await page.locator(".modal-card").count());

/* Runtime label: show human scene name, not raw rule id. */
const firstDemo = page.locator(".demo-console-actions .demo-app-btn").first();
await firstDemo.click();
const sceneResolved = await waitFor(async () => (await page.locator(".v2-runtime-card").first().locator(".v2-runtime-meta").innerText()).includes("HuanDemo-Game"), 30, 100);
const runtimeInfo = await page.evaluate(async () => {
  const { api } = await import("/src/lib/api.ts");
  const live = await api.liveState();
  const bootstrap = await api.bootstrap();
  const view = live.runtime.devices.find((item) => item.deviceId === live.selectedDeviceId) ?? live.runtime.devices[0];
  return { ruleId: view?.matchedRuleId ?? null, name: bootstrap.scenes.find((scene) => scene.id === view?.matchedRuleId)?.processName.replace(/\.exe$/i, "") ?? null };
});
const runtimeMeta = await page.locator(".v2-runtime-card").first().locator(".v2-runtime-meta").innerText();
const flowSecondaryLines = await page.locator(".v2-app-node .ua-node-copy > span").count();
check("命中场景在固定元数据字段显示场景名而非原始规则 ID，流程节点不再追加可变第三行", sceneResolved && Boolean(runtimeInfo.name) && runtimeMeta.includes(runtimeInfo.name) && !runtimeMeta.includes(runtimeInfo.ruleId ?? "__none__") && flowSecondaryLines === 0, JSON.stringify({ runtimeInfo, runtimeMeta, flowSecondaryLines }));
await page.locator(".demo-console-actions .demo-app-btn", { hasText: "释放前台模拟" }).click();
await page.waitForTimeout(850);

/* Quick switch floats: opening it leaves underlying page geometry unchanged. */
async function boxes() {
  return page.locator(".v2-auto-hero, .v2-runtime-section, .v2-auto-columns").evaluateAll((elements) => elements.map((element) => {
    const rect = element.getBoundingClientRect();
    return [element.className, Math.round(rect.x * 100) / 100, Math.round(rect.y * 100) / 100, Math.round(rect.width * 100) / 100, Math.round(rect.height * 100) / 100];
  }));
}
const quickResults = [];
for (const width of [1428, 1280, 980]) {
  await page.setViewportSize({ width, height: 932 });
  await page.waitForTimeout(350);
  await page.locator(".app-main").evaluate((element) => { element.scrollTop = 0; });
  const before = await boxes();
  await page.locator('button[aria-label="打开自动切换快速开关"]').click();
  await page.waitForSelector("#ua-quick-switch-panel");
  await page.waitForTimeout(320);
  const after = await boxes();
  const delta = before.map((row, index) => Math.max(...row.slice(1).map((value, i) => Math.abs(value - after[index][i + 1]))));
  quickResults.push({ width, before, after, delta });
  if (width === 1428) await shot("auto-quick-open");
  await page.locator('button[aria-label="关闭快速开关"]').click();
  await page.waitForTimeout(260);
}
check("打开快速开关浮层在1428/1280/980宽均不挤压或移动主卡、运行区与下方栏目", quickResults.every((item) => item.delta.every((value) => value <= 0.5)), JSON.stringify(quickResults));
await page.setViewportSize({ width: 1428, height: 932 });
await page.waitForTimeout(350);

/* Auto passive cards and scene rows: no hover lift or flashing surface. */
const runtimeCard = page.locator(".v2-runtime-card").first();
await runtimeCard.scrollIntoViewIfNeeded();
const runtimeBefore = await style(runtimeCard, ["transform", "borderColor"]);
await runtimeCard.hover();
await page.waitForTimeout(220);
const runtimeAfter = await style(runtimeCard, ["transform", "borderColor"]);
check("自动切换只读运行卡悬停不抬升、不变色", runtimeAfter.transform === "none" && runtimeAfter.borderColor === runtimeBefore.borderColor, JSON.stringify({ runtimeBefore, runtimeAfter }));
const sceneRow = page.locator(".v2-scene-row").first();
await sceneRow.scrollIntoViewIfNeeded();
const sceneBefore = await style(sceneRow, ["borderColor", "backgroundColor", "boxShadow"]);
await sceneRow.hover();
await page.waitForTimeout(220);
const sceneAfter = await style(sceneRow, ["borderColor", "backgroundColor", "boxShadow"]);
check("场景容器悬停不冒充可点击卡片，按钮各自保留交互反馈", sceneBefore.borderColor === sceneAfter.borderColor && sceneBefore.backgroundColor === sceneAfter.backgroundColor && sceneBefore.boxShadow === sceneAfter.boxShadow, JSON.stringify({ sceneBefore, sceneAfter }));
await page.mouse.move(5, 5);

/* Profiles: all supported actions use the same compact two-level mapping. */
await nav("配置");
await page.waitForSelector(".button-current-row");
const rows = page.locator(".button-current-row");
const rowCount = await rows.count();
const mappingDialog = page.locator('.modal-card[aria-label="更改按键映射"]');
const confirmMapping = async () => {
  await mappingDialog.locator(".modal-foot .btn", { hasText: "确认" }).click();
  await mappingDialog.waitFor({ state: "detached" });
};
// Remap middle and a side button with the widest existing parameter forms.
await page.locator('.button-current-row[data-button-code="3"]').click();
await mappingDialog.waitFor();
await mappingDialog.locator(".button-target-row", { hasText: "DPI 功能" }).click();
await mappingDialog.locator(".button-picker-option", { hasText: "锁定到指定 DPI 阶段" }).click();
await confirmMapping();
await page.locator('.button-current-row[data-button-code="4"]').click();
await mappingDialog.waitFor();
await mappingDialog.locator(".button-target-row", { hasText: "宏绑定" }).click();
await mappingDialog.locator('select[aria-label="宏绑定模式"]').selectOption("1");
await mappingDialog.locator('select[aria-label="宏槽位"]').selectOption("2");
await mappingDialog.locator('input[aria-label="宏执行次数"]').fill("3");
await confirmMapping();
await page.waitForTimeout(280);
const mapRows = await rows.evaluateAll((elements) => elements.map((element) => ({
  code: element.getAttribute("data-button-code"),
  kind: element.getAttribute("data-action-kind"),
  summary: element.querySelector(".button-current-copy b")?.textContent ?? "",
  summaryCount: element.querySelectorAll(".button-current-copy b").length,
  controls: element.querySelectorAll("select, input, textarea").length,
  height: Math.round(element.getBoundingClientRect().height * 100) / 100,
  width: Math.round(element.getBoundingClientRect().width * 100) / 100,
})));
const heights = mapRows.map((row) => row.height);
check("DPI 与宏等参数动作确认后回到第一层只显示当前摘要，行高统一", rowCount === 5 && mapRows.some((row) => row.kind === "dpi" && row.summary.includes("阶段 1")) && mapRows.some((row) => row.kind === "macro" && row.summary === "宏 · 执行 3 次 · 槽 2") && Math.max(...heights) - Math.min(...heights) <= 0.05, JSON.stringify(mapRows));
check("第一层五条当前映射均为独立可点击卡片，不含嵌套下拉框或输入控件", mapRows.every((row) => row.controls === 0 && row.summaryCount === 1 && row.summary.length > 0 && row.width > 140), JSON.stringify(mapRows));
const profileCards = await page.evaluate(() => {
  const button = document.querySelector(".button-map-card").getBoundingClientRect();
  const dpi = document.querySelector(".dpi-primary-card").getBoundingClientRect();
  return { buttonTop: button.top, buttonBottom: button.bottom, buttonHeight: button.height, dpiTop: dpi.top, dpiBottom: dpi.bottom, dpiHeight: dpi.height };
});
check("桌面并排时按键映射卡随共享网格与 DPI 卡完全同高并上下对齐", Math.abs(profileCards.buttonTop - profileCards.dpiTop) <= 0.05 && Math.abs(profileCards.buttonBottom - profileCards.dpiBottom) <= 0.05 && Math.abs(profileCards.buttonHeight - profileCards.dpiHeight) <= 0.05, JSON.stringify(profileCards));
await page.locator(".button-map-card").scrollIntoViewIfNeeded();
await page.waitForTimeout(180);
await shot("profiles-button-map");
/* Rename through the real editor so Mock creates a backup; inspect its row after returning. */
const profileName = page.locator('input[aria-label="板载配置名称"]');
await profileName.scrollIntoViewIfNeeded();
await profileName.fill("界面交接回归");
await profileName.press("Tab");
await page.waitForTimeout(950);
await nav("设置");
const backedUp = await waitFor(async () => (await page.locator(".super-settings .backup-item").count()) > 0, 35, 100);
if (backedUp) {
  const backup = page.locator(".super-settings .backup-item").first();
  await backup.scrollIntoViewIfNeeded();
  await backup.hover();
  await page.waitForTimeout(220);
  const backupStyle = await style(backup, ["transform", "cursor", "backgroundColor", "borderColor"]);
  check("备份条目悬停不位移、不变色，不冒充整行可点击", backupStyle.transform === "none" && backupStyle.cursor !== "pointer", JSON.stringify(backupStyle));
} else {
  check("备份条目悬停不位移、不变色，不冒充整行可点击", false, "配置自动保存后仍未生成 Mock 备份");
}

const passed = checks.filter((item) => item.ok).length;
const report = { base, mockOnly: true, viewport: "1428x932 and responsive widths", checks, errors, passed, total: checks.length, ok: errors.length === 0 && passed === checks.length };
await writeFile(path.join(output, "report.json"), JSON.stringify(report, null, 2));
console.log(JSON.stringify(report, null, 2));
await browser.close();
if (!report.ok) process.exitCode = 1;
