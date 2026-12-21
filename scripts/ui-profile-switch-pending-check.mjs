// Browser Mock regression for pending profile switching across page remounts.
// Run: node scripts/ui-profile-switch-pending-check.mjs (Vite Mock on 1421 by default)
import { chromium } from "playwright-core";
import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";

const base = process.env.HUAN_UI_URL || "http://127.0.0.1:1421";
const edge = process.env.HUAN_EDGE || "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const output = path.resolve("screenshots/ui-profile-switch-pending");
await mkdir(output, { recursive: true });
const browser = await chromium.launch({ executablePath: edge, headless: true, args: ["--disable-gpu", "--no-sandbox"] });
const page = await browser.newPage({ viewport: { width: 1428, height: 932 }, locale: "zh-CN" });
const errors = [];
const checks = [];
page.on("pageerror", (error) => errors.push(error.message));
page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
const check = (name, ok, detail = "") => checks.push({ name, ok: Boolean(ok), detail: String(detail) });
const shot = (name) => page.screenshot({ path: path.join(output, `${name}.png`) });
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

try {
  await page.goto(base, { waitUntil: "networkidle" });
  await page.waitForSelector(".app-shell", { timeout: 15000 });
  check("Browser Mock only，不接触真实设备", await page.evaluate(() => !window.__TAURI_INTERNALS__));
  await page.locator(".main-nav .nav-item", { hasText: "配置" }).click();
  await page.waitForSelector(".page-profiles");
  await page.waitForTimeout(650);
  await page.evaluate(async () => {
    const { api } = await import("/src/lib/api.ts");
    const original = api.switchProfile.bind(api);
    window.__switchTrace = { starts: 0, ends: 0 };
    api.switchProfile = async (...args) => {
      window.__switchTrace.starts += 1;
      await new Promise((resolve) => setTimeout(resolve, 1700));
      const result = await original(...args);
      window.__switchTrace.ends += 1;
      return result;
    };
  });

  const tab2 = page.getByRole("tab", { name: /^配置 2 / });
  await tab2.click();
  await page.waitForFunction(() => window.__switchTrace.starts === 1);
  await page.waitForTimeout(120);
  const pending = await page.evaluate(() => ({
    kind: document.querySelector(".page-profiles")?.className,
    status: document.querySelector(".profile-save-status")?.textContent?.trim(),
    pendingChip: document.querySelector(".profile-switching-chip")?.textContent?.trim(),
    selected: document.querySelector('.profile-tab[aria-selected="true"] .profile-tab-top b')?.textContent,
    disabledTabs: [...document.querySelectorAll(".profile-tab")].map((element) => element.disabled),
    rows: document.querySelectorAll(".button-current-row").length,
    inlineControls: document.querySelectorAll(".button-map-card select, .button-map-card input").length,
  }));
  check("切档未完成时立即显示正在切换到配置2，目标档带切换中标记", pending.status?.includes("正在切换到配置 2") && pending.pendingChip === "切换中" && pending.kind.includes("is-switching-profile"), JSON.stringify(pending));
  check("待切档期间保留当前真实使用档与数据，不把配置1误标为已切换", pending.selected?.includes("配置 1") && pending.rows === 5 && pending.inlineControls === 0 && pending.disabledTabs.every(Boolean), JSON.stringify(pending));
  await shot("pending-inside-profiles");

  const leaveStart = Date.now();
  await page.locator(".main-nav .nav-item", { hasText: "设备" }).click();
  await page.waitForSelector(".page-device", { timeout: 1500 });
  const leaveMs = Date.now() - leaveStart;
  check("切档请求仍挂起时可以立即返回设备页", leaveMs < 1000 && (await page.evaluate(() => window.__switchTrace.ends)) === 0, `leaveMs=${leaveMs}`);
  await shot("pending-on-device");

  const reenterStart = Date.now();
  await page.locator(".main-nav .nav-item", { hasText: "配置" }).click();
  await page.waitForSelector(".page-profiles", { timeout: 1500 });
  await page.waitForTimeout(140);
  const reenterMs = Date.now() - reenterStart;
  const remounted = await page.evaluate(() => ({
    status: document.querySelector(".profile-save-status")?.textContent?.trim(),
    pendingChip: document.querySelector(".profile-switching-chip")?.textContent?.trim(),
    selected: document.querySelector('.profile-tab[aria-selected="true"] .profile-tab-top b')?.textContent,
    className: document.querySelector(".page-profiles")?.className,
    blockPointer: getComputedStyle(document.querySelector(".profiles-layout")).pointerEvents,
    starts: window.__switchTrace.starts,
    ends: window.__switchTrace.ends,
    rows: document.querySelectorAll(".button-current-row").length,
  }));
  check("重新进入配置页立即渲染，不等待挂起的切档请求结束", reenterMs < 1000 && remounted.ends === 0 && remounted.rows === 5, `reenterMs=${reenterMs} trace=${JSON.stringify(remounted)}`);
  check("页面重挂载后仍显示目标配置2的切换中状态，不再退回空闲文案", remounted.status?.includes("正在切换到配置 2") && remounted.pendingChip === "切换中" && remounted.className.includes("is-switching-profile"), JSON.stringify(remounted));
  check("待切档期间旧配置只读防误编辑，切档请求没有被重复发送", remounted.selected?.includes("配置 1") && remounted.blockPointer === "none" && remounted.starts === 1 && remounted.ends === 0, JSON.stringify(remounted));
  await shot("pending-reentered-profiles");

  await page.waitForFunction(() => window.__switchTrace.ends === 1, null, { timeout: 5000 });
  await page.waitForFunction(() => document.querySelector('.profile-tab[aria-selected="true"]')?.textContent?.includes("使用中") && !document.querySelector(".page-profiles")?.classList.contains("is-switching-profile"), null, { timeout: 2500 });
  const settled = await page.evaluate(() => ({
    trace: window.__switchTrace,
    selected: document.querySelector('.profile-tab[aria-selected="true"] .profile-tab-top')?.textContent,
    status: document.querySelector(".profile-save-status")?.textContent?.trim(),
    chips: [...document.querySelectorAll(".profile-switching-chip")].length,
    className: document.querySelector(".page-profiles")?.className,
    blockPointer: getComputedStyle(document.querySelector(".profiles-layout")).pointerEvents,
    disabledTabs: [...document.querySelectorAll(".profile-tab")].some((element) => element.disabled),
    rows: document.querySelectorAll(".button-current-row").length,
  }));
  check("延迟响应到达后自动载入配置2并标记使用中，清除切换中状态", settled.trace.starts === 1 && settled.trace.ends === 1 && settled.selected?.includes("使用中") && settled.chips === 0 && !settled.className.includes("is-switching-profile"), JSON.stringify(settled));
  check("切档完成后恢复可编辑且没有重复请求", settled.blockPointer !== "none" && !settled.disabledTabs && settled.rows === 5 && !settled.status?.includes("正在切换到"), JSON.stringify(settled));
  await shot("pending-settled-config2");
} catch (error) {
  errors.push(String(error?.stack || error));
}

const passed = checks.filter((item) => item.ok).length;
const report = { base, mockOnly: true, simulatedSwitchLatencyMs: 1700, checks, errors, passed, total: checks.length, ok: errors.length === 0 && passed === checks.length };
await writeFile(path.join(output, "report.json"), JSON.stringify(report, null, 2));
console.log(JSON.stringify(report, null, 2));
await browser.close();
if (!report.ok) process.exitCode = 1;
