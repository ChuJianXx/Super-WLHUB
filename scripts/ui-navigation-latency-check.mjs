// Rapid Config → Device → Auto navigation regression. Device is the heaviest
// page (frozen read-only receiver gallery); it must stay mounted off-screen
// instead of being rebuilt in the middle of a new navigation gesture.
// Browser Mock only, fresh Vite server expected on 1421.
import { chromium } from "playwright-core";
import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";

const base = process.env.HUAN_UI_URL || "http://127.0.0.1:1421";
const edge = process.env.HUAN_EDGE || "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const output = path.resolve("screenshots/ui-navigation-latency");
await mkdir(output, { recursive: true });
const browser = await chromium.launch({ executablePath: edge, headless: true, args: ["--disable-gpu", "--no-sandbox"] });
const page = await browser.newPage({ viewport: { width: 1428, height: 932 }, locale: "zh-CN" });
let currentRoute = "initial";
const errors = [];
const checks = [];
page.on("pageerror", (error) => errors.push(error.message));
page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
const check = (name, ok, detail = "") => checks.push({ name, ok: Boolean(ok), detail: String(detail) });
const nav = (name) => page.locator(".main-nav .nav-item").filter({ hasText: new RegExp(`^${name}$`) });
const visible = async (selector) => page.locator(selector).evaluate((element) => {
  const rect = element.getBoundingClientRect();
  return getComputedStyle(element).display !== "none" && rect.width > 0 && rect.height > 0;
});

try {
  await page.goto(base, { waitUntil: "networkidle" });
  await page.waitForSelector(".app-shell", { timeout: 15000 });
  check("仅使用内存 Browser Mock，不访问真实设备", await page.evaluate(() => !window.__TAURI_INTERNALS__));
  await page.waitForFunction(() => Boolean(document.querySelector(".page-device")?.offsetParent));
  await page.evaluate(() => {
    document.querySelector(".page-device").__retainedNode = "original-device-instance";
    window.__navLongTasks = [];
    try {
      new PerformanceObserver((list) => { for (const entry of list.getEntries()) window.__navLongTasks.push({ start: entry.startTime, duration: entry.duration }); }).observe({ entryTypes: ["longtask"] });
    } catch { /* Chromium supports longtask; keep the frame-gap measurement portable. */ }
    window.__navFrames = [];
    let previous = performance.now();
    const frame = (now) => { window.__navFrames.push(now - previous); previous = now; window.__navFrameRequest = requestAnimationFrame(frame); };
    window.__navFrameRequest = requestAnimationFrame(frame);
  });

  const routes = [
    ["配置", "自动切换", ".v2-auto-hero"],
    ["自动切换", "配置", ".page-profiles"],
    ["配置", "活动", ".page-activity"],
    ["活动", "设置", ".page-settings"],
    ["设置", "自动切换", ".v2-auto-hero"],
    ["自动切换", "配置", ".page-profiles"],
    ["配置", "设置", ".page-settings"],
    ["设置", "活动", ".page-activity"],
  ];
  const selectors = { 设备: ".page-device", 配置: ".page-profiles", 自动切换: ".v2-auto-hero", 活动: ".page-activity", 设置: ".page-settings" };
  const cycles = [];
  for (let index = 0; index < 16; index += 1) {
    const [from, destination, destinationSelector] = routes[index % routes.length];
    const cycle = index + 1;
    currentRoute = `#${cycle} ${from} -> device -> ${destination}`;
    const fromSelector = selectors[from];
    if (!(await page.evaluate((selector) => Boolean(document.querySelector(selector)?.offsetParent), fromSelector))) {
      await nav(from).click();
      await page.waitForFunction((selector) => Boolean(document.querySelector(selector)?.offsetParent), fromSelector, { timeout: 2500 });
    }
    await page.waitForTimeout(140);
    const start = Date.now();
    // No wait between gestures: immediately leave the freshly entered Device page.
    await nav("设备").click();
    const deviceClickMs = Date.now() - start;
    await nav(destination).click();
    const autoClickMs = Date.now() - start - deviceClickMs;
    await page.waitForFunction((selector) => Boolean(document.querySelector(selector)?.offsetParent && !document.querySelector(".page-device")?.offsetParent), destinationSelector, { timeout: 2500 });
    const totalMs = Date.now() - start;
    const state = await page.evaluate(({ selector, destination }) => ({
      destination,
      autoVisible: Boolean(document.querySelector(selector)?.offsetParent),
      deviceDisplay: getComputedStyle(document.querySelector(".retained-device-page")).display,
      deviceRetained: document.querySelector(".page-device").__retainedNode === "original-device-instance",
      deviceCount: document.querySelectorAll(".page-device").length,
      activePageCount: [...document.querySelectorAll(".page-device,.v2-auto-page,.page-profiles,.page-activity,.page-settings")].filter((element) => Boolean(element.offsetParent)).length,
    }), { selector: destinationSelector, destination });
    cycles.push({ cycle, from, deviceClickMs, autoClickMs, totalMs, ...state });
    if (!state.autoVisible || !state.deviceRetained) break;
    await page.waitForTimeout(70);
  }
  const worst = Math.max(...cycles.map((item) => item.totalMs));
  const average = Math.round(cycles.reduce((sum, item) => sum + item.totalMs, 0) / cycles.length);
  check("连续16次进入设备页后立刻切往其余四页，全部落在目标页且无导航丢失", cycles.length === 16 && cycles.every((item) => item.autoVisible) && new Set(cycles.map((item) => item.destination)).size === 4, JSON.stringify(cycles.map((item) => ({ cycle: item.cycle, from: item.from, to: item.destination, totalMs: item.totalMs, ok: item.autoVisible }))));
  check("每次切走设备页只是隐藏，未重建 DOM，返回时复用同一设备实例", cycles.every((item) => item.deviceRetained && item.deviceCount === 1 && item.deviceDisplay === "none"), JSON.stringify(cycles.slice(0, 2)));
  check("任一时刻仅目标页可见，隐藏的设备页不参与点击命中或无障碍树", cycles.every((item) => item.activePageCount === 1), JSON.stringify(cycles.slice(0, 2)));
  check("快速导航总耗时稳定，最慢不超过1.2秒，平均不超过600毫秒", worst <= 1200 && average <= 600, JSON.stringify({ average_ms: average, worst_ms: worst, cycles: cycles.map((item) => item.totalMs) }));

  await page.waitForTimeout(250);
  const metrics = await page.evaluate(() => {
    cancelAnimationFrame(window.__navFrameRequest);
    const frames = window.__navFrames.slice();
    return { frames: frames.length, maxFrameGap: Math.max(...frames), over50ms: frames.filter((gap) => gap > 50).length, longTasks: window.__navLongTasks };
  });
  check("导航期间主线程没有超过250毫秒的长任务，帧间隔无超过350毫秒的停顿", metrics.longTasks.every((entry) => entry.duration < 250) && metrics.maxFrameGap < 350, JSON.stringify({ frames: metrics.frames, maxFrameGap: Math.round(metrics.maxFrameGap), over50ms: metrics.over50ms, maxLongTask: Math.round(Math.max(0, ...metrics.longTasks.map((entry) => entry.duration))) }));

  // Returning explicitly must still reveal the retained page and its data.
  await nav("设备").click();
  await page.waitForFunction(() => document.querySelector(".page-device")?.offsetParent !== null, null, { timeout: 1800 });
  const returned = await page.evaluate(() => ({ visible: Boolean(document.querySelector(".page-device")?.offsetParent), retained: document.querySelector(".page-device").__retainedNode === "original-device-instance", title: document.querySelector(".page-device h1")?.textContent ?? document.querySelector(".page-device h2")?.textContent }));
  check("再次进入设备页恢复显示并保留原来的已渲染实例", returned.visible && returned.retained && /我的设备/.test(returned.title), JSON.stringify(returned));
  await page.screenshot({ path: path.join(output, "device-returned.png") });
} catch (error) {
  await page.screenshot({ path: path.join(output, "navigation-failure.png") }).catch(() => {});
  errors.push(String(error?.stack || error));
}

const passed = checks.filter((item) => item.ok).length;
const report = { base, mockOnly: true, currentRoute, checks, errors, passed, total: checks.length, ok: errors.length === 0 && passed === checks.length };
await writeFile(path.join(output, "report.json"), JSON.stringify(report, null, 2));
console.log(JSON.stringify(report, null, 2));
await browser.close();
if (!report.ok) process.exitCode = 1;
