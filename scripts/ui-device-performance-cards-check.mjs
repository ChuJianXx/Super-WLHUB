// Device hero: restored debounce/sleep/angle summary cards + switch-only auto
// setting beside Edit Current Profile. Browser Mock only (fresh Vite on 1421).
import { chromium } from "playwright-core";
import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";

const base = process.env.HUAN_UI_URL || "http://127.0.0.1:1421";
const edge = process.env.HUAN_EDGE || "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const output = path.resolve("screenshots/ui-device-performance-cards");
await mkdir(output, { recursive: true });
const browser = await chromium.launch({ executablePath: edge, headless: true, args: ["--disable-gpu", "--no-sandbox"] });
const page = await browser.newPage({ viewport: { width: 1792, height: 966 }, locale: "zh-CN" });
const errors = [];
const checks = [];
page.on("pageerror", (error) => errors.push(error.message));
page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
const check = (name, ok, detail = "") => checks.push({ name, ok: Boolean(ok), detail: typeof detail === "string" ? detail : JSON.stringify(detail) });
const shot = (name) => page.screenshot({ path: path.join(output, `${name}.png`) });
const auto = page.locator(".device-auto-switch");
const autoSwitch = auto;
const inspect = () => page.evaluate(() => {
  const tile = (name) => {
    const element = document.querySelector(`[data-performance-card="${name}"]`);
    const rect = element?.getBoundingClientRect();
    return element ? { label: element.querySelector("small")?.textContent, value: element.querySelector("b")?.textContent, x: rect.x, y: rect.y, width: rect.width, height: rect.height, tag: element.tagName, role: element.getAttribute("role"), tabIndex: element.getAttribute("tabindex") } : null;
  };
  const card = document.querySelector(".device-auto-switch");
  const style = card ? getComputedStyle(card) : null;
  const button = document.querySelector(".di-actions > .btn");
  const cr = card?.getBoundingClientRect(), br = button?.getBoundingClientRect();
  const icon = card?.querySelector("svg"), label = card?.querySelector("span");
  const bs = button ? getComputedStyle(button) : null;
  const hero = document.querySelector(".device-hero");
  return {
    heroText: hero?.innerText,
    oldStatusCards: document.querySelectorAll(".device-hero .hero-auto-card, .device-hero .auto-status-card").length,
    oldAutoLinks: [...document.querySelectorAll(".device-hero .ud-auto-foot, .device-hero .runtime-message")].length,
    tiles: ["debounce", "sleep", "angle"].map(tile),
    grid: document.querySelector(".performance-grid")?.getBoundingClientRect().toJSON(),
    topGrid: document.querySelector(".device-hero .stat-grid:not(.performance-grid)")?.getBoundingClientRect().toJSON(),
    auto: card ? {
      tag: card.tagName, role: card.getAttribute("role"), ariaLabel: card.getAttribute("aria-label"), text: card.innerText.trim(), className: card.className, background: style.background, backgroundColor: style.backgroundColor, backgroundImage: style.backgroundImage, borderColor: style.borderColor, color: style.color, boxShadow: style.boxShadow, borderRadius: style.borderRadius, height: style.height, fontWeight: style.fontWeight, fontSize: style.fontSize, gap: style.gap, padding: style.padding, transform: style.transform,
      left: cr.left, right: cr.right, top: cr.top, width: cr.width, checked: card.getAttribute("aria-checked"), tabIndex: card.tabIndex,
      nestedControls: card.querySelectorAll("button, [role=switch], .switch").length,
      icon: icon ? { width: icon.getBoundingClientRect().width, height: icon.getBoundingClientRect().height, left: icon.getBoundingClientRect().left, right: icon.getBoundingClientRect().right, ariaHidden: icon.getAttribute("aria-hidden") } : null,
      label: label ? { text: label.textContent, left: label.getBoundingClientRect().left, right: label.getBoundingClientRect().right } : null,
    } : null,
    edit: button ? { text: button.innerText.trim(), left: br.left, right: br.right, top: br.top, width: br.width, height: `${br.height}px`, borderRadius: bs.borderRadius, boxShadow: bs.boxShadow, fontWeight: bs.fontWeight, fontSize: bs.fontSize, gap: bs.gap, padding: bs.padding, transform: bs.transform } : null,
    actionsGap: cr && br ? Math.round((cr.left - br.right) * 100) / 100 : null,
    sameRow: cr && br ? Math.abs(cr.top - br.top) < 0.6 : false,
    sibling: document.querySelector(".di-actions > .btn + .device-auto-switch") !== null,
  };
});

try {
  await page.goto(base, { waitUntil: "networkidle" });
  await page.waitForSelector(".app-shell", { timeout: 15000 });
  check("仅使用内存 Browser Mock，不写入真实设备", await page.evaluate(() => !window.__TAURI_INTERNALS__));
  await page.waitForSelector('[data-performance-card="debounce"]');
  await page.waitForTimeout(500);
  const expected = await page.evaluate(async () => {
    const { api } = await import("/src/lib/api.ts");
    const state = await api.liveState();
    const profile = state.device.profiles.find((item) => item.id === state.device.activeProfile) ?? state.device.profiles[0];
    const sleepOff = profile.sleepSeconds === 0 || profile.sleepSeconds === 65535;
    return { debounce: `${profile.debounceMs} ms`, sleep: sleepOff ? "关闭" : `${Math.max(1, Math.min(30, Math.round(profile.sleepSeconds / 60) || 1))} min`, angle: `${profile.angleTuneDeg > 0 ? "+" : ""}${profile.angleTuneDeg}°`, enabled: state.settings.autoSwitchEnabled };
  });
  const on = await inspect();
  check("设备主卡恢复消抖、休眠、角度调整三张性能卡并显示当前配置真实值", on.tiles.length === 3 && on.tiles[0]?.label === "消抖" && on.tiles[1]?.label === "休眠" && on.tiles[2]?.label === "角度调整" && on.tiles[0]?.value === expected.debounce && on.tiles[1]?.value === expected.sleep && on.tiles[2]?.value === expected.angle, { expected, tiles: on.tiles });
  check("三张性能卡为只读概览卡，与顶部DPI/回报率/LOD指标共用样式和三列网格", on.tiles.every((tile) => tile.tag === "DIV" && tile.role === null && tile.tabIndex === null && tile.height === on.tiles[0].height) && on.grid.x === on.topGrid.x && on.grid.width === on.topGrid.width && on.tiles.every((tile, index) => index === 0 || tile.x > on.tiles[index - 1].x), { grid: on.grid, topGrid: on.topGrid, tiles: on.tiles });
  check("原大号自动切换状态卡、说明小字和管理规则链接已从设备主卡移除", on.oldStatusCards === 0 && on.oldAutoLinks === 0 && !on.heroText.includes("保持原选择配置") && !on.heroText.includes("等待应用切换") && !on.heroText.includes("管理规则"), { oldStatusCards: on.oldStatusCards, oldAutoLinks: on.oldAutoLinks });
  check("自动切换整张卡片本身是 role=switch 的按钮，左侧图标加固定标签，内部不再嵌套任何开关或按钮", expected.enabled === true && on.sibling && on.auto.tag === "BUTTON" && on.auto.role === "switch" && on.auto.ariaLabel === "自动切换" && on.auto.checked === "true" && on.auto.tabIndex === 0 && on.auto.text === "自动切换" && on.auto.nestedControls === 0 && on.auto.icon?.width === 16 && on.auto.icon?.height === 16 && on.auto.icon?.ariaHidden === "true" && on.auto.icon.right < on.auto.label.left, on.auto);
  check("小卡片与编辑按钮同宽同高同排，圆角、字号、字重、内边距、图标间距与阴影几何完全统一", on.auto.width === on.edit.width && on.auto.height === on.edit.height && on.auto.borderRadius === on.edit.borderRadius && on.auto.fontSize === on.edit.fontSize && on.auto.fontWeight === on.edit.fontWeight && on.auto.gap === on.edit.gap && on.auto.padding === on.edit.padding && on.sameRow && on.actionsGap === 10 && Math.abs(parseFloat(on.auto.boxShadow.match(/0px (\d+)px/)[1]) - parseFloat(on.edit.boxShadow.match(/0px (\d+)px/)[1])) === 0, { auto: on.auto, edit: on.edit, gap: on.actionsGap });
  check("开启时整张自动切换卡片本身为绿色渐变，不再在右侧显示拨动开关", on.auto.backgroundImage.includes("linear-gradient") && on.auto.borderColor !== on.edit.borderColor && on.auto.boxShadow !== "none" && on.auto.color !== on.auto.borderColor, on.auto);
  await page.mouse.move(2, 2);
  await page.waitForTimeout(220);
  await auto.hover();
  await page.waitForTimeout(240);
  const onHovered = await inspect();
  await page.mouse.move(2, 2);
  await page.waitForTimeout(220);
  await page.locator(".di-actions > .btn").hover();
  await page.waitForTimeout(240);
  const editHovered = await inspect();
  check("开启态悬停时整卡像左侧按钮一样上移1px并放大阴影，过渡时长同为0.16s", onHovered.auto.transform === editHovered.edit.transform && onHovered.auto.transform !== "none" && onHovered.auto.boxShadow !== on.auto.boxShadow && onHovered.auto.boxShadow.includes("0px 11px 24px") && editHovered.edit.boxShadow.includes("0px 11px 24px") && await auto.evaluate((element) => getComputedStyle(element).transitionDuration === "0.16s, 0.16s, 0.16s, 0.16s, 0.16s"), { enabledBefore: on.auto.transform, enabledHover: onHovered.auto.transform, editHover: editHovered.edit.transform, enabledShadow: onHovered.auto.boxShadow, editShadow: editHovered.edit.boxShadow });
  await page.mouse.move(2, 2);
  await page.waitForTimeout(220);
  await shot("light-on");

  // Click empty padding near the left edge: the whole pill is the switch.
  await autoSwitch.click({ position: { x: 12, y: 8 } });
  await page.waitForFunction(() => document.querySelector(".device-auto-switch")?.classList.contains("is-off"));
  await page.mouse.move(2, 2);
  await page.waitForTimeout(240);
  const off = await inspect();
  check("点击卡片边缘留白也能切换，关闭后文字、图标、宽度不动且 aria-checked 同步", off.auto.checked === "false" && off.auto.text === "自动切换" && off.auto.className.includes("is-off") && off.auto.width === on.auto.width && off.auto.icon.left === on.auto.icon.left && off.auto.label.left === on.auto.label.left, off.auto);
  check("关闭时整卡为透明底、绿色描边，并沿用左侧按钮同尺寸的小晕染", off.auto.backgroundImage === "none" && off.auto.backgroundColor !== on.auto.backgroundColor && off.auto.boxShadow !== "none" && off.auto.boxShadow.includes("0px 8px 18px") && off.edit.boxShadow.includes("0px 8px 18px") && off.auto.borderColor !== on.auto.borderColor, { off: off.auto, editShadow: off.edit.boxShadow });
  await auto.hover();
  await page.waitForTimeout(240);
  const offHovered = await inspect();
  check("关闭态悬停同样上移1px并放大绿色小晕染，不改变文案或尺寸", offHovered.auto.transform === editHovered.edit.transform && offHovered.auto.transform !== "none" && offHovered.auto.boxShadow.includes("0px 11px 24px") && offHovered.auto.width === off.auto.width, { offBase: off.auto.transform, offHover: offHovered.auto.transform, editHover: editHovered.edit.transform, shadow: offHovered.auto.boxShadow });
  await page.mouse.move(2, 2);
  await page.waitForTimeout(220);
  await shot("light-off");
  await autoSwitch.click();
  await page.waitForFunction(() => document.querySelector(".device-auto-switch")?.classList.contains("is-on"));
  await page.waitForTimeout(220);

  await page.getByRole("button", { name: "切换到深色主题", exact: true }).click();
  await page.waitForTimeout(300);
  const darkOn = await inspect();
  check("深色主题开启态仍为整卡绿色渐变，左侧图标与标签保持对比", darkOn.auto.backgroundImage.includes("linear-gradient") && darkOn.auto.checked === "true" && darkOn.auto.boxShadow !== "none" && darkOn.auto.nestedControls === 0, darkOn.auto);
  await shot("dark-on");
  await autoSwitch.click();
  await page.mouse.move(2, 2);
  await page.waitForTimeout(240);
  const darkOff = await inspect();
  check("深色主题关闭态保留绿色描边、同尺寸晕染与透明底", darkOff.auto.backgroundImage === "none" && darkOff.auto.borderColor !== darkOn.auto.borderColor && darkOff.auto.boxShadow.includes("0px 8px 18px"), darkOff.auto);
  await shot("dark-off");
  await autoSwitch.click();
  await page.waitForTimeout(220);
  await page.getByRole("button", { name: "切换到浅色主题", exact: true }).click();
  await page.waitForTimeout(280);

  const widths = [];
  for (const width of [1792, 1428, 1280, 1121, 980, 760]) {
    await page.setViewportSize({ width, height: 966 });
    await page.waitForTimeout(220);
    const state = await inspect();
    const overflow = await page.evaluate(() => { const main = document.querySelector(".app-main"); return main.scrollWidth > main.clientWidth + 1 || document.documentElement.scrollWidth > innerWidth + 1; });
    const sizes = state.tiles.map((tile) => `${Math.round(tile.width)}x${Math.round(tile.height)}`);
    widths.push({ width, overflow, sizes, gap: state.actionsGap, autoWidth: Math.round(state.auto.width), editWidth: Math.round(state.edit.width), autoHeight: Math.round(parseFloat(state.auto.height)), editHeight: Math.round(parseFloat(state.edit.height)), autoTop: Math.round(state.auto.top), editTop: Math.round(state.edit.top) });
    check(`${width}px 三张性能卡保持三列等高，自动切换与编辑按钮等宽且页面无横向溢出`, !overflow && state.tiles.length === 3 && new Set(state.tiles.map((tile) => Math.round(tile.height))).size === 1 && state.tiles.every((tile) => tile.width > 100) && state.auto.width === state.edit.width && state.auto.width >= 134 && state.auto.height === "38px" && state.auto.top >= state.edit.top, widths[widths.length - 1]);
  }
  check("全部宽度中自动切换与编辑按钮间距保持10px，窄屏允许整卡换行但不裁切", widths.every((item) => item.gap === 10 || item.autoTop > item.editTop), widths);
  await page.setViewportSize({ width: 1792, height: 966 });
  await page.waitForTimeout(220);
  await shot("light-on-final");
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
