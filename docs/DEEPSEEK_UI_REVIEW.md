# DeepSeek UI 审查与右键菜单/切设备修复

对象：`D:\DeepSeek\逆向分析类\huan-local-hub` 当前工作树（v0.23.5 基线 + 用户与主代理多轮 UI/DPI 改动）。
范围：前端非接收器、仅浏览器 Mock。未启动 Tauri、真实 HID、官方 HUB，未运行 `scripts/ui-check.mjs`（按要求留给主代理统一跑）。

## 1. 我改了什么

| 文件 | 内容 |
| --- | --- |
| [src/App.tsx](</D:/DeepSeek/逆向分析类/huan-local-hub/src/App.tsx#L210-L223>) | 新增顶层 `useEffect`：`document` 捕获阶段监听 `contextmenu` 并 `preventDefault`，卸载时移除。 |
| [src/App.tsx](</D:/DeepSeek/逆向分析类/huan-local-hub/src/App.tsx#L119-L157>) | `selectDevice` 在 `api.selectDevice` 前等待 `profileSaveFlushRef` 注册的保存；失败/抛错时中止切换并提示；新增切换序号 `deviceSwitchSeqRef` 丢弃过期响应。 |
| [scripts/context-menu-check.mjs](</D:/DeepSeek/逆向分析类/huan-local-hub/scripts/context-menu-check.mjs>) | 新增专项脚本，35 项检查，覆盖右键菜单抑制、左键/右键事件、映射下拉、宏录制、portal 弹窗、切设备保存顺序与失败中止、失焦提交 DPI 的归属、navigate 规则。 |
| `screenshots/context-menu-check/` | 脚本产出的报告与截图（`report.json`、`mapping-right-button.png`、`modal-right-click.png`、`switch-after-flush.png`、`switch-aborted-on-save-error.png`，`review/` 下为只读审查取证图）。 |

没有改动 Rust、Tauri 配置、`ui.tsx`、`ProfilesPage.tsx`、`DpiValueInput.tsx`、任何 CSS、接收器冻结文件、`src/lib/api.ts` 与 `src/types.ts`。

### 1.1 右键菜单

选择 `document` + 捕获阶段而不是根节点 React handler，原因有三：portal 弹窗（`.modal-overlay`）挂在 `body`，不在根节点内；原生 `select`/`input` 的菜单事件不会被根节点 handler 稳定拦截；捕获阶段可先于组件内部逻辑生效。只取消 `contextmenu` 本身，不碰 `mousedown`/`mouseup`/`click`：

- 宏录制仍收到 `button=2` 的物理右键（实测录制出“鼠标按下 · 右键 / 鼠标松开 · 右键”）；
- 按键映射的“右键”选项与选中值不变（实测 25 个选项、`value=2`）；
- 左键、`Ctrl+V` 粘贴、`Shift+F10`/菜单键（同样派发 `contextmenu`）行为符合预期。

### 1.2 切设备等待保存

`ProfilesPage` 的自动保存是 280 ms 防抖 + 失焦提交。按最新约定（见 1.3），DPI 只在 Enter 或 blur 时提交、Esc 取消，输入期间不进入配置草稿。点“切换设备”会先让输入框失焦并触发一次提交，再触发设备切换，所以旧设备的待保存草稿必须在新设备被选中前落盘。现在的顺序是：

1. 若 `profileSaveFlushRef` 已注册，先 `await flush()`；
2. flush 抛错 → 提示错误并中止；flush 返回 `false`（保存失败）→ 提示“当前配置尚未成功保存，已取消切换设备”并中止，停留原设备；
3. flush 成功后重新比较当前设备（flush 会回读），再调用 `api.selectDevice` → `applyLive` → `bootstrap`；
4. 每次调用递增序号，过期响应直接丢弃，避免快速连点导致旧响应覆盖新选择。

`navigate` 的既有规则（离开配置页前 flush，失败则拦截）未改，脚本中单独做了回归。

### 1.3 本次审查依据的 DPI 最新约定

用户追加的交互约定（我只按此约定做审查与专项验证，未改任何 DPI 代码）：

- 输入期间只在 `DpiValueInput` 内保留局部字符串，不写入配置草稿，不触发配置写入；
- **Enter 或 blur（离开输入框）提交，Esc 取消**；
- 允许输入 1–30000 的正整数；提交时按设备现有能力规范化到最近的 50 步进，且最低 50；
- 输入 `1` 时输入框保持 `1`，提交后才显示并应用 `50`；`1125` 提交为 `1150`；
- 这只是输入规范化，**不放行真实 1 DPI 写入**，设备能力不变；
- `ProfilesPage` 保存路径已去掉提前的 `round`/`clamp`，`DpiValueInput.tsx` 只在提交时规范化。

我在 Mock 中复核了这套约定：输入 `1` 等待 700 ms 无写入、按 Enter 后输入框变 `50` 且只写一次；输入 `1125` 等待 650 ms 仍无写入、失焦后变 `1150`；输入 `0` 按 Enter 报错且不写入，Esc 恢复到 `1150`。主代理的 `scripts/dpi-enter-check.mjs` 现为 40 项通过（含 `1/11/110/1100` 期间零写入、blur/Enter/导航/配置切换/XY/阶段 6/延迟回读），该脚本由主代理维护，我未运行也未修改。

## 2. 验证

`http://127.0.0.1:1421` 独立 Vite Mock（`1420` 未触碰）。TypeScript 与构建使用仓库内已安装依赖，未重新安装。

| 检查 | 命令 | 结果 |
| --- | --- | --- |
| 类型检查 | `node node_modules/typescript/bin/tsc --noEmit` | 通过（exit 0） |
| 生产构建 | `node node_modules/vite/bin/vite.js build --outDir node_modules/.vite-review-dist` | 通过，2256 模块；产物已删除，未覆盖 `dist/` |
| 右键菜单与切设备专项 | `node scripts/context-menu-check.mjs` | **35/35 通过，0 控制台错误** |

脚本关键结果：

- 标题栏 / 导航 / 设备主卡 / 主区域四处 `contextmenu` 均 `defaultPrevented=true`，同时各收到 4 组 `mousedown:2` / `mouseup:2`；
- 左键点击仍派发 `click:0` 且导航生效，`contextmenu` 计数为 0；
- `Shift+F10` 与菜单键唤起的菜单同样被取消；
- 右键映射下拉：菜单被取消，选项数 25、选中值 2 不变，左键仍可改值；
- 宏录制期间右键：菜单被取消，右键仍被记录；
- portal 弹窗（`parentElement === document.body`）内右键菜单被取消，弹窗不被关闭；
- 切换前写入调用顺序：`renameProfile` → `applyProfile` → `applyProfileDone` → `selectDevice`，写入 `deviceId` 全部是旧设备 `demo-huan`；新设备 `demo-ying` 三档名称未被旧草稿覆盖；切回旧设备后名称已落库；
- 失焦提交的 DPI 归属：输入 `1125` 等待 650 ms 无写入（输入框仍是 `1125`、设备仍为 `800`），点“影 YING”后先 `applyProfile`（`demo-huan`）再 `selectDevice`（`demo-ying`）；切回幻 HUAN 8K 后旧设备存的是规范化的 `1150`，新设备仍是 `800`，输入框显示 `1150`；
- 记录现状：输入非法 DPI（`0`）后切设备，因为草稿从未落盘，flush 视为“无待保存内容”而放行，非法文本被丢弃（该行为符合“未提交内容不落盘”，脚本按现状记录而非期望）；
- 注入一次写入失败：`selectDevice` 未被调用、停留原设备、出现“已取消切换设备”、保存状态进入错误态并提供“重试保存”；
- 失败时离开配置页仍被 `navigate` 拦截，恢复后可正常离开。

报告：`screenshots/context-menu-check/report.json`。

未运行 `scripts/ui-check.mjs`（截图争用）、未跑 `npm run build` 到 `dist/`、未跑 `dpi-enter-check.mjs`（主代理负责）。

## 3. 只读审查发现的风险

按严重度排列，均未擅自修改（CSS/DPI 组件由主代理持有）。

### 3.1 自动切换：暂停时设备卡仍显示“守护中”（中）

[AutoPage.tsx:496](</D:/DeepSeek/逆向分析类/huan-local-hub/src/pages/AutoPage.tsx#L496>) 把 `idle`/`observing` 统一改写成“守护中”。但 Mock（[mockBridge.ts:899-908](</D:/DeepSeek/逆向分析类/huan-local-hub/src/lib/mockBridge.ts#L899-L908>)）与真实服务（[service.rs:3486-3502](</D:/DeepSeek/逆向分析类/huan-local-hub/crates/huan-core/src/service.rs#L3486-L3502>)）在“无前台应用”时无论总开关是否开启都返回 `observing`。实测关闭总开关、无前台应用时：页头写“自动切换已暂停”，三张设备卡却都写“守护中”，且卡片消息被 `showDeviceMessage` 隐藏，用户看不到暂停原因。有前台应用时才变成“自动切换已暂停”。建议 badge 文案同时参考 `live.settings.autoSwitchEnabled`，或在暂停态保留一行说明。

### 3.2 自动切换：删掉“尚未切换”留下空 span（低）

[AutoPage.tsx:517-526](</D:/DeepSeek/逆向分析类/huan-local-hub/src/pages/AutoPage.tsx#L517-L526>) 把默认文案改成 `""`，页脚仍渲染该 `span`。实测每张卡页脚是 `["在线", "", ""]` 两个空节点，`justify-content: space-between` 下会留出无法解释的空白。建议条件渲染。

### 3.3 活动页：最后一张卡缺下边框（低，视觉缺陷）

[user-brand.css:88-107](</D:/DeepSeek/逆向分析类/huan-local-hub/src/styles/user-brand.css#L88-L107>) 给 `.timeline-card` 加了完整 1px 边框 + 14px 圆角，而 [styles.css:4005-4007](</D:/DeepSeek/逆向分析类/huan-local-hub/src/styles.css#L4005-L4007>) 的 `.timeline-group:last-child .timeline-card { border-bottom: 0 }` 仍然生效。实测最后一张卡 `border-bottom-width: 0px`，其余三边 1px，截图 `screenshots/context-menu-check/review/last-timeline-card.png` 能看到底边断开。建议在新覆盖里显式恢复 `border-bottom-width: 1px`。

### 3.4 悬停态暗示了不存在的可点击性（中，系统性）

多份新 CSS 给纯展示容器加了 hover 位移/描边/阴影，但这些节点都不可点、不可聚焦（实测 `DIV`/`ARTICLE`、`tabIndex=-1`、`cursor:auto`、无 `role`）：

| 选择器 | 位置 |
| --- | --- |
| `.page-device .stat-tile:hover` | [user-device.css:1300](</D:/DeepSeek/逆向分析类/huan-local-hub/src/styles/user-device.css#L1300>) |
| `.super-settings .setting-row:hover` | [user-settings.css:64](</D:/DeepSeek/逆向分析类/huan-local-hub/src/styles/user-settings.css#L64>) |
| `.super-settings .backup-item:hover` | [user-settings.css:85](</D:/DeepSeek/逆向分析类/huan-local-hub/src/styles/user-settings.css#L85>) |
| `.page-activity .timeline-row:hover .timeline-card` | [user-brand.css:109](</D:/DeepSeek/逆向分析类/huan-local-hub/src/styles/user-brand.css#L109>) |
| `.v2-runtime-card:hover` / `.v2-scene-row:hover` | [user-auto.css:1926](</D:/DeepSeek/逆向分析类/huan-local-hub/src/styles/user-auto.css#L1926>)、[user-auto.css:1939](</D:/DeepSeek/逆向分析类/huan-local-hub/src/styles/user-auto.css#L1939>) |

设置页 `setting-row` 更明显：`margin: 0 -8px` 让整行在悬停时“浮起并右移 2px”，看起来像可点击条目。建议要么去掉位移、只保留极轻的背景变化，要么把真正可点的行提升为 `button`/`role="button"` 并补键盘焦点。

### 3.5 快速开关弹窗造成首屏跳变（中）

打开快速开关时 `.v2-auto-hero` 从两列变一列，`.v2-auto-control` 落到第二行。实测 1428 宽下：hero 高度 134 → 198px，`.v2-runtime-section` 顶部 415 → 479px，即整页内容下移 64px。交接文档要求“异步卡片固定占位，避免布局跳动”，这里虽然是用户主动操作，但同一页面的规则区、运行区整体位移仍然明显。建议弹窗只覆盖不挤压（或预留轨道高度）。

### 3.6 按键映射：强制两列导致三控件行折行（低）

[user-profiles.css:87-88](</D:/DeepSeek/逆向分析类/huan-local-hub/src/styles/user-profiles.css#L87-L88>) 把 `.button-map-fields` 固定为 `repeat(2, …)`。DPI 功能（+锁定阶段）与宏绑定（+宏槽位 +循环次数）是 3–4 个控件，实测被排成两行：这两行 `.button-map-row` 高 115px，其余三行 62px，列表节奏不一致（截图 `review/button-map-three-controls.png`）。`grid-column: 1 / -1` 已给 summary，建议再给“需要第三个控件时跨两列”的规则。

### 3.7 CSS 冗余与覆盖顺序（低，可维护性）

- `.v2-control-note` 在 [user-auto.css](</D:/DeepSeek/逆向分析类/huan-local-hub/src/styles/user-auto.css>) 有 5 处规则（386、1612、1725、1792、1834），但 [AutoPage.tsx](</D:/DeepSeek/逆向分析类/huan-local-hub/src/pages/AutoPage.tsx>) 已无该节点 —— 死规则；同理 [user-auto.css:1604](</D:/DeepSeek/逆向分析类/huan-local-hub/src/styles/user-auto.css#L1604>) 的三列模板第三列已没有子元素。
- `.super-profiles .dpi-primary-card .polling-segmented` 在 [user-profiles.css:52](</D:/DeepSeek/逆向分析类/huan-local-hub/src/styles/user-profiles.css#L52>) 与 [:54](</D:/DeepSeek/逆向分析类/huan-local-hub/src/styles/user-profiles.css#L54>) 重复；`.button-map-summary` 在 91 与 94 重复。
- `.page-device .quick-profile-card.is-active` 出现两次（[647](</D:/DeepSeek/逆向分析类/huan-local-hub/src/styles/user-device.css#L647>) 与 [1311](</D:/DeepSeek/逆向分析类/huan-local-hub/src/styles/user-device.css#L1311>)）。后者的 `box-shadow` 整条覆盖了前者的 `inset 0 0 0 1px` 描边，实测激活卡只剩外阴影，圆角内描边丢失（对比 `qp-color` 语义色描边设计意图）。建议改成追加 `, var(--shadow-sm)` 或换用 `outline`。
- 新的 `.super-settings .settings-card { overflow: hidden }`（[user-settings.css:38](</D:/DeepSeek/逆向分析类/huan-local-hub/src/styles/user-settings.css#L38>)）目前只裁到圆角，实测导出结果块（`resultBottom 758 < cardBottom 818`）与焦点环都在卡内，安全；但以后若在设置卡里放下拉/浮层会被直接裁掉，需要留意。

### 3.8 DPI 输入与切设备的交互边界（提示，不是缺陷）

DPI 输入非法值（如 `0`）时按 blur 提交会报错但不写入草稿；此时点切换设备，flush 认为“无待保存内容”而放行，于是**非法输入被静默丢弃**并完成切换（实测：提示“第 1 阶段 DPI 请输入 1–30000 之间的整数”，随后切到影 YING，输入框回到 `800`）。这符合“未提交内容不落盘”的规则，但用户可能以为切换被拦下了。若希望更保守，可让 `DpiValueInput` 在 `aria-invalid` 时对外暴露“有未提交非法值”，由 `flush` 返回 `false` 阻断切换。

### 3.9 接收器冻结文件已被改动（边界提示）

`git status` 显示 [ReceiverControls.tsx](</D:/DeepSeek/逆向分析类/huan-local-hub/src/components/ReceiverControls.tsx>) 与 [user-receiver.css](</D:/DeepSeek/逆向分析类/huan-local-hub/src/styles/user-receiver.css>) 处于已修改状态：新增 `.receiver-official-notice` 冻结说明与“前往官方 HUB”按钮（调用 `detectOfficialHub`/`launchOfficialHub`）。交接文档说明这是接手前基线，我按要求保留现状、未再改动；但 AGENTS.md 把这两个文件列为冻结，请所有者确认这次解冻是有意为之。`RECEIVER_WRITE_ENABLED` 仍为 `false`（[ReceiverControls.tsx:19](</D:/DeepSeek/逆向分析类/huan-local-hub/src/components/ReceiverControls.tsx#L19>)），未渲染任何上传/应用控件。

### 3.10 弹窗遮罩的右键行为（既有，未改）

[ui.tsx:270-272](</D:/DeepSeek/逆向分析类/huan-local-hub/src/components/ui.tsx#L270-L272>) 只看 `target === currentTarget`，不看 `button`，所以在遮罩空白处**右键按下也会关闭弹窗**。现在右键菜单已被屏蔽，这个行为会更“意外”。脚本把它记录为现状而非期望（“记录现状：遮罩层右键 mousedown 会关闭弹窗”）。如需收敛，可在 `ui.tsx` 加 `event.button === 0`，但那超出我的改动范围，留给主代理决定。

### 3.11 命中场景列显示原始规则 id（低）

[AutoPage.tsx:512-515](</D:/DeepSeek/逆向分析类/huan-local-hub/src/pages/AutoPage.tsx#L512-L515>) 的“命中场景”直接渲染 `view.matchedRuleId`（如 `demo-work`）。精简掉其它说明文案后，这一列成为卡片里唯一的技术标识，对用户可读性偏低；可考虑映射为场景名或进程名。

### 3.12 已在审查中提出、由主代理修掉的问题（已闭环）

- **独立 XY 下五位数 DPI 被截断**：审查时 1280 宽下 `.dpi-input input` 的 `clientWidth` 只有 12px（`scrollWidth` 18），`25600` 只显示成 `25`。主代理已用 `.stage-inputs:has(.has-axis) { flex-direction: column }`（[user-profiles.css:40](</D:/DeepSeek/逆向分析类/huan-local-hub/src/styles/user-profiles.css#L40>)）改为 X/Y 上下排列；我随后复测 560 / 600 / 640 / 700 / 760 / 980 / 1120 / 1280 / 1428 九档宽度：所有输入框 `scrollWidth === clientWidth`，无截断，页面也无横向溢出。

## 4. 边界与未执行

- 只改 `src/App.tsx`、新增 `scripts/context-menu-check.mjs`、本文件；未改 CSS、DPI 组件、`ui.tsx`、API 契约、Rust、Tauri 配置、接收器资产。
- 未运行 `scripts/ui-check.mjs`、`final-visual.mjs`、`dpi-enter-check.mjs`，未占用 `screenshots/*.png` 基线。
- 未 commit、未 push、未打包、未发布。
- 验证均基于浏览器内存 Mock；桌面 WebView2 与真机行为仍待所有者验收。
