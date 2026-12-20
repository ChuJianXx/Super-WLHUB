import { chromium } from "playwright-core";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { createHash } from "node:crypto";
import path from "node:path";

const BASE = process.env.HUAN_UI_URL || "http://127.0.0.1:1420";
const EDGE = process.env.HUAN_EDGE || "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const shotDir = path.resolve("screenshots");
await mkdir(shotDir, { recursive: true });
const consoleErrors = [];
const checks = [];
const failures = [];
function check(name, condition, detail = "") {
  checks.push({ name, ok: Boolean(condition), detail });
  if (!condition) failures.push(`${name}${detail ? `: ${detail}` : ""}`);
}

const browser = await chromium.launch({
  executablePath: EDGE,
  headless: true,
  args: ["--disable-gpu", "--no-sandbox", "--font-render-hinting=none"],
});
const context = await browser.newContext({
  viewport: { width: 1428, height: 932 },
  deviceScaleFactor: 1,
  locale: "zh-CN",
});
const page = await context.newPage();
page.on("console", (message) => {
  if (message.type() === "error") consoleErrors.push(message.text());
});
page.on("pageerror", (error) => consoleErrors.push(`pageerror: ${error.message}`));

async function shot(name) {
  await page.screenshot({ path: path.join(shotDir, name), fullPage: false });
}
async function nav(label) {
  await page.locator(".main-nav .nav-item", { hasText: label }).click();
  await page.waitForTimeout(450);
}
async function step(name, fn) {
  try {
    await fn();
  } catch (error) {
    failures.push(`${name}: ${error instanceof Error ? error.message : String(error)}`);
    await shot(`error-${name.replace(/[^a-z0-9]+/gi, "-")}.png`).catch(() => {});
  }
}
async function waitFor(predicate, attempts = 20, interval = 140) {
  for (let i = 0; i < attempts; i++) {
    if (await predicate()) return true;
    await page.waitForTimeout(interval);
  }
  return predicate();
}
const runtimeCard = (name) => page.locator(".v2-runtime-card", { hasText: name });
const switchPill = (name) => page.locator(".device-switch-pill", { hasText: name });

await page.addInitScript(() => { window.__WLHUB_PREVIEW_DELAY__ = 400; });
await page.goto(BASE, { waitUntil: "networkidle" });
await page.waitForSelector(".app-shell", { timeout: 12000 });
await page.waitForTimeout(750);

await step("device-initial", async () => {
  check("多设备切换器显示三台设备", (await page.locator(".device-switch-pill").count()) === 3, String(await page.locator(".device-switch-pill").count()));
  check("默认选中幻 HUAN 8K", (await page.locator(".device-switch-pill.is-active").innerText()).includes("幻 HUAN 8K"));
  check("设备页显示三档配置槽", (await page.locator(".dock-slot").count()) === 3);
  const switcherText = await page.locator(".device-switcher").innerText();
  check("切换器显示三型号", ["幻 HUAN 8K", "影 YING", "花•兽 X"].every((name) => switcherText.includes(name)), switcherText.replace(/\s+/g, " "));
  await shot("01-device-light.png");
});

await step("final-user-layout", async () => {
  const sourceHash = async (file) => createHash("sha256").update(await readFile(file)).digest("hex");
  check("窗口与界面使用 Super WLHUB 品牌", (await page.locator(".titlebar-brand").innerText()).includes("Super WLHUB") && (await page.locator(".app-header .super-brandmark").innerText()).replace(/\s+/g, " ").includes("Super WLHUB"));
  const deviceText = await page.locator(".page-device").innerText();
  check("我的设备不再展示最近动态和本地保障营销模块", !deviceText.includes("最近动态") && !deviceText.includes("本地保障") && (await page.locator(".page-device .backup-item").count()) === 0);
  check("鼠标大图没有叠加三档配置选项", (await page.locator(".device-visual .dock-slot, .device-visual .quick-profile-card").count()) === 0);
  const presetManifest = JSON.parse(await readFile("public/receiver-presets/SOURCES.json", "utf8"));
  let presetHashesOk = presetManifest.presetCount === 25 && presetManifest.assets.length === 25;
  for (const asset of presetManifest.assets) {
    if ((await sourceHash(`public/${asset.publicPath}`)) !== asset.sha256) presetHashesOk = false;
  }
  check("万灵官方接收器预设25款原图与清单哈希一致", presetHashesOk);
  check("接收器卡片初始即显示当前图片与官方预设图库", (await page.locator(".receiver-user-card").count()) === 1 && (await page.locator(".receiver-current-thumb:not(.is-loading)").count()) === 2 && (await page.locator(".receiver-preset").count()) === 25);
  await page.locator(".receiver-user-card").scrollIntoViewIfNeeded();
  await page.waitForTimeout(250);
  const allPresetImagesLoaded = await page.locator(".receiver-preset img").evaluateAll((nodes) => nodes.every((node) => node.complete && node.naturalWidth > 0));
  check("官方预设缩略图均可实际解码显示", allPresetImagesLoaded);
  const quickBoxes = () => page.locator(".quick-profile-card").evaluateAll((nodes) => nodes.map((node) => { const r = node.getBoundingClientRect(); return [Math.round(r.x * 10) / 10, Math.round(r.y * 10) / 10, Math.round(r.width * 10) / 10, Math.round(r.height * 10) / 10]; }));
  const boxesLoaded = await quickBoxes();
  await page.locator(".receiver-refresh").click();
  const loadingStable = await waitFor(async () => (await page.locator(".receiver-current-thumb.is-loading").count()) === 2, 12, 20);
  const boxesDuringRead = await quickBoxes();
  check("读取真实图片期间接收器以同尺寸骨架占位且不消失", loadingStable && (await page.locator(".receiver-user-card").count()) === 1 && (await page.locator(".receiver-preset").count()) === 25 && JSON.stringify(boxesLoaded) === JSON.stringify(boxesDuringRead), JSON.stringify({ boxesLoaded, boxesDuringRead }));
  const lcdDuringRead = page.locator('button[role="switch"][aria-label="接收器屏幕显示"]');
  const switchStarted = Date.now();
  await lcdDuringRead.click();
  const switchedDuringRead = await waitFor(async () => (await lcdDuringRead.getAttribute("aria-checked")) === "false", 12, 20);
  check("当前图片读取期间屏幕开关立即可操作并在完成后回读", switchedDuringRead && Date.now() - switchStarted < 700, `${Date.now() - switchStarted}ms`);
  await waitFor(async () => (await page.locator(".receiver-current-thumb:not(.is-loading) img").count()) === 2, 35, 60);
  await lcdDuringRead.click();
  await waitFor(async () => (await lcdDuringRead.getAttribute("aria-checked")) === "true", 15, 30);
  const boxesAfterRead = await quickBoxes();
  check("异步图片返回后三档配置框保持原尺寸不再突然变大", JSON.stringify(boxesLoaded) === JSON.stringify(boxesAfterRead), JSON.stringify({ boxesLoaded, boxesAfterRead }));
  await page.locator('.receiver-preset[aria-label="预览官方预设 WL18"]').click();
  await page.waitForTimeout(120);
  check("点击官方预设可放大预览且标明WL18", (await page.locator(".receiver-preview-stage img").getAttribute("src")).includes("/receiver-presets/WL18.gif") && (await page.locator(".receiver-preview-caption").innerText()).includes("官方预设 · WL18") && (await page.locator('.receiver-preset[aria-label="预览官方预设 WL18"]').getAttribute("aria-pressed")) === "true");
  await page.locator(".receiver-current-thumb").first().click();
  await page.waitForTimeout(100);
  check("可返回查看设备当前主图片", (await page.locator(".receiver-preview-caption").innerText()).includes("当前图片 · 360×360") && (await page.locator(".receiver-preview-stage img").getAttribute("src")).includes("WL24.png"));
  check("初始图片槽来自设备读取的一主一随机图", (await page.locator(".receiver-stage-chip").count()) === 2 && (await page.locator(".receiver-stage-chip").first().innerText()).includes("主图") && (await page.locator(".receiver-stage-chip").nth(1).innerText()).includes("随机 1"));
  await page.locator('.receiver-preset[aria-label="预览官方预设 WL18"]').click();
  check("GIF官方预设限定用于随机图槽", await page.locator(".receiver-picked-actions button", { hasText: "设为主图" }).isDisabled());
  await page.locator('.receiver-preset[aria-label="预览官方预设 WL24"]').click();
  await page.locator(".receiver-picked-actions button", { hasText: "设为主图" }).click();
  await waitFor(async () => (await page.locator(".receiver-stage-chip").first().innerText()).includes("WL24.png"), 20, 80);
  check("官方静态预设可真正设为主图待应用", (await page.locator(".receiver-stage-chip").first().innerText()).includes("主图") && (await page.locator(".receiver-stage-chip").first().innerText()).includes("WL24.png") && (await page.locator(".receiver-stage-chip").count()) === 2);
  await page.locator('.receiver-preset[aria-label="预览官方预设 WL20"]').click();
  await page.locator(".receiver-picked-actions button", { hasText: "加入随机图" }).click();
  await waitFor(async () => (await page.locator(".receiver-stage-chip").count()) === 3, 20, 80);
  check("官方预设可加入随机图槽", (await page.locator(".receiver-stage-chip").last().innerText()).includes("随机 2") && (await page.locator(".receiver-stage-chip").last().innerText()).includes("WL20.gif"));
  const tinyPng = await readFile("public/receiver-presets/WL24.png");
  await page.locator('input[aria-label="导入自定义主图"]').setInputFiles({ name: "red.png", mimeType: "image/png", buffer: tinyPng });
  const uploadedMain = await waitFor(async () => (await page.locator(".receiver-stage-chip").first().innerText()).includes("red.png"), 35, 80);
  check("可添加自定义PNG为主图并自动转为360静态图", uploadedMain && (await page.locator(".receiver-stage-chip").first().innerText()).includes("主图") && (await page.locator(".receiver-stage-chip").count()) === 3, await page.locator(".receiver-stage-chip").first().innerText());
  await waitFor(async () => !(await page.locator(".receiver-gallery-tools button", { hasText: "添加随机图" }).isDisabled()), 20, 40);
  await page.locator('input[aria-label="导入自定义随机图片"]').setInputFiles({ name: "WL16.gif", mimeType: "image/gif", buffer: await readFile("public/receiver-presets/WL16.gif") });
  const uploadedGif = await waitFor(async () => (await page.locator(".receiver-stage-chip").count()) === 4, 25, 80);
  check("可添加自定义GIF为随机动图", uploadedGif && (await page.locator(".receiver-stage-chip").last().innerText()).includes("WL16.gif") && (await page.locator(".receiver-stage-chip").last().innerText()).includes("随机 3"), `chips=${await page.locator(".receiver-stage-chip").count()} toast=${(await page.locator(".toast").allInnerTexts()).join(" | ")}`);
  await page.locator(".receiver-apply-btn").click();
  const applied = await waitFor(async () => (await page.locator(".toast").allInnerTexts()).join(" ").includes("已应用 4 张屏幕图片并逐字节回读一致"), 50, 80);
  check("应用到屏幕写入全部四张图片并提示回读一致", applied, (await page.locator(".toast").allInnerTexts()).join(" | "));
  const reflected = await waitFor(async () => (await page.locator(".receiver-current-thumb:not(.is-loading)").count()) === 4, 35, 80);
  check("应用后当前图片区回读为四个已保存槽位", reflected && (await page.locator(".receiver-stage-chip").count()) === 4 && (await page.locator(".receiver-preview-caption").innerText()).includes("当前图片 · 360×360"), `thumbs=${await page.locator(".receiver-current-thumb").count()} chips=${await page.locator(".receiver-stage-chip").count()} caption=${await page.locator(".receiver-preview-caption").innerText()}`);
  const autoCardPlacement = await page.locator(".device-info-card .hero-auto-card").boundingBox();
  const statPlacement = await page.locator(".device-info-card .stat-grid").boundingBox();
  const heroActionPlacement = await page.locator(".device-info-card .di-actions").boundingBox();
  check("自动切换调整卡位于DPI回报率静默高度下方且不重复出现在下半区", Boolean(autoCardPlacement && statPlacement && heroActionPlacement && autoCardPlacement.y >= statPlacement.y + statPlacement.height && heroActionPlacement.y >= autoCardPlacement.y + autoCardPlacement.height && (await page.locator(".device-lower-grid .auto-status-card").count()) === 0), JSON.stringify({ statPlacement, autoCardPlacement, heroActionPlacement }));
  const officialBlack = await sourceHash("public/models/wlx-huan/3.png");
  check("HUAN 曜黑使用官方 WLX_HUAN 渲染而非花兽图片", officialBlack === "dbc120b666de7b1851d7eaceb8e512cf474facd0575d060c5e7fe3b446cc849e" && (await sourceHash("public/brand/huan-black.png")) === officialBlack);
  const artworkManifest = JSON.parse(await readFile("public/models/SOURCES.json", "utf8"));
  let artworkHashesOk = artworkManifest.assets.length === 34;
  for (const asset of artworkManifest.assets) {
    if ((await sourceHash(`public/${asset.publicPath}`)) !== asset.sha256) artworkHashesOk = false;
  }
  check("11 个官方 UI 素材组共 34 张型号图片逐字节保留并校验", artworkHashesOk);
  await page.locator('.ud-appearance-option', { hasText: "曜黑" }).click();
  await page.waitForTimeout(150);
  check("鼠标图案可切换为官方曜黑外观并持久化", (await page.locator(".device-visual").getAttribute("data-appearance")) === "black" && (await page.locator(".hero-mouse").getAttribute("src")).includes("huan-black") && (await page.evaluate(() => localStorage.getItem("huan-hub:device-appearance:huan"))) === "black");
  await page.locator('.ud-appearance-option', { hasText: "星粉" }).click();
  await page.waitForTimeout(120);
  check("鼠标图案可切回官方星粉外观", (await page.locator(".device-visual").getAttribute("data-appearance")) === "pink");
  await switchPill("影 YING").click(); await page.waitForTimeout(450);
  check("影 YING 显示自身官方图片而非通用占位", (await page.locator(".hero-mouse").getAttribute("src")).includes("/models/wl-ying/1.png") && (await page.locator(".ud-generic").count()) === 0);
  await page.locator('.ud-appearance-option').nth(1).click(); await page.waitForTimeout(120);
  check("非 HUAN 型号也可切换官方外观且按型号保存", (await page.locator(".hero-mouse").getAttribute("src")).includes("/models/wl-ying/2.png") && (await page.evaluate(() => localStorage.getItem("huan-hub:device-appearance:ying"))) === "2");
  await switchPill("幻 HUAN 8K").click(); await page.waitForTimeout(450);
  check("切回 HUAN 保持其独立外观选择", (await page.locator(".hero-mouse").getAttribute("src")).includes("huan-hero") && (await page.locator(".device-visual").getAttribute("data-appearance")) === "pink");
  check("配置小图标提供自定义入口", (await page.locator(".qp-icon-button").count()) === 3 && (await page.locator('.qp-icon-button[aria-label*="自定义"]').count()) === 3);

  await nav("配置");
  check("配置页取消重复大标题并将档位置于顶部", (await page.locator(".page-profiles .page-head").count()) === 0 && (await page.locator(".profile-top-tabs .profile-tab").count()) === 3);
  const tabBoxes = await page.locator(".profile-top-tabs .profile-tab").evaluateAll((nodes) => nodes.map((node) => { const r = node.getBoundingClientRect(); return { x: r.x, y: r.y, bottom: r.bottom }; }));
  const toolbarBox = await page.locator(".editor-toolbar").boundingBox();
  check("三个档位横向对齐并位于编辑区上方", tabBoxes.every((box) => Math.abs(box.y - tabBoxes[0].y) < 2) && tabBoxes[2].x > tabBoxes[1].x && toolbarBox && tabBoxes[0].bottom <= toolbarBox.y);
  await page.locator(".profile-top-tabs .profile-tab").nth(1).click();
  const switchedToSecond = await waitFor(async () => (await page.locator(".profile-top-tabs .profile-tab.is-selected").innerText()).includes("配置 2") && (await page.locator(".profile-top-tabs .profile-tab.is-selected").innerText()).includes("使用中"), 25, 100);
  check("点击左侧档位同步切换并回读当前使用配置", switchedToSecond, await page.locator(".profile-top-tabs .profile-tab.is-selected").innerText());
  await page.locator(".profile-top-tabs .profile-tab").first().click();
  await waitFor(async () => (await page.locator(".profile-top-tabs .profile-tab.is-selected").innerText()).includes("配置 1"), 25, 100);
  check("按键映射改为鼠标图与五个延伸控件", (await page.locator(".button-map-card .button-mouse-diagram img").count()) === 1 && (await page.locator(".button-map-card .button-hotspot").count()) === 5 && (await page.locator(".button-map-card .button-map-row").count()) === 5);
  const mapBox = await page.locator(".button-map-card").boundingBox();
  const dpiBox = await page.locator(".dpi-primary-card").boundingBox();
  check("按键映射在左、DPI与回报率在右且同一行", Boolean(mapBox && dpiBox && mapBox.x < dpiBox.x && Math.abs(mapBox.y - dpiBox.y) < 4), JSON.stringify({ mapBox, dpiBox }));
  const activeMarker = page.locator(".dpi-stage.is-active .stage-marker");
  const markerBox = await activeMarker.boundingBox();
  check("当前 DPI 阶段标记保持固定圆形且不含椭圆当前标签", Boolean(markerBox && Math.abs(markerBox.width - markerBox.height) < 1 && (await activeMarker.locator("i").count()) === 0 && !(await activeMarker.innerText()).includes("当前")) && (await activeMarker.getAttribute("aria-current")) === "true", JSON.stringify(markerBox));
  check("DPI 输入框不显示灵敏度文字标签", !(await page.locator(".dpi-primary-card").innerText()).includes("灵敏度") && (await page.locator(".dpi-primary-card .dpi-input > span").count()) === 0);
  const xyToggle = page.locator('.dpi-primary-card button[role="switch"][aria-label="独立 XY 轴灵敏度"]');
  await xyToggle.click(); await page.waitForTimeout(250);
  check("独立 XY 模式也仅用框内 X/Y 区分轴且无灵敏度标签", (await page.locator('.dpi-input.has-axis[data-axis="X"]').count()) >= 1 && (await page.locator('.dpi-input.has-axis[data-axis="Y"]').count()) >= 1 && !(await page.locator(".dpi-primary-card").innerText()).includes("灵敏度"));
  await xyToggle.click(); await page.waitForTimeout(250);
  const activeStageNumber = (await activeMarker.innerText()).trim();
  const activeColorInput = page.locator(`input[aria-label="第 ${activeStageNumber} 阶段指示灯色"]`);
  const originalStageColor = await activeColorInput.inputValue();
  const stageAccent = () => page.locator(".dpi-stage.is-active").evaluate((node) => node.style.getPropertyValue("--stage-accent").trim().toUpperCase());
  check("阶段框颜色取自对应阶段指示灯色", (await stageAccent()) === originalStageColor.toUpperCase(), `${await stageAccent()} vs ${originalStageColor}`);
  const tabsBeforeSave = await page.locator(".profile-top-tabs .profile-tab").evaluateAll((nodes) => nodes.map((node) => { const r = node.getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; }));
  const saveStatusWidth = (await page.locator(".profile-top-actions .profile-save-status").boundingBox())?.width ?? 0;
  await activeColorInput.fill("#ff8800");
  const accentUpdated = await waitFor(async () => (await stageAccent()) === "#FF8800", 25, 80);
  await page.waitForTimeout(240);
  const markerColor = accentUpdated ? await page.locator(".dpi-stage.is-active .stage-marker span").evaluate((node) => getComputedStyle(node).backgroundColor) : "";
  check("修改阶段指示灯色后当前阶段框与圆形标记同步变色", accentUpdated && markerColor === "rgb(255, 136, 0)", `${await stageAccent()} / ${markerColor}`);
  await waitFor(async () => (await page.locator(".profile-save-status.state-saved").count()) === 1, 25, 80);
  const tabsAfterSave = await page.locator(".profile-top-tabs .profile-tab").evaluateAll((nodes) => nodes.map((node) => { const r = node.getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; }));
  check("自动保存提示变化时三档控件位置尺寸保持稳定", saveStatusWidth >= 170 && JSON.stringify(tabsBeforeSave) === JSON.stringify(tabsAfterSave), JSON.stringify({ saveStatusWidth, tabsBeforeSave, tabsAfterSave }));
  await activeColorInput.fill(originalStageColor);
  await waitFor(async () => (await stageAccent()) === originalStageColor.toUpperCase(), 25, 80);
});

await step("auto-multi-device", async () => {
  await nav("自动切换");
  check("自动切换页显示三台设备运行卡", (await page.locator(".v2-runtime-card").count()) === 3, String(await page.locator(".v2-runtime-card").count()));
  check("场景规则列表有三条演示场景", (await page.locator(".v2-scene-row").count()) === 3, String(await page.locator(".v2-scene-row").count()));
  check("演示控制台可见", (await page.locator(".demo-console").count()) === 1);
  check("自动切换矩阵展示本地配置目标", (await page.locator(".v2-auto-page").innerText()).includes("本地配置 · 精准瞄准"));
  await shot("02-auto-idle.png");
  await page.locator('button[aria-label="打开自动切换快速开关"]').click();
  await page.waitForSelector('#ua-quick-switch-panel[role="dialog"]');
  const dockChoices = page.locator('.ua-dock-picker button[role="radio"]');
  check("自动切换提供可选开关的快速弹窗与四个停靠位置", (await dockChoices.count()) === 4 && (await page.locator('#ua-quick-switch-panel button[role="switch"]').count()) >= 2);
  await page.locator('.ua-dock-picker button[role="radio"]', { hasText: "左下" }).click();
  await page.waitForTimeout(120);
  check("快速开关弹窗停靠左下并保存位置", (await page.locator("#ua-quick-switch-panel").getAttribute("class")).includes("dock-bottom-left") && (await page.evaluate(() => localStorage.getItem("wlhub.auto.quick-dock"))) === "bottom-left");
  const quickSceneSwitch = page.locator('#ua-quick-switch-panel button[role="switch"][aria-label="快速启用场景 HuanDemo-Work.exe"]');
  check("快速弹窗包含逐条场景开关", (await quickSceneSwitch.count()) === 1 && (await quickSceneSwitch.getAttribute("aria-checked")) === "true");
  await quickSceneSwitch.click(); await page.waitForTimeout(250);
  check("快速弹窗可关闭单条场景", (await quickSceneSwitch.getAttribute("aria-checked")) === "false");
  await quickSceneSwitch.click(); await page.waitForTimeout(250);
  await page.locator('.ua-dock-picker button[role="radio"]', { hasText: "右上" }).click();
  await page.waitForTimeout(120);
  check("快速弹窗位置可切换到右上", (await page.locator("#ua-quick-switch-panel").getAttribute("class")).includes("dock-top-right"));
  await page.locator('button[aria-label="关闭快速开关"]').click();
  await page.waitForTimeout(160);
  check("快速开关弹窗可关闭", (await page.locator("#ua-quick-switch-panel").count()) === 0);
  await page.locator('select[aria-label="切换防抖时长"]').selectOption("200");
  await page.waitForTimeout(700);
  check("切换防抖可在界面调整", (await page.locator(".v2-auto-control").innerText()).includes("防抖 200 ms"), (await page.locator(".v2-auto-control").innerText()).replace(/\s+/g, " "));
  await page.locator(".demo-app-btn", { hasText: "HuanDemo-Work" }).click();
  await page.waitForTimeout(180);
  await shot("03-auto-candidate.png");
  const switched = await waitFor(async () => {
    const huan = await runtimeCard("幻 HUAN 8K").innerText();
    const ying = await runtimeCard("影 YING").innerText();
    const beast = await runtimeCard("花•兽 X").innerText();
    return huan.includes("板载 2") && ying.includes("板载 3") && beast.includes("本地 · 办公低延迟");
  }, 30, 140);
  check("同一应用三台设备切到各自目标", switched, [
    (await runtimeCard("幻 HUAN 8K").innerText()).replace(/\s+/g, " "),
    (await runtimeCard("影 YING").innerText()).replace(/\s+/g, " "),
    (await runtimeCard("花•兽 X").innerText()).replace(/\s+/g, " "),
  ].join(" || "));
  await page.waitForTimeout(350);
  await shot("04-auto-switched.png");
  const huanText = await runtimeCard("幻 HUAN 8K").innerText();
  check("幻使用板载配置 2 并记录自动切换", huanText.includes("板载 2") && huanText.includes("自动"), huanText.replace(/\s+/g, " "));
  const beastText = await runtimeCard("花•兽 X").innerText();
  check("花•兽 X 以本地软件配置代替额外板载槽", beastText.includes("本地 · 办公低延迟") && beastText.includes("办公低延迟"), beastText.replace(/\s+/g, " "));
  const workRow = page.locator(".v2-scene-row", { hasText: "HuanDemo-Work.exe" });
  const workText = await workRow.innerText();
  check("场景行展示每设备不同目标", workText.includes("幻 HUAN 8K") && workText.includes("配置 2") && workText.includes("影 YING") && workText.includes("配置 3") && workText.includes("本地配置 · 办公低延迟"), workText.replace(/\s+/g, " "));
  // Leaving the target app must undo every temporary override immediately,
  // including the local software overlay, instead of keeping a fallback.
  await page.locator(".demo-app-btn", { hasText: "非目标应用" }).click();
  const restoredByOther = await waitFor(async () => {
    const huan = await runtimeCard("幻 HUAN 8K").innerText();
    const ying = await runtimeCard("影 YING").innerText();
    const beast = await runtimeCard("花•兽 X").innerText();
    return huan.includes("板载 1") && ying.includes("板载 1") && beast.includes("板载 1") && !beast.includes("本地 · 办公低延迟") && huan.includes("原选择配置已生效") && beast.includes("已恢复原选择配置 1");
  }, 20, 100);
  check("切到非目标应用后三台设备恢复各自原配置并退出本地覆盖", restoredByOther, [
    (await runtimeCard("幻 HUAN 8K").innerText()).replace(/\s+/g, " "),
    (await runtimeCard("影 YING").innerText()).replace(/\s+/g, " "),
    (await runtimeCard("花•兽 X").innerText()).replace(/\s+/g, " "),
  ].join(" || "));
  await page.locator(".demo-app-btn", { hasText: "HuanDemo-Work" }).click();
  const reapplied = await waitFor(async () => {
    const huan = await runtimeCard("幻 HUAN 8K").innerText();
    const ying = await runtimeCard("影 YING").innerText();
    const beast = await runtimeCard("花•兽 X").innerText();
    return huan.includes("板载 2") && ying.includes("板载 3") && beast.includes("本地 · 办公低延迟") && beast.includes("自动");
  }, 30, 140);
  check("重新进入目标应用再次应用临时配置", reapplied);
  await page.locator(".demo-app-btn", { hasText: "释放前台模拟" }).click();
  const restoredOnRelease = await waitFor(async () => {
    const huan = await runtimeCard("幻 HUAN 8K").innerText();
    const ying = await runtimeCard("影 YING").innerText();
    const beast = await runtimeCard("花•兽 X").innerText();
    return huan.includes("板载 1") && ying.includes("板载 1") && beast.includes("板载 1") && !beast.includes("本地 · 办公低延迟") && huan.includes("已恢复原选择配置 1");
  }, 20, 100);
  check("释放前台模拟后也恢复原配置而不是停留在最后一次自动目标", restoredOnRelease, (await runtimeCard("幻 HUAN 8K").innerText()).replace(/\s+/g, " "));
  await page.locator(".demo-app-btn", { hasText: "HuanDemo-Work" }).click();
  const activeForManual = await waitFor(async () => {
    const huan = await runtimeCard("幻 HUAN 8K").innerText();
    const ying = await runtimeCard("影 YING").innerText();
    const beast = await runtimeCard("花•兽 X").innerText();
    return huan.includes("板载 2") && ying.includes("板载 3") && beast.includes("本地 · 办公低延迟");
  }, 30, 140);
  check("退出再进入后可继续正常自动切换", activeForManual);
});

await step("manual-override-per-device", async () => {
  await nav("设备");
  await page.locator(".dock-slot", { hasText: "配置 3" }).click();
  await page.waitForTimeout(550);
  check("手动切换只改幻到配置 3", (await page.locator(".hero-profile-badge").innerText()).includes("配置 3"), await page.locator(".hero-profile-badge").innerText());
  await nav("自动切换");
  const huanHeld = await runtimeCard("幻 HUAN 8K").innerText();
  const yingHeld = await runtimeCard("影 YING").innerText();
  const beastHeld = await runtimeCard("花•兽 X").innerText();
  check("幻进入本设备手动保持", huanHeld.includes("板载 3") && huanHeld.includes("手动保持"), huanHeld.replace(/\s+/g, " "));
  check("手动保持不影响影的自动目标", yingHeld.includes("板载 3") && !yingHeld.includes("手动保持"), yingHeld.replace(/\s+/g, " "));
  check("手动保持不影响花•兽 X 本地配置", beastHeld.includes("本地 · 办公低延迟") && !beastHeld.includes("手动保持"), beastHeld.replace(/\s+/g, " "));
  await shot("05-device-manual-hold.png");
  await page.locator(".demo-app-btn", { hasText: "HuanDemo-Game" }).click();
  const resumed = await waitFor(async () => {
    const huan = await runtimeCard("幻 HUAN 8K").innerText();
    const ying = await runtimeCard("影 YING").innerText();
    const beast = await runtimeCard("花•兽 X").innerText();
    return huan.includes("板载 1") && ying.includes("板载 3") && beast.includes("本地 · 精准瞄准");
  }, 30, 140);
  check("切换到新应用后手动保持解除并恢复各自场景目标", resumed, [
    (await runtimeCard("幻 HUAN 8K").innerText()).replace(/\s+/g, " "),
    (await runtimeCard("影 YING").innerText()).replace(/\s+/g, " "),
    (await runtimeCard("花•兽 X").innerText()).replace(/\s+/g, " "),
  ].join(" || "));
  await page.waitForTimeout(420);
});

await step("device-switch-and-local-profile", async () => {
  await switchPill("影 YING").click();
  await page.waitForTimeout(750);
  check("切换器切到影 YING", (await page.locator(".device-switch-pill.is-active").innerText()).includes("影 YING"));
  check("当前设备选中影 YING", (await page.locator(".v2-auto-status").innerText()).includes("当前选中设备 · 影 YING"));
  const localPanel = page.locator(".v2-local-panel");
  check("本地软件配置按设备显示", (await localPanel.innerText()).includes("影音柔光") && !(await localPanel.innerText()).includes("办公低延迟"), (await localPanel.innerText()).replace(/\s+/g, " "));
  await page.locator('input[aria-label="本地配置名称"]').fill("测试影音");
  await page.locator(".v2-local-create .btn", { hasText: "存当前配置" }).click();
  await page.waitForTimeout(750);
  const localRow = page.locator(".v2-local-row", { hasText: "测试影音" });
  check("当前配置可保存为本地软件配置", (await localRow.count()) === 1 && (await localPanel.innerText()).includes("测试影音"), (await localPanel.innerText()).replace(/\s+/g, " "));
  await shot("06-local-profiles.png");
  await localRow.locator('button[aria-label^="删除本地配置"]').click();
  await page.waitForSelector(".modal-card");
  await page.locator(".modal-foot .btn", { hasText: "删除本地配置" }).click();
  await page.waitForTimeout(700);
  check("未被引用的本地配置可删除", (await page.locator(".v2-local-row", { hasText: "测试影音" }).count()) === 0);
});

await step("scene-dialog-matrix", async () => {
  await page.locator(".page-actions .btn", { hasText: "新增场景" }).click();
  await page.waitForSelector(".modal-card");
  await page.waitForTimeout(320);
  const dialog = page.locator(".modal-card");
  check("场景弹窗标题正确", (await dialog.innerText()).includes("新增应用场景"));
  check("场景弹窗展示运行应用", (await dialog.locator(".app-pick").count()) >= 3, String(await dialog.locator(".app-pick").count()));
  check("场景弹窗列出三台设备目标行", (await dialog.locator(".scene-target-row").count()) === 3);
  const processField = dialog.locator('input[placeholder^="例如 VALORANT"]');
  await processField.fill("HuanDemo-Browser.exe");
  const processInner = await processField.evaluate((node) => { const s = getComputedStyle(node); return { border: s.borderTopWidth, shadow: s.boxShadow, background: s.backgroundColor, radius: s.borderTopLeftRadius }; });
  const processOuter = await dialog.locator(".rule-form .input-with-icon").evaluate((node) => { const s = getComputedStyle(node); return { border: s.borderTopWidth, shadow: s.boxShadow }; });
  check("自动切换场景输入框只绘制一层边框和焦点环", processInner.border === "0px" && processInner.shadow === "none" && processInner.background === "rgba(0, 0, 0, 0)" && processOuter.border === "1px" && processOuter.shadow !== "none", JSON.stringify({ processInner, processOuter }));
  await dialog.locator('input[placeholder^="同一程序按项目"]').fill("项目A");
  await dialog.locator('input[placeholder^="例如：修图时"]').fill("Playwright 多设备场景");
  await dialog.locator('select[aria-label="幻 HUAN 8K 的目标配置"]').selectOption("onboard:2");
  await dialog.locator('select[aria-label="影 YING 的目标配置"]').selectOption("local:local-demo-ying-movie");
  await dialog.locator('select[aria-label="花•兽 X 的目标配置"]').selectOption("onboard:1");
  await page.waitForTimeout(150);
  await shot("10-rule-dialog.png");
  await dialog.locator(".modal-body").evaluate((element) => { element.scrollTop = element.scrollHeight; });
  await page.waitForTimeout(180);
  await shot("10b-rule-dialog-targets.png");
  await dialog.locator(".modal-foot .btn", { hasText: "创建场景" }).click();
  await page.waitForTimeout(900);
  const scenes = page.locator(".v2-scene-row");
  check("新的每设备场景已加入列表", (await scenes.count()) === 4, String(await scenes.count()));
  let newRow = page.locator(".v2-scene-row", { hasText: "HuanDemo-Browser.exe" });
  const rowText = await newRow.innerText();
  check("新场景按设备显示不同目标", rowText.includes("幻 HUAN 8K") && rowText.includes("配置 2") && rowText.includes("影 YING") && rowText.includes("本地配置 · 影音柔光") && rowText.includes("花•兽 X") && rowText.includes("配置 1"), rowText.replace(/\s+/g, " "));
  check("新场景包含标题过滤和备注", rowText.includes("项目A") && rowText.includes("Playwright 多设备场景"), rowText.replace(/\s+/g, " "));
  await shot("16-scene-matrix.png");
  await newRow.locator('[role="switch"]').click();
  await page.waitForTimeout(550);
  check("场景可停用", (await newRow.getAttribute("class"))?.includes("is-disabled"));
  await newRow.locator('[role="switch"]').click();
  await page.waitForTimeout(550);
  check("场景可重新启用", !(await newRow.getAttribute("class"))?.includes("is-disabled"));
  await newRow.locator('button[aria-label="上移场景"]').click();
  await page.waitForTimeout(650);
  const names = await page.locator(".v2-scene-row .rule-process").allInnerTexts();
  check("场景上移后优先级改变", names.findIndex((name) => name.includes("HuanDemo-Browser.exe")) === 2, names.join(" | "));
  newRow = page.locator(".v2-scene-row", { hasText: "HuanDemo-Browser.exe" });
  await newRow.locator('button[aria-label="删除场景"]').click();
  await page.waitForSelector(".modal-card");
  await page.locator(".modal-foot .btn", { hasText: "删除场景" }).click();
  await page.waitForTimeout(750);
  check("新场景删除成功", (await page.locator(".v2-scene-row").count()) === 3);
  check("被删除场景不再出现", (await page.locator(".v2-scene-row", { hasText: "HuanDemo-Browser.exe" }).count()) === 0);
});

await step("profile-editor", async () => {
  await switchPill("幻 HUAN 8K").click();
  await page.waitForTimeout(700);
  await nav("配置");
  check("配置中心显示三档侧栏", (await page.locator(".profile-tab").count()) === 3);
  check("DPI 六个阶段输入框", (await page.locator(".dpi-stage").count()) === 6);
  check("板载配置名从设备读取", (await page.locator('input[aria-label="板载配置名称"]').inputValue()) === "配置 1", await page.locator('input[aria-label="板载配置名称"]').inputValue());
  check("六个 DPI 阶段色表控件", (await page.locator('input[type="color"][aria-label*="阶段指示灯色"]').count()) === 6);
  check("滚轮红色快捷预设使用官方纯红而非偏粉旧色值", (await page.locator(".light-color").first().getAttribute("title")) === "#FF0000", String(await page.locator(".light-color").first().getAttribute("title")));
  await shot("08-profiles-initial.png");
  await page.locator('input[aria-label="板载配置名称"]').fill("竞技主配置");
  await page.locator('input[type="color"][aria-label="第 1 阶段指示灯色"]').evaluate((element, value) => {
    const input = element;
    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
    setter.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.dispatchEvent(new Event("change", { bubbles: true }));
  }, "#112233");
  await page.locator(".polling-segmented .segment", { hasText: "8K" }).click();
  await page.locator(".toggle-tile", { hasText: "直线修正" }).locator(".switch").click();
  await page.locator(".lighting-row .segment", { hasText: "呼吸" }).click();
  await page.locator('.light-color[title="#FF00D0"]').click();
  check("按键映射面板显示五个物理按键", (await page.locator(".button-map-row").count()) === 5);
  check("默认后退侧键映射为鼠标后退", (await page.locator('[aria-label="按键 4 功能类型"]').inputValue()) === "mouseButton" && (await page.locator('[aria-label="按键 4 鼠标功能"]').inputValue()) === "4");
  await page.locator('[aria-label="按键 4 功能类型"]').selectOption("keyboard");
  await page.locator('[aria-label="按键 4 修饰键 Ctrl"]').check();
  await page.locator('[aria-label="按键 4 键盘键码"]').selectOption("6");
  await page.locator('[aria-label="按键 5 功能类型"]').selectOption("macro");
  await page.locator('[aria-label="按键 5 宏绑定模式"]').selectOption("1");
  await page.locator('[aria-label="按键 5 宏槽位"]').selectOption("2");
  await page.locator('[aria-label="按键 5 宏循环次数"]').selectOption("3");
  check("按键映射改为键盘 Ctrl+C", (await page.locator('[aria-label="按键 4 功能类型"]').inputValue()) === "keyboard" && (await page.locator('[aria-label="按键 4 修饰键 Ctrl"]').isChecked()) && (await page.locator('[aria-label="按键 4 键盘键码"]').inputValue()) === "6");
  check("前进侧键绑定宏 I 槽位 2 循环 3 次", (await page.locator('[aria-label="按键 5 功能类型"]').inputValue()) === "macro" && (await page.locator('[aria-label="按键 5 宏绑定模式"]').inputValue()) === "1" && (await page.locator('[aria-label="按键 5 宏槽位"]').inputValue()) === "2" && (await page.locator('[aria-label="按键 5 宏循环次数"]').inputValue()) === "3");
  check("配置页已移除手动保存按钮", (await page.locator(".page-actions .btn", { hasText: "保存并应用" }).count()) === 0 && (await page.locator(".editor-toolbar-actions .btn", { hasText: "保存到设备" }).count()) === 0);
  check("修改后无需点击保存即进入自动保存队列", ((await page.locator(".profile-save-status").innerText()).includes("自动保存") || (await page.locator(".profile-save-status").innerText()).includes("写入设备并回读")), await page.locator(".profile-save-status").innerText());
  await shot("07-profiles-edited.png");
  const autoSaved = await waitFor(async () => (await page.locator(".profile-save-status.state-saved").count()) === 1, 50, 100);
  check("停止输入后自动写入设备并回读成功", autoSaved && (await page.locator(".profile-save-status").innerText()).includes("已自动保存"), await page.locator(".profile-save-status").innerText());
  check("板载名称保存后保留在设备快照", (await page.locator('input[aria-label="板载配置名称"]').inputValue()) === "竞技主配置", await page.locator('input[aria-label="板载配置名称"]').inputValue());
  check("DPI 阶段颜色保存后回读", (await page.locator('input[type="color"][aria-label="第 1 阶段指示灯色"]').inputValue()) === "#112233", await page.locator('input[type="color"][aria-label="第 1 阶段指示灯色"]').inputValue());
  check("按键映射保存后回读为键盘 Ctrl+C", (await page.locator('[aria-label="按键 4 功能类型"]').inputValue()) === "keyboard" && (await page.locator('[aria-label="按键 4 修饰键 Ctrl"]').isChecked()) && (await page.locator('[aria-label="按键 4 键盘键码"]').inputValue()) === "6", `kind=${await page.locator('[aria-label="按键 4 功能类型"]').inputValue()} ctrl=${await page.locator('[aria-label="按键 4 修饰键 Ctrl"]').isChecked()} key=${await page.locator('[aria-label="按键 4 键盘键码"]').inputValue()}`);
  check("宏绑定保存后回读为宏 I 槽位 2 循环 3 次", (await page.locator('[aria-label="按键 5 功能类型"]').inputValue()) === "macro" && (await page.locator('[aria-label="按键 5 宏绑定模式"]').inputValue()) === "1" && (await page.locator('[aria-label="按键 5 宏槽位"]').inputValue()) === "2" && (await page.locator('[aria-label="按键 5 宏循环次数"]').inputValue()) === "3");
  await page.locator(".editor-toolbar").scrollIntoViewIfNeeded();
  await page.waitForTimeout(200);
  await shot("09-profiles-saved.png");
  await page.locator(".button-map-card").scrollIntoViewIfNeeded();
  await page.waitForTimeout(220);
  await shot("18-button-mapping.png");
  // A pending debounce must be flushed before leaving the page.
  await page.locator(".polling-segmented .segment", { hasText: "4K" }).click();
  await page.locator(".nav-item", { hasText: "设备" }).click();
  await page.waitForSelector(".page-device");
  await page.locator(".nav-item", { hasText: "配置" }).click();
  await page.waitForSelector(".page-profiles");
  await page.waitForTimeout(180);
  check("修改后立即离开配置页会先冲刷保存并在返回后保留", (await page.locator(".polling-segmented .segment.is-active").innerText()).includes("4K"), await page.locator(".polling-segmented .segment.is-active").innerText());
  await page.locator(".editor-toolbar-actions .btn", { hasText: "恢复默认" }).click();
  await page.waitForSelector(".modal-card");
  await page.locator(".modal-foot .btn", { hasText: "恢复默认" }).click();
  await page.waitForTimeout(950);
  check("恢复默认后板载名称回到设备默认值", (await page.locator('input[aria-label="板载配置名称"]').inputValue()) === "配置 1", await page.locator('input[aria-label="板载配置名称"]').inputValue());
  check("恢复默认后 DPI 阶段色表回到默认", (await page.locator('input[type="color"][aria-label="第 1 阶段指示灯色"]').inputValue()).toLowerCase() === "#ff0000", await page.locator('input[type="color"][aria-label="第 1 阶段指示灯色"]').inputValue());
  check("恢复默认后未保存标记清除", (await page.locator(".dirty-chip").count()) === 0);
  check("恢复默认后按键映射回到鼠标后退", (await page.locator('[aria-label="按键 4 功能类型"]').inputValue()) === "mouseButton" && (await page.locator('[aria-label="按键 4 鼠标功能"]').inputValue()) === "4", `kind=${await page.locator('[aria-label="按键 4 功能类型"]').inputValue()} code=${await page.locator('[aria-label="按键 4 鼠标功能"]').inputValue()}`);
  check("恢复默认后前进侧键回到鼠标前进", (await page.locator('[aria-label="按键 5 功能类型"]').inputValue()) === "mouseButton" && (await page.locator('[aria-label="按键 5 鼠标功能"]').inputValue()) === "5");
  check("恢复默认提示出现", (await page.locator(".toast").allInnerTexts()).join(" ").includes("恢复默认"), (await page.locator(".toast").allInnerTexts()).join(" | "));
  await shot("17-profile-reset.png");
  await page.locator(".macro-editor-card").scrollIntoViewIfNeeded();
  await page.waitForTimeout(250);
  check("宏编辑器显示四个独立宏槽", (await page.locator(".macro-slot-tab").count()) === 4);
  // Official-style window recorder: keyboard, modifiers, five mouse buttons,
  // wheel, delay strategy, stop/cancel, save and draft restore.
  await page.locator(".macro-slot-tab", { hasText: "宏 1" }).click();
  await page.locator('select[aria-label="录制延迟方式"]').selectOption("fixed");
  await page.locator('input[aria-label="录制固定延迟"]').fill("25");
  await page.locator(".macro-recorder-controls .btn", { hasText: "开始录制" }).click();
  await page.waitForTimeout(120);
  check("开始录制后显示录制状态并禁用其他编辑控件", (await page.locator(".macro-recorder-bar.is-recording").count()) === 1 && (await page.locator('input[aria-label="宏名称"]').inputValue()) === "录制宏1" && await page.locator(".macro-add-row .btn", { hasText: "添加按键" }).isDisabled() && await page.locator(".macro-actions .btn", { hasText: "保存宏" }).isDisabled());
  await page.keyboard.down("Control");
  await page.keyboard.down("a");
  await page.keyboard.up("a");
  await page.keyboard.up("Control");
  const recordHead = await page.locator(".macro-editor-card .edit-card-head").boundingBox();
  const recordX = Math.round(recordHead.x + Math.min(220, recordHead.width / 2));
  const recordY = Math.round(recordHead.y + recordHead.height / 2);
  await page.mouse.move(recordX, recordY);
  await page.mouse.down({ button: "left" });
  await page.mouse.up({ button: "left" });
  await page.mouse.down({ button: "right" });
  await page.mouse.up({ button: "right" });
  await page.mouse.down({ button: "middle" });
  await page.mouse.up({ button: "middle" });
  await page.mouse.wheel(0, 120);
  await page.mouse.wheel(0, -120);
  await page.evaluate(() => {
    const target = document.querySelector(".macro-editor-card .edit-card-head");
    if (!target) return;
    for (const button of [3, 4]) {
      target.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button }));
      target.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, button }));
    }
  });
  await page.waitForTimeout(120);
  await page.locator(".macro-recorder-controls .btn", { hasText: "停止录制" }).click();
  await page.waitForTimeout(180);
  const recordedRows = await page.locator(".macro-step-row").count();
  const recordedTexts = await page.locator(".macro-step-row").allInnerTexts();
  const recordedDelays = await page.locator('input[aria-label$="延时"]').evaluateAll((nodes) => nodes.map((node) => node.value));
  check("宏录制捕获修饰键+键盘+五鼠标键+滚轮共31步", recordedRows === 31 && recordedTexts[0].includes("修饰键按下 · 左 Ctrl") && recordedTexts[2].includes("按键按下") && recordedTexts[8].includes("鼠标按下 · 左键") && recordedTexts[12].includes("鼠标按下 · 右键") && recordedTexts[16].includes("鼠标按下 · 中键") && recordedTexts[20].includes("滚轮下滚") && recordedTexts[22].includes("滚轮上滚") && recordedTexts[24].includes("鼠标按下 · 后退侧键") && recordedTexts[28].includes("鼠标按下 · 前进侧键") && recordedTexts[30].includes("鼠标松开 · 前进侧键"), `rows=${recordedRows} sample=${recordedTexts.filter((_, i) => [0,2,8,12,16,20,22,24,28,30].includes(i)).join(" | ")}`);
  check("录制固定延迟策略生成15个25ms延时", recordedDelays.length === 15 && recordedDelays.every((value) => value === "25"), recordedDelays.join(","));
  check("停止录制按钮点击未写入额外鼠标事件且保存已可用", recordedRows === 31 && !(await page.locator(".macro-recorder-bar.is-recording").count()) && !(await page.locator(".macro-actions .btn", { hasText: "保存宏" }).isDisabled()));
  await shot("23c-macro-recording.png");
  await page.locator(".macro-actions .btn", { hasText: "保存宏" }).click();
  await page.waitForTimeout(1100);
  check("录制的31步宏保存回读为62字节", (await page.locator(".macro-step-row").count()) === 31 && (await page.locator(".macro-slot-tab", { hasText: "宏 1" }).innerText()).includes("录制宏1") && (await page.locator(".macro-slot-tab", { hasText: "宏 1" }).innerText()).includes("62 字节"), (await page.locator(".macro-slot-tab", { hasText: "宏 1" }).innerText()).replace(/\n/g, " | "));
  await page.locator(".macro-recorder-controls .btn", { hasText: "开始录制" }).click();
  await page.waitForTimeout(100);
  await page.keyboard.press("b");
  await page.waitForTimeout(100);
  await page.locator(".macro-recorder-controls .btn", { hasText: "取消录制" }).click();
  await page.waitForTimeout(180);
  check("取消录制恢复原草稿且不标记未保存", (await page.locator(".macro-step-row").count()) === 31 && (await page.locator('input[aria-label="宏名称"]').inputValue()) === "录制宏1" && (await page.locator(".macro-actions .btn", { hasText: "保存宏" }).isDisabled()));
  await page.locator('select[aria-label="录制延迟方式"]').selectOption("none");
  await page.locator(".macro-recorder-controls .btn", { hasText: "开始录制" }).click();
  await page.waitForTimeout(100);
  await page.keyboard.press("b");
  await page.waitForTimeout(80);
  await page.locator(".macro-recorder-controls .btn", { hasText: "停止录制" }).click();
  await page.waitForTimeout(160);
  check("不记录延迟模式只生成B按下与松开两步", (await page.locator(".macro-step-row").count()) === 2 && (await page.locator(".macro-step-row").first().innerText()).includes("按键按下") && (await page.locator(".macro-step-row").last().innerText()).includes("按键松开") && (await page.locator('select[aria-label="宏步骤 1 键码"]').inputValue()) === "5");
  await page.locator(".macro-actions .btn", { hasText: "还原修改" }).click();
  await page.waitForTimeout(150);
  check("还原修改可丢弃临时无延迟录制草稿", (await page.locator(".macro-step-row").count()) === 31 && (await page.locator(".macro-slot-tab", { hasText: "宏 1" }).innerText()).includes("62 字节"));
  await page.locator(".macro-actions .btn", { hasText: "删除宏" }).click();
  await page.waitForSelector(".modal-card");
  await page.locator(".modal-foot .btn", { hasText: "删除宏" }).click();
  await page.waitForTimeout(1100);
  check("录制验证宏可删除并回读为空", (await page.locator(".macro-slot-tab", { hasText: "宏 1" }).innerText()).includes("空槽") && (await page.locator(".macro-step-row").count()) === 0);
  await page.locator('select[aria-label="录制延迟方式"]').selectOption("fixed");
  await page.locator('input[aria-label="录制固定延迟"]').fill("200");
  await page.locator(".macro-slot-tab", { hasText: "宏 4" }).click();
  await page.locator('input[aria-label="宏名称"]').fill("办公宏");
  await page.locator('select[aria-label="要添加的宏按键"]').selectOption("6");
  await page.locator(".macro-add-row .btn", { hasText: "添加按键" }).click();
  await page.locator(".macro-add-row .btn", { hasText: "添加延时" }).click();
  await page.locator(".macro-add-row .btn", { hasText: "添加滚轮上滚" }).click();
  await page.locator('select[aria-label="要添加的宏鼠标键"]').selectOption("left");
  await page.locator(".macro-add-row .btn", { hasText: "添加鼠标按下" }).click();
  await page.locator(".macro-add-row .btn", { hasText: "添加鼠标松开" }).click();
  check("宏事件列表包含键盘/延时/滚轮/鼠标六步", (await page.locator(".macro-step-row").count()) === 6 && (await page.locator('input[aria-label="宏步骤 3 延时"]').inputValue()) === "200" && (await page.locator('[data-step-index="4"]').innerText()).includes("滚轮上滚") && (await page.locator('[data-step-index="5"]').innerText()).includes("鼠标按下") && (await page.locator('[data-step-index="6"]').innerText()).includes("鼠标松开"), `rows=${await page.locator(".macro-step-row").count()} step5=${await page.locator('[data-step-index="5"]').innerText()} step6=${await page.locator('[data-step-index="6"]').innerText()}`);
  await shot("22-macro-editor.png");
  await page.locator(".macro-actions .btn", { hasText: "保存宏" }).click();
  await page.waitForTimeout(1100);
  check("宏保存后名称与步骤回读", (await page.locator('input[aria-label="宏名称"]').inputValue()) === "办公宏" && (await page.locator(".macro-step-row").count()) === 6 && (await page.locator('select[aria-label="宏步骤 1 键码"]').inputValue()) === "6");
  check("宏槽 4 标签显示名称与字节数", (await page.locator(".macro-slot-tab", { hasText: "宏 4" }).innerText()).includes("办公宏") && (await page.locator(".macro-slot-tab", { hasText: "宏 4" }).innerText()).includes("12 字节"), (await page.locator(".macro-slot-tab", { hasText: "宏 4" }).innerText()).replace(/\n/g, " | "));
  await page.locator(".macro-slot-tab", { hasText: "宏 1" }).click();
  check("切换到空宏槽时编辑器清空", (await page.locator('input[aria-label="宏名称"]').inputValue()) === "" && (await page.locator(".macro-step-row").count()) === 0);
  await page.locator(".macro-slot-tab", { hasText: "宏 4" }).click();
  check("切回宏槽 4 重新读取已保存事件", (await page.locator(".macro-step-row").count()) === 6 && ((await page.locator(".toast").allInnerTexts()).join(" ").includes("已保存并通过回读校验")));
  await shot("23-macro-multi-slot.png");
  await page.locator('select[aria-label="要添加的宏修饰键"]').selectOption("16");
  await page.locator(".macro-add-row .btn", { hasText: "按下修饰键" }).click();
  await page.locator(".macro-add-row .btn", { hasText: "松开修饰键" }).click();
  check("宏编辑器可添加右 Ctrl 修饰键按下与松开（opcode 9/10）", (await page.locator(".macro-step-row").count()) === 8 && (await page.locator('[data-step-index="7"]').innerText()).includes("修饰键按下 · 右 Ctrl") && (await page.locator('[data-step-index="7"]').innerText()).includes("操作码 9") && (await page.locator('[data-step-index="8"]').innerText()).includes("操作码 10"), `${await page.locator('[data-step-index="7"]').innerText()} | ${await page.locator('[data-step-index="8"]').innerText()}`);
  await page.locator(".macro-actions .btn", { hasText: "保存宏" }).click();
  await page.waitForTimeout(1100);
  check("含修饰键的宏保存后回读为 8 步 16 字节", (await page.locator(".macro-step-row").count()) === 8 && (await page.locator(".macro-slot-tab", { hasText: "宏 4" }).innerText()).includes("16 字节"), (await page.locator(".macro-slot-tab", { hasText: "宏 4" }).innerText()).replace(/\n/g, " | "));
  await shot("23b-macro-modifier.png");
  await page.locator(".macro-actions .btn", { hasText: "删除宏" }).click();
  await page.waitForSelector(".modal-card");
  await page.locator(".modal-foot .btn", { hasText: "删除宏" }).click();
  await page.waitForTimeout(1100);
  check("删除宏后槽位回读为空", (await page.locator(".macro-slot-tab", { hasText: "宏 4" }).innerText()).includes("空槽") && (await page.locator('input[aria-label="宏名称"]').inputValue()) === "" && (await page.locator(".macro-step-row").count()) === 0, (await page.locator(".macro-slot-tab", { hasText: "宏 4" }).innerText()).replace(/\n/g, " | "));
  await switchPill("影 YING").click();
  await page.waitForTimeout(900);
  const yingLightModes = (await page.locator(".lighting-row .segment").allInnerTexts()).map((text) => text.trim());
  check("影 YING 灯效按官方能力显示频谱与波浪", yingLightModes.includes("频谱") && yingLightModes.includes("波浪") && yingLightModes.includes("常亮") && yingLightModes.includes("呼吸") && !yingLightModes.includes("电量指示"), yingLightModes.join(" / "));
  await page.locator(".lighting-row .segment", { hasText: "波浪" }).click();
  await page.waitForTimeout(220);
  await page.locator(".lighting-card, .edit-card", { hasText: "滚轮灯效" }).first().scrollIntoViewIfNeeded().catch(() => {});
  await shot("24-ying-wave-effects.png");
  const yingWaveSaved = await waitFor(async () => (await page.locator(".profile-save-status.state-saved").count()) === 1, 50, 100);
  check("影 YING 波浪效果无需手动保存即可回读", yingWaveSaved && (await page.locator(".lighting-row .segment.is-active").innerText()).includes("波浪"), await page.locator(".profile-save-status").innerText());
  await switchPill("幻 HUAN 8K").click();
  await page.waitForTimeout(900);
  const huanLightModes = (await page.locator(".lighting-row .segment").allInnerTexts()).map((text) => text.trim());
  check("幻 HUAN 灯效仍只开放验证过的常亮/呼吸/关闭", huanLightModes.includes("常亮") && huanLightModes.includes("呼吸") && huanLightModes.includes("关闭") && !huanLightModes.includes("频谱") && !huanLightModes.includes("波浪") && !huanLightModes.includes("电量指示"), huanLightModes.join(" / "));
});

await step("meta-dialog", async () => {
  await page.locator(".profile-top-actions .btn", { hasText: "自定义外观" }).click();
  await page.waitForSelector(".modal-card");
  check("外观弹窗包含三档标签", (await page.locator(".meta-tab").count()) === 3);
  await page.locator(".modal-head .icon-btn").click();
  await page.waitForTimeout(220);
});

await step("activity", async () => {
  await nav("活动");
  check("活动页显示多设备自动切换记录", (await page.locator(".timeline-row").count()) >= 4, String(await page.locator(".timeline-row").count()));
  check("活动页统计卡片", (await page.locator(".activity-summary").count()) === 3);
  await shot("11-activity.png");
});

await step("settings", async () => {
  await nav("设置");
  check("设置页显示导入导出", (await page.locator(".data-action-row .btn").count()) === 2);
  check("设置页只在设置中展示设备备份", (await page.locator(".backup-card").count()) === 1 && (await page.locator(".backup-policy").innerText()).includes("最多 3 份"));
  check("正式设置页已移除演示模式入口", (await page.locator('button[role="switch"][aria-label="演示模式"]').count()) === 0 && (await page.locator(".mode-card").count()) === 0);
  check("设置页保留官方 HUB / 固件升级入口", (await page.locator(".official-hub-card").count()) === 1 && (await page.locator('.official-hub-actions .btn').allInnerTexts()).join(" ").includes("启动官方 HUB"));
  await page.locator(".official-hub-actions .btn", { hasText: "自动检测" }).click();
  await page.waitForTimeout(350);
  check("自动检测填入官方 HUB 路径", (await page.locator('input[aria-label="官方 HUB 可执行文件路径"]').inputValue()) === "C:\\Program Files\\HUAN-HUB\\HUAN-HUB.exe", await page.locator('input[aria-label="官方 HUB 可执行文件路径"]').inputValue());
  await page.locator(".official-hub-actions .btn", { hasText: "保存" }).click();
  await page.waitForTimeout(400);
  check("官方 HUB 路径保存成功", (await page.locator(".toast").allInnerTexts()).join(" ").includes("路径已保存"), (await page.locator(".toast").allInnerTexts()).join(" | "));
  await page.locator(".official-hub-actions .btn", { hasText: "启动官方 HUB" }).click();
  await page.waitForTimeout(450);
  check("启动官方 HUB 返回成功提示", (await page.locator(".toast").allInnerTexts()).join(" ").includes("已启动官方 HUB"), (await page.locator(".toast").allInnerTexts()).join(" | "));
  check("接收器设置不再出现在设置页", (await page.locator(".receiver-user-card").count()) === 0);
  await shot("12-settings.png");
  await nav("设备");
  await page.waitForSelector(".receiver-user-card");
  check("接收器屏幕与麦克风流到我的设备并标明三档共用", (await page.locator(".receiver-user-card").innerText()).includes("三档配置共用"));
  const lcdSwitch = page.locator('button[role="switch"][aria-label="接收器屏幕显示"]');
  const micSwitch = page.locator('button[role="switch"][aria-label="接收器麦克风"]');
  check("HUAN 显示接收器屏幕与麦克风开关", (await lcdSwitch.count()) === 1 && (await micSwitch.count()) === 1 && (await lcdSwitch.getAttribute("aria-checked")) === "true" && (await micSwitch.getAttribute("aria-checked")) === "true");
  await lcdSwitch.click(); await page.waitForTimeout(300);
  check("接收器屏幕状态可关闭且不影响麦克风", (await lcdSwitch.getAttribute("aria-checked")) === "false" && (await micSwitch.getAttribute("aria-checked")) === "true");
  await lcdSwitch.click(); await page.waitForTimeout(300);
  await micSwitch.click(); await page.waitForTimeout(300);
  check("接收器麦克风状态可关闭并独立恢复", (await micSwitch.getAttribute("aria-checked")) === "false" && (await lcdSwitch.getAttribute("aria-checked")) === "true");
  await micSwitch.click(); await page.waitForTimeout(300);
  await switchPill("影 YING").click(); await page.waitForTimeout(500);
  check("无屏幕接收器的型号隐藏接收器控制", (await page.locator(".receiver-user-card").count()) === 0);
  await switchPill("幻 HUAN 8K").click(); await page.waitForTimeout(500);
});
await step("dark-theme", async () => {
  await page.locator('.header-tools .icon-btn[title*="深色主题"]').click();
  await page.waitForTimeout(650);
  check("深色主题切换成功", (await page.evaluate(() => document.documentElement.dataset.theme)) === "dark");
  await nav("设备");
  await shot("13-device-dark.png");
  await nav("自动切换");
  await page.waitForTimeout(300);
  await shot("14-auto-dark.png");
  await nav("配置");
  await shot("15-profiles-dark.png");
  await page.locator('.header-tools .icon-btn[title*="浅色主题"]').click();
  await page.waitForTimeout(500);
});

const report = {
  ok: failures.length === 0 && consoleErrors.length === 0,
  checks: checks.length,
  passed: checks.filter((item) => item.ok).length,
  failedChecks: failures,
  details: checks,
  consoleErrors,
  screenshots: shotDir,
  checkedAt: new Date().toISOString(),
};
await writeFile(path.join(shotDir, "ui-report.json"), JSON.stringify(report, null, 2));
console.log(JSON.stringify({ ok: report.ok, checks: report.checks, passed: report.passed, failedChecks: failures, consoleErrors }, null, 2));
await browser.close();
process.exit(report.ok ? 0 : 1);
