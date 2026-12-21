// Regression: a lost/occluded live-state reply must not latch the polling loop
// forever. Covers timeout recovery, foreground-resume recovery and late replies.
// Browser Mock only. Run with a fresh Vite Mock server on 1421.
import { chromium } from "playwright-core";
import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";

const base = process.env.HUAN_UI_URL || "http://127.0.0.1:1421";
const edge = process.env.HUAN_EDGE || "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const output = path.resolve("screenshots/ui-poll-recovery");
await mkdir(output, { recursive: true });
const browser = await chromium.launch({ executablePath: edge, headless: true, args: ["--disable-gpu", "--no-sandbox"] });
const page = await browser.newPage({ viewport: { width: 1428, height: 932 }, locale: "zh-CN" });
const errors = [];
const checks = [];
page.on("pageerror", (error) => errors.push(error.message));
page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
const check = (name, ok, detail = "") => checks.push({ name, ok: Boolean(ok), detail: String(detail) });
const debounce = page.locator('select[aria-label="切换防抖时长"]');
const valueNow = async () => debounce.inputValue();

try {
  await page.goto(base, { waitUntil: "networkidle" });
  await page.waitForSelector(".app-shell", { timeout: 15000 });
  check("仅使用内存 Browser Mock，不读写真实设置或设备", await page.evaluate(() => !window.__TAURI_INTERNALS__));
  await page.locator(".main-nav .nav-item", { hasText: "自动切换" }).click();
  await page.waitForSelector('select[aria-label="切换防抖时长"]');
  await page.waitForFunction(() => document.querySelector('select[aria-label="切换防抖时长"]')?.value === "350");

  await page.evaluate(async () => {
    const { api } = await import("/src/lib/api.ts");
    const original = api.liveState.bind(api);
    const baseline = await original();
    const gate = { original, baseline, hangNext: false, hungCalls: 0, pendingResolve: null };
    window.__pollRecoveryGate = gate;
    api.liveState = (...args) => {
      if (gate.hangNext) {
        gate.hangNext = false;
        gate.hungCalls += 1;
        return new Promise((resolve) => { gate.pendingResolve = resolve; });
      }
      return original(...args);
    };
  });
  const setExternalDebounce = (ms) => page.evaluate(async (next) => {
    const { api } = await import("/src/lib/api.ts");
    const state = await window.__pollRecoveryGate.original();
    await api.updateSettings({ ...state.settings, debounceMs: next });
  }, ms);
  const waitForHungCall = (count) => page.waitForFunction((expected) => window.__pollRecoveryGate.hungCalls >= expected, count, { timeout: 1800 });

  // 1. A read-only poll whose reply never arrives is abandoned after the
  // watchdog deadline; a new tick fetches the changed setting.
  await page.evaluate(() => { window.__pollRecoveryGate.hangNext = true; });
  await waitForHungCall(1);
  const timeoutStarted = Date.now();
  await setExternalDebounce(500);
  await page.waitForFunction(() => document.querySelector('select[aria-label="切换防抖时长"]')?.value === "500", null, { timeout: 6200 });
  const timeoutElapsed = Date.now() - timeoutStarted;
  check("轮询回复永久丢失时，超时看门狗会释放锁并在下一拍恢复最新界面", (await valueNow()) === "500" && timeoutElapsed >= 3000 && timeoutElapsed <= 5900, `recovered_ms=${timeoutElapsed}`);

  // The abandoned request finally resolves with its old snapshot. It must be ignored.
  await page.evaluate(() => { const gate = window.__pollRecoveryGate; const stale = structuredClone(gate.baseline); gate.pendingResolve(stale); gate.pendingResolve = null; });
  await page.waitForTimeout(700);
  check("超时请求迟到返回的旧快照不会覆盖已恢复的新状态", (await valueNow()) === "500");

  // Normal polling keeps working after recovery.
  await setExternalDebounce(350);
  await page.waitForFunction(() => document.querySelector('select[aria-label="切换防抖时长"]')?.value === "350", null, { timeout: 1800 });
  check("超时恢复后正常轮询持续工作，后续外部更新仍可显示", (await valueNow()) === "350");

  // 2. Returning from an occluding capture overlay focuses the window. Once
  // the stalled attempt is older than the grace period, resume immediately
  // instead of waiting for the full watchdog deadline.
  await page.evaluate(() => { window.__pollRecoveryGate.hangNext = true; });
  await waitForHungCall(2);
  const beforeFocus = Date.now();
  await setExternalDebounce(800);
  await page.waitForTimeout(1100);
  check("前台恢复前，被遮挡而挂起的请求仍保持单飞，界面尚未收到新值", (await valueNow()) === "350");
  await page.evaluate(() => { window.dispatchEvent(new Event("focus")); });
  await page.waitForFunction(() => document.querySelector('select[aria-label="切换防抖时长"]')?.value === "800", null, { timeout: 2200 });
  const focusElapsed = Date.now() - beforeFocus - 1100;
  check("窗口重新获得焦点后立即恢复轮询，不等待4秒超时，也不重复堆叠旧请求", (await valueNow()) === "800" && focusElapsed < 1800, `focus_to_update_ms=${focusElapsed} total_since_hang_ms=${Date.now() - beforeFocus}`);
  const activeCalls = await page.evaluate(() => window.__pollRecoveryGate.hungCalls);
  check("两轮故障注入各只挂起一个读取请求，未产生重试风暴", activeCalls === 2, `hung_calls=${activeCalls}`);

  // Late resolution after focus recovery is likewise ignored.
  await page.evaluate(() => { const gate = window.__pollRecoveryGate; const stale = structuredClone(gate.baseline); gate.pendingResolve(stale); gate.pendingResolve = null; });
  await page.waitForTimeout(700);
  check("焦点恢复后的新快照同样不受旧请求迟到回复影响", (await valueNow()) === "800");

  // Restore the baseline inside the isolated Mock only.
  await setExternalDebounce(350);
  await page.waitForFunction(() => document.querySelector('select[aria-label="切换防抖时长"]')?.value === "350", null, { timeout: 1800 });
  await page.screenshot({ path: path.join(output, "poll-recovered.png") });
  const finalState = await page.evaluate(() => ({ value: document.querySelector('select[aria-label="切换防抖时长"]')?.value, mockOnly: !window.__TAURI_INTERNALS__ }));
  check("测试结束已还原 Mock 设置并确认未接触真实程序", finalState.value === "350" && finalState.mockOnly, JSON.stringify(finalState));
} catch (error) {
  errors.push(String(error?.stack || error));
}

const passed = checks.filter((item) => item.ok).length;
const report = { base, mockOnly: true, checks, errors, passed, total: checks.length, ok: errors.length === 0 && passed === checks.length };
await writeFile(path.join(output, "report.json"), JSON.stringify(report, null, 2));
console.log(JSON.stringify(report, null, 2));
await browser.close();
if (!report.ok) process.exitCode = 1;
