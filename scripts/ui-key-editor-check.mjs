// Official-HUB-style keyboard binding editor + DPI stage-color inset regression.
// Browser Mock only. Run: node scripts/ui-key-editor-check.mjs (Vite Mock on 1421 by default)
import { chromium } from "playwright-core";
import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";

const base = process.env.HUAN_UI_URL || "http://127.0.0.1:1421";
const edge = process.env.HUAN_EDGE || "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const output = path.resolve("screenshots/ui-key-editor-check");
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
const nav = async (label) => {
  await page.locator(".main-nav .nav-item", { hasText: label }).click();
  await page.locator(".app-main").evaluate((element) => { element.scrollTop = 0; });
  await page.waitForTimeout(450);
};
async function metrics() {
  return page.evaluate(() => {
    const rect = (selector) => {
      const element = document.querySelector(selector);
      if (!element) return null;
      const box = element.getBoundingClientRect();
      return { x: box.x, y: box.y, right: box.right, bottom: box.bottom, width: box.width, height: box.height };
    };
    return {
      width: innerWidth,
      rows: [...document.querySelectorAll(".button-map-row")].map((element) => element.getBoundingClientRect().height),
      button: rect(".button-map-card"),
      dpi: rect(".dpi-primary-card"),
    };
  });
}

await page.goto(base, { waitUntil: "networkidle" });
await page.waitForSelector(".app-shell", { timeout: 15000 });
check("Browser Mock only，无 Tauri runtime", await page.evaluate(() => !window.__TAURI_INTERNALS__));
await nav("配置");
const initial = await metrics();
check("初始鼠标动作的五条映射行等高等卡", initial.rows.length === 5 && Math.max(...initial.rows) - Math.min(...initial.rows) < 0.05 && Math.abs(initial.button.height - initial.dpi.height) < 0.05, JSON.stringify(initial));

const action4 = page.locator('[aria-label="按键 4 功能类型"]');
const row4 = page.locator('.button-map-row[data-button-code="4"]');
await action4.selectOption("keyboard");
await page.waitForSelector('.modal-card[aria-label="键码编辑"]');
await page.waitForTimeout(180);
const modalState = await page.evaluate(() => ({
  title: document.querySelector(".modal-card")?.getAttribute("aria-label"),
  active: document.activeElement?.getAttribute("aria-label"),
  capture: document.querySelector('[aria-label="键码编辑输入"]')?.value,
  modifiers: [...document.querySelectorAll(".key-modifier-option input")].map((input) => ({ label: input.getAttribute("aria-label"), checked: input.checked })),
  key: document.querySelector('[aria-label="按键 4 键盘键码"]')?.value,
  inlineModifiers: document.querySelectorAll(".button-map-card .button-modifiers").length,
}));
check("选择键盘动作立即打开官方风格的键码编辑弹窗并自动聚焦输入", modalState.title === "键码编辑" && modalState.active === "键码编辑输入" && modalState.capture === "A" && modalState.modifiers.length === 4 && modalState.key === "4", JSON.stringify(modalState));
const pending = await metrics();
check("弹窗待确认期间按键行不展开修饰键，行高与双卡高度保持", (await row4.locator(".button-field").count()) === 2 && Math.abs(pending.rows[3] - initial.rows[3]) < 0.05 && Math.abs(pending.button.height - initial.button.height) < 0.05 && Math.abs(pending.button.height - pending.dpi.height) < 0.05, JSON.stringify(pending));

await page.locator(".modal-card .modal-foot .btn", { hasText: "取消" }).click();
await page.waitForTimeout(160);
check("取消键码编辑保留原鼠标动作且不产生键盘组合控件", (await page.locator(".modal-card").count()) === 0 && (await action4.inputValue()) === "mouseButton" && (await page.locator('[aria-label="编辑按键 4 键盘组合"]').count()) === 0);

await action4.selectOption("keyboard");
await page.waitForSelector('.modal-card[aria-label="键码编辑"]');
const capture = page.locator('[aria-label="键码编辑输入"]');
await capture.click();
await page.keyboard.down("Control");
await page.waitForTimeout(60);
check("直接按下修饰键会勾选对应 CTRL 选项", await page.locator('[aria-label="按键 4 修饰键 Ctrl"]').isChecked());
await page.keyboard.press("c");
await page.keyboard.up("Control");
await page.waitForTimeout(120);
check("直接按 Ctrl+C 捕获键码 C 并保留 Ctrl 修饰", await capture.inputValue() === "C" && (await page.locator('[aria-label="按键 4 修饰键 Ctrl"]').isChecked()) && (await page.locator('[aria-label="按键 4 键盘键码"]').inputValue()) === "6", `capture=${await capture.inputValue()} ctrl=${await page.locator('[aria-label="按键 4 修饰键 Ctrl"]').isChecked()} usage=${await page.locator('[aria-label="按键 4 键盘键码"]').inputValue()}`);
await page.locator('[aria-label="按键 4 修饰键 Shift"]').check();
await page.locator('[aria-label="按键 4 修饰键 Shift"]').uncheck();
await shot("key-editor-open");

await page.locator(".modal-card .modal-foot .btn", { hasText: "确认" }).click();
await page.waitForTimeout(220);
const combo = page.locator('[aria-label="编辑按键 4 键盘组合"]');
check("确认后写回键盘动作，行内仅显示紧凑组合摘要", (await page.locator(".modal-card").count()) === 0 && (await action4.inputValue()) === "keyboard" && (await combo.count()) === 1 && (await combo.innerText()).includes("Ctrl + C") && (await row4.locator(".button-field").count()) === 2, await combo.innerText());
const confirmed = await metrics();
check("键盘动作确认后五行仍同高，按键卡与DPI卡仍完全对齐", Math.max(...confirmed.rows) - Math.min(...confirmed.rows) < 0.05 && Math.abs(confirmed.rows[3] - initial.rows[3]) < 0.05 && Math.abs(confirmed.button.height - confirmed.dpi.height) < 0.05, JSON.stringify(confirmed));
await shot("keyboard-confirmed");

await combo.click();
await page.waitForSelector('.modal-card[aria-label="键码编辑"]');
check("再次打开编辑器回填当前 Ctrl+C，不丢失已保存组合", (await page.locator('[aria-label="键码编辑输入"]').inputValue()) === "C" && (await page.locator('[aria-label="按键 4 修饰键 Ctrl"]').isChecked()) && (await page.locator('[aria-label="按键 4 键盘键码"]').inputValue()) === "6");
await page.locator('[aria-label="按键 4 修饰键 Ctrl"]').uncheck();
await page.locator('[aria-label="按键 4 键盘键码"]').selectOption("14");
await page.locator(".modal-card .modal-foot .btn", { hasText: "取消" }).click();
await page.waitForTimeout(160);
check("取消再次编辑不会改动已确认的 Ctrl+C", (await combo.innerText()).includes("Ctrl + C") && (await action4.inputValue()) === "keyboard");

for (const width of [1792, 1428, 1280, 1121, 1120]) {
  await page.setViewportSize({ width, height: 966 });
  await page.waitForTimeout(280);
  const measured = await metrics();
  check(`${width}px 键盘组合场景仍保持全部行等高且双卡等高`, measured.rows.length === 5 && Math.max(...measured.rows) - Math.min(...measured.rows) < 0.05 && Math.abs(measured.button.height - measured.dpi.height) < 0.05, JSON.stringify({ rows: measured.rows, button: measured.button.height, dpi: measured.dpi.height }));
}

await page.setViewportSize({ width: 1428, height: 932 });
await page.waitForTimeout(300);
for (const width of [1792, 1428, 1280, 1121, 1120, 980]) {
  await page.setViewportSize({ width, height: 932 });
  await page.waitForTimeout(260);
  const inset = await page.evaluate(() => {
    const rect = (element) => element.getBoundingClientRect();
    const row = rect(document.querySelector(".dpi-colors-row"));
    const card = rect(document.querySelector(".dpi-primary-card"));
    const colors = [...document.querySelectorAll(".dpi-color-list input[type=color]")].map(rect);
    const first = colors[0];
    const last = colors[colors.length - 1];
    return {
      count: colors.length,
      rowToLast: Math.round((row.right - last.right) * 100) / 100,
      cardToLast: Math.round((card.right - last.right) * 100) / 100,
      firstToRow: Math.round((first.left - row.left) * 100) / 100,
      topGap: Math.round((first.top - row.top) * 100) / 100,
      rowHeight: row.height,
    };
  });
  check(`${width}px 六个阶段色块整体内收，右侧与圆角行/外卡均有呼吸空间`, inset.count === 6 && inset.rowToLast >= 13.5 && inset.cardToLast >= 29 && inset.topGap >= 8, JSON.stringify(inset));
}
await page.locator(".dpi-colors-row").scrollIntoViewIfNeeded();
await page.waitForTimeout(200);
await shot("dpi-colors-inset");

const passed = checks.filter((item) => item.ok).length;
const report = { base, mockOnly: true, checks, errors, passed, total: checks.length, ok: errors.length === 0 && passed === checks.length };
await writeFile(path.join(output, "report.json"), JSON.stringify(report, null, 2));
console.log(JSON.stringify(report, null, 2));
await browser.close();
if (!report.ok) process.exitCode = 1;
