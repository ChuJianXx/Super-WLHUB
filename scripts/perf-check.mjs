import { chromium } from "playwright-core";

const browser = await chromium.launch({ executablePath: "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe", headless: true, args: ["--no-sandbox"] });
const page = await browser.newPage({ viewport: { width: 1600, height: 1000 } });
await page.addInitScript(() => {
  window.__longTasks = [];
  new PerformanceObserver((list) => {
    for (const entry of list.getEntries()) window.__longTasks.push({ start: entry.startTime, duration: entry.duration });
  }).observe({ entryTypes: ["longtask"] });
});
await page.goto("http://127.0.0.1:1420", { waitUntil: "networkidle" });
await page.waitForSelector(".app-header");
const results = [];
for (const [label, selector] of [["配置", ".page-profiles"], ["设备", ".page-device"], ["自动切换", ".v2-auto-page"], ["配置", ".page-profiles"], ["设置", ".page-settings"], ["配置", ".page-profiles"], ["设备", ".page-device"]]) {
  const start = await page.evaluate(() => performance.now());
  await page.locator(".nav-item", { hasText: label }).click();
  await page.waitForSelector(selector);
  const afterSelector = await page.evaluate((t) => new Promise((resolve) => requestAnimationFrame(() => resolve(performance.now() - t))), start);
  const inputMs = await page.evaluate(() => new Promise((resolve) => {
    const start = performance.now();
    requestAnimationFrame(() => resolve(Math.round(performance.now() - start)));
  }));
  results.push({ label, selectorMs: Math.round(afterSelector), inputRoundTripMs: inputMs });
  await page.waitForTimeout(650);
}
const longTasks = await page.evaluate(() => window.__longTasks);
console.log(JSON.stringify({ results, longTasks }, null, 2));
await browser.close();
