// Official-style two-level button mapping, keyboard capture, shared card height and DPI color inset.
// Browser Mock only. Run: node scripts/ui-key-editor-check.mjs (Vite Mock on 1421 by default)
import { chromium } from "playwright-core";
import { mkdir, writeFile } from "node:fs/promises";
import path from "node:path";

const base = process.env.HUAN_UI_URL || "http://127.0.0.1:1421";
const edge = process.env.HUAN_EDGE || "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const output = path.resolve("screenshots/ui-key-editor-check");
await mkdir(output, { recursive: true });
const browser = await chromium.launch({ executablePath: edge, headless: true, args: ["--disable-gpu", "--no-sandbox"] });
const page = await browser.newPage({ viewport: { width: 1428, height: 932 }, locale: "zh-CN" });
for (const signal of ["uncaughtException", "unhandledRejection"]) {
  process.on(signal, (error) => {
    console.error(error);
    void browser.close().finally(() => process.exit(1));
  });
}
const errors = [];
const checks = [];
page.on("pageerror", (error) => errors.push(error.message));
page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
const check = (name, ok, detail = "") => checks.push({ name, ok: Boolean(ok), detail: detail === undefined ? "" : String(detail) });
const shot = (name) => page.screenshot({ path: path.join(output, `${name}.png`) });
const nav = async (label) => {
  await page.locator(".main-nav .nav-item", { hasText: label }).click();
  await page.locator(".app-main").evaluate((element) => { element.scrollTop = 0; });
  await page.waitForTimeout(450);
};
const mappingDialog = page.locator('.modal-card[aria-label="更改按键映射"]');
const keyDialog = page.locator('.modal-card[aria-label="键码编辑"]');
async function metrics() {
  return page.evaluate(() => {
    const rect = (selector) => {
      const element = document.querySelector(selector);
      if (!element) return null;
      const box = element.getBoundingClientRect();
      return { x: box.x, y: box.y, right: box.right, bottom: box.bottom, width: box.width, height: box.height };
    };
    return {
      width: innerWidth,
      rows: [...document.querySelectorAll(".button-current-row")].map((element) => element.getBoundingClientRect().height),
      button: rect(".button-map-card"),
      dpi: rect(".dpi-primary-card"),
    };
  });
}
const same = (a, b, tolerance = 0.05) => Math.abs(a - b) < tolerance;
const equalCards = (measured) => measured.button && measured.dpi && same(measured.button.height, measured.dpi.height) && same(measured.button.bottom, measured.dpi.bottom) && same(measured.button.y, measured.dpi.y);
const row = (code) => page.locator(`.button-current-row[data-button-code="${code}"]`);
const summary = (code) => row(code).locator(".button-current-copy b").innerText();
const kind = (code) => row(code).getAttribute("data-action-kind");
async function savedAction(code) {
  await page.waitForFunction(() => document.querySelector(".profile-save-status")?.classList.contains("state-saved"), null, { timeout: 4000 });
  return page.evaluate(async (buttonCode) => {
    const { api } = await import("/src/lib/api.ts");
    const state = await api.bootstrap();
    return state.device.profiles.find((profile) => profile.id === state.device.activeProfile).buttons.find((button) => button.buttonCode === buttonCode).action;
  }, code);
}
async function openCurrent(code) {
  await row(code).click();
  await mappingDialog.waitFor({ state: "visible" });
  await page.waitForTimeout(160);
}
async function chooseRootRow(label) {
  await mappingDialog.locator(".button-target-row", { hasText: label }).click();
  await page.waitForTimeout(160);
}
async function confirmPicker() {
  await mappingDialog.locator(".modal-foot .btn", { hasText: "确认" }).click();
  await mappingDialog.waitFor({ state: "detached" });
  await page.waitForTimeout(180);
}

await page.goto(base, { waitUntil: "networkidle" });
await page.waitForSelector(".app-shell", { timeout: 15000 });
check("Browser Mock only，无 Tauri runtime", await page.evaluate(() => !window.__TAURI_INTERNALS__));
await nav("配置");
const saveStatusOptics = await page.locator(".profile-save-status").evaluate((pill) => {
  const pillRect = pill.getBoundingClientRect();
  const textRect = pill.querySelector(".profile-save-status-label").getBoundingClientRect();
  const iconRect = pill.querySelector("svg").getBoundingClientRect();
  return { textOffset: (textRect.top + textRect.bottom) / 2 - (pillRect.top + pillRect.bottom) / 2, iconOffset: (iconRect.top + iconRect.bottom) / 2 - (pillRect.top + pillRect.bottom) / 2, transform: getComputedStyle(pill.querySelector(".profile-save-status-label")).transform };
});
check("保存状态胶囊文字下移至2.25px作光学校正，与居中的时钟图标和胶囊中线对齐", saveStatusOptics.textOffset > 2.1 && saveStatusOptics.textOffset < 2.4 && saveStatusOptics.transform.includes("2.25") && Math.abs(saveStatusOptics.iconOffset) <= 0.1, JSON.stringify(saveStatusOptics));
const initial = await metrics();
check("初始五条当前映射行等大，按键卡与 DPI 卡上下边和高度一致", initial.rows.length === 5 && Math.max(...initial.rows) - Math.min(...initial.rows) < 0.05 && equalCards(initial), JSON.stringify(initial));
const firstLevel = await page.evaluate(() => ({
  selectCount: document.querySelectorAll(".button-map-card select").length,
  inlinePickerCount: document.querySelectorAll(".button-map-card .button-key-picker, .button-map-card .button-modifiers").length,
  rows: [...document.querySelectorAll(".button-current-row")].map((element) => {
    const box = element.getBoundingClientRect();
    return { code: element.dataset.buttonCode, text: element.querySelector(".button-current-copy b")?.textContent, physical: element.querySelector(".button-current-copy small")?.textContent, x: box.x, y: box.y, right: box.right };
  }),
  mouse: (() => { const box = document.querySelector(".button-mouse-diagram").getBoundingClientRect(); return { x: box.x, right: box.right }; })(),
  hotspots: [...document.querySelectorAll(".button-hotspot")].map((element) => element.tagName + ":" + element.textContent.trim()),
}));
const byCode = Object.fromEntries(firstLevel.rows.map((item) => [item.code, item]));
check("第一层只有当前映射总览，不含动作下拉框或展开的键码/修饰键控件", firstLevel.selectCount === 0 && firstLevel.inlinePickerCount === 0 && firstLevel.rows.length === 5);
check("第一层左边从上到下为左键、前进侧键、后退侧键，右边为中键、右键", same(byCode[1].x, byCode[4].x) && same(byCode[4].x, byCode[5].x) && byCode[1].y < byCode[4].y && byCode[4].y < byCode[5].y && same(byCode[3].x, byCode[2].x) && byCode[3].y < byCode[2].y && byCode[5].right < firstLevel.mouse.x && byCode[3].x > firstLevel.mouse.right, JSON.stringify(firstLevel));
check("底层键码保持 1/4/5 在左、3/2 在右，不交换物理映射", firstLevel.rows.length === 5 && firstLevel.rows.every((item) => item.code === ["1", "4", "5", "3", "2"][firstLevel.rows.indexOf(item)]), firstLevel.rows.map((item) => item.code).join(","));
check("默认映射显示为左键/右键/中键/前进键/后退键", ["1:左键", "2:右键", "3:中键", "4:前进键", "5:后退键"].every((pair) => { const [code, label] = pair.split(":"); return byCode[code].text === label && byCode[code].physical; }), firstLevel.rows.map((item) => `${item.code}:${item.physical}:${item.text}`).join(" | "));
check("鼠标上的五个编号点都是可点击按钮并指向对应物理按键", firstLevel.hotspots.length === 5 && firstLevel.hotspots.every((item) => item.startsWith("BUTTON:")) && (await page.locator(".button-hotspot").evaluateAll((nodes) => nodes.map((node) => node.getAttribute("aria-label")).join("|"))).includes("更改按键 4 前进侧键"));
await shot("mapping-first-level");

await openCurrent(4);
const pending = await metrics();
const rootState = await page.evaluate(() => ({
  title: document.querySelector(".modal-card")?.getAttribute("aria-label"),
  current: document.querySelector(".button-picker-current")?.innerText,
  direct: [...document.querySelectorAll(".button-target-card")].map((element) => element.innerText.replace(/\s+/g, " ").trim()),
  categories: [...document.querySelectorAll(".button-picker .button-target-row b")].map((element) => element.textContent),
  size: (() => { const box = document.querySelector(".modal-card").getBoundingClientRect(); return { top: box.top, bottom: box.bottom, height: box.height }; })(),
}));
check("点击前进侧键当前映射打开第二层“更改按键映射”，显示当前值与可改成什么", rootState.title === "更改按键映射" && rootState.current.includes("前进侧键 · 当前映射") && rootState.current.includes("前进键") && rootState.direct.join(",") === "左键,右键,中键,前进键,后退键", JSON.stringify(rootState));
const mouseTargetIcons = await page.locator(".button-target-card").evaluateAll((cards) => cards.map((card) => {
  const icon = card.querySelector("[data-mouse-button-icon]");
  return { label: icon?.nextElementSibling?.textContent, button: icon?.getAttribute("data-mouse-button-icon"), state: icon?.getAttribute("data-mouse-state"), shape: icon?.tagName };
}));
check("第二层五个鼠标按键图标分别突出左/右/中/前侧/后侧，不再共用箭头", mouseTargetIcons.length === 5 && mouseTargetIcons.every((item) => item.shape === "svg" && item.state === "map") && mouseTargetIcons.map((item) => `${item.label}:${item.button}`).join(",") === "左键:left,右键:right,中键:middle,前进键:forward,后退键:backward", JSON.stringify(mouseTargetIcons));
check("第二层保留滚动/扩展鼠标功能、键盘、多媒体、DPI、板载配置、宏和禁用七类入口", rootState.categories.length === 7 && ["键盘按键", "多媒体与快捷功能", "DPI 功能", "板载配置切换", "宏绑定", "禁用按键"].every((label) => rootState.categories.includes(label)), rootState.categories.join(","));
check("第二层弹窗在应用默认窗口内完整显示", rootState.size.top >= 0 && rootState.size.bottom <= 932, JSON.stringify(rootState.size));
check("更改按键映射弹窗移除重复描述小字，仅保留标题与当前映射信息", (await mappingDialog.locator(".button-picker-heading small, .button-target-row small").count()) === 0);
check("打开第二层前后不展开行内控件，五条当前映射尺寸与双卡高度保持", pending.rows.length === 5 && Math.max(...pending.rows) - Math.min(...pending.rows) < 0.05 && equalCards(pending) && same(pending.button.height, initial.button.height), JSON.stringify(pending));
await shot("choice-root");

await mappingDialog.locator(".modal-foot .btn", { hasText: "取消" }).click();
await mappingDialog.waitFor({ state: "detached" });
check("取消第二层不修改原前进键映射", (await summary(4)) === "前进键" && (await kind(4)) === "mouseButton");

await openCurrent(4);
await mappingDialog.locator(".button-target-card", { hasText: "后退键" }).click();
await mappingDialog.waitFor({ state: "detached" });
check("基础鼠标键在第二层单击即可改成后退键并写回父映射", (await summary(4)) === "后退键" && (await kind(4)) === "mouseButton");
await openCurrent(4);
await page.locator('.button-target-card', { hasText: "前进键" }).click();
await mappingDialog.waitFor({ state: "detached" });
check("再次选择前进键可恢复，底层仍是鼠标按键动作", (await summary(4)) === "前进键" && (await kind(4)) === "mouseButton");

await openCurrent(4);
await chooseRootRow("键盘按键");
await keyDialog.waitFor({ state: "visible" });
await page.waitForTimeout(180);
const modalState = await page.evaluate(() => ({
  title: [...document.querySelectorAll(".modal-card")].at(-1)?.getAttribute("aria-label"),
  active: document.activeElement?.getAttribute("aria-label"),
  capture: document.querySelector('[aria-label="键码编辑输入"]')?.value,
  modifiers: [...document.querySelectorAll(".key-modifier-option input")].map((input) => ({ label: input.getAttribute("aria-label"), checked: input.checked })),
  key: document.querySelector('[aria-label="按键 4 键盘键码"]')?.value,
  inlineModifiers: document.querySelectorAll(".button-map-card .button-modifiers").length,
  hintCount: document.querySelectorAll(".key-capture-field small").length,
}));
check("第二层选择键盘按键后打开官方风格键码编辑并自动聚焦输入", modalState.title === "键码编辑" && modalState.active === "键码编辑输入" && modalState.capture === "A" && modalState.modifiers.length === 4 && modalState.key === "4" && modalState.inlineModifiers === 0 && modalState.hintCount === 0, JSON.stringify(modalState));
const keyPending = await metrics();
check("键码弹窗待确认期间第一层映射和双卡高度保持不变", equalCards(keyPending) && same(keyPending.button.height, initial.button.height) && (await kind(4)) === "mouseButton", JSON.stringify(keyPending));
await keyDialog.locator(".modal-foot .btn", { hasText: "返回" }).click();
await keyDialog.waitFor({ state: "detached" });
check("键码编辑返回后回到一级更改按键映射页面，不改动原前进键映射", (await mappingDialog.count()) === 1 && (await kind(4)) === "mouseButton" && (await summary(4)) === "前进键");
await mappingDialog.locator(".modal-foot .btn", { hasText: "取消" }).click();
await mappingDialog.waitFor({ state: "detached" });

await openCurrent(4);
await chooseRootRow("键盘按键");
await keyDialog.waitFor({ state: "visible" });
const capture = page.locator('[aria-label="键码编辑输入"]');
await capture.click();
await page.keyboard.down("Control");
await page.waitForTimeout(60);
check("直接按下修饰键会勾选对应 CTRL 选项", await page.locator('[aria-label="按键 4 修饰键 Ctrl"]').isChecked());
await page.keyboard.press("c");
await page.keyboard.up("Control");
await page.waitForTimeout(120);
check("直接按 Ctrl+C 捕获键码 C 并保留 Ctrl 修饰", await capture.inputValue() === "C" && (await page.locator('[aria-label="按键 4 修饰键 Ctrl"]').isChecked()) && (await page.locator('[aria-label="按键 4 键盘键码"]').inputValue()) === "6", `capture=${await capture.inputValue()} ctrl=${await page.locator('[aria-label="按键 4 修饰键 Ctrl"]').isChecked()} usage=${await page.locator('[aria-label="按键 4 键盘键码"]').inputValue()}`);
await page.locator('[aria-label="按键 4 修饰键 Shift"]').check();
await page.locator('[aria-label="按键 4 修饰键 Shift"]').uncheck();
await shot("key-editor-open");
await keyDialog.locator(".modal-foot .btn", { hasText: "确认" }).click();
await keyDialog.waitFor({ state: "detached" });
check("键码确认后返回一级更改按键映射页面且当前映射已更新", (await mappingDialog.count()) === 1 && (await mappingDialog.locator(".button-picker-current").innerText()).includes("Ctrl + C"));
await mappingDialog.locator(".modal-foot .btn", { hasText: "取消" }).click();
await mappingDialog.waitFor({ state: "detached" });
await page.waitForTimeout(220);
check("确认后第一层前进侧键只显示紧凑摘要 Ctrl + C", (await kind(4)) === "keyboard" && (await summary(4)) === "Ctrl + C" && (await mappingDialog.count()) === 0, await summary(4));
const confirmed = await metrics();
check("键盘动作确认后五条当前映射等大，按键卡与 DPI 卡仍完全对齐", Math.max(...confirmed.rows) - Math.min(...confirmed.rows) < 0.05 && equalCards(confirmed), JSON.stringify(confirmed));
await shot("keyboard-confirmed");
await openCurrent(4);
check("再次打开第二层显示当前 Ctrl + C 映射", (await mappingDialog.locator(".button-picker-current").innerText()).includes("Ctrl + C"));
await chooseRootRow("键盘按键");
await keyDialog.waitFor({ state: "visible" });
check("再次打开键码编辑回填当前 Ctrl+C，不丢失已保存组合", (await page.locator('[aria-label="键码编辑输入"]').inputValue()) === "C" && (await page.locator('[aria-label="按键 4 修饰键 Ctrl"]').isChecked()) && (await page.locator('[aria-label="按键 4 键盘键码"]').inputValue()) === "6");
await page.locator('[aria-label="按键 4 修饰键 Ctrl"]').uncheck();
await page.locator('[aria-label="按键 4 键盘键码"]').selectOption("14");
await keyDialog.locator(".modal-foot .btn", { hasText: "返回" }).click();
await keyDialog.waitFor({ state: "detached" });
await mappingDialog.locator(".modal-foot .btn", { hasText: "取消" }).click();
await mappingDialog.waitFor({ state: "detached" });
check("返回再次编辑不会改动已确认的 Ctrl+C", (await summary(4)) === "Ctrl + C" && (await kind(4)) === "keyboard");

await openCurrent(5);
await chooseRootRow("宏绑定");
const macroDialog = mappingDialog.locator(".button-macro-picker");
const macroMode = macroDialog.locator('select[aria-label="宏绑定模式"]');
const macroCount = macroDialog.locator('input[aria-label="宏执行次数"]');
const macroConfirm = mappingDialog.locator(".modal-foot .btn", { hasText: "确认" });
check("宏指令在第二层提供官方三种执行方式", (await macroDialog.count()) === 1 && (await macroMode.locator("option").allInnerTexts()).join("|") === "宏执行N次|宏执行直至按键释放|宏执行直至按键再次被按下", (await macroMode.locator("option").allInnerTexts()).join("|"));
check("官方默认方式为宏执行N次，次数为可编辑的1次", (await macroMode.inputValue()) === "1" && (await macroCount.inputValue()) === "1" && !(await macroCount.isDisabled()) && (await macroCount.getAttribute("inputmode")) === "numeric");
for (const invalidCount of ["", "0", "256"]) {
  await macroCount.fill(invalidCount);
  const state = { disabled: await macroConfirm.isDisabled(), error: await macroDialog.locator(".button-picker-error").innerText().catch(() => ""), invalid: await macroCount.getAttribute("aria-invalid") };
  check(`空值/越界输入 ${JSON.stringify(invalidCount)} 不写回且禁用确认，提示1–255`, state.disabled && state.invalid === "true" && state.error.includes("1–255"), JSON.stringify(state));
}
await macroCount.fill("3");
check("输入合法次数3后恢复确认且错误提示消失", !(await macroConfirm.isDisabled()) && (await macroDialog.locator(".button-picker-error").count()) === 0);
await macroDialog.locator('select[aria-label="宏槽位"]').selectOption("2");
await shot("mapping-macro-subview");
await confirmPicker();
const fixedWireAction = await savedAction(5);
check("宏执行3次确认并保存为 mode=1、槽位2、次数3，第一层显示语义摘要", (await kind(5)) === "macro" && (await summary(5)) === "宏 · 执行 3 次 · 槽 2" && fixedWireAction.mode === 1 && fixedWireAction.slot === 2 && fixedWireAction.repeats === 3, JSON.stringify(fixedWireAction));
const afterMacro = await metrics();
check("宏绑定不再撑高映射行或卡片", equalCards(afterMacro) && Math.max(...afterMacro.rows) - Math.min(...afterMacro.rows) < 0.05, JSON.stringify(afterMacro));

await openCurrent(5);
check("第二层显示当前固定次数宏摘要", (await mappingDialog.locator(".button-picker-current").innerText()).includes("宏 · 执行 3 次 · 槽 2"));
await chooseRootRow("宏绑定");
check("重新进入宏指令回填执行方式1、槽位2、执行次数3", (await macroMode.inputValue()) === "1" && (await macroDialog.locator('select[aria-label="宏槽位"]').inputValue()) === "2" && (await macroCount.inputValue()) === "3");
await macroMode.selectOption("2");
check("切到宏执行直至按键释放时次数框保留3但禁用，界面说明类型0x11不写次数", (await macroCount.inputValue()) === "3" && (await macroCount.isDisabled()) && (await macroDialog.locator(".button-picker-note").innerText()).includes("0x11") && !(await macroConfirm.isDisabled()));
await macroDialog.locator('select[aria-label="宏槽位"]').selectOption("3");
await shot("mapping-macro-hold");
await confirmPicker();
const holdWireAction = await savedAction(5);
check("按住重复宏保存为 mode=2、槽位3，次数归一为1且第一层语义正确", (await summary(5)) === "宏 · 按住重复 · 槽 3" && holdWireAction.mode === 2 && holdWireAction.slot === 3 && holdWireAction.repeats === 1, JSON.stringify(holdWireAction));

await openCurrent(5);
await chooseRootRow("宏绑定");
check("重新进入按住重复宏只回填规范化次数1且为禁用态", (await macroMode.inputValue()) === "2" && (await macroCount.inputValue()) === "1" && (await macroCount.isDisabled()));
await macroMode.selectOption("1");
check("从按住重复切回固定次数后次数框恢复可编辑并保留1", !(await macroCount.isDisabled()) && (await macroCount.inputValue()) === "1");
await macroCount.fill("8");
await macroMode.selectOption("3");
check("切到宏执行直至按键再次被按下时保留草稿8但禁用，界面说明类型0x12不写次数", (await macroMode.inputValue()) === "3" && (await macroCount.inputValue()) === "8" && (await macroCount.isDisabled()) && (await macroDialog.locator(".button-picker-note").innerText()).includes("0x12"));
await macroDialog.locator('select[aria-label="宏槽位"]').selectOption("4");
await shot("mapping-macro-toggle");
await confirmPicker();
const toggleWireAction = await savedAction(5);
check("再次按下停止宏保存为 mode=3、槽位4，次数归一为1且第一层语义正确", (await summary(5)) === "宏 · 再次按下停止 · 槽 4" && toggleWireAction.mode === 3 && toggleWireAction.slot === 4 && toggleWireAction.repeats === 1, JSON.stringify(toggleWireAction));
await openCurrent(5);
await chooseRootRow("宏绑定");
check("重新进入再次按下停止宏回填方式3、槽位4、规范化次数1", (await macroMode.inputValue()) === "3" && (await macroDialog.locator('select[aria-label="宏槽位"]').inputValue()) === "4" && (await macroCount.inputValue()) === "1" && (await macroCount.isDisabled()));
await mappingDialog.locator(".modal-foot .btn", { hasText: "返回" }).click();
await mappingDialog.locator(".modal-foot .btn", { hasText: "取消" }).click();
await mappingDialog.waitFor({ state: "detached" });
check("返回后取消不改变已确认的再次按下停止宏", (await kind(5)) === "macro" && (await summary(5)) === "宏 · 再次按下停止 · 槽 4");
await openCurrent(3);
await chooseRootRow("DPI 功能");
const option = (text) => mappingDialog.locator(".button-picker-option", { hasText: text });
await option("锁定到指定 DPI 阶段").click();
check("DPI 锁定阶段按钮在第二层展开，默认阶段 1", (await mappingDialog.locator(".button-stage-choices button").count()) === 6 && (await mappingDialog.locator('[aria-label="锁定 DPI 阶段 1"]').getAttribute("aria-pressed")) === "true");
await mappingDialog.locator('[aria-label="锁定 DPI 阶段 4"]').click();
check("阶段四选中后设置写回待确认草稿", (await mappingDialog.locator('[aria-label="锁定 DPI 阶段 4"]').getAttribute("aria-pressed")) === "true");
await shot("mapping-dpi-subview");
await confirmPicker();
check("DPI 功能确认后中键第一层显示功能与阶段", (await kind(3)) === "dpi" && (await summary(3)) === "锁定到指定 DPI 阶段 · 阶段 4", await summary(3));

await openCurrent(2);
await chooseRootRow("多媒体与快捷功能");
check("多媒体快捷功能保留现有选项在第二层选择", (await mappingDialog.locator(".button-picker-option").count()) === 18);
await option("音量 +").click();
await confirmPicker();
check("快捷功能确认后右键第一层显示音量 +", (await kind(2)) === "consumer" && (await summary(2)) === "音量 +", await summary(2));

await openCurrent(5);
await chooseRootRow("滚动、DPI 等鼠标功能");
check("滚动、DPI 等扩展鼠标功能仍在第二层完整提供", (await mappingDialog.locator(".button-picker-option").count()) === 20);
await mappingDialog.locator(".modal-foot .btn", { hasText: "返回" }).click();
check("滚动、DPI 等鼠标功能返回后回到一级更改按键映射页面", (await mappingDialog.count()) === 1 && (await mappingDialog.locator(".button-target-row", { hasText: "键盘按键" }).count()) === 1);
await chooseRootRow("滚动、DPI 等鼠标功能");
await option("滚轮下滚").click();
await mappingDialog.waitFor({ state: "detached" });
check("扩展鼠标功能单击即可更改并回到第一层", (await kind(5)) === "mouseButton" && (await summary(5)) === "滚轮下滚", await summary(5));

await openCurrent(2);
await chooseRootRow("禁用按键");
await mappingDialog.waitFor({ state: "detached" });
check("禁用是明确的第二层选择，确认前原映射不被控件更新破坏", (await kind(2)) === "disabled" && (await summary(2)) === "禁用", await summary(2));
await openCurrent(2);
await page.locator('.button-target-card', { hasText: "右键" }).click();
await mappingDialog.waitFor({ state: "detached" });
const finalState = await metrics();
check("恢复右键后第一层只读摘要更新，所有行与双卡仍等高", (await kind(2)) === "mouseButton" && (await summary(2)) === "右键" && Math.max(...finalState.rows) - Math.min(...finalState.rows) < 0.05 && equalCards(finalState), JSON.stringify(finalState));
await shot("mapping-multiple-actions");

for (const width of [1792, 1428, 1280, 1121]) {
  await page.setViewportSize({ width, height: 932 });
  await page.waitForTimeout(280);
  const measured = await metrics();
  check(`${width}px 并排时键盘/宏/DPI/快捷功能混合映射仍保持行等大、双卡底边一致`, measured.rows.length === 5 && Math.max(...measured.rows) - Math.min(...measured.rows) < 0.05 && equalCards(measured), JSON.stringify(measured));
}
for (const width of [1120, 980]) {
  await page.setViewportSize({ width, height: 932 });
  await page.waitForTimeout(280);
  const stacked = await page.evaluate(() => {
    const b = document.querySelector(".button-map-card").getBoundingClientRect();
    const d = document.querySelector(".dpi-primary-card").getBoundingClientRect();
    return { stacked: d.top >= b.bottom - 0.5, overflow: document.documentElement.scrollWidth > innerWidth + 1, rows: [...document.querySelectorAll(".button-current-row")].map((e) => e.getBoundingClientRect().height) };
  });
  check(`${width}px 单列堆叠正常且映射行保持统一高度、无横向溢出`, stacked.stacked && !stacked.overflow && stacked.rows.length === 5 && Math.max(...stacked.rows) - Math.min(...stacked.rows) < 0.05, JSON.stringify(stacked));
}

await page.setViewportSize({ width: 1428, height: 932 });
await page.waitForTimeout(300);
for (const width of [1792, 1428, 1280, 1121, 1120, 980]) {
  await page.setViewportSize({ width, height: 932 });
  await page.waitForTimeout(260);
  const inset = await page.evaluate(() => {
    const rect = (element) => element.getBoundingClientRect();
    const colorRow = rect(document.querySelector(".dpi-colors-row"));
    const card = rect(document.querySelector(".dpi-primary-card"));
    const colors = [...document.querySelectorAll(".dpi-color-list input[type=color]")].map(rect);
    const first = colors[0];
    const last = colors[colors.length - 1];
    return {
      count: colors.length,
      rowToLast: Math.round((colorRow.right - last.right) * 100) / 100,
      cardToLast: Math.round((card.right - last.right) * 100) / 100,
      firstToRow: Math.round((first.left - colorRow.left) * 100) / 100,
      topGap: Math.round((first.top - colorRow.top) * 100) / 100,
    };
  });
  check(`${width}px 六个阶段色块仍整体内收，右侧与圆角行/外卡均有留白`, inset.count === 6 && inset.rowToLast >= 13.5 && inset.cardToLast >= 29 && inset.topGap >= 8, JSON.stringify(inset));
}
await page.locator(".dpi-colors-row").scrollIntoViewIfNeeded();
await page.waitForTimeout(200);
await shot("dpi-colors-inset");

// Mouse-action icons: physical button silhouette for the five mapping targets
// and the selected physical mouse button + down/up state in the macro editor.
await page.setViewportSize({ width: 1428, height: 932 });
await page.locator(".macro-editor-card").scrollIntoViewIfNeeded();
await page.waitForTimeout(280);
const macroMouseSelect = page.locator('select[aria-label="要添加的宏鼠标键"]');
const macroDown = page.locator(".macro-add-row button", { hasText: "添加鼠标按下" }).locator("[data-mouse-button-icon]");
const macroUp = page.locator(".macro-add-row button", { hasText: "添加鼠标松开" }).locator("[data-mouse-button-icon]");
const macroButtonStates = [];
for (const button of ["left", "right", "middle", "backward", "forward"]) {
  await macroMouseSelect.selectOption(button);
  macroButtonStates.push({ button, down: await macroDown.getAttribute("data-mouse-button-icon"), up: await macroUp.getAttribute("data-mouse-button-icon"), downState: await macroDown.getAttribute("data-mouse-state"), upState: await macroUp.getAttribute("data-mouse-state") });
}
check("宏编辑器添加鼠标按下/松开图标跟随所选实际鼠标键，不再共用箭头", macroButtonStates.every((item) => item.down === item.button && item.up === item.button) && macroButtonStates.some((item) => item.button === "forward") && macroButtonStates.some((item) => item.button === "backward"), JSON.stringify(macroButtonStates));
check("宏编辑器按下图标为实心按钮状态，松开图标为轮廓上箭头状态", macroButtonStates.every((item) => item.downState === "down" && item.upState === "up"), JSON.stringify(macroButtonStates));
await macroMouseSelect.selectOption("right");
await page.locator(".macro-add-row button", { hasText: "添加鼠标按下" }).click();
await page.locator(".macro-add-row button", { hasText: "添加鼠标松开" }).click();
await page.waitForTimeout(180);
const macroStepIcons = await page.locator(".macro-step-row").evaluateAll((rows) => rows.slice(-2).map((item) => {
  const icon = item.querySelector(".macro-step-icon [data-mouse-button-icon]");
  return { text: item.querySelector("b")?.textContent, button: icon?.getAttribute("data-mouse-button-icon"), state: icon?.getAttribute("data-mouse-state") };
}));
check("宏步骤列表的鼠标按下/松开行也显示对应右键与各自状态", macroStepIcons.length === 2 && macroStepIcons[0].button === "right" && macroStepIcons[0].state === "down" && macroStepIcons[0].text?.includes("右键") && macroStepIcons[1].button === "right" && macroStepIcons[1].state === "up" && macroStepIcons[1].text?.includes("右键"), JSON.stringify(macroStepIcons));
await page.locator(".macro-add-row").scrollIntoViewIfNeeded();
await page.waitForTimeout(220);
await shot("macro-mouse-buttons");

const passed = checks.filter((item) => item.ok).length;
const report = { base, mockOnly: true, checks, errors, passed, total: checks.length, ok: errors.length === 0 && passed === checks.length };
await writeFile(path.join(output, "report.json"), JSON.stringify(report, null, 2));
console.log(JSON.stringify(report, null, 2));
await browser.close();
if (!report.ok) process.exitCode = 1;
