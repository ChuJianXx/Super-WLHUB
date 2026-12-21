// Profiles sensor toggles: official-HUB order and hover/focus help bubbles.
// Browser Mock only (fresh Vite on 1421), no settings are written by hovering help.
import { chromium } from "playwright-core";
import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";

const base = process.env.HUAN_UI_URL || "http://127.0.0.1:1421";
const edge = process.env.HUAN_EDGE || "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const output = path.resolve("screenshots/ui-toggle-help");
const detailDir = path.join(output, "tooltips");
await mkdir(detailDir, { recursive: true });
const browser = await chromium.launch({ executablePath: edge, headless: true, args: ["--disable-gpu", "--no-sandbox"] });
const page = await browser.newPage({ viewport: { width: 1792, height: 966 }, locale: "zh-CN" });
const errors = [];
const checks = [];
page.on("pageerror", (error) => errors.push(error.message));
page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
const check = (name, ok, detail = "") => checks.push({ name, ok: Boolean(ok), detail: typeof detail === "string" ? detail : JSON.stringify(detail) });
const shot = (name) => page.screenshot({ path: path.join(output, `${name}.png`) });
const detailShot = (name) => page.screenshot({ path: path.join(detailDir, `${name}.png`) });

const expectedOrder = ["移动同步", "高速模式", "极速模式", "波纹控制", "直线修正", "按键组合"];
const expectedHelp = {
  移动同步: "使指针和鼠标移动更加同步，轨迹更准确",
  高速模式: "高速模式有利于提高性能，但会增加功耗，可以和高回报率同时开启",
  极速模式: "20K扫描率，极致性能，但会增加功耗，可以和高回报率同时开启，此模式需先开启高速模式",
  波纹控制: "消除鼠标高速移动时指针的波纹抖动",
  直线修正: "修正鼠标移动时指针的偏移抖动",
  按键组合: "通过同时按压鼠标组合按键修改鼠标设置，关闭后，无法使用组合键的配对和1K/8K接收器切换功能",
};

const snapshot = () => page.evaluate(() => [...document.querySelectorAll(".toggle-tile")].map((tile) => {
  const box = (element) => { const r = element.getBoundingClientRect(); return { x: r.x, y: r.y, width: r.width, height: r.height, right: r.right, bottom: r.bottom }; };
  const title = tile.querySelector(".toggle-tile-title > span");
  const mainIcon = tile.querySelector(".toggle-tile-title > svg");
  const help = tile.querySelector(".toggle-help-trigger");
  const helpIcon = help?.querySelector("svg");
  return {
    title: title?.textContent,
    box: box(tile), titleBox: box(title), mainIcon: mainIcon ? { box: box(mainIcon), className: mainIcon.getAttribute("class") } : null,
    help: help ? { box: box(help), role: help.getAttribute("role"), type: help.getAttribute("type"), label: help.getAttribute("aria-label"), describedBy: help.getAttribute("aria-describedby"), tag: help.tagName, svg: { box: box(helpIcon), className: helpIcon.getAttribute("class"), ariaHidden: helpIcon.getAttribute("aria-hidden") } } : null,
    switchCount: tile.querySelectorAll('.switch[role="switch"]').length,
    checked: tile.querySelector('.switch[role="switch"]')?.getAttribute("aria-checked"),
    focusableCount: tile.querySelectorAll('button, [tabindex]').length,
  };
}));
const openHelp = (trigger) => trigger.evaluate((element) => {
  const id = element.getAttribute("aria-describedby");
  const bubble = id ? document.getElementById(id) : null;
  if (!bubble) return null;
  const r = bubble.getBoundingClientRect();
  const br = element.getBoundingClientRect();
  const style = getComputedStyle(bubble);
  return {
    id, text: bubble.textContent, role: bubble.getAttribute("role"), tag: bubble.tagName, ariaHidden: bubble.getAttribute("aria-hidden"), rect: { x: r.x, y: r.y, width: r.width, height: r.height, right: r.right, bottom: r.bottom }, trigger: { x: br.x, y: br.y, right: br.right, bottom: br.bottom },
    style: { opacity: style.opacity, visibility: style.visibility, position: style.position, whiteSpace: style.whiteSpace, overflowWrap: style.overflowWrap, fontSize: style.fontSize, lineHeight: style.lineHeight, fontWeight: style.fontWeight, color: style.color, background: style.backgroundColor, borderColor: style.borderColor, textAlign: style.textAlign, pointerEvents: style.pointerEvents, transform: style.transform, transitionProperty: style.transitionProperty, transitionDuration: style.transitionDuration, transitionDelay: style.transitionDelay },
    overflow: { horizontal: bubble.scrollWidth > bubble.clientWidth + 1, vertical: bubble.scrollHeight > bubble.clientHeight + 1 },
    counts: { tooltips: document.querySelectorAll('[role="tooltip"]').length, open: document.querySelectorAll('[role="tooltip"][aria-hidden="false"]').length, wrappersOpen: document.querySelectorAll(".toggle-help.is-open").length },
  };
});
const settingValues = () => page.evaluate(async () => {
  const { api } = await import("/src/lib/api.ts");
  const live = await api.liveState();
  const profile = live.device?.profiles.find((item) => item.id === live.device.activeProfile) ?? live.device?.profiles[0];
  return profile ? { motionSync: profile.motionSync, hyperMode: profile.hyperMode, trackingMode: profile.trackingMode, rippleControl: profile.rippleControl, angleSnap: profile.angleSnap, buttonCombine: profile.buttonCombine } : null;
});

try {
  await page.goto(base, { waitUntil: "networkidle" });
  await page.waitForSelector(".app-shell", { timeout: 15000 });
  check("仅使用内存 Browser Mock，不访问真实设备", await page.evaluate(() => !window.__TAURI_INTERNALS__));
  await page.locator(".main-nav .nav-item", { hasText: "配置" }).click();
  await page.waitForSelector(".toggle-grid");
  await page.locator(".toggle-grid").scrollIntoViewIfNeeded();
  await page.waitForTimeout(350);
  let tiles = await snapshot();
  check("六张性能开关卡按指定官方 HUB 顺序逐行排列", tiles.map((tile) => tile.title).join("|") === expectedOrder.join("|"), tiles.map((tile) => tile.title));
  check("三列网格第一行依次为移动同步、高速模式、极速模式，第二行依次为波纹控制、直线修正、按键组合", tiles.length === 6 && tiles.slice(0, 3).every((tile) => Math.abs(tile.box.y - tiles[0].box.y) < 0.6) && tiles.slice(3).every((tile) => Math.abs(tile.box.y - tiles[3].box.y) < 0.6) && tiles[3].box.y > tiles[0].box.y && tiles.slice(0, 3).every((tile, index) => index === 0 || tile.box.x > tiles[index - 1].box.x) && tiles.slice(3).every((tile, index) => index === 0 || tile.box.x > tiles[index - 1].box.x), tiles.map((tile) => ({ title: tile.title, x: tile.box.x, y: tile.box.y })));
  check("每张卡保留原主图标、标题和独立开关：主图标在标题前，小问号在标题后", tiles.every((tile) => {
    const widest = tile.titleBox.right > tile.mainIcon.box.right && tile.titleBox.x > tile.mainIcon.box.x && tile.help && tile.help.box.x >= tile.titleBox.right && tile.help.box.x >= tile.box.x && tile.help.box.right <= tile.box.right && tile.switchCount === 1 && tile.checked !== null;
    return widest;
  }), tiles.map((tile) => ({ title: tile.title, mainIcon: tile.mainIcon, titleBox: tile.titleBox, help: tile.help?.box, switchCount: tile.switchCount, checked: tile.checked })));
  check("六个小问号都是独立、可聚焦的原生按钮，不是开关，不嵌套拨钮", tiles.every((tile) => tile.help?.tag === "BUTTON" && tile.help.type === "button" && tile.help.role === null && tile.help.label === `${tile.title}功能说明` && tile.help.svg.ariaHidden === "true" && tile.help.svg.className.includes("lucide-circle-help") && tile.help.svg.box.width === 14 && tile.help.svg.box.height === 14 && tile.focusableCount === 2), tiles.map((tile) => ({ title: tile.title, help: tile.help, focusables: tile.focusableCount })));
  const closedBubbles = await page.locator('[role="tooltip"]').evaluateAll((nodes) => nodes.map((node) => { const style = getComputedStyle(node); return { hidden: node.getAttribute("aria-hidden"), opacity: style.opacity, visibility: style.visibility, transform: style.transform, property: style.transitionProperty, duration: style.transitionDuration, delay: style.transitionDelay }; }));
  check("未悬停或聚焦时六个提示气泡视觉隐藏且不参与无障碍树，并预置淡入淡出、上移与缩放过渡", await page.locator('[role="tooltip"]:not([aria-hidden="true"])').count() === 0 && closedBubbles.length === 6 && closedBubbles.every((item) => item.hidden === "true" && item.opacity === "0" && item.visibility === "hidden" && item.transform !== "none" && item.property.includes("opacity") && item.property.includes("transform") && item.property.includes("visibility") && item.duration.includes("0.16s") && item.delay.includes("0.16s")) && tiles.every((tile) => tile.help?.describedBy === null), closedBubbles);
  await shot("toggle-grid-light-overview");

  // Hovering the plain title must not open help; only the little question mark owns it.
  const firstTile = page.locator(".toggle-tile").first();
  await firstTile.locator(".toggle-tile-title > span").first().hover();
  await page.waitForTimeout(100);
  check("只把鼠标移到标题文字上不会弹出气泡", await page.locator('[role="tooltip"]:not([aria-hidden="true"])').count() === 0);
  await page.mouse.move(2, 2);
  await page.waitForTimeout(100);

  const settingsBefore = await settingValues();
  const switchStates = tiles.map((tile) => tile.checked);
  let enterSample = null;
  for (let i = 0; i < expectedOrder.length; i += 1) {
    const title = expectedOrder[i];
    const trigger = page.getByRole("button", { name: `${title}功能说明`, exact: true });
    await trigger.hover();
    if (i === 0) {
      await page.waitForTimeout(55);
      enterSample = await openHelp(trigger);
      await page.waitForTimeout(165);
    } else {
      await page.waitForTimeout(220);
    }
    const info = await openHelp(trigger);
    const staysInside = info && info.rect.x >= 0 && info.rect.right <= 1792 && info.rect.y >= 0 && info.rect.bottom <= 966 && info.rect.bottom <= info.trigger.y && info.rect.width <= 300 && info.rect.width >= 180 && info.style.opacity === "1" && info.style.visibility === "visible" && info.style.position === "absolute" && info.style.whiteSpace === "normal" && info.style.overflowWrap === "anywhere" && info.style.pointerEvents === "none" && info.style.fontSize === "12px" && info.style.fontWeight === "500" && info.style.textAlign === "left" && info.style.transform !== "none" && info.style.transitionProperty.includes("transform") && info.ariaHidden === "false" && info.counts.tooltips === 6 && info.counts.open === 1 && info.counts.wrappersOpen === 1 && info.tag === "SPAN" && !info.overflow.horizontal && !info.overflow.vertical;
    check(`${title}：仅悬停小问号时在其上方显示唯一气泡，文案与官方 HUB 一致且完整换行`, info?.text === expectedHelp[title] && info?.role === "tooltip" && info.id === (await trigger.getAttribute("aria-describedby")) && staysInside, { expected: expectedHelp[title], actual: info });
    await detailShot(`${String(i + 1).padStart(2, "0")}-${title}`);
    await page.mouse.move(2, 2);
    await page.waitForTimeout(55);
    const exiting = await page.evaluate((id) => { const bubble = document.getElementById(id); const style = getComputedStyle(bubble); return { hidden: bubble.getAttribute("aria-hidden"), opacity: Number(style.opacity), visibility: style.visibility, transform: style.transform }; }, info.id);
    await page.waitForTimeout(135);
    const exited = await page.evaluate((id) => { const bubble = document.getElementById(id); const style = getComputedStyle(bubble); return { opacity: Number(style.opacity), visibility: style.visibility }; }, info.id);
    check(`${title}：移开后立即撤销 aria-describedby，气泡经0.16s淡出和回落退出视觉层`, await page.locator('[role="tooltip"]:not([aria-hidden="true"])').count() === 0 && await trigger.getAttribute("aria-describedby") === null && exiting.hidden === "true" && exiting.opacity > 0.05 && exiting.opacity < 0.99 && exiting.visibility === "visible" && exiting.transform !== "none" && exited.opacity === 0 && exited.visibility === "hidden", { exiting, exited });
  }
  check("气泡进入时同样渐进：0.16s过渡中透明度与位移/缩放处于中间帧，而非瞬间切换", enterSample && enterSample.ariaHidden === "false" && Number(enterSample.style.opacity) > 0.02 && Number(enterSample.style.opacity) < 0.99 && enterSample.style.visibility === "visible" && enterSample.style.transform !== "none", enterSample);
  check("六个问号的悬停没有切换任何开关或写入设备配置", JSON.stringify(await settingValues()) === JSON.stringify(settingsBefore) && JSON.stringify((await snapshot()).map((tile) => tile.checked)) === JSON.stringify(switchStates), { before: settingsBefore, after: await settingValues() });

  const focusTrigger = page.getByRole("button", { name: "极速模式功能说明", exact: true });
  await focusTrigger.focus();
  await page.waitForTimeout(220);
  const focusedInfo = await openHelp(focusTrigger);
  check("键盘聚焦小问号也显示同一气泡并正确关联 aria-describedby", focusedInfo?.text === expectedHelp["极速模式"] && focusedInfo.role === "tooltip" && focusedInfo.counts.tooltips === 6 && focusedInfo.counts.open === 1 && focusedInfo.style.opacity === "1" && await focusTrigger.getAttribute("aria-describedby") === focusedInfo.id, focusedInfo);
  await focusTrigger.evaluate((element) => element.blur());
  await page.waitForTimeout(220);
  check("失去焦点后气泡淡出消失，键盘焦点未改变任何开关", await page.locator('[role="tooltip"]:not([aria-hidden="true"])').count() === 0 && JSON.stringify((await snapshot()).map((tile) => tile.checked)) === JSON.stringify(switchStates));

  await page.getByRole("button", { name: "高速模式功能说明", exact: true }).hover();
  await page.waitForTimeout(220);
  await shot("toggle-grid-light-help-high-speed");
  await page.mouse.move(2, 2);
  await page.waitForTimeout(100);
  await page.getByRole("button", { name: "按键组合功能说明", exact: true }).click();
  await page.waitForTimeout(220);
  const clickedInfo = await openHelp(page.getByRole("button", { name: "按键组合功能说明", exact: true }));
  check("点击小问号本身可保持聚焦查看较长说明，但不会触发相邻开关", clickedInfo?.text === expectedHelp["按键组合"] && JSON.stringify((await snapshot()).map((tile) => tile.checked)) === JSON.stringify(switchStates), clickedInfo);
  await page.mouse.move(2, 2);
  await page.waitForTimeout(150);

  // Dark theme and compact widths: every bubble remains legible and inside viewport.
  await page.getByRole("button", { name: "切换到深色主题", exact: true }).click();
  await page.waitForTimeout(280);
  const darkTrigger = page.getByRole("button", { name: "极速模式功能说明", exact: true });
  await darkTrigger.hover();
  await page.waitForTimeout(220);
  const darkInfo = await openHelp(darkTrigger);
  check("深色主题提示气泡使用深色表面、清晰边框和文本，内容保持完整", darkInfo?.text === expectedHelp["极速模式"] && darkInfo.style.background !== "rgb(255, 255, 255)" && darkInfo.style.borderColor !== "rgba(0, 0, 0, 0)" && darkInfo.counts.open === 1 && !darkInfo.overflow.horizontal && !darkInfo.overflow.vertical, darkInfo);
  await shot("toggle-grid-dark-help-extreme");
  await page.getByRole("button", { name: "切换到浅色主题", exact: true }).click();
  await page.waitForTimeout(220);

  await page.emulateMedia({ reducedMotion: "reduce" });
  const reducedTrigger = page.getByRole("button", { name: "波纹控制功能说明", exact: true });
  await reducedTrigger.hover();
  await page.waitForTimeout(40);
  const reducedInfo = await openHelp(reducedTrigger);
  const reducedDurations = reducedInfo?.style.transitionDuration.split(",").map((item) => Number.parseFloat(item)) ?? [];
  check("系统要求减少动态效果时，气泡过渡压缩到近乎即时但仍可读取", reducedInfo?.style.opacity === "1" && reducedInfo.style.visibility === "visible" && reducedDurations.length >= 1 && reducedDurations.every((value) => value < 0.001), { duration: reducedInfo?.style.transitionDuration, opacity: reducedInfo?.style.opacity, visibility: reducedInfo?.style.visibility });
  await page.mouse.move(2, 2);
  await page.waitForTimeout(40);
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await page.waitForTimeout(200);

  for (const width of [1428, 1280, 1120, 980, 760, 640]) {
    await page.setViewportSize({ width, height: 932 });
    await page.waitForTimeout(220);
    await page.locator(".toggle-grid").scrollIntoViewIfNeeded();
    await page.waitForTimeout(150);
    tiles = await snapshot();
    const rowOk = width <= 760
      ? tiles.length === 6 && Math.abs(tiles[0].box.y - tiles[1].box.y) < 0.6 && Math.abs(tiles[2].box.y - tiles[3].box.y) < 0.6 && Math.abs(tiles[4].box.y - tiles[5].box.y) < 0.6
      : tiles.length === 6 && tiles.slice(0, 3).every((tile) => Math.abs(tile.box.y - tiles[0].box.y) < 0.6) && tiles.slice(3).every((tile) => Math.abs(tile.box.y - tiles[3].box.y) < 0.6);
    const orderOk = tiles.map((tile) => tile.title).join("|") === expectedOrder.join("|") && tiles.every((tile) => tile.help && tile.help.box.right <= tile.box.right && tile.titleBox.right <= tile.help.box.x + 0.6 && tile.switchCount === 1);
    const results = [];
    if (rowOk && orderOk) {
      for (const title of ["移动同步", "极速模式", "按键组合"]) {
        const trigger = page.getByRole("button", { name: `${title}功能说明`, exact: true });
        await trigger.hover();
        await page.waitForTimeout(220);
        const info = await openHelp(trigger);
        const overflow = await page.evaluate(() => { const main = document.querySelector(".app-main"); return document.documentElement.scrollWidth > innerWidth + 1 || main.scrollWidth > main.clientWidth + 1; });
        results.push({ title, text: info?.text, rect: info?.rect, trigger: info?.trigger, overflow, fits: Boolean(info && info.text === expectedHelp[title] && info.rect.x >= 0 && info.rect.right <= width && info.rect.y >= 0 && info.rect.width <= 300 && !info.overflow.horizontal && !info.overflow.vertical && !overflow) });
        await page.mouse.move(2, 2);
        await page.waitForTimeout(190);
      }
    }
    check(`${width}px：六卡顺序、问号位置、主图标/开关保留，长提示气泡不越界不截断`, rowOk && orderOk && results.length === 3 && results.every((item) => item.fits), { rowOk, orderOk, tiles: tiles.map((tile) => ({ title: tile.title, x: Math.round(tile.box.x), y: Math.round(tile.box.y), width: Math.round(tile.box.width), help: tile.help && Math.round(tile.help.box.x) })), results });
    if (width === 980 || width === 640) await shot(`toggle-grid-${width}-checked`);
  }
} catch (error) {
  await shot("failure").catch(() => {});
  errors.push(String(error?.stack || error));
}

const passed = checks.filter((item) => item.ok).length;
const report = { base, mockOnly: true, checks, errors, passed, total: checks.length, ok: errors.length === 0 && passed === checks.length };
await writeFile(path.join(output, "report.json"), JSON.stringify(report, null, 2));
console.log(JSON.stringify(report, null, 2));
await browser.close();
if (!report.ok) process.exitCode = 1;
