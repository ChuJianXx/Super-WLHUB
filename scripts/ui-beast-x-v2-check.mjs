// Opt-in memory-Mock regression for the compact Beast X V2 extension card.
// No Tauri/HID calls and no V2 hardware claim: validates rendering and Mock round-trip only.
import { chromium } from "playwright-core";
import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";

const base = process.env.HUAN_UI_URL || "http://127.0.0.1:1421";
const edge = process.env.HUAN_EDGE || "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const out = path.resolve("screenshots/ui-beast-x-v2");
await mkdir(out, { recursive: true });
const browser = await chromium.launch({ executablePath: edge, headless: true, args: ["--disable-gpu", "--no-sandbox"] });
const page = await browser.newPage({ viewport: { width: 1792, height: 1050 }, locale: "zh-CN" });
const errors = [], checks = [];
page.on("pageerror", (error) => errors.push(error.message));
page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
const check = (name, ok, detail = "") => checks.push({ name, ok: Boolean(ok), detail: String(detail) });
const nav = async (label) => { await page.locator(".main-nav .nav-item", { hasText: label }).click(); await page.waitForTimeout(350); };
const v2Pill = page.locator(".device-switch-pill", { hasText: "BEAST X V2" });

try {
  await page.addInitScript(() => { globalThis.__WLHUB_V2_DEMO__ = true; });
  await page.goto(base, { waitUntil: "networkidle" });
  await page.waitForSelector(".app-shell", { timeout: 12000 });
  check("仅内存Mock注入第四台V2演示设备，不进入Tauri", await page.evaluate(() => !window.__TAURI_INTERNALS__ && window.__WLHUB_V2_DEMO__ === true));
  check("原有三台设备外增加V2，默认选择仍为HUAN", (await page.locator(".device-switch-pill").count()) === 4 && (await page.locator(".device-switch-pill.is-active").innerText()).includes("幻 HUAN"));
  await v2Pill.click();
  await page.waitForFunction(() => document.querySelector(".device-switch-pill.is-active")?.textContent?.includes("BEAST X V2"), null, { timeout: 6000 });
  await nav("配置");
  const card = page.locator(".v2-settings-card");
  await card.waitFor({ timeout: 8000 });
  const initial = (await card.innerText()).replace(/\s+/g, " ").trim();
  check("仅V2显示一张紧凑专属卡，无重复说明小字", (await card.count()) === 1 && initial.includes("BEAST X V2 专属") && initial.length < 170 && !/公开|协议|注意|备份|请勿|说明/.test(initial), initial);
  check("初始读取精确模式、BHop开启与动态DPI点数正确呈现", await card.getByRole("radio", { name: "精准" }).getAttribute("aria-checked") === "true" && await card.getByRole("switch", { name: "启用 BHop 滚轮滤波" }).getAttribute("aria-checked") === "true" && initial.includes("3 个速度点") && await card.getByRole("switch", { name: "启用动态 DPI" }).getAttribute("aria-checked") === "true");
  await card.scrollIntoViewIfNeeded();
  await page.screenshot({ path: path.join(out, "v2-settings.png") });
  await card.getByRole("button", { name: /编辑曲线/ }).click();
  const dialog = page.getByRole("dialog", { name: "动态 DPI 曲线" });
  await dialog.waitFor({ timeout: 5000 });
  check("曲线弹窗读取三个速度点与两位小数倍率", await dialog.getByLabel("第 1 点速度").inputValue() === "0" && await dialog.getByLabel("第 2 点速度").inputValue() === "20" && await dialog.getByLabel("第 3 点倍率").inputValue() === "4.80");
  await page.waitForTimeout(300);
  await page.screenshot({ path: path.join(out, "v2-curve-dialog.png") });
  await dialog.getByLabel("第 3 点速度").fill("251");
  await dialog.getByRole("button", { name: "应用曲线" }).click();
  check("曲线越界输入在弹窗内阻止应用", (await dialog.getByRole("alert").innerText()).includes("速度须为 0–250") && await dialog.isVisible());
  await dialog.getByLabel("第 3 点速度").fill("250");
  await dialog.getByLabel("第 3 点倍率").fill("8.00");
  await dialog.getByRole("button", { name: "添加速度点" }).click();
  check("曲线可添加至第四点，删除按钮可用", (await dialog.locator(".v2-curve-row").count()) === 4 && await dialog.getByLabel("第 4 点速度").inputValue() === "0");
  await dialog.getByRole("button", { name: "删除第 4 点" }).click();
  await dialog.getByRole("button", { name: "应用曲线" }).click();
  await dialog.waitFor({ state: "hidden", timeout: 5000 });
  await page.waitForTimeout(350);
  check("曲线修改提交到配置并走自动保存", (await card.innerText()).includes("3 个速度点") && (await page.locator(".profile-save-status-label").innerText()).includes("已自动保存"));
  await card.getByRole("radio", { name: "标准" }).click();
  await card.getByRole("switch", { name: "启用 BHop 滚轮滤波" }).click();
  await card.getByRole("switch", { name: "启用动态 DPI" }).click();
  await page.waitForFunction(() => document.querySelector(".profile-save-status-label")?.textContent?.includes("已自动保存"), null, { timeout: 8000 });
  check("标准模式与两个开关变更走Mock自动保存并回读", await card.getByRole("radio", { name: "标准" }).getAttribute("aria-checked") === "true" && await card.getByRole("switch", { name: "启用 BHop 滚轮滤波" }).getAttribute("aria-checked") === "false" && await card.getByRole("switch", { name: "启用动态 DPI" }).getAttribute("aria-checked") === "false" && !(await card.innerText()).includes("滤波窗口"));
  await page.waitForTimeout(300);
  await page.screenshot({ path: path.join(out, "v2-settings-edited.png") });
  await nav("设备");
  await page.locator(".device-switch-pill", { hasText: "幻 HUAN" }).click();
  await nav("配置");
  await page.waitForTimeout(250);
  check("切回HUAN不显示V2专属卡", (await page.locator(".v2-settings-card").count()) === 0);
  await nav("设备");
  await v2Pill.click();
  await nav("配置");
  await card.waitFor({ timeout: 6000 });
  check("重新选择V2后扩展修改仍保留，Mock往返不丢字段", await card.getByRole("radio", { name: "标准" }).getAttribute("aria-checked") === "true" && await card.getByRole("switch", { name: "启用 BHop 滚轮滤波" }).getAttribute("aria-checked") === "false" && await card.getByRole("switch", { name: "启用动态 DPI" }).getAttribute("aria-checked") === "false" && errors.length === 0, errors);
  await card.getByRole("button", { name: /编辑曲线/ }).click();
  await dialog.waitFor({ timeout: 5000 });
  check("重新进入曲线弹窗仍为修改后的250速度与8.00倍率", await dialog.getByLabel("第 3 点速度").inputValue() === "250" && await dialog.getByLabel("第 3 点倍率").inputValue() === "8.00" && (await dialog.locator(".v2-curve-row").count()) === 3);
  await dialog.getByRole("button", { name: "取消" }).click();
} catch (error) {
  errors.push(String(error?.stack || error));
}
const passed = checks.filter((item) => item.ok).length;
const report = { base, mockOnly: true, checks, errors, passed, total: checks.length, ok: errors.length === 0 && passed === checks.length };
await writeFile(path.join(out, "report.json"), JSON.stringify(report, null, 2));
await browser.close();
if (!report.ok) { console.error(JSON.stringify(report, null, 2)); process.exit(1); }
console.log(`V2 Mock UI: ${passed}/${checks.length} passed`);
