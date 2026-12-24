// Memory-Mock UI regression for the reopened receiver image editor.
// No Tauri/HID calls: verifies wireless-only messaging, staging and apply round trip.
import { chromium } from "playwright-core";
import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";

const base = process.env.HUAN_UI_URL || "http://127.0.0.1:1421";
const edge = process.env.HUAN_EDGE || "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const out = path.resolve("screenshots/ui-receiver-wireless-edit");
await mkdir(out, { recursive: true });
const browser = await chromium.launch({ executablePath: edge, headless: true, args: ["--disable-gpu", "--no-sandbox"] });
const page = await browser.newPage({ viewport: { width: 1792, height: 1050 }, locale: "zh-CN" });
const errors = [], checks = [];
page.on("pageerror", (error) => errors.push(error.message));
page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
const check = (name, ok, detail = "") => checks.push({ name, ok: Boolean(ok), detail: String(detail) });

try {
  await page.goto(base, { waitUntil: "networkidle" });
  await page.waitForSelector(".receiver-user-card", { timeout: 15000 });
  await page.locator(".receiver-user-card").scrollIntoViewIfNeeded();
  await page.locator(".receiver-refresh").click();
  await page.waitForSelector(".receiver-stage-chip", { timeout: 15000 });
  check("仅内存演示模式，未进入 Tauri runtime", await page.evaluate(() => !window.__TAURI_INTERNALS__));
  const card = page.locator(".receiver-user-card");
  const text = await card.innerText();
  check("接收器页直接呈现官方控制，不重复显示无线连接说明小字", !text.includes("仅在无线模式下操作接收器图片") && !text.includes("请断开鼠标数据线") && !text.includes("已冻结") && !text.includes("暂停开发") && !text.includes("前往官方 HUB") && (await page.locator(".receiver-wireless-notice").count()) === 0, text.slice(0, 400));
  check("旧冻结提示与官方 HUB 启动按钮不再渲染", (await page.locator(".receiver-official-notice").count()) === 0 && (await card.getByRole("button", { name: /前往官方 HUB/ }).count()) === 0);
  check("恢复两张当前图片的暂存槽位及可用应用按钮", (await page.locator(".receiver-stage-chip").count()) === 2 && await page.locator(".receiver-apply-btn").isEnabled());
  check("恢复25个官方预设、上传入口与预览动作", (await page.locator(".receiver-preset").count()) === 25 && (await page.locator('input[aria-label="导入自定义主图"]').count()) === 1 && (await page.locator('input[aria-label="导入自定义随机图片"]').count()) === 1 && (await page.locator(".receiver-gallery-tools button").count()) === 2);
  await page.screenshot({ path: path.join(out, "receiver-editor.png"), fullPage: false });
  await page.locator('.receiver-preset[aria-label="预览官方预设 WL24"]').click();
  await page.waitForTimeout(100);
  check("静态官方预设可进入预览并启用设为主图/加入随机图", await card.getByRole("button", { name: "设为主图", exact: true }).isEnabled() && await card.getByRole("button", { name: "加入随机图", exact: true }).isEnabled());
  await card.getByRole("button", { name: "设为主图", exact: true }).click();
  await page.waitForFunction(() => document.querySelector(".receiver-stage-chip.is-main")?.getAttribute("title") === "WL24.png", null, { timeout: 5000 });
  check("设为主图只替换第一个待应用槽，保留第二张随机图", (await page.locator(".receiver-stage-chip").count()) === 2 && (await page.locator(".receiver-stage-chip.is-main").getAttribute("title")) === "WL24.png");
  await page.locator(".receiver-apply-btn").click();
  await page.waitForFunction(() => [...document.querySelectorAll(".toast")].some((node) => node.textContent?.includes("已应用 2 张屏幕图片并逐字节回读一致")), null, { timeout: 8000 });
  check("Mock 应用往返成功并回报两张图片逐字节回读一致", (await page.locator(".toast").allInnerTexts()).some((value) => value.includes("已应用 2 张屏幕图片并逐字节回读一致")), await page.locator(".toast").allInnerTexts());
  await page.waitForTimeout(250);
  check("应用后暂存回到当前图片槽且无用例错误", (await page.locator(".receiver-stage-chip").count()) === 2 && errors.length === 0, errors);
  await page.screenshot({ path: path.join(out, "receiver-applied.png") });
  await page.evaluate(() => { globalThis.__WLHUB_POST_APPLY_READ_FAILURES__ = 1; });
  await page.locator(".receiver-apply-btn").click();
  await page.waitForFunction(() => document.querySelector(".receiver-preview-caption")?.textContent?.includes("已写入 · 预览暂忙"), null, { timeout: 8000 });
  const delayedText = await card.innerText();
  check("写后预览遇一次A3只显示简短暂忙标题且不出现失败标题或重复小字", delayedText.includes("已写入 · 预览暂忙") && delayedText.includes("稍后重试") && !delayedText.includes("当前图片读取失败") && !delayedText.includes("请不要重复应用") && !delayedText.includes("写入与逐字节回读已成功"), delayedText.slice(0, 550));
  check("写后暂忙保留成功回执与重试读取入口", (await page.locator(".toast").allInnerTexts()).some((value) => value.includes("已应用 2 张屏幕图片并逐字节回读一致")) && await page.locator(".receiver-retry").isVisible() && await page.locator(".receiver-retry").isEnabled());
  await page.screenshot({ path: path.join(out, "receiver-post-write-preview-busy-simple.png") });
  await page.locator(".receiver-retry").click();
  await page.waitForFunction(() => document.querySelector(".receiver-preview-caption")?.textContent?.includes("当前图片") && document.querySelectorAll(".receiver-stage-chip").length === 2, null, { timeout: 8000 });
  check("手动重试读取成功后恢复当前图片与暂存槽并清除暂忙标题", !(await card.innerText()).includes("已写入 · 预览暂忙") && (await page.locator(".receiver-stage-chip").count()) === 2 && (await page.locator(".receiver-current-thumb").count()) === 2 && errors.length === 0, errors);
} catch (error) {
  errors.push(String(error?.stack || error));
}
const passed = checks.filter((item) => item.ok).length;
const report = { base, mockOnly: true, checks, errors, passed, total: checks.length, ok: errors.length === 0 && passed === checks.length };
await writeFile(path.join(out, "report.json"), JSON.stringify(report, null, 2));
console.log(JSON.stringify(report, null, 2));
await browser.close();
if (!report.ok) process.exitCode = 1;
