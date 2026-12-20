import { chromium } from "playwright-core";
import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";

const base = process.env.HUAN_UI_URL || "http://127.0.0.1:1421";
const output = path.resolve("screenshots/dpi-enter-fix");
await mkdir(output, { recursive: true });
const browser = await chromium.launch({
  executablePath: process.env.HUAN_EDGE || "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
  headless: true,
});
const page = await browser.newPage({ viewport: { width: 1428, height: 932 }, locale: "zh-CN" });
const errors = [];
const checks = [];
page.on("pageerror", (error) => errors.push(error.message));
page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
function check(name, ok, detail) { checks.push({ name, ok: Boolean(ok), detail }); }
await page.goto(base, { waitUntil: "networkidle" });
await page.evaluate(async () => {
  if (window.__TAURI_INTERNALS__) throw new Error("Browser Mock is required");
  const { api } = await import("/src/lib/api.ts");
  const apply = api.applyProfile;
  window.__dpiTestWrites = [];
  window.__dpiTestWriteTargets = [];
  api.applyProfile = async (profile, deviceId) => {
    window.__dpiTestWrites.push(structuredClone(profile));
    window.__dpiTestWriteTargets.push(deviceId);
    if (window.__dpiTestDelay) await new Promise((resolve) => setTimeout(resolve, window.__dpiTestDelay));
    if (window.__dpiTestFail) throw new Error("DPI test save failure");
    return apply(profile, deviceId);
  };
});
const writes = () => page.evaluate(() => structuredClone(window.__dpiTestWrites));
const current = () => page.evaluate(async () => {
  const { api } = await import("/src/lib/api.ts");
  const state = await api.bootstrap();
  return state.device.profiles.find((profile) => profile.id === state.device.activeProfile);
});
const nav = async (label) => {
  await page.locator(".nav-item", { hasText: label }).click();
  await page.waitForTimeout(350);
};
async function saved(predicate) {
  for (let i = 0; i < 40; i++) {
    if (await predicate(await current())) return true;
    await page.waitForTimeout(80);
  }
  return false;
}
await nav("配置");
const input = page.getByLabel("第 1 阶段 DPI", { exact: true });
const initial = await current();
const initialWrites = (await writes()).length;
await input.fill("");
await page.waitForTimeout(700);
check("Empty input remains empty without a write", await input.inputValue() === "" && (await writes()).length === initialWrites);
for (const text of ["1", "11", "110", "1100"]) {
  await input.fill(text);
  await page.waitForTimeout(700);
  check(`Typing ${text} stays local across autosave and polling intervals`, await input.inputValue() === text && (await current()).dpiStages[0].x === initial.dpiStages[0].x && (await writes()).length === initialWrites);
}
await page.screenshot({ path: path.join(output, "1100-before-enter.png") });
await input.press("Enter");
check("Enter commits 1100 and updates both axes when XY is linked", await saved((profile) => profile.dpiStages[0].x === 1100 && profile.dpiStages[0].y === 1100));
check("Only one profile application for the completed value", (await writes()).length === initialWrites + 1);
await input.press("Enter");
await page.waitForTimeout(300);
check("Enter on unchanged value does not write again", (await writes()).length === initialWrites + 1);

for (const text of ["", "0", "-50", "1100.5", "30050"]) {
  const before = (await writes()).length;
  await input.fill(text);
  await input.press("Enter");
  await page.waitForTimeout(350);
  check(`Invalid value ${JSON.stringify(text)} is rejected without rounding or a write`, await input.getAttribute("aria-invalid") === "true" && await input.inputValue() === text && (await current()).dpiStages[0].x === 1100 && (await writes()).length === before);
}
for (const [text, expected] of [["1", 50], ["49", 50], ["51", 50], ["1125", 1150], ["1101", 1100]]) {
  const before = (await writes()).length;
  await input.fill(text);
  await page.waitForTimeout(600);
  check(`Typing ${text} is not normalized or saved until submission`, await input.inputValue() === text && (await writes()).length === before);
  await input.press("Enter");
  check(`Submitting ${text} uses the supported ${expected} DPI step`, await saved((profile) => profile.dpiStages[0].x === expected) && await input.inputValue() === String(expected));
}
await input.fill("1150");
await input.press("Enter");
check("A valid correction commits after an invalid value", await saved((profile) => profile.dpiStages[0].x === 1150));

let before = (await writes()).length;
await input.fill("1");
await input.press("Escape");
await page.waitForTimeout(400);
check("Escape restores the last committed value without a write", await input.inputValue() === "1150" && (await writes()).length === before);
await input.fill("2250");
await page.getByRole("heading", { name: "DPI 与回报率", exact: true }).click();
check("Blur submits the completed input once", await saved((profile) => profile.dpiStages[0].x === 2250) && (await writes()).length === before + 1);

await input.fill("1");
await page.getByRole("radio", { name: "8K Hz", exact: true }).click();
check("Blur to another setting submits the final DPI before auto-save", await saved((profile) => profile.pollingRate === 8000 && profile.dpiStages[0].x === 50));
before = (await writes()).length;
await input.fill("2350");
await nav("设备");
await nav("配置");
check("Navigation submits the completed DPI on blur", await input.inputValue() === "2350" && (await current()).dpiStages[0].x === 2350 && (await writes()).length === before + 1);
await input.fill("2450");
await page.getByRole("tab", { name: /^配置 2 / }).click();
await page.waitForTimeout(450);
const switchedProfile = await current();
const switchedWrites = await writes();
const switchedTargets = await page.evaluate(() => structuredClone(window.__dpiTestWriteTargets));
check("Profile switch submits to the previous profile before switching", switchedProfile?.id === 2 && switchedWrites.at(-1)?.id === 1 && switchedWrites.at(-1)?.dpiStages[0].x === 2450, JSON.stringify({ current: switchedProfile?.id, lastWrite: switchedWrites.at(-1)?.id, lastX: switchedWrites.at(-1)?.dpiStages[0].x, writes: switchedWrites.length, targets: switchedTargets }));
if (!checks.at(-1).ok) console.error("PROFILE_SWITCH_DIAGNOSTIC", JSON.stringify({ detail: checks.at(-1).detail, toasts: await page.locator(".toast").allInnerTexts(), saveStatus: await page.locator(".profile-save-status").innerText().catch(() => "") }));
await page.getByRole("tab", { name: /^配置 1 / }).click();
await page.waitForTimeout(450);
check("Returning to a profile keeps its blur-committed DPI", await input.inputValue() === "2450");

await page.getByRole("switch", { name: "独立 XY 轴灵敏度", exact: true }).click();
await saved((profile) => profile.independentXy);
const yInput = page.getByLabel("第 1 阶段 Y 轴 DPI", { exact: true });
before = (await writes()).length;
await yInput.fill("1");
await page.waitForTimeout(700);
check("Independent Y input is also local until Enter", (await current()).dpiStages[0].y === 2450 && await yInput.inputValue() === "1" && (await writes()).length === before);
await yInput.fill("1250");
await yInput.press("Enter");
check("Enter commits only the selected Y axis", await saved((profile) => profile.dpiStages[0].y === 1250 && profile.dpiStages[0].x === 2450));
await input.fill("1300");
await input.press("Enter");
check("Enter commits only the selected X axis", await saved((profile) => profile.dpiStages[0].x === 1300 && profile.dpiStages[0].y === 1250));
for (let stage = 3; stage <= 6; stage++) {
  await page.getByRole("button", { name: "启用下一阶段", exact: true }).click();
  await saved((profile) => profile.dpiStageCount === stage);
}
for (const [axis, label, value] of [["x", "第 6 阶段 DPI", "30000"], ["y", "第 6 阶段 Y 轴 DPI", "50"]]) {
  const sixth = page.getByLabel(label, { exact: true });
  before = (await writes()).length;
  await sixth.fill(value);
  await page.waitForTimeout(600);
  check(`Sixth-stage ${axis.toUpperCase()} does not auto-save while typing`, (await writes()).length === before);
  await sixth.press("Enter");
  check(`Sixth-stage ${axis.toUpperCase()} accepts the ${value} boundary on Enter`, await saved((profile) => profile.dpiStages[5][axis] === Number(value)));
}
await page.getByRole("switch", { name: "独立 XY 轴灵敏度", exact: true }).click();
check("Turning XY off keeps the confirmed X value on both axes", await saved((profile) => !profile.independentXy && profile.dpiStages[0].x === 1300 && profile.dpiStages[0].y === 1300));
await page.evaluate(() => { window.__dpiTestDelay = 400; });
await input.fill("1350");
await input.press("Enter");
await page.waitForTimeout(100);
await input.fill("1");
await page.waitForTimeout(700);
check("Delayed readback does not overwrite newer typing", await input.inputValue() === "1" && (await current()).dpiStages[0].x === 1350);
await input.press("Escape");
await input.fill("1400");
await page.locator(".device-switch-pill", { hasText: "影 YING" }).click();
await page.waitForTimeout(80);
check("Device switching waits for a blur-triggered delayed save", (await page.locator(".device-switch-pill.is-active").innerText()).includes("幻 HUAN 8K"));
await page.waitForTimeout(800);
check("Device selection completes after the pending save", (await page.locator(".device-switch-pill.is-active").innerText()).includes("影 YING"));
await page.locator(".device-switch-pill", { hasText: "幻 HUAN 8K" }).click();
await page.waitForTimeout(450);
check("Blur-triggered save stays on the original device", await input.inputValue() === "1400" && (await current()).dpiStages[0].x === 1400);
await page.evaluate(() => { window.__dpiTestFail = true; });
await input.fill("1450");
await page.locator(".device-switch-pill", { hasText: "影 YING" }).click();
await page.waitForTimeout(800);
check("A failed save prevents switching devices", (await page.locator(".device-switch-pill.is-active").innerText()).includes("幻 HUAN 8K") && (await current()).dpiStages[0].x === 1400);
await page.evaluate(() => { window.__dpiTestFail = false; window.__dpiTestDelay = 0; });
const dpiRetry = page.getByRole("button", { name: "重试保存", exact: true });
if (await dpiRetry.count() > 0) {
  await dpiRetry.click();
} else {
  console.error("DPI_RETRY_DIAGNOSTIC", JSON.stringify({ failed: checks.filter((item) => !item.ok), toasts: await page.locator(".toast").allInnerTexts(), saveStatus: await page.locator(".profile-save-status").innerText().catch(() => ""), writes: (await writes()).length }));
}
check("Failed DPI save can be retried", await saved((profile) => profile.dpiStages[0].x === 1450));
check("Every applied payload uses valid DPI values", (await writes()).every((profile) => profile.dpiStages.every((stage) => [stage.x, stage.y].every((value) => Number.isInteger(value) && value >= 50 && value <= 30000 && value % 50 === 0))));
await page.screenshot({ path: path.join(output, "confirmed-inputs.png") });
const report = { base, mockOnly: true, checks, errors, passed: errors.length === 0 && checks.every((item) => item.ok) };
await writeFile(path.join(output, "report.json"), JSON.stringify(report, null, 2));
console.log(JSON.stringify(report, null, 2));
await browser.close();
if (!report.passed) process.exitCode = 1;
