import { chromium } from "playwright-core";
import { mkdir, writeFile } from "node:fs/promises";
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

await step("auto-multi-device", async () => {
  await nav("自动切换");
  check("自动切换页显示三台设备运行卡", (await page.locator(".v2-runtime-card").count()) === 3, String(await page.locator(".v2-runtime-card").count()));
  check("场景规则列表有三条演示场景", (await page.locator(".v2-scene-row").count()) === 3, String(await page.locator(".v2-scene-row").count()));
  check("演示控制台可见", (await page.locator(".demo-console").count()) === 1);
  check("自动切换矩阵展示本地配置目标", (await page.locator(".v2-auto-page").innerText()).includes("本地配置 · 精准瞄准"));
  await shot("02-auto-idle.png");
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
  await dialog.locator('input[placeholder^="例如 VALORANT"]').fill("HuanDemo-Browser.exe");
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
  await page.waitForTimeout(220);
  check("配置页已移除手动保存按钮", (await page.locator(".page-actions .btn", { hasText: "保存并应用" }).count()) === 0 && (await page.locator(".editor-toolbar-actions .btn", { hasText: "保存到设备" }).count()) === 0);
  check("修改后无需点击保存即进入自动保存队列", ((await page.locator(".profile-save-status").innerText()).includes("自动保存") || (await page.locator(".profile-save-status").innerText()).includes("写入设备并回读")) && (await page.locator(".profile-save-status.state-saved").count()) === 0, await page.locator(".profile-save-status").innerText());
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
  await page.locator(".page-actions .btn", { hasText: "名称与外观" }).click();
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
  check("本地配置/保存产生设备备份", (await page.locator(".backup-item").count()) >= 1, String(await page.locator(".backup-item").count()));
  await page.waitForSelector(".receiver-state-card");
  await page.waitForTimeout(500);
  const lcdSwitch = page.locator('button[role="switch"][aria-label="接收器 LCD / 图像模式"]');
  const micSwitch = page.locator('button[role="switch"][aria-label="接收器麦克风状态"]');
  check("HUAN 演示设备显示接收器 LCD 与麦克风状态", (await lcdSwitch.count()) === 1 && (await micSwitch.count()) === 1 && (await lcdSwitch.getAttribute("aria-checked")) === "true" && (await micSwitch.getAttribute("aria-checked")) === "true");
  check("接收器已存 LCD 图片元数据只读展示", (await page.locator(".receiver-image-item").count()) === 2 && (await page.locator(".receiver-image-item").first().innerText()).includes("360×360") && (await page.locator(".receiver-image-item").first().innerText()).includes("类型 1"), await page.locator(".receiver-image-list").innerText());
  await page.locator(".receiver-export-btn").click();
  await page.waitForTimeout(750);
  check("接收器图片只读导出返回 raw 与类型1 PNG 预览路径", (await page.locator(".receiver-export-result").first().locator("span").count()) === 2 && (await page.locator(".receiver-export-result").first().innerText()).includes("image-1-1.raw") && (await page.locator(".receiver-export-result").first().innerText()).includes("image-1-1.png") && ((await page.locator(".toast").allInnerTexts()).join(" ").includes("已只读导出接收器图片 2 张")), (await page.locator(".receiver-export-result").first().innerText()).replace(/\n/g, " | "));
  await page.locator("button", { hasText: "从最近导出恢复全部" }).click();
  await page.waitForTimeout(850);
  check("HUAN 设置页可从最近导出恢复全部图片并显示恢复前备份（演示）", ((await page.locator(".toast").allInnerTexts()).join(" ").includes("已恢复并回读验证 2 张图片")), (await page.locator(".toast").allInnerTexts()).join(" | "));
  await page.locator('input[aria-label="选择用于替换主图的 PNG 文件"]').setInputFiles({ name: "main.png", mimeType: "image/png", buffer: Buffer.from([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0]) });
  await page.waitForTimeout(900);
  check("接收器主图 PNG 替换返回备份路径与回读确认", (await page.locator(".receiver-image-list").innerText()).includes("pre-write-demo") && ((await page.locator(".toast").allInnerTexts()).join(" ").includes("主图已写入并整包回读一致")), (await page.locator(".receiver-image-list").innerText()).replace(/\n/g, " | "));
  const pairButton = page.locator("button", { hasText: "RF 配对（双有线）" });
  check("HUAN 设置页已恢复双有线 RF 配对入口", (await pairButton.count()) === 1 && !(await pairButton.isDisabled()));
  await pairButton.click();
  await page.waitForSelector(".modal-card");
  const pairDialog = await page.locator(".modal-card").innerText();
  check("RF 配对先显示双有线、重启与恢复默认提示", pairDialog.includes("HUAN 8K RF 配对") && pairDialog.includes("数据线直连且接收器同时在线") && pairDialog.includes("两次重启接收器") && pairDialog.includes("恢复默认"), pairDialog.replace(/\n/g, " | "));
  await page.locator(".modal-foot .btn", { hasText: "执行 RF 配对" }).click();
  await page.waitForTimeout(900);
  check("RF 配对确认后返回官方流程完成提示（演示）", ((await page.locator(".toast").allInnerTexts()).join(" ").includes("已按官方流程完成 RF 配对请求")), (await page.locator(".toast").allInnerTexts()).join(" | "));
  check("RF 配对演示完成后入口恢复可用", !(await pairButton.isDisabled()));
  await page.locator("button", { hasText: "清除表情关联（逻辑）" }).click();
  await page.waitForSelector(".modal-card");
  const logicalClearDialog = await page.locator(".modal-card").innerText();
  check("逻辑清除先显示确认框并明确不擦除原始槽", logicalClearDialog.includes("清除主/随机表情关联") && logicalClearDialog.includes("cmd0x09 data[02]") && logicalClearDialog.includes("不会擦除已存原始图片槽") && logicalClearDialog.includes("不能用于清除隐私数据或释放存储"), logicalClearDialog.replace(/\n/g, " | "));
  await page.locator(".modal-foot .btn", { hasText: "清除表情关联" }).click();
  await page.waitForTimeout(750);
  const logicalClearResult = await page.locator(".receiver-image-list").innerText();
  check("逻辑清除返回官方回显并提示原始槽仍保留", ((await page.locator(".toast").allInnerTexts()).join(" ").includes("已清除主/随机表情关联") && logicalClearResult.includes("接收器回显 [02]") && logicalClearResult.includes("原始图片槽未被擦除")), logicalClearResult.replace(/\n/g, " | "));
  check("逻辑清除后原始图片元数据仍显示 2 张", (await page.locator(".receiver-image-item").count()) === 2);
  await lcdSwitch.click();
  await page.waitForTimeout(650);
  check("接收器 LCD 状态可关闭并回读且不影响麦克风", (await lcdSwitch.getAttribute("aria-checked")) === "false" && (await micSwitch.getAttribute("aria-checked")) === "true" && (await page.locator(".toast").allInnerTexts()).join(" ").includes("接收器 LCD 状态"), (await page.locator(".toast").allInnerTexts()).join(" | "));
  await lcdSwitch.click();
  await page.waitForTimeout(650);
  check("接收器 LCD 状态可恢复开启", (await lcdSwitch.getAttribute("aria-checked")) === "true");
  await micSwitch.click();
  await page.waitForTimeout(650);
  check("接收器麦克风状态可关闭并回读", (await micSwitch.getAttribute("aria-checked")) === "false", await micSwitch.getAttribute("aria-checked"));
  await micSwitch.click();
  await page.waitForTimeout(650);
  check("接收器麦克风状态可恢复开启", (await micSwitch.getAttribute("aria-checked")) === "true");
  check("设置页提供官方 HUB / 固件升级入口", (await page.locator(".official-hub-card").count()) === 1 && (await page.locator('.official-hub-actions .btn').allInnerTexts()).join(" ").includes("启动官方 HUB"));
  await page.locator(".official-hub-actions .btn", { hasText: "自动检测" }).click();
  await page.waitForTimeout(350);
  check("自动检测填入官方 HUB 可执行文件路径", (await page.locator('input[aria-label="官方 HUB 可执行文件路径"]').inputValue()) === "C:\\Program Files\\HUAN-HUB\\HUAN-HUB.exe", await page.locator('input[aria-label="官方 HUB 可执行文件路径"]').inputValue());
  await page.locator(".official-hub-actions .btn", { hasText: "保存路径" }).click();
  await page.waitForTimeout(650);
  check("官方 HUB 路径保存成功并回显", (await page.locator(".official-hub-card .data-note").innerText()).includes("HUAN-HUB.exe") && ((await page.locator(".toast").allInnerTexts()).join(" ").includes("路径已保存")), (await page.locator(".toast").allInnerTexts()).join(" | "));
  await page.locator(".official-hub-actions .btn", { hasText: "启动官方 HUB" }).click();
  await page.waitForTimeout(650);
  check("启动官方 HUB 入口返回成功提示且不写入设备", (await page.locator(".toast").allInnerTexts()).join(" ").includes("已启动官方 HUB"), (await page.locator(".toast").allInnerTexts()).join(" | "));
  await shot("12-settings.png");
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
