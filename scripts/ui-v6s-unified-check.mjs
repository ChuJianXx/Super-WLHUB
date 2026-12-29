// Opt-in memory-Mock regression for the Scyrox V6S page after the WLMouse
// (万灵) layout rewrite. Validates structure parity, 5-stage DPI editing,
// button mapping / macro flows, layering (no overlap) and hover clipping.
import { chromium } from "playwright-core";
import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";

const base = process.env.HUAN_UI_URL || "http://127.0.0.1:1420";
const edge = process.env.HUAN_EDGE || "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const out = path.resolve("screenshots/ui-v6s-redesign");
await mkdir(out, { recursive: true });
const browser = await chromium.launch({ executablePath: edge, headless: true, args: ["--disable-gpu", "--no-sandbox"] });
const page = await browser.newPage({ viewport: { width: 1428, height: 932 }, locale: "zh-CN" });
const errors = [];
const checks = [];
page.on("pageerror", (error) => errors.push(error.message));
page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
const check = (name, ok, detail = "") => checks.push({ name, ok: Boolean(ok), detail: String(detail) });
const nav = async (label) => { await page.locator(".main-nav .nav-item", { hasText: label }).click(); await page.waitForTimeout(320); };
const waitSaved = () => page.waitForFunction(() => document.querySelector(".v6s-provider-page .profile-save-status")?.classList.contains("state-saved"), null, { timeout: 8000 });
const waitSelectedTab = (text) => page.waitForFunction((value) => document.querySelector(".profile-tab.is-selected")?.textContent?.includes(value), text, { timeout: 8000 });
const dpiInput = (stage) => page.locator(`input[aria-label="第 ${stage} 阶段 DPI"]`);
const rect = (selector) => page.evaluate((sel) => {
  const el = document.querySelector(sel);
  if (!el) return null;
  const r = el.getBoundingClientRect();
  return { left: r.left, top: r.top, right: r.right, bottom: r.bottom, width: r.width, height: r.height };
}, selector);
const overlaps = (a, b) => Boolean(a && b && a.left < b.right - 0.5 && a.right > b.left + 0.5 && a.top < b.bottom - 0.5 && a.bottom > b.top + 0.5);
const lastToast = async () => (await page.locator(".toast").allInnerTexts()).join(" | ");
const clearToasts = () => page.waitForFunction(() => !document.querySelector(".toast"), null, { timeout: 9000 }).catch(() => {});

try {
  await page.goto(`${base}${base.includes("?") ? "&" : "?"}v6s=1`, { waitUntil: "networkidle" });
  await page.waitForSelector(".app-shell", { timeout: 12000 });
  await page.waitForSelector(".v6s-provider-page .device-hero", { timeout: 12000 });

  // ================= Device view =================
  const headerTitle = await page.locator(".v6s-provider-page .page-header h1").innerText();
  const headerSub = await page.locator(".v6s-provider-page .page-header p").innerText();
  check("?v6s=1 可独立启用 V6S Mock；设备页复用万灵 PageHeader（我的设备 / 刷新设备）", headerTitle === "我的设备" && headerSub.includes("接收器在线") && headerSub.includes("固件 21.21") && (await page.getByRole("button", { name: "刷新设备" }).count()) === 1, `${headerTitle} | ${headerSub}`);
  check("设备主卡复用万灵 device-hero / ud-stage / ud-info 结构", (await page.locator(".v6s-provider-page.page-device .device-hero.panel .device-visual.ud-stage .hero-mouse").count()) === 1 && (await page.locator(".device-hero .device-info-card.ud-info").count()) === 1);
  const statTiles = page.locator(".v6s-provider-page .device-hero .stat-tile");
  const statTexts = (await statTiles.allInnerTexts()).map((text) => text.replace(/\s+/g, " "));
  check("主卡 6 项万灵指标（DPI/回报率/LOD + 消抖/休眠/角度）", (await statTiles.count()) === 6
    && statTexts[0].includes("当前 DPI") && statTexts[0].includes("1100")
    && statTexts[1].includes("回报率") && statTexts[1].includes("1 kHz")
    && statTexts[2].includes("静默高度") && statTexts[2].includes("1.2 mm")
    && statTexts[3].includes("消抖") && statTexts[3].includes("20 ms")
    && statTexts[4].includes("休眠") && statTexts[4].includes("10 min")
    && statTexts[5].includes("角度调整") && statTexts[5].includes("0°"), statTexts.join(" / "));
  check("当前配置徽标与固件行对齐万灵设备信息区", (await page.locator(".ud-info .hero-profile-badge").innerText()).includes("当前配置 · 配置 2") && (await page.locator(".ud-info .ud-firmware").innerText()).includes("固件 21.21"));
  const actionAlign = await page.evaluate(() => {
    const box = (sel) => { const el = document.querySelector(sel); if (!el) return null; const r = el.getBoundingClientRect(); const cs = getComputedStyle(el); return { top: r.top, bottom: r.bottom, height: r.height, lineHeight: cs.lineHeight, fontSize: cs.fontSize }; };
    return { btn: box(".di-actions > .btn"), btnText: box(".di-actions > .btn > span"), btnIcon: box(".di-actions > .btn > svg"), auto: box(".di-actions > .device-auto-switch"), autoText: box(".di-actions > .device-auto-switch > span"), autoIcon: box(".di-actions > .device-auto-switch > svg") };
  });
  check("编辑当前配置与自动切换两按钮同高、文字与图标基线对齐（通病修复）", Boolean(actionAlign.btn && actionAlign.auto)
    && Math.abs(actionAlign.btn.top - actionAlign.auto.top) < 0.6 && Math.abs(actionAlign.btn.height - actionAlign.auto.height) < 0.6
    && Math.abs(actionAlign.btnText.top - actionAlign.autoText.top) < 0.6 && Math.abs(actionAlign.btnText.bottom - actionAlign.autoText.bottom) < 0.6
    && Math.abs(actionAlign.btnIcon.top - actionAlign.autoIcon.top) < 0.6 && actionAlign.autoText.lineHeight === actionAlign.btnText.lineHeight,
    JSON.stringify(actionAlign));

  // Appearance picker (local only)
  const options = page.locator(".ud-appearance-option");
  check("设备外观栏提供 4 种 V6S 配色", (await options.count()) === 4 && (await options.evaluateAll((els) => els.every((el) => el.getBoundingClientRect().width > 0))));
  await page.locator('.ud-appearance-option[aria-label="曜黑外观"]').click();
  await page.waitForTimeout(200);
  check("切换外观为曜黑后主图同步更新", (await page.locator(".device-hero .hero-mouse").getAttribute("src")).includes("mouse_black1") && (await page.locator('.ud-appearance-option[aria-label="曜黑外观"]').getAttribute("aria-pressed")) === "true");
  await page.locator('.ud-appearance-option[aria-label="樱粉外观"]').click();
  await page.waitForTimeout(200);

  // Layering / overlap audit on the hero
  const stage = await rect(".device-hero .device-visual");
  const mouse = await rect(".device-hero .hero-mouse");
  const status = await rect(".device-hero .ud-hero-status");
  const picker = await rect(".device-hero .ud-appearance-picker");
  check("状态行不遮挡鼠标图案（无悬浮角标压图）", !overlaps(status, mouse) && (await page.locator(".v6s-conn-chip").count()) === 0 && (await page.locator(".ud-status-primary").innerText()).includes("接收器在线"), `status.bottom=${status?.bottom} mouse.top=${mouse?.top}`);
  check("外观选择栏不遮挡鼠标图案", !overlaps(picker, mouse), `picker.left=${picker?.left} mouse.right=${mouse?.right}`);
  check("鼠标主图完整落在主视觉区域内", Boolean(stage && mouse && mouse.left >= stage.left && mouse.right <= stage.right && mouse.top >= stage.top && mouse.bottom <= stage.bottom && mouse.width > 100 && mouse.height > 220));
  await page.screenshot({ path: path.join(out, "device.png") });

  // Device switcher hover clipping regression (the screenshot bug)
  const lastPill = page.locator(".device-switch-pill").last();
  await lastPill.hover();
  await page.waitForTimeout(220);
  const hoverState = await page.evaluate(() => {
    const pills = document.querySelector(".device-switcher-pills")?.getBoundingClientRect();
    const active = document.querySelector(".device-switch-pill.is-active");
    const pill = active?.getBoundingClientRect();
    if (!pills || !pill || !active) return null;
    const style = getComputedStyle(active);
    const topHit = document.elementFromPoint(pill.left + 12, pill.top + 1);
    return {
      pillsTop: pills.top, pillsBottom: pills.bottom, pillTop: pill.top, pillBottom: pill.bottom,
      transform: style.transform, overflowY: getComputedStyle(active.parentElement).overflowY,
      topHitInside: Boolean(topHit && active.contains(topHit)),
    };
  });
  check("设备选择器悬浮时上边沿不再越界裁切", Boolean(hoverState)
    && hoverState.pillTop >= hoverState.pillsTop - 0.5
    && hoverState.pillBottom <= hoverState.pillsBottom + 0.5
    && hoverState.transform === "none"
    && hoverState.topHitInside, JSON.stringify(hoverState));
  const switcher = page.locator(".device-switcher");
  await switcher.screenshot({ path: path.join(out, "device-switcher-hover.png") });

  // Quick profile cards
  const cards = page.locator(".quick-profile-card");
  const cardRects = await cards.evaluateAll((els) => els.map((el) => { const r = el.getBoundingClientRect(); return { width: r.width, height: r.height, top: r.top }; }));
  check("四档板载配置卡等宽等高且同排对齐", cardRects.length === 4 && Math.max(...cardRects.map((r) => r.width)) - Math.min(...cardRects.map((r) => r.width)) < 0.6 && Math.max(...cardRects.map((r) => r.height)) - Math.min(...cardRects.map((r) => r.height)) < 0.6 && Math.max(...cardRects.map((r) => r.top)) - Math.min(...cardRects.map((r) => r.top)) < 0.6, JSON.stringify(cardRects));
  const activeCardText = (await page.locator(".quick-profile-card.is-active").innerText()).replace(/\s+/g, " ");
  check("第 2 档卡片为使用中并显示当前 DPI/回报率", activeCardText.includes("使用中") && activeCardText.includes("配置 2") && activeCardText.includes("1100 DPI") && activeCardText.includes("1 kHz"), activeCardText);

  // Auto switch quick toggle in hero actions
  const auto = page.locator("[data-auto-quick-switch]");
  const autoBefore = await auto.getAttribute("aria-checked");
  await auto.click();
  await page.waitForFunction((prev) => document.querySelector("[data-auto-quick-switch]")?.getAttribute("aria-checked") !== prev, autoBefore, { timeout: 5000 });
  const autoAfter = await auto.getAttribute("aria-checked");
  check("主卡“自动切换”与万灵同款整卡开关并写入设置", autoAfter !== autoBefore && /自动切换已(开启|暂停)/.test(await lastToast()), `${autoBefore} -> ${autoAfter}`);
  await auto.click();
  await page.waitForFunction((prev) => document.querySelector("[data-auto-quick-switch]")?.getAttribute("aria-checked") === prev, autoBefore, { timeout: 5000 });

  // Click card to switch device profile, then active card enters profiles
  await cards.nth(0).click();
  await page.waitForFunction(() => document.querySelector(".quick-profile-card.is-active .qp-name")?.textContent?.includes("配置 1"), null, { timeout: 8000 });
  const switchedCardText = (await page.locator(".quick-profile-card.is-active").innerText()).replace(/\s+/g, " ");
  check("点击板载配置卡可切换设备当前配置", switchedCardText.includes("使用中") && switchedCardText.includes("配置 1"), switchedCardText);
  await page.locator(".quick-profile-card").nth(1).click();
  await page.waitForFunction(() => document.querySelector(".quick-profile-card.is-active .qp-name")?.textContent?.includes("配置 2"), null, { timeout: 8000 });
  await page.locator(".quick-profile-card.is-active").click();
  await page.waitForSelector(".v6s-provider-page .dpi-primary-card", { timeout: 8000 });
  check("点击当前配置卡进入配置视图并保留当前配置", (await page.locator(".v6s-provider-page.page-profiles").count()) === 1 && (await page.locator(".profile-tab.is-selected").innerText()).includes("配置 2"));

  // ================= Config view =================
  check("配置页复用万灵 super-profiles 壳层、四档 profile-tab 与保存状态", (await page.locator(".v6s-provider-page.page-profiles.super-profiles .profile-top-tabs .profile-tab").count()) === 4
    && (await page.locator(".profile-tab.is-selected").innerText()).includes("配置 2")
    && (await page.locator(".profile-save-status.state-saved").innerText()).includes("已与设备同步")
    && (await page.getByRole("button", { name: "去官网配置" }).count()) === 1);
  check("编辑器工具栏：配置标题、当前使用中、配置名称输入与重新读取", (await page.locator(".editor-toolbar .editor-title-row h2").innerText()) === "配置 2"
    && (await page.locator(".editor-toolbar .editor-title-row .active-chip").innerText()).includes("当前使用中")
    && (await page.locator('.editor-toolbar input[aria-label="当前配置名称"]').count()) === 1
    && (await page.locator(".editor-toolbar-actions .btn", { hasText: "重新读取" }).count()) === 1);

  // Primary row structure & strict alignment
  check("主区双列：按键映射卡 + DPI 与回报率卡", (await page.locator(".profile-primary-row > .button-map-card").count()) === 1 && (await page.locator(".profile-primary-row > .dpi-primary-card").count()) === 1);
  const layout = await page.evaluate(() => {
    const box = (sel) => { const el = document.querySelector(sel); if (!el) return null; const r = el.getBoundingClientRect(); return { left: r.left, top: r.top, right: r.right, bottom: r.bottom, width: r.width, height: r.height }; };
    const rows = [...document.querySelectorAll(".button-current-row")].map((el) => { const r = el.getBoundingClientRect(); return { width: r.width, height: r.height, top: r.top, left: r.left }; });
    const tabs = [...document.querySelectorAll(".profile-tab")].map((el) => { const r = el.getBoundingClientRect(); return { width: r.width, height: r.height, top: r.top }; });
    const tiles = [...document.querySelectorAll(".v6s-toggle-grid .toggle-tile")].map((el) => { const r = el.getBoundingClientRect(); return { width: r.width, height: r.height, top: r.top }; });
    const sensorBlocks = [...document.querySelectorAll(".sensor-grid > *")].map((el) => { const r = el.getBoundingClientRect(); return { width: r.width, height: r.height, top: r.top, left: r.left }; });
    const rangeFields = [...document.querySelectorAll(".sensor-grid > .range-field.has-icon")].map((el, index) => {
      const r = el.getBoundingClientRect(); const v = el.querySelector(".range-value")?.getBoundingClientRect(); const cs = getComputedStyle(el);
      return { index, width: r.width, height: r.height, top: r.top, right: r.right, padRight: parseFloat(cs.paddingRight), valueTop: v?.top ?? 0, valueRight: v?.right ?? 0, valueHeight: v?.height ?? 0 };
    });
    const card = document.querySelector(".dpi-primary-card")?.getBoundingClientRect(); const polling = document.querySelector(".dpi-primary-card .polling-row")?.getBoundingClientRect();
    const padBottom = parseFloat(getComputedStyle(document.querySelector(".dpi-primary-card")).paddingBottom);
    return { row: box(".profile-primary-row"), map: box(".button-map-card"), dpi: box(".dpi-primary-card"), sensor: box(".sensor-card"), macro: box(".macro-editor-card"), rows, tabs, tiles, sensorBlocks, rangeFields, dpiFill: card && polling ? { gapBelowPolling: card.bottom - polling.bottom, padBottom } : null };
  });
  check("按键映射与 DPI 卡同顶同高、间距一致且不重叠", Math.abs(layout.map.top - layout.dpi.top) < 0.6 && Math.abs(layout.map.bottom - layout.dpi.bottom) < 0.6 && layout.map.right <= layout.dpi.left && Math.abs((layout.dpi.left - layout.map.right) - 12) < 1.1, JSON.stringify({ map: layout.map, dpi: layout.dpi }));
  check("传感器卡与宏卡左右边界同主区严格对齐", Math.abs(layout.sensor.left - layout.row.left) < 0.6 && Math.abs(layout.sensor.width - layout.row.width) < 0.6 && Math.abs(layout.macro.left - layout.row.left) < 0.6 && Math.abs(layout.macro.width - layout.row.width) < 0.6, JSON.stringify({ row: layout.row, sensor: layout.sensor, macro: layout.macro }));
  check("四个配置 tab 等宽同排，按键映射左右列各 3 张等宽卡", Math.max(...layout.tabs.map((t) => t.width)) - Math.min(...layout.tabs.map((t) => t.width)) < 0.6 && Math.max(...layout.tabs.map((t) => t.top)) - Math.min(...layout.tabs.map((t) => t.top)) < 0.6
    && layout.rows.length === 6 && Math.max(...layout.rows.map((r) => r.width)) - Math.min(...layout.rows.map((r) => r.width)) < 0.6, JSON.stringify({ tabs: layout.tabs.map((t) => t.width), rows: layout.rows.map((r) => r.width) }));
  check("四个开关磁贴同行等宽，传感器 2×2 网格等宽对齐", layout.tiles.length === 4 && Math.max(...layout.tiles.map((t) => t.width)) - Math.min(...layout.tiles.map((t) => t.width)) < 0.6 && Math.max(...layout.tiles.map((t) => t.top)) - Math.min(...layout.tiles.map((t) => t.top)) < 0.6
    && layout.sensorBlocks.length === 4 && Math.abs(layout.sensorBlocks[0].width - layout.sensorBlocks[1].width) < 0.6 && Math.abs(layout.sensorBlocks[2].width - layout.sensorBlocks[3].width) < 0.6 && Math.abs(layout.sensorBlocks[0].top - layout.sensorBlocks[1].top) < 0.6 && Math.abs(layout.sensorBlocks[2].top - layout.sensorBlocks[3].top) < 0.6, JSON.stringify({ tiles: layout.tiles, sensor: layout.sensorBlocks }));
  check("传感器四张卡片等高（休眠/角度与按键消抖同高）", layout.sensorBlocks.every((block) => Math.abs(block.height - layout.sensorBlocks[1].height) < 0.6), JSON.stringify(layout.sensorBlocks.map((b) => b.height)));
  check("角度调整读数位于卡片右上角，与按键消抖读数结构与位置一致", layout.rangeFields.length === 2
    && Math.abs((layout.rangeFields[0].valueTop - layout.rangeFields[0].top) - (layout.rangeFields[1].valueTop - layout.rangeFields[1].top)) < 0.6
    && Math.abs((layout.rangeFields[0].right - layout.rangeFields[0].valueRight - layout.rangeFields[0].padRight) - (layout.rangeFields[1].right - layout.rangeFields[1].valueRight - layout.rangeFields[1].padRight)) < 0.6
    && Math.abs(layout.rangeFields[0].height - layout.rangeFields[1].height) < 0.6, JSON.stringify(layout.rangeFields));
  check("DPI 与回报率卡纵向占满，下方无大片留白", Boolean(layout.dpiFill)
    && Math.abs(layout.dpiFill.gapBelowPolling - layout.dpiFill.padBottom) <= 2.5
    && layout.dpiFill.gapBelowPolling < 22, JSON.stringify(layout.dpiFill));

  // Button map card content
  check("按键映射卡：万灵鼠标图示 + 6 个热点 + 6 张当前映射卡", (await page.locator(".button-map-card .button-mouse-diagram img").count()) === 1 && (await page.locator(".button-map-card .button-hotspot").count()) === 6 && (await page.locator(".button-current-row").count()) === 6);
  check("等待左键保持只读保留", (await page.locator('.button-current-row[data-v6s-key="0"]').isDisabled()) && (await page.locator('.button-current-row[data-v6s-key="4"]').isEnabled()));

  // DPI card structure + PAWNext1 rules
  check("DPI 卡复用万灵 dpi-primary-card / 5 阶段 / 当前第 2 档", (await page.locator(".dpi-primary-card .dpi-stage").count()) === 5 && (await page.locator(".dpi-stage:not(.is-inactive)").count()) === 2 && (await page.locator(".dpi-stage.is-active .stage-marker").innerText()).trim() === "2");
  const attrs = await dpiInput(2).evaluate((el) => ({ min: el.getAttribute("min"), max: el.getAttribute("max"), step: el.getAttribute("step"), value: el.value }));
  check("DPI 输入按 PAWNext1 规则 100–50000、步进 1 渲染", attrs.min === "100" && attrs.max === "50000" && attrs.step === "1" && attrs.value === "1100", JSON.stringify(attrs));
  check("DPI 卡保留单行范围提示与 2 / 5 计数", (await page.locator(".dpi-primary-card .dpi-entry-hint").innerText()).includes("100–50000") && (await page.locator(".dpi-primary-card .dpi-count").innerText()).includes("2 / 5"));
  check("回报率使用万灵 Segmented（7 档，当前 1K）", (await page.locator(".polling-row .segment").count()) === 7 && (await page.locator(".polling-row .segment.is-active").innerText()).replace(/\s+/g, " ").includes("1K Hz"));
  await clearToasts();
  await page.screenshot({ path: path.join(out, "config.png") });
  await page.evaluate(() => { const m = document.querySelector(".app-main"); if (m) m.scrollTop = m.scrollHeight; });
  await page.waitForTimeout(250);
  await page.screenshot({ path: path.join(out, "config-bottom.png") });
  await page.evaluate(() => { const m = document.querySelector(".app-main"); if (m) m.scrollTop = 0; });
  await page.waitForTimeout(200);

  // Polling segmented interaction
  await page.locator(".polling-row .segment", { hasText: "4K" }).click();
  await waitSaved();
  check("点击回报率 4K 分段写入并回读", (await page.locator(".polling-row .segment.is-active").innerText()).replace(/\s+/g, " ").includes("4K Hz") && /已写入/.test(await lastToast()));
  await page.locator(".polling-row .segment", { hasText: "1K" }).click();
  await waitSaved();

  // DPI writing: 1-DPI step, 50000 ceiling, rejections, restore
  await dpiInput(2).fill("49999");
  await dpiInput(2).press("Enter");
  await page.waitForFunction(() => document.querySelector('input[aria-label="第 2 阶段 DPI"]')?.value === "49999", null, { timeout: 6000 });
  check("写入非 50 倍数的 49999 成功并回读（步进 1）", (await dpiInput(2).inputValue()) === "49999" && (await lastToast()).includes("DPI 第 2 档已写入并回读确认"));

  await dpiInput(2).fill("50000");
  await dpiInput(2).press("Enter");
  await page.waitForFunction(() => document.querySelector('input[aria-label="第 2 阶段 DPI"]')?.value === "50000", null, { timeout: 6000 });
  check("写入上限 50000 成功并回读", (await dpiInput(2).inputValue()) === "50000");

  await dpiInput(2).fill("99");
  await dpiInput(2).press("Enter");
  await page.waitForTimeout(220);
  const lowInvalid = await dpiInput(2).evaluate((el) => ({ invalid: el.getAttribute("aria-invalid"), value: el.value }));
  await page.locator(".profile-top-tabs .profile-tab").nth(2).click();
  await waitSelectedTab("配置 3");
  await page.locator(".profile-top-tabs .profile-tab").nth(1).click();
  await waitSelectedTab("配置 2");
  check("低于 100 的 DPI 被拒绝、进入无效态且不写入设备（切回后仍为 50000）", lowInvalid.invalid === "true" && (await page.locator(".toast.toast-error").allInnerTexts()).join(" ").includes("100–50000") && (await dpiInput(2).inputValue()) === "50000", JSON.stringify(lowInvalid));

  await dpiInput(2).fill("50001");
  await dpiInput(2).press("Enter");
  await page.waitForTimeout(220);
  const highInvalid = await dpiInput(2).evaluate((el) => ({ invalid: el.getAttribute("aria-invalid"), value: el.value }));
  await page.locator(".profile-top-tabs .profile-tab").nth(2).click();
  await waitSelectedTab("配置 3");
  await page.locator(".profile-top-tabs .profile-tab").nth(1).click();
  await waitSelectedTab("配置 2");
  check("高于 50000 的 DPI 被拒绝、进入无效态且不写入设备（切回后仍为 50000）", highInvalid.invalid === "true" && (await page.locator(".toast.toast-error").allInnerTexts()).join(" ").includes("100–50000") && (await dpiInput(2).inputValue()) === "50000", JSON.stringify(highInvalid));

  await dpiInput(2).fill("1100");
  await dpiInput(2).press("Enter");
  await page.waitForFunction(() => document.querySelector('input[aria-label="第 2 阶段 DPI"]')?.value === "1100", null, { timeout: 6000 });
  check("恢复原值 1100 成功", (await dpiInput(2).inputValue()) === "1100");

  // Stage count via 万灵 mini actions
  await page.getByRole("button", { name: "启用下一阶段" }).click();
  await page.waitForFunction(() => document.querySelector(".dpi-count")?.textContent?.includes("3 / 5"), null, { timeout: 6000 });
  check("启用下一阶段后第 3 档可用", !(await dpiInput(3).isDisabled()) && (await page.locator(".dpi-count").innerText()).includes("3 / 5"));
  await page.getByRole("button", { name: "停用最后阶段" }).click();
  await page.waitForFunction(() => document.querySelector(".dpi-count")?.textContent?.includes("2 / 5"), null, { timeout: 6000 });
  check("停用最后阶段后第 3 档恢复不可用", await dpiInput(3).isDisabled());

  // Sensor card: segmented LOD / sleep + range debounce + switches
  check("传感器卡含 LOD 11 档与休眠 6 档分段", (await page.locator(".v6s-lod-segmented .segment").count()) === 11 && (await page.locator(".v6s-sleep-segmented .segment").count()) === 6);
  await page.locator(".v6s-lod-segmented .segment", { hasText: /^1\.5$/ }).click();
  await waitSaved();
  check("LOD 分段切换为 1.5 并写入", (await page.locator(".v6s-lod-segmented .segment.is-active").innerText()).trim() === "1.5" && /已写入/.test(await lastToast()));
  await page.locator(".v6s-lod-segmented .segment", { hasText: /^1\.2$/ }).click();
  await waitSaved();
  await page.locator(".v6s-sleep-segmented .segment", { hasText: "5 分钟" }).click();
  await waitSaved();
  check("休眠分段切换为 5 分钟并写入", (await page.locator(".v6s-sleep-segmented .segment.is-active").innerText()).includes("5 分钟"));
  await page.locator(".v6s-sleep-segmented .segment", { hasText: "10 分钟" }).click();
  await waitSaved();

  const debounce = page.locator('input[aria-label="按键消抖"]');
  await debounce.focus();
  await debounce.press("ArrowRight");
  await waitSaved();
  check("消抖滑杆单次键盘调整写入 21 ms", (await debounce.inputValue()) === "21" && (await page.locator(".sensor-grid > .range-field.has-icon").first().locator(".range-value").innerText()).replace(/\s+/g, " ").includes("21 ms"));
  await debounce.press("ArrowLeft");
  await waitSaved();
  check("消抖滑杆恢复 20 ms", (await debounce.inputValue()) === "20");

  const motion = page.locator(".v6s-toggle-grid").getByRole("switch", { name: "移动同步" });
  await motion.click();
  await waitSaved();
  check("万灵 ToggleTile 切换移动同步并回读", (await motion.getAttribute("aria-checked")) === "true");
  await motion.click();
  await waitSaved();

  // Button mapping modal (two-level, matching WLMouse)
  const row4 = page.locator('.button-current-row[data-v6s-key="4"]');
  await row4.click();
  await page.waitForSelector('.modal-card[aria-label="更改按键映射"]', { timeout: 5000 });
  check("按键映射弹窗：6 个鼠标目标 + 当前前进键映射", (await page.locator(".modal-card .button-target-card").count()) === 6 && (await page.locator(".modal-card .button-picker-current").innerText()).includes("前进"));
  await page.locator(".modal-card .button-target-card", { hasText: "右键" }).click();
  await page.waitForSelector('.modal-card[aria-label="更改按键映射"]', { state: "detached", timeout: 5000 });
  await waitSaved();
  check("选择右键写入改键并回读（前进侧键 → 右键）", (await row4.innerText()).replace(/\s+/g, " ").includes("右键") && (await lastToast()).includes("改键已写入并回读确认"));
  await row4.click();
  await page.waitForSelector('.modal-card[aria-label="更改按键映射"]', { timeout: 5000 });
  await page.locator(".modal-card .button-target-card").nth(4).click();
  await page.waitForSelector('.modal-card[aria-label="更改按键映射"]', { state: "detached", timeout: 5000 });
  await waitSaved();
  check("恢复前进键默认映射", (await row4.innerText()).replace(/\s+/g, " ").includes("前进"));

  // Macro editor: save new macro, bind, delete with confirm
  check("宏编辑器复用万灵 slot tabs / 录制条，空槽默认无任何事件", (await page.locator(".macro-slot-tab").count()) === 4 && (await page.locator(".macro-recorder-bar").count()) === 1
    && (await page.locator(".v6s-macro-event").count()) === 0 && (await page.locator(".macro-editor-card .macro-empty").innerText()).includes("空槽")
    && await page.getByRole("button", { name: "保存新宏" }).isDisabled());
  await page.getByRole("button", { name: "添加事件" }).click();
  await page.getByRole("button", { name: "添加事件" }).click();
  const addedRows = await page.locator(".v6s-macro-event").evaluateAll((rows) => rows.map((row) => row.innerText.replace(/\s+/g, " ")));
  check("空宏通过“添加事件”生成按下+松开两条事件", addedRows.length === 2 && addedRows[0].includes("按下") && addedRows[1].includes("释放") && !(await page.getByRole("button", { name: "保存新宏" }).isDisabled()), JSON.stringify(addedRows));
  await page.locator('input[aria-label="宏名称"]').fill("测试宏");
  await page.getByRole("button", { name: "保存新宏" }).click();
  await page.waitForFunction(() => document.querySelector(".macro-slot-tab")?.textContent?.includes("测试宏"), null, { timeout: 6000 });
  check("保存新宏后槽位保留选中并可继续绑定", (await page.locator(".macro-slot-tab").first().innerText()).replace(/\s+/g, " ").includes("测试宏 · 2 个事件") && (await page.locator(".v6s-macro-bind").count()) === 1);
  await page.getByRole("button", { name: "绑定", exact: true }).click();
  await waitSaved();
  const row2 = page.locator('.button-current-row[data-v6s-key="1"]');
  check("绑定当前宏到右键并回读", (await row2.innerText()).replace(/\s+/g, " ").includes("宏 1 · 执行 1 次") && (await lastToast()).includes("宏已绑定并回读确认"));

  // Macro picker inside mapping modal
  await row2.click();
  await page.locator(".modal-card .button-target-row", { hasText: "宏绑定" }).click();
  await page.waitForTimeout(200);
  check("按键映射弹窗内可配置宏绑定方式/槽位/次数", (await page.locator(".modal-card .button-picker-field").count()) === 3 && (await page.locator('.modal-card select[aria-label="宏槽位"] option').allInnerTexts()).some((text) => text.includes("测试宏")));
  await page.screenshot({ path: path.join(out, "config-mapping-macro.png") });
  await page.locator(".modal-foot .btn", { hasText: "返回" }).click();
  await page.locator(".modal-foot .btn", { hasText: "取消" }).click();
  await page.waitForSelector('.modal-card[aria-label="更改按键映射"]', { state: "detached", timeout: 5000 });

  // Delete macro via ConfirmDialog (WLMouse behaviour)
  await page.getByRole("button", { name: "删除宏" }).click();
  await page.waitForSelector('.modal-card[aria-label="删除宏 1"]', { timeout: 5000 });
  check("删除宏前出现万灵样式确认弹窗", (await page.locator(".modal-card .confirm-message").innerText()).includes("测试宏"));
  await page.locator(".modal-card .modal-foot .btn", { hasText: "删除宏" }).click();
  await page.waitForSelector('.modal-card[aria-label="删除宏 1"]', { state: "detached", timeout: 5000 });
  await waitSaved();
  check("删除宏后槽位清空且绑定按键恢复默认", (await page.locator(".macro-slot-tab").first().innerText()).replace(/\s+/g, " ").includes("空槽") && (await row2.innerText()).replace(/\s+/g, " ").includes("右键"));

  // Dark theme + 1120 narrow layout
  await page.locator('.header-tools .icon-btn[title*="深色主题"]').click();
  await page.waitForTimeout(300);
  check("深色主题下 V6S 配置页结构保持完整", (await page.evaluate(() => document.documentElement.dataset.theme)) === "dark" && (await page.locator(".dpi-stage").count()) === 5);
  await clearToasts();
  await page.evaluate(() => { const m = document.querySelector(".app-main"); if (m) m.scrollTop = 0; });
  await page.screenshot({ path: path.join(out, "config-dark.png") });
  await page.locator('.header-tools .icon-btn[title*="浅色主题"]').click();
  await page.waitForTimeout(250);
  await page.setViewportSize({ width: 1120, height: 900 });
  await page.waitForTimeout(350);
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  check("1120 宽度下无横向溢出", overflow <= 1, `overflow=${overflow}`);
  const tabFits = await page.evaluate(() => [...document.querySelectorAll(".profile-top-tabs .profile-tab-top b")].map((el) => ({ text: el.textContent, scroll: el.scrollWidth, client: el.clientWidth })));
  check("1120 宽度下四档配置名完整显示不被挤压截断", tabFits.length === 4 && tabFits.every((item) => item.scroll <= item.client + 1), JSON.stringify(tabFits));
  await clearToasts();
  await page.screenshot({ path: path.join(out, "config-1120.png") });
  await page.evaluate(() => { const m = document.querySelector(".app-main"); if (m) m.scrollTop = m.scrollHeight; });
  await page.waitForTimeout(200);
  await page.screenshot({ path: path.join(out, "config-1120-bottom.png") });
  await page.setViewportSize({ width: 1428, height: 932 });
  await page.waitForTimeout(250);

  // Custom profile appearance (WLMouse ProfileMetaDialog parity, local metadata)
  await page.getByRole("button", { name: "自定义外观" }).click();
  await page.waitForSelector('.modal-card[aria-label="配置展示外观"]', { timeout: 5000 });
  await page.waitForTimeout(260);
  const metaTabs = await page.locator(".meta-dialog .meta-tab").evaluateAll((els) => els.map((el) => { const r = el.getBoundingClientRect(); return { width: r.width, top: r.top }; }));
  check("配置页顶部提供万灵同款“自定义外观”，四档外观标签等宽同排", metaTabs.length === 4 && Math.max(...metaTabs.map((t) => t.width)) - Math.min(...metaTabs.map((t) => t.width)) < 0.6 && Math.max(...metaTabs.map((t) => t.top)) - Math.min(...metaTabs.map((t) => t.top)) < 0.6, JSON.stringify(metaTabs));
  await page.locator("#meta-alias").fill("游戏模式");
  await page.locator('.meta-colors .color-dot[aria-label="选择颜色 #E5B454"]').click();
  await page.locator('.meta-icons .meta-icon-option[aria-label="开发"]').click();
  await page.screenshot({ path: path.join(out, "config-custom-appearance.png") });
  await page.locator(".modal-foot .btn", { hasText: "保存外观" }).click();
  await page.waitForSelector('.modal-card[aria-label="配置展示外观"]', { state: "detached", timeout: 5000 });
  await page.waitForTimeout(300);
  const customTab = page.locator(".profile-top-tabs .profile-tab.is-selected");
  const customState = await customTab.evaluate((el) => ({ text: el.innerText.replace(/\s+/g, " "), color: el.style.getPropertyValue("--tab-color"), icon: el.querySelector(".profile-tab-icon svg")?.getAttribute("class") ?? "" }));
  check("保存自定义外观后配置 tab 同步别名/主题色/图标", customState.text.includes("游戏模式") && customState.color === "#E5B454" && (await page.locator(".editor-toolbar .editor-title-row h2").innerText()) === "游戏模式", JSON.stringify(customState));
  const storedMeta = await page.evaluate(() => JSON.parse(localStorage.getItem("wlhub.scyrox-v6s.profileMeta.v1") ?? "[]"));
  check("自定义外观持久化到本机存储（不改写设备配置）", Array.isArray(storedMeta) && storedMeta.length === 4 && storedMeta[1]?.alias === "游戏模式" && storedMeta[1]?.icon === "code" && storedMeta[1]?.color === "#E5B454", JSON.stringify(storedMeta[1]));

  await nav("设备");
  await page.waitForSelector(".v6s-provider-page .device-hero", { timeout: 6000 });
  await page.waitForTimeout(250);
  const customCard = page.locator(".quick-profile-card").nth(1);
  check("设备页配置卡同步自定义名称与图标编辑按钮", (await customCard.locator(".qp-name").innerText()) === "游戏模式" && (await page.locator('.quick-profile-card .qp-icon-button[aria-label="自定义「游戏模式」的图标与外观"]').count()) === 1);
  await customCard.locator(".qp-icon-button").click();
  await page.waitForSelector('.modal-card[aria-label="配置展示外观"]', { timeout: 5000 });
  check("设备页配置卡编辑图标可打开外观弹窗", (await page.locator(".modal-card .meta-tab.is-active").innerText()).includes("游戏模式"));
  await page.locator(".modal-foot .btn", { hasText: "取消" }).click();
  await page.waitForSelector('.modal-card[aria-label="配置展示外观"]', { state: "detached", timeout: 5000 });

  check("控制台与页面无错误", errors.length === 0, errors.join(" | "));
} catch (error) {
  errors.push(error instanceof Error ? error.message : String(error));
}

await page.setViewportSize({ width: 1428, height: 932 }).catch(() => {});
const report = { ok: errors.length === 0 && checks.every((item) => item.ok), checks: checks.length, passed: checks.filter((item) => item.ok).length, failedChecks: checks.filter((item) => !item.ok), details: checks, errors };
await writeFile(path.join(out, "report.json"), JSON.stringify(report, null, 2));
console.log(JSON.stringify({ ok: report.ok, passed: report.passed, checks: report.checks, failed: report.failedChecks, errors: report.errors }, null, 2));
await browser.close();
process.exit(report.ok ? 0 : 1);
