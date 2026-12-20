import { chromium } from "playwright-core";
import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";

// Browser-only visual evidence. This script never starts a Tauri session.
const base = process.env.HUAN_UI_URL || "http://127.0.0.1:1421";
const edge = process.env.HUAN_EDGE || "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const output = path.resolve("screenshots/ui-design-round1");
await mkdir(output, { recursive: true });

const browser = await chromium.launch({ executablePath: edge, headless: true });
const context = await browser.newContext({ viewport: { width: 1792, height: 966 }, locale: "zh-CN" });
const page = await context.newPage();
const errors = [];
const layouts = [];
page.on("pageerror", (error) => errors.push(error.message));
page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
await page.goto(base, { waitUntil: "networkidle" });
await page.waitForSelector(".device-hero");
if (await page.evaluate(() => Boolean(window.__TAURI_INTERNALS__))) throw new Error("Mock browser required");

const pages = [["设备", "device"], ["自动切换", "auto"], ["配置", "profiles"], ["活动", "activity"], ["设置", "settings"]];
async function navigate(label) {
  await page.locator(".main-nav .nav-item", { hasText: label }).click();
  await page.locator(".app-main").evaluate((element) => { element.scrollTop = 0; });
  await page.waitForTimeout(300);
}
async function capture(name) {
  await page.screenshot({ path: path.join(output, `${name}.png`) });
  const dimensions = await page.evaluate(() => {
    const main = document.querySelector(".app-main");
    return { width: innerWidth, documentWidth: document.documentElement.scrollWidth, mainWidth: main.clientWidth, mainScrollWidth: main.scrollWidth };
  });
  layouts.push({ name, ...dimensions, horizontalOverflow: dimensions.documentWidth > dimensions.width || dimensions.mainScrollWidth > dimensions.mainWidth + 1 });
}

for (const [label, name] of pages) { await navigate(label); await capture(`${name}-light`); }
await page.getByRole("button", { name: "切换到深色主题", exact: true }).click();
await page.waitForTimeout(400);
await page.getByRole("button", { name: "关闭提示", exact: true }).click().catch(() => {});
for (const [label, name] of pages) { await navigate(label); await capture(`${name}-dark`); }
for (const width of [1280, 980, 760]) {
  await page.setViewportSize({ width, height: 932 });
  for (const [label, name] of pages) { await navigate(label); await capture(`${name}-dark-${width}`); }
}
const report = { base, mockOnly: true, errors, layouts, passed: errors.length === 0 && layouts.every((item) => !item.horizontalOverflow) };
await writeFile(path.join(output, "visual-report.json"), JSON.stringify(report, null, 2));
console.log(JSON.stringify(report, null, 2));
await browser.close();
if (!report.passed) process.exitCode = 1;
