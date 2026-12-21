// Auto-switch status cleanup: no routine diagnostic prose and no layout flashes
// while foreground applications change. Browser Mock only (Vite on 1421).
import { chromium } from "playwright-core";
import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";

const base = process.env.HUAN_UI_URL || "http://127.0.0.1:1421";
const edge = process.env.HUAN_EDGE || "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const output = path.resolve("screenshots/ui-auto-stability");
await mkdir(output, { recursive: true });
const browser = await chromium.launch({ executablePath: edge, headless: true, args: ["--disable-gpu", "--no-sandbox"] });
const page = await browser.newPage({ viewport: { width: 1428, height: 932 }, locale: "zh-CN" });
const errors = [];
const checks = [];
page.on("pageerror", (error) => errors.push(error.message));
page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
const check = (name, ok, detail = "") => checks.push({ name, ok: Boolean(ok), detail: String(detail) });
const shot = (name) => page.screenshot({ path: path.join(output, `${name}.png`) });
const round = (value) => Math.round(value * 100) / 100;
const unique = (values) => [...new Set(values.map((value) => typeof value === "number" ? round(value) : value))];

async function ordinaryState() {
  return page.evaluate(() => {
    const box = (element) => { const r = element.getBoundingClientRect(); return { x: r.x, y: r.y, width: r.width, height: r.height, bottom: r.bottom }; };
    const heroMessage = document.querySelector(".ua-status-message");
    const hero = document.querySelector(".v2-auto-hero");
    const nodes = [...document.querySelectorAll(".v2-app-node")];
    const cards = [...document.querySelectorAll(".v2-runtime-card")];
    return {
      title: document.querySelector(".ua-status-copy h2")?.textContent,
      statusMessage: { text: heroMessage?.textContent, visible: heroMessage?.classList.contains("is-visible"), hidden: heroMessage?.getAttribute("aria-hidden") },
      heroText: hero.innerText,
      nodeTexts: nodes.map((node) => node.innerText),
      nodeSecondaryLines: hero.querySelectorAll(".ua-node-copy > span").length,
      nodes: nodes.map(box),
      stats: box(hero.querySelector(".v2-auto-stats")),
      flowArrow: box(hero.querySelector(".v2-flow-arrow")),
      hero: box(hero),
      badges: cards.map((card) => ({ text: card.querySelector(".v2-runtime-badge")?.textContent?.trim(), box: box(card.querySelector(".v2-runtime-badge")) })),
      cards: cards.map((card) => ({ box: box(card), message: { text: card.querySelector(".v2-runtime-message")?.textContent, visible: card.querySelector(".v2-runtime-message")?.classList.contains("is-visible"), hidden: card.querySelector(".v2-runtime-message")?.getAttribute("aria-hidden") } })),
      cardText: cards.map((card) => card.innerText),
    };
  });
}

try {
  await page.goto(base, { waitUntil: "networkidle" });
  await page.waitForSelector(".app-shell", { timeout: 15000 });
  check("仅使用内存 Browser Mock，不操作真实设备", await page.evaluate(() => !window.__TAURI_INTERNALS__));
  await page.locator(".main-nav .nav-item", { hasText: "自动切换" }).click();
  await page.waitForSelector(".v2-auto-page .v2-runtime-card");
  await page.waitForTimeout(550);
  const baseline = await ordinaryState();
  check("空闲时顶栏与三张设备卡都不显示说明段落或占位文字", baseline.statusMessage.text === "" && !baseline.statusMessage.visible && baseline.cards.length === 3 && baseline.cards.every((card) => card.message.text === "" && !card.message.visible), JSON.stringify({ status: baseline.statusMessage, cards: baseline.cards.map((card) => card.message) }));
  check("前台节点只保留标签与应用名，不再渲染窗口标题第二条；两个节点结构一致", baseline.nodeTexts[0] === "当前前台\n等待前台窗口" && baseline.nodeSecondaryLines === 0 && baseline.nodes.length === 2 && baseline.nodes[0].height === baseline.nodes[1].height, JSON.stringify({ nodeTexts: baseline.nodeTexts, nodeHeights: baseline.nodes.map((node) => node.height) }));
  const motionStyles = await page.evaluate(() => {
    const read = (selector) => { const style = getComputedStyle(document.querySelector(selector)); return { animationName: style.animationName, animationDuration: style.animationDuration, transitionProperty: style.transitionProperty, transitionDuration: style.transitionDuration }; };
    return { state: read(".ua-status-copy h2"), badge: read(".v2-runtime-badge"), value: read(".ua-node-copy b"), heroMessage: read(".ua-status-message"), cardMessage: read(".v2-runtime-message") };
  });
  check("状态标题、徽章和动态值使用短淡入位移过渡，而非硬切闪烁", ["state", "badge", "value"].every((key) => motionStyles[key].animationName === "ua-soft-swap" && motionStyles[key].animationDuration === "0.17s"), JSON.stringify(motionStyles));
  check("异常详情槽使用最大高度/透明度/位移过渡，正常状态高度为0", ["heroMessage", "cardMessage"].every((key) => motionStyles[key].transitionProperty.includes("max-height") && motionStyles[key].transitionProperty.includes("opacity") && motionStyles[key].transitionDuration !== "0s"), JSON.stringify(motionStyles));

  // Start sampling real rendered geometry at ~60Hz before foreground changes.
  await page.evaluate(() => {
    window.__autoSamples = [];
    const sample = () => {
      const box = (element) => { const r = element.getBoundingClientRect(); return { top: r.top, bottom: r.bottom, left: r.left, width: r.width, height: r.height }; };
      const hero = document.querySelector(".v2-auto-hero");
      const cards = [...document.querySelectorAll(".v2-runtime-card")];
      const heroMsg = document.querySelector(".ua-status-message");
      window.__autoSamples.push({
        title: document.querySelector(".ua-status-copy h2")?.textContent ?? "",
        foreground: document.querySelector(".v2-app-node b")?.textContent ?? "",
        target: document.querySelector(".v2-app-node-target b")?.textContent ?? "",
        hero: box(hero),
        stats: box(hero.querySelector(".v2-auto-stats")),
        arrow: box(hero.querySelector(".v2-flow-arrow")),
        nodes: [...document.querySelectorAll(".v2-app-node")].map(box),
        cards: cards.map((card) => ({ box: box(card), height: card.getBoundingClientRect().height, badge: card.querySelector(".v2-runtime-badge")?.textContent?.trim() ?? "" })),
        heroMessageText: heroMsg?.textContent ?? "",
        heroMessageVisible: heroMsg?.classList.contains("is-visible") ?? false,
        cardMessages: cards.map((card) => ({ text: card.querySelector(".v2-runtime-message")?.textContent ?? "", visible: card.querySelector(".v2-runtime-message")?.classList.contains("is-visible") ?? false })),
      });
    };
    window.__autoSampler = window.setInterval(sample, 16);
  });
  await page.getByRole("button", { name: "HuanDemo-Work", exact: true }).click();
  await page.waitForFunction(() => document.querySelector(".ua-status-copy h2")?.textContent === "准备切换配置", null, { timeout: 1800 });
  const candidate = await ordinaryState();
  check("目标应用进入防抖候选时只显示短标题“准备切换配置”，不再展示倒计时长句", candidate.title === "准备切换配置" && candidate.statusMessage.text === "" && !candidate.statusMessage.visible && candidate.badges.every((badge) => badge.text === "准备切换配置") && candidate.cards.every((card) => card.message.text === "" && !card.message.visible), JSON.stringify({ title: candidate.title, status: candidate.statusMessage, badges: candidate.badges, cards: candidate.cards }));
  await shot("auto-stable-candidate");
  await page.waitForFunction(() => document.querySelector(".ua-status-copy h2")?.textContent === "自动切换正在守护" && [...document.querySelectorAll(".v2-runtime-badge")].every((badge) => badge.textContent.includes("守护中")), null, { timeout: 2200 });
  const switched = await ordinaryState();
  check("防抖结束切档后状态回到“守护中”，仅保留目标/当前配置等固定字段", switched.cards.every((card) => card.message.text === "" && !card.message.visible) && switched.cardText.some((text) => text.includes("最近：配置 2 · 自动")), JSON.stringify(switched.cardText));

  await page.getByRole("button", { name: "非目标应用", exact: true }).click();
  await page.waitForFunction(() => document.querySelector(".ua-status-copy h2")?.textContent === "原选择配置已生效", null, { timeout: 1800 });
  await page.waitForTimeout(200);
  const restored = await ordinaryState();
  const forbidden = ["不是自动切换目标", "保持原选择配置", "DeepSeek Harness", "鼠标驱动本地化自动切换配置", "检测到 ", "后为 "];
  check("原选择恢复时蓝框三类长文案全部消失：顶栏无说明、无窗口标题、设备卡无灰条文字", forbidden.every((text) => !restored.heroText.includes(text) && restored.cardText.every((card) => !card.includes(text))) && restored.statusMessage.text === "" && restored.cards.every((card) => card.message.text === "" && !card.message.visible), JSON.stringify({ hero: restored.heroText, cards: restored.cardText }));
  check("恢复后只保留“原选择配置已生效”等短状态、应用名与固定字段", restored.title === "原选择配置已生效" && restored.nodeTexts[0] === "当前前台\nNotATarget.exe" && restored.nodeSecondaryLines === 0 && restored.badges.every((badge) => badge.text === "原选择配置已生效") && restored.cardText.every((text) => (text.includes("目标\n保持当前") || text.includes("目标\n配置 1")) && text.includes("当前配置\n板载 1")), JSON.stringify({ title: restored.title, nodes: restored.nodeTexts, badges: restored.badges.map((badge) => badge.text), cardText: restored.cardText }));
  await shot("auto-stable-restored");

  // Rapid foreground switches: each state must keep the same flow geometry.
  for (const [app, text] of [["HuanDemo-Game", "准备切换配置"], ["HuanDemo-Music", "准备切换配置"], ["HuanDemo-Work", "准备切换配置"]]) {
    await page.getByRole("button", { name: app, exact: true }).click();
    await page.waitForFunction((expected) => document.querySelector(".ua-status-copy h2")?.textContent === expected, text, { timeout: 1500 }).catch(() => {});
    await page.waitForTimeout(70);
  }
  await page.getByRole("button", { name: "非目标应用", exact: true }).click();
  await page.waitForFunction(() => document.querySelector(".ua-status-copy h2")?.textContent === "原选择配置已生效", null, { timeout: 2500 });
  await page.waitForTimeout(320);
  const samples = await page.evaluate(() => { window.clearInterval(window.__autoSampler); return window.__autoSamples; });
  await page.evaluate(() => { delete window.__autoSampler; delete window.__autoSamples; });
  const titles = unique(samples.map((sample) => sample.title));
  const foregrounds = unique(samples.map((sample) => sample.foreground));
  check("约60Hz连续采样覆盖空闲/候选/切档后守护/恢复与多次前台应用切换", samples.length > 60 && titles.includes("自动切换正在守护") && titles.includes("准备切换配置") && titles.includes("原选择配置已生效") && foregrounds.includes("HuanDemo-Work.exe") && foregrounds.includes("NotATarget.exe"), JSON.stringify({ samples: samples.length, titles, foregrounds }));
  check("所有常规状态采样中顶栏/设备卡详情始终为空且不可见，不出现闪现文字", samples.every((sample) => sample.heroMessageText === "" && !sample.heroMessageVisible && sample.cardMessages.every((message) => message.text === "" && !message.visible)), JSON.stringify(samples.filter((sample) => sample.heroMessageText || sample.heroMessageVisible || sample.cardMessages.some((message) => message.text || message.visible)).slice(0, 2)));
  check("前台应用、目标与状态变化期间 Hero 与统计区尺寸不变", unique(samples.map((sample) => sample.hero.height)).length === 1 && unique(samples.map((sample) => sample.hero.top)).length === 1 && unique(samples.map((sample) => `${sample.hero.width}/${sample.hero.height}`)).length === 1 && unique(samples.map((sample) => `${sample.stats.left}/${sample.stats.top}/${sample.stats.width}/${sample.stats.height}`)).length === 1 && unique(samples.map((sample) => `${sample.arrow.left}/${sample.arrow.top}/${sample.arrow.width}/${sample.arrow.height}`)).length === 1, JSON.stringify({ heroHeights: unique(samples.map((sample) => sample.hero.height)), heroTops: unique(samples.map((sample) => sample.hero.top)), stats: unique(samples.map((sample) => `${sample.stats.left}/${sample.stats.top}/${sample.stats.width}/${sample.stats.height}`)), arrows: unique(samples.map((sample) => `${sample.arrow.left}/${sample.arrow.top}/${sample.arrow.width}/${sample.arrow.height}`)) }));
  check("两个流程节点与三张运行卡的尺寸/位置在各状态间固定，不因文字长短变化跳动", unique(samples.flatMap((sample) => sample.nodes.map((box) => `${box.left}/${box.top}/${box.width}/${box.height}`))).length === 2 && unique(samples.flatMap((sample) => sample.cards.map((card) => `${card.box.left}/${card.box.top}/${card.box.width}/${card.height}`))).length === 3, JSON.stringify({ nodes: unique(samples.flatMap((sample) => sample.nodes.map((box) => `${box.left}/${box.top}/${box.width}/${box.height}`))), cards: unique(samples.flatMap((sample) => sample.cards.map((card) => `${card.box.left}/${card.box.top}/${card.box.width}/${card.height}`))) }));

  // Theme / responsive stability after the rapid switching.
  await page.getByRole("button", { name: "切换到深色主题", exact: true }).click();
  await page.waitForTimeout(300);
  const dark = await ordinaryState();
  check("深色主题下仍无常规详情文案，卡片高度与几何稳定", dark.statusMessage.text === "" && dark.cards.every((card) => card.message.text === "" && card.message.visible === false) && unique(dark.cards.map((card) => card.box.height)).length === 1 && dark.cards[0].box.height === restored.cards[0].box.height, JSON.stringify({ baseline: restored.cards.map((card) => card.box.height), dark: dark.cards.map((card) => card.box.height) }));
  await shot("auto-stable-restored-dark");
  await page.getByRole("button", { name: "切换到浅色主题", exact: true }).click();
  await page.waitForTimeout(250);
  for (const width of [1428, 1280, 1121, 980]) {
    await page.setViewportSize({ width, height: 932 });
    await page.waitForTimeout(250);
    const responsive = await ordinaryState();
    const overflow = await page.evaluate(() => { const main = document.querySelector(".app-main"); return document.documentElement.scrollWidth > innerWidth + 1 || main.scrollWidth > main.clientWidth + 1; });
    check(`${width}px 下恢复状态无长文案、三张设备卡等高且无横向溢出`, !overflow && responsive.statusMessage.text === "" && responsive.cards.every((card) => card.message.text === "" && !card.message.visible) && unique(responsive.cards.map((card) => card.box.height)).length === 1, JSON.stringify({ overflow, heights: responsive.cards.map((card) => card.box.height), badgeWidths: responsive.badges.map((badge) => badge.box.width) }));
  }
  await page.setViewportSize({ width: 1428, height: 932 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.waitForTimeout(120);
  const reduced = await page.evaluate(() => {
    const read = (selector) => { const style = getComputedStyle(document.querySelector(selector)); return { animationName: style.animationName, transitionDuration: style.transitionDuration }; };
    return { state: read(".ua-status-copy h2"), badge: read(".v2-runtime-badge"), value: read(".ua-node-copy b"), heroMessage: read(".ua-status-message"), cardMessage: read(".v2-runtime-message") };
  });
  const motionStopped = (duration) => duration.split(",").every((part) => Number.parseFloat(part) < 0.001);
  check("系统要求减少动态效果时，状态/数值过渡及异常详情展开均停用", reduced.state.animationName === "none" && reduced.badge.animationName === "none" && reduced.value.animationName === "none" && motionStopped(reduced.heroMessage.transitionDuration) && motionStopped(reduced.cardMessage.transitionDuration), JSON.stringify(reduced));
  await page.emulateMedia({ reducedMotion: "no-preference" });
} catch (error) {
  errors.push(String(error?.stack || error));
}

const passed = checks.filter((item) => item.ok).length;
const report = { base, mockOnly: true, checks, errors, passed, total: checks.length, ok: errors.length === 0 && passed === checks.length };
await writeFile(path.join(output, "report.json"), JSON.stringify(report, null, 2));
console.log(JSON.stringify(report, null, 2));
await browser.close();
if (!report.ok) process.exitCode = 1;
