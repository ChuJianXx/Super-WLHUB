// Selected Motion Sync icon (concept 05 "Sync Orbit") in the real ToggleTile layout.
// Browser Mock only. Run: node scripts/ui-motion-sync-icon-check.mjs (Vite Mock on 1421)
import { chromium } from "playwright-core";
import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";

const base = process.env.HUAN_UI_URL || "http://127.0.0.1:1421";
const edge = process.env.HUAN_EDGE || "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const output = path.resolve("screenshots/ui-motion-sync-icon");
await mkdir(output, { recursive: true });
const browser = await chromium.launch({ executablePath: edge, headless: true, args: ["--disable-gpu", "--no-sandbox"] });
const page = await browser.newPage({ viewport: { width: 1428, height: 932 }, locale: "zh-CN" });
const errors = [];
const checks = [];
page.on("pageerror", (error) => errors.push(error.message));
page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
const check = (name, ok, detail = "") => checks.push({ name, ok: Boolean(ok), detail: String(detail) });
const shot = (name) => page.screenshot({ path: path.join(output, `${name}.png`) });
const motionTile = page.locator(".toggle-tile").filter({ has: page.locator(".toggle-tile-title span", { hasText: /^移动同步$/ }) });
const rippleTile = page.locator(".toggle-tile").filter({ has: page.locator(".toggle-tile-title span", { hasText: /^波纹控制$/ }) });
const motionIcon = motionTile.locator('[data-motion-sync-icon="sync-orbit"]');
const expectedPaths = [
  "M4.2 9.3C5.3 5.9 8.3 3.8 12 3.8C15.7 3.8 18.9 5.9 20.1 9.2",
  "M16.9 9.3H20.3V5.9",
  "M19.8 14.7C18.7 18.1 15.7 20.2 12 20.2C8.3 20.2 5.1 18.1 3.9 14.8",
  "M7.1 14.7H3.7V18.1",
  "M12 8.1V15.9",
];
async function inspectIcons() {
  return page.evaluate(() => {
    const tile = (label) => [...document.querySelectorAll(".toggle-tile")].find((item) => item.querySelector(".toggle-tile-title span")?.textContent === label);
    const describe = (label) => {
      const item = tile(label);
      const icon = item?.querySelector(".toggle-tile-title svg");
      if (!icon) return null;
      const box = icon.getBoundingClientRect();
      const style = getComputedStyle(icon);
      return {
        label,
        tag: icon.tagName,
        className: icon.getAttribute("class"),
        motionKind: icon.getAttribute("data-motion-sync-icon"),
        paths: [...icon.querySelectorAll("path")].map((element) => element.getAttribute("d")),
        circles: icon.querySelectorAll("circle").length,
        width: box.width,
        height: box.height,
        top: box.top,
        right: box.right,
        color: style.color,
        opacity: style.opacity,
        strokeLinecap: style.strokeLinecap,
        strokeLinejoin: style.strokeLinejoin,
        checked: item.querySelector('[role="switch"]')?.getAttribute("aria-checked"),
      };
    };
    return { motion: describe("移动同步"), ripple: describe("波纹控制") };
  });
}

try {
  await page.goto(base, { waitUntil: "networkidle" });
  await page.waitForSelector(".app-shell", { timeout: 15000 });
  check("仅 Browser Mock，无真实设备通信", await page.evaluate(() => !window.__TAURI_INTERNALS__));
  await page.locator(".main-nav .nav-item", { hasText: "配置" }).click();
  await page.waitForSelector(".toggle-grid");
  await page.locator(".toggle-grid").scrollIntoViewIfNeeded();
  await page.waitForTimeout(450);
  const light = await inspectIcons();
  check("移动同步使用独立的 Sync Orbit SVG，不再渲染 Waves", Boolean(light.motion) && light.motion.tag === "svg" && light.motion.motionKind === "sync-orbit" && !String(light.motion.className).includes("waves"), JSON.stringify({ motion: light.motion?.className, kind: light.motion?.motionKind }));
  check("移动同步图形为选定的双轨道、回向箭头、中心脉冲线与实心节点", JSON.stringify(light.motion?.paths) === JSON.stringify(expectedPaths) && light.motion?.circles === 1, JSON.stringify(light.motion));
  check("波纹控制保留原 Lucide Waves，不被新图标替换", light.ripple?.className?.includes("lucide-waves") && light.ripple?.paths.length === 3 && light.ripple?.motionKind === null, JSON.stringify(light.ripple));
  check("两者均为15×15且使用相同主题色、透明度和圆端点风格", light.motion?.width === 15 && light.motion?.height === 15 && light.ripple?.width === 15 && light.ripple?.height === 15 && light.motion?.color === light.ripple?.color && light.motion?.opacity === light.ripple?.opacity && light.motion?.strokeLinecap === "round" && light.motion?.strokeLinejoin === "round", JSON.stringify({ motion: light.motion, ripple: light.ripple }));
  check("同步轨道使用封闭的纵向/环状轮廓，与三道横向波纹明显区分", light.motion?.paths.length === 5 && light.motion?.circles === 1 && light.ripple?.paths.length === 3 && light.ripple?.circles === 0);
  await shot("motion-sync-light");

  const before = light.motion?.checked;
  await motionTile.locator('[role="switch"]').click();
  await page.waitForTimeout(260);
  const flipped = await inspectIcons();
  check("移动同步开关从开/关切换后仍保留 Sync Orbit 图标", before !== flipped.motion?.checked && (await motionIcon.count()) === 1, `before=${before} after=${flipped.motion?.checked}`);
  await motionTile.locator('[role="switch"]').click();
  await page.waitForTimeout(420);
  const restored = await inspectIcons();
  check("还原开关状态后图标与主题色不变", restored.motion?.checked === before && (await motionIcon.count()) === 1 && restored.motion?.color === light.motion?.color, `before=${before} restored=${restored.motion?.checked}`);

  await page.getByRole("button", { name: "切换到深色主题", exact: true }).click();
  await page.waitForTimeout(320);
  const dark = await inspectIcons();
  check("深色主题下两类图标仍保持相同 currentColor 与15px尺寸", dark.motion?.color === dark.ripple?.color && dark.motion?.width === 15 && dark.motion?.height === 15 && dark.motion?.color !== light.motion?.color, JSON.stringify({ light: light.motion?.color, dark: dark.motion?.color, ripple: dark.ripple?.color }));
  await shot("motion-sync-dark");
  await page.getByRole("button", { name: "切换到浅色主题", exact: true }).click();
  await page.waitForTimeout(280);

  for (const width of [1428, 1280, 1121, 980]) {
    await page.setViewportSize({ width, height: 932 });
    await page.waitForTimeout(250);
    const geometry = await page.evaluate(() => {
      const tile = [...document.querySelectorAll(".toggle-tile")].find((item) => item.querySelector(".toggle-tile-title span")?.textContent === "移动同步");
      const icon = tile?.querySelector('[data-motion-sync-icon="sync-orbit"]');
      const label = tile?.querySelector(".toggle-tile-title span");
      const main = document.querySelector(".app-main");
      if (!icon || !label || !tile) return null;
      const i = icon.getBoundingClientRect(), l = label.getBoundingClientRect(), t = tile.getBoundingClientRect();
      return { icon: { left: i.left, right: i.right, top: i.top, bottom: i.bottom, width: i.width, height: i.height }, label: { left: l.left, right: l.right }, tile: { left: t.left, right: t.right }, overflow: document.documentElement.scrollWidth > innerWidth + 1 || main.scrollWidth > main.clientWidth + 1 };
    });
    check(`${width}px 下 Sync Orbit 15px 完整显示、不压住“移动同步”文字、无横向溢出`, Boolean(geometry) && geometry.icon.width === 15 && geometry.icon.height === 15 && geometry.icon.right <= geometry.label.left && geometry.icon.left >= geometry.tile.left && !geometry.overflow, JSON.stringify(geometry));
  }
} catch (error) {
  errors.push(String(error?.stack || error));
}

const passed = checks.filter((item) => item.ok).length;
const report = { base, mockOnly: true, selectedConcept: "05-sync-orbit", checks, errors, passed, total: checks.length, ok: errors.length === 0 && passed === checks.length };
await writeFile(path.join(output, "report.json"), JSON.stringify(report, null, 2));
console.log(JSON.stringify(report, null, 2));
await browser.close();
if (!report.ok) process.exitCode = 1;
