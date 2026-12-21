import { chromium } from "playwright-core";
import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";

const base = process.env.HUAN_UI_URL || "http://127.0.0.1:1421";
const output = path.resolve("screenshots/ui-design-round2");
await mkdir(output, { recursive: true });
const browser = await chromium.launch({
  executablePath: process.env.HUAN_EDGE || "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
  headless: true,
});
const page = await browser.newPage({ viewport: { width: 1792, height: 966 }, locale: "zh-CN" });
const errors = [];
const checks = [];
page.on("pageerror", (error) => errors.push(error.message));
page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
const check = (name, ok, detail) => checks.push({ name, ok: Boolean(ok), detail });
const shot = (name) => page.screenshot({ path: path.join(output, `${name}.png`) });
const nav = async (name) => {
  await page.locator(".nav-item", { hasText: name }).click();
  await page.locator(".app-main").evaluate((element) => { element.scrollTop = 0; });
  await page.waitForTimeout(300);
};
await page.goto(base, { waitUntil: "networkidle" });
check("Browser Mock only", await page.evaluate(() => !window.__TAURI_INTERNALS__));
await nav("配置");
check("Debounce setting has an icon", await page.locator(".sensor-grid .range-field.has-icon .field-icon svg").count() === 1);
const upButton = page.getByRole("button", { name: "添加滚轮上滚", exact: true });
const downButton = page.getByRole("button", { name: "添加滚轮下滚", exact: true });
check("Scroll-up button has upward wheel icon", await upButton.locator("svg.scroll-wheel-up").count() === 1);
check("Scroll-down button has downward wheel icon", await downButton.locator("svg.scroll-wheel-down").count() === 1);
await upButton.click();
await downButton.click();
check("Scroll-up event uses matching icon", await page.locator(".macro-step-icon.scrollUp .scroll-wheel-up").count() === 1);
check("Scroll-down event uses matching icon", await page.locator(".macro-step-icon.scrollDown .scroll-wheel-down").count() === 1);
await page.locator(".macro-editor-card").scrollIntoViewIfNeeded();
await shot("wheel-icons-light");
await page.locator(".sensor-card").scrollIntoViewIfNeeded();
await shot("debounce-light");

for (const theme of ["light", "dark"]) {
  if (theme === "dark") {
    await page.getByRole("button", { name: "切换到深色主题", exact: true }).click();
    await page.getByRole("button", { name: "关闭提示", exact: true }).click().catch(() => {});
  }
  for (const width of [2180, 1792, 1428, 1280, 1120, 980, 760]) {
    await page.setViewportSize({ width, height: 966 });
    await page.waitForTimeout(150);
    await nav("配置");
    const layout = await page.evaluate(() => {
      const box = (selector) => document.querySelector(selector).getBoundingClientRect();
      const dpi = box(".dpi-primary-card");
      const mapping = box(".button-map-card");
      const footer = box(".dpi-footer");
      const polling = box(".polling-row");
      const main = document.querySelector(".app-main");
      const mappingCards = [...document.querySelectorAll(".button-current-row")].map((element) => ({
        height: element.getBoundingClientRect().height,
        width: element.getBoundingClientRect().width,
        editableControls: element.querySelectorAll("select, input, textarea").length,
      }));
      return {
        width: innerWidth,
        dpiHeight: Math.round(dpi.height), mappingHeight: Math.round(mapping.height),
        pollingGap: Math.round(polling.y - footer.bottom),
        consistentOrder: mapping.x < dpi.x || mapping.bottom <= dpi.y,
        alignedWhenSideBySide: Math.abs(mapping.y - dpi.y) > 5 || Math.abs(mapping.height - dpi.height) <= 0.05,
        compactMappingCards: mappingCards.length === 5 && mappingCards.every((item) => item.editableControls === 0 && item.width > 120 && Math.abs(item.height - 68) < 0.05),
        overflow: document.documentElement.scrollWidth > innerWidth || main.scrollWidth > main.clientWidth + 1,
      };
    });
    check(`${theme} ${width} compact profile layout`, !layout.overflow && layout.consistentOrder && layout.alignedWhenSideBySide && layout.compactMappingCards && layout.pollingGap <= 20, layout);
    await shot(`profiles-${theme}-${width}`);
    await page.getByRole("switch", { name: "独立 XY 轴灵敏度", exact: true }).click();
    await page.waitForTimeout(250);
    const xyOverflow = await page.locator(".dpi-primary-card").evaluate((element) => element.scrollWidth > element.clientWidth + 1);
    check(`${theme} ${width} XY controls fit`, !xyOverflow);
    const xyTextFits = await page.locator('.dpi-input.has-axis input').evaluateAll((inputs) => {
      const canvas = document.createElement("canvas");
      const context = canvas.getContext("2d");
      return inputs.every((input) => {
        const style = getComputedStyle(input);
        context.font = `${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
        const available = input.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
        return available >= context.measureText("30000").width;
      });
    });
    check(`${theme} ${width} full five-digit XY values remain readable`, xyTextFits);
    await shot(`profiles-xy-${theme}-${width}`);
    await page.getByRole("switch", { name: "独立 XY 轴灵敏度", exact: true }).click();
    await page.waitForTimeout(250);
    await nav("自动切换");
    const autoLayout = await page.evaluate(() => {
      const main = document.querySelector(".app-main");
      return {
        overflow: main.scrollWidth > main.clientWidth + 1,
        idleMessages: [...document.querySelectorAll(".v2-runtime-message.is-visible")].filter((element) => element.textContent.trim()).length,
        heroDetails: [...document.querySelectorAll(".ua-status-message.is-visible")].filter((element) => element.textContent.trim()).length,
      };
    });
    check(`${theme} ${width} concise auto layout`, !autoLayout.overflow && autoLayout.idleMessages === 0 && autoLayout.heroDetails === 0, autoLayout);
    await shot(`auto-${theme}-${width}`);
  }
}

await page.setViewportSize({ width: 1428, height: 932 });
await page.getByRole("button", { name: "HuanDemo-Work", exact: true }).click();
const candidateSeen = await page.waitForFunction(() => document.querySelector(".ua-status-copy h2")?.textContent === "准备切换配置", null, { timeout: 1500 }).then(() => true).catch(() => false);
const candidateVisibleDetails = await page.locator(".ua-status-message.is-visible, .v2-runtime-message.is-visible").count();
check("Candidate switch keeps concise status feedback without long transient prose", candidateSeen && candidateVisibleDetails === 0, { candidateSeen, candidateVisibleDetails });
await page.waitForTimeout(900);
check("Active auto-switch keeps target and last action", (await page.locator(".v2-runtime-card").first().innerText()).includes("板载 2") && (await page.locator(".v2-runtime-card").first().innerText()).includes("自动"));
await shot("auto-switched-dark");
const report = { base, checks, errors, passed: errors.length === 0 && checks.every((item) => item.ok) };
await writeFile(path.join(output, "report.json"), JSON.stringify(report, null, 2));
console.log(JSON.stringify(report, null, 2));
await browser.close();
if (!report.passed) process.exitCode = 1;
