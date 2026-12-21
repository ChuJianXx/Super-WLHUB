# Super WLHUB UI 设计交接手册

> **交付更新：** GPT 两轮 UI 与 DPI/右键交付已经接收，后续收尾见 [UI_HANDOFF_FOLLOWUP.md](UI_HANDOFF_FOLLOWUP.md)。本文保留作为设计系统、页面地图与工作流参考；收尾后的专项脚本和交互状态以复核记录为准。

> 接手对象：GPT / 下一位 UI 设计师  
> 基线：**v0.23.5 只读回滚版**，2026-12-21  
> 一句话：这是本地优先的万灵鼠标桌面配置中心；请只做非接收器的 UI/UX 设计，**幻接收器模块已冻结，相关功能请前往官方 HUB**。

## 1. 先读结论

1. **你要接手的是界面设计，不是 HID/接收器逆向。** 当前应用已有完整 Mock，可在普通浏览器中改界面、交互和视觉并跑 UI 回归，全程不碰硬件。
2. **幻接收器相关模块暂停开发。** 屏幕图片、随机图、图片槽、配对、固件升级、清除/恢复等接收器专属功能全部移出范围，引导使用万灵官方 HUB。应用内冻结提示与“前往官方 HUB”按钮是产品标记，必须保留。
3. **v0.23.4 的图片写入已撤回。** 真机出现写入报错和约一分钟周期断连，只有恢复接收器出厂稳定。不要被仓库里残留的类型、命令名或死代码误导；不要解冻 `RECEIVER_WRITE_ENABLED`，不要真实写入验证。事故证据与代码对照在 [V12_RECEIVER_WRITE_INCIDENT.md](V12_RECEIVER_WRITE_INCIDENT.md)。
4. **不改后端。** UI 设计优先动 `src/pages`、`src/components`、`src/styles/user-*.css`；真实 Tauri/Rust/HID、发布脚本不在范围。
5. **先跑 Mock 并看截图，再提方案。** 以当前工作树和 `screenshots/final-*.png` 为准，不照抄本文的旧版本结论。

## 2. 60 秒开工

前提：Node.js、npm；Windows 上安装 Microsoft Edge 供 Playwright 使用。

```powershell
# 在仓库根目录
npm install          # 首次或依赖变化时
npm run dev          # Vite，strictPort 127.0.0.1:1420
```

浏览器打开 `http://127.0.0.1:1420`。普通浏览器里没有 `window.__TAURI_INTERNALS__`，`src/lib/api.ts` 自动走 `src/lib/mockBridge.ts`，看到的是内存演示设备，不读取真实鼠标或接收器。

```powershell
npm run typecheck    # tsc --noEmit
npm run build        # tsc --noEmit && vite build
npm run test:ui      # 需要上面的 dev 服务仍在运行
```

- UI 回归脚本是 `scripts/ui-check.mjs`，用 `playwright-core` 启动 Edge headless；默认地址 `http://127.0.0.1:1420`、默认 Edge 路径见脚本。可用环境变量 `HUAN_UI_URL`、`HUAN_EDGE` 覆盖。
- `test:ui` 会在 `screenshots/` 更新测试截图与 `ui-report.json`。先提交/保存自己的设计改动，再根据差异判断哪些是预期基线变化。
- 截图脚本 `scripts/final-visual.mjs` 生成六张 `final-*.png`；它要求 dev 服务运行，内部使用本机 Edge 路径，换机器时按实际路径调整后再运行。
- 纯 UI 工作不需要安装 Rust、不需要 `npm run tauri dev`、不需要真实设备。不要为了看界面启动桌面硬件会话。
- 当前基线回归：**140 项通过，0 项失败，0 控制台错误**。其中包含冻结接收器的否定测试：不渲染上传、暂存、应用按钮，并显示官方 HUB 指引。

## 3. 产品与用户

**Super WLHUB** 是面向万灵（WLMOUSE / HUAN）鼠标的本地配置中心：把板载配置、灯效、按键映射、宏、按前台应用自动切换放到一个桌面界面。本地运行、无云依赖。当前物理通道以 HUAN 8K 为主，其他型号按官方能力目录展示；不要在海报/界面把未真机验证型号写成已支持。

目标用户已经了解 DPI、回报率、LOD、按键映射、宏和板载配置。设计应像一款**精密、安静、可信的桌面控制软件**：高信息密度但不拥挤，操作反馈快，关键状态一眼可见。

当前视觉方向：

- 白色/深墨绿色的圆润桌面壳，胶囊顶栏导航，柔和灰绿卡片，薄荷绿强调色。
- 用少量琥珀色表达演示、睡眠、等待或范围提示；红色只用于错误/危险；蓝、紫、橙作为配置语义色。
- 界面文案简短、直接、以动作和结果为中心；中文为主，单位和协议缩写保留原样（DPI、Hz、LOD、ms 等）。
- 这是桌面优先的高密度工具，不是营销落地页。避免用大面积装饰牺牲配置效率。

## 4. 范围冻结：幻接收器

### 4.1 写进项目与界面的规则

- 后续不再做幻接收器相关模块；尤其不要“顺手修一下”接收器读写、配对或图库。
- 用户要在接收器上配置屏幕图片、随机图、配对或固件时：**请使用万灵官方 HUB**。应用“设置 → 官方 HUB”保留检测、路径和启动入口。
- “我的设备”底部 `ReceiverControls` 是冻结的只读遗留卡片。它当前显示：
  - 标题“接收器屏幕”，副标题“功能已冻结 · 请前往官方 HUB”；
  - 琥珀提示条：“幻接收器模块暂停开发”，说明屏幕图片、随机图、配对与固件升级使用官方 HUB，本页只保留只读预览，已移出 UI 设计范围；
  - 按钮“前往官方 HUB”（调用已有 `detectOfficialHub` / `launchOfficialHub`，未检测到路径时提示去“设置 → 官方 HUB”）；
  - 只读当前图片、25 款官方预设放大、既有屏幕/麦克风开关。它们是冻结基线，不属于本次 redesign 交付，不主动扩功能。
- 设计稿若要调整设备页整体构成，必须给这张冻结卡片保留稳定位置和清晰官方 HUB 文案；不得把提示改成“即将支持”“写入测试”等误导内容。

### 4.2 冻结文件与资产

| 类型 | 路径 | 处理 |
|---|---|---|
| 接收器组件 | `src/components/ReceiverControls.tsx` | 不改；保留 `RECEIVER_WRITE_ENABLED = false` |
| 接收器样式 | `src/styles/user-receiver.css` | 不改；只有所有者明确批准才可调整外观 |
| 官方预设图库 | `public/receiver-presets/**` | 不改、不新增、不删除 |
| 接收器历史报告 | `docs/V10_*`、`docs/V11_*`、`docs/V12_*`、`docs/RELEASE_NOTES_v0.23.4.md`、`V3_PHASE3U_FIRMWARE_INCIDENT.md`、`V3_PHASE3X_PAIRING_PROTOCOL_AUDIT.md` | 只读审计资料，不当任务清单 |
| Rust 接收器服务/协议 | `crates/huan-core/src/{receiver_image.rs,device.rs,service.rs,models.rs}` 中 receiver 相关方法 | 不改、不调用实机 |
| Tauri 接收器命令 | `src-tauri/src/lib.rs` 中 `cmd_*receiver*`、`cmd_pair_huan_receiver` | 不改；图片写入口已强制报暂停 |
| 前端遗留 API 类型 | `src/types.ts` 的 `ReceiverImage*`、`src/lib/api.ts` 对应方法 | 属于契约，UI 任务不要清理或启用 |

`mockBridge.ts` 里可能仍有早期“图片应用成功”的模拟分支和官方预设文件；那只是撤回前的死实现，**不是功能可用证据，也不是设计范围**。不要在界面或文档中重新宣传图片写入。若清理死代码，应仅由后端负责人处理，并保留回归。

### 4.3 为什么这么严格

v0.23.4 在真机写入图片时出现错误，随后接收器约一分钟掉线一次，只能恢复接收器出厂后稳定。初步对照已确认：旧实现没有像官方 `getImageToFw` 那样等待每张图片提交完成，块 ACK 判定也过宽。协议没有修好，写入目标已经撤回，v0.23.5 前端隐藏所有写入入口、后端在 HID 操作前直接返回暂停错误。完整记录见 [事故报告](V12_RECEIVER_WRITE_INCIDENT.md) 与 [v0.23.5 发布说明](RELEASE_NOTES_v0.23.5.md)。

## 5. 允许你设计的内容

| 区域 | 页面/组件 | 可探索方向（建议，不是已定方案） |
|---|---|---|
| 全局壳层 | `App.tsx`、`ui.tsx` 中 `TitleBar/AppHeader/Toast/Button/Switch/Segmented/Modal`、`user-brand.css` | 品牌一致性、导航层级与选中态、状态反馈、明暗主题、信息密度、圆角/阴影收敛 |
| 我的设备（非接收器） | `DevicePage.tsx`、`user-device.css` | 鼠标主视觉与外观、设备状态/指标层级、三档板载卡比较与切换、自动切换摘要、空/睡眠/断开状态 |
| 自动切换 | `AutoPage.tsx`、`RuleDialog.tsx`、`user-auto.css` | 规则列表可读性、启用/候选/已切换/手动保持状态、目标选择、前台模拟、快速开关浮层、场景矩阵 |
| 配置 | `ProfilesPage.tsx`、`ButtonMapper.tsx`、`MacroEditor.tsx`、`ProfileMetaDialog.tsx`、`user-profiles.css` | DPI 六阶段、XY 独立、灯效、传感器控件分组、保存/回读状态、按键映射、宏编辑器、配置命名/图标对话框 |
| 活动 | `ActivityPage.tsx` | 过滤、时间线扫描、状态色、长详情可读性、空状态 |
| 设置 | `SettingsPage.tsx`、`user-settings.css` | 外观与启动、配置导入导出、设备备份、关于、官方 HUB 入口的层次与可理解性 |
| 响应式/可访问性 | 全局及页面样式 | 键盘焦点、对比度、1280/1120/980/760 等断点、长中文/英文、减少动态效果 |

不建议 UI 任务改：真实 HID 协议、Rust 服务、真实设备扫描/写入、安装器/NSIS/签名、更新机制、应用数据目录格式。可以改前端 Mock 的**展示数据**来覆盖设计状态，但不要把 Mock 成功当作真实能力。

## 6. 仓库与前端架构地图

```text
.
├─ AGENTS.md                     接手硬规则（先读）
├─ README.md                     项目总览与截图
├─ package.json                  scripts / 依赖
├─ vite.config.ts                Vite 127.0.0.1:1420，React 插件
├─ src/
│  ├─ main.tsx                   React root；styles.css → user-brand.css
│  ├─ App.tsx                    全局状态、主题、加载/轮询、五页切换
│  ├─ types.ts                   Bootstrap/Live/Profile/Scene/Activity 等类型
│  ├─ styles.css                 全局基础 + 历史样式（6450 行，改动要查冲突）
│  ├─ styles/user-brand.css      品牌字标与壳层小修
│  ├─ styles/user-device.css     设备页最终覆盖样式
│  ├─ styles/user-auto.css       自动切换最终覆盖样式
│  ├─ styles/user-profiles.css   配置页样式
│  ├─ styles/user-settings.css   设置页样式
│  ├─ styles/user-receiver.css   接收器冻结样式
│  ├─ components/ui.tsx          Toast/Switch/Button/IconButton/Segmented/Modal/AppHeader 等
│  ├─ components/…               ReceiverControls（冻结）、RuleDialog、ProfileMetaDialog、ButtonMapper、MacroEditor
│  ├─ pages/                     DevicePage/AutoPage/ProfilesPage/ActivityPage/SettingsPage
│  └─ lib/
│     ├─ api.ts                  isTauriRuntime ? invoke : mockInvoke
│     ├─ mockBridge.ts           浏览器内存 Mock 全部命令与演示数据
│     ├─ format.ts               dpi/polling/LOD/时间等格式化
│     └─ macroRecorder.ts        前端宏录制交互
├─ screenshots/                  测试/交付截图（最终基线 final-*.png）
├─ scripts/ui-check.mjs          140 项 UI 行为/结构/视觉回归（Mock）
├─ scripts/final-visual.mjs      六张最终截图
├─ public/                       官方素材与图库（冻结）
├─ src-tauri/                    Tauri 桌面壳；UI 设计不改
├─ crates/huan-core/             Rust 服务与 HID；UI 设计不改
└─ docs/                         协议、历史报告、使用指南、本交接
```

### 6.1 渲染与数据流

- `main.tsx` 只挂载 `App` 并引入全局样式。页面文件各自引入 `styles/user-*.css`，所以同一元素可能同时受 `styles.css` 旧规则与 `user-*` 后置覆盖影响。改布局前先查选择器命中，避免重复边框/阴影/拉伸（DPI 和规则弹窗已有此类修复）。
- `App.tsx` 持有 `bootstrap/live/scenes/localProfiles/profileMeta/activity/backups/page/theme`。`AppHeader` 改变 `page`；切出 `profiles` 前会等待未保存配置 flush。`liveState` 每约 520ms 轮询，只在签名变化时更新。纯视觉状态放页面/组件本地，不要随便塞进全局轮询。
- 浏览器 `api.ts` 全部走 `mockBridge.ts`；桌面才走 Tauri。UI 可以依赖 `api` 抽象，避免直接写平台调用。
- `types.ts` 是 UI 与桥接层契约。设计新增纯展示字段时优先在页面内派生；跨文件字段先确认不影响后端序列化。
- 主题通过 `document.documentElement.dataset.theme = "light" | "dark"` 切换，CSS 用 `:root[data-theme="dark"]` 变量。不要硬编码只适配浅色的新颜色；新增颜色优先用已有变量或 `color-mix`。

### 6.2 页面地图与视觉基线

基线视口：功能回归 `1428×932`；最终展示截图 `1792×966`、缩放 1、中文 locale。页面是应用式固定壳内滚动，不是普通长网页。

#### 我的设备 — 默认入口

- 文件：`pages/DevicePage.tsx`、`styles/user-device.css`。
- 结构：页头“我的设备/上次读取”；断开时显示连接引导；连接后大圆角设备主卡左右分栏：
  - 左：接收器/连线条、电量提示、官方型号鼠标渲染与配色选择（星粉、曜黑、皓白、樱粉等按型号能力）。
  - 右：设备名、当前配置 pill、固件；第一排指标“当前 DPI / 回报率 / 静默高度”，第二排只读性能卡“消抖 / 休眠 / 角度调整”。底部操作行左侧为主按钮“编辑当前配置”，右侧为同宽同高的自动切换胶囊开关按钮：左侧雷达小图标加固定标签，整卡 `role="switch"` 且无内部独立拨钮，点击整卡切换；悬停上移1px、阴影放大与左侧按钮同为0.16s。开启整卡绿色渐变，关闭绿色描边、透明微染底与同尺寸柔和阴影。原大号自动切换状态卡已移除，规则管理统一走顶部“自动切换”页。
  - 下方通栏“三档板载配置”：三张可点配置卡，活动卡有“使用中”，其余可切换；显示别名、DPI/回报率、轮毂/灯效摘要。
  - 最底 `ud-receiver-slot` 放冻结的接收器卡片，不在 redesign 范围。
- 状态：初始化加载、未连接、演示设备（琥珀）、睡眠（保留最后状态、禁编辑/切换）、多设备切换条。
- 视觉重点：主卡应稳、层级明确；异步状态不得改变其他卡片尺寸导致跳动。三档板载配置是核心高频操作，当前通栏卡很宽，信息集中在左侧，存在重新组织的设计空间。

![我的设备顶部](../screenshots/final-device.png)

![冻结的接收器卡片与官方 HUB 指引](../screenshots/final-receiver.png)

#### 自动切换

- 文件：`pages/AutoPage.tsx`、`components/RuleDialog.tsx`、`styles/user-auto.css`。
- 结构：页头与概况、运行状态卡（自动切换开关、防抖）、应用场景列表（匹配规则、目标、排序、编辑、删除）、本地软件配置、快速开关浮层；弹窗内选择目标、配置板载或本地配置，支持多条件矩阵。
- 状态：空闲、候选切换、已切换、手动保持、设备睡眠、规则为空、删除确认、快速开关四个角落位置、明暗主题。**在线设备数为 0 时直接渲染与配置页空状态同款的面板**（`profiles-empty` 规格：雷达图标、“连接设备后即可使用自动切换”、前往我的设备），不渲染页头状态徽章、按钮、总开关、运行卡、场景、本地配置或演示台；持久化启用意图保留，重连即恢复。顶栏与运行卡不再渲染 `.ua-status-message` / `.v2-runtime-message` 或任何恢复失败、毫秒重试详情；真实错误仅保留“切换需要处理”短标题。
- 关键组件：`.rule-form .field .input-with-icon` 只能有一层边框/焦点环；可执行文件名搜索已有高特异性覆盖，改样式时保持。
- 测试会真实点击并检查 03-auto-candidate/04-auto-switched、10-rule-dialog、16-scene-matrix 等。

![自动切换](../screenshots/final-auto.png)

#### 配置

- 文件：`pages/ProfilesPage.tsx`、`components/ButtonMapper.tsx`、`MacroEditor.tsx`、`ProfileMetaDialog.tsx`、`styles/user-profiles.css`。
- 结构：顶部三档配置 tab/rail；当前配置标题、重命名、颜色/图标自定义；DPI 六阶段与 XY 独立、回报率、LOD、消抖、休眠、角度、传感器开关、滚轮灯效等分区；按键映射器提供五键延伸控件；宏编辑器支持按键步骤、修饰键、多槽。
- 传感器开关：`.toggle-grid` 三列顺序固定为第一行“移动同步 / 高速模式 / 极速模式”，第二行“波纹控制 / 直线修正 / 按键组合”；≤760px 为两列。`ToggleTile` 在标题后渲染 `.toggle-help-trigger` 小问号（14px CircleHelp，独立原生按钮、可聚焦、位于开关之外）；仅悬停/聚焦问号时通过 `.toggle-help.is-open` 显示其上方 `role="tooltip"` 的 `.toggle-help-bubble`，文案取 `ToggleTile.description` 的官方 HUB 说明。显隐过渡为0.16s：透明度、4px上移与0.98→1缩放，退出时延迟隐藏；减少动态效果下近乎即时。左右列自动向内对齐避免越界，提示不写设备，标题本身悬停不触发。
- 状态：初始读取、自动保存/保存中/已保存、回读、失败回滚、复位确认、未连接引导；各配置有专属主题色。
- 测试覆盖初始、编辑、保存、复位、按键映射、宏录制、修饰键、宏槽，以及“鹰/星粉/樱粉”等演示设备外观；视觉改动不应破坏控件 label 和自动保存反馈。

![配置](../screenshots/final-profiles.png)

#### 活动

- 文件：`pages/ActivityPage.tsx`。
- 结构：顶部标题与刷新，筛选 chips，时间线/记录卡（图标、标题、详情、时间、触发来源）。`user-brand.css` 对活动页做紧凑宽度与间距覆盖。
- 状态：全部/设备/配置/自动切换/宏/错误等筛选、空记录、空分类；日志长文本可能包含英文错误，注意换行与时间列宽度。
- 设计机会：减少日志墙的视觉噪声，让错误/成功/自动触发快速可扫读。

![活动](../screenshots/final-activity.png)

#### 设置

- 文件：`pages/SettingsPage.tsx`、`styles/user-settings.css`。
- 结构：外观与启动（主题等）、配置导入导出、设备备份（最多保留3份）、关于 Super WLHUB、官方 HUB 路径/自动检测/启动。右侧/底部可能展示导出结果与备份列表。
- 官方 HUB 卡片是接收器暂停后的正式去向之一，保留清晰入口与“固件升级请在官方 HUB 中完成”等文案。
- 测试覆盖主题切换、设置/外观、备份等。不要将“演示模式”模拟值混进真实状态说明。

![设置](../screenshots/final-settings.png)

### 6.3 关键子组件与测试状态图

- `src/components/ui.tsx`：全局复用原语。`Button` 支持 variant/size/icon/loading；`Switch` 用于设置开关，注意接收器冻结处也有 `aria-label` 目标，不要改它的回调；`Segmented` 用于有限选项；`Modal/ConfirmDialog` 用于目标、命名、删除确认；`ToastProvider/useToast` 用于成功/错误/信息提示；`StatusDot` 用 mint/amber/red/muted。
- `RuleDialog.tsx`：场景新增/编辑。截图 `screenshots/10-rule-dialog.png`、`10b-rule-dialog-targets.png`。
- `ButtonMapper`：截图 `screenshots/18-button-mapping.png`。
- `MacroEditor`：截图 `screenshots/22-macro-editor.png`、`23-macro-recording.png`、`23b-macro-modifier.png`、`23c-macro-recording.png`、`23-macro-multi-slot.png`。
- 暗色基线：`screenshots/13-device-dark.png`、`14-auto-dark.png`、`15-profiles-dark.png`。最终 `final-*.png` 是亮色；设计明暗两套都要覆盖。

## 7. 视觉系统速查

完整变量见 `src/styles.css` 顶部。下表是当前值，不代表必须原封不动，但新设计应先明确保留/替换策略，避免页面各自发明色值。

| 语义 | 浅色 `:root` | 深色 `[data-theme="dark"]` |
|---|---|---|
| 页面背景 `--bg` | `#edf2f0` | `#06110f` |
| 壳/主表面 `--shell` / `--surface` | `#ffffff` | `#0b1916` / `#0f201c` |
| 柔表面 `--surface-soft` | `#f4f7f5` | `#122621` |
| 卡片表面 `--surface-card` | `#eef2f0` | `#10211d` |
| 悬停 `--surface-hover` | `#eaf1ee` | `#172f29` |
| 主文字 `--text` | `#11231e` | `#eef8f4` |
| 次文字 `--text-2` | `#566a63` | `#a4bdb5` |
| 弱文字 `--text-3` | `#8a9b95` | `#739188` |
| 分割线 `--line` / `--line-strong` | `#e3ebe7` / `#d2ded9` | `#1d3832` / `#2a4c44` |
| 薄荷强调 `--mint` / `--mint-strong` | `#23caa6` / `#0ca786` | `#3ee0bd` / `#2bceac` |
| 强调文字 `--mint-ink` | `#0a7864` | `#6ee8ce` |
| 强调柔底 `--mint-soft` / `--mint-soft-2` | `#e0f8f2` / `#c6f1e7` | `#113c33` / `#164a3e` |
| 琥珀 `--amber` / `--amber-soft` | `#cf902a` / `#fff4df` | `#efb353` / `#372d1a` |
| 蓝 / 紫 / 橙 / 红 | 各有 `--blue/violet/orange/red` 与 `-soft` | 对应明亮前景与深色柔底 |
| 小/中/大阴影 | `--shadow-sm/md/lg` 见变量 | 更深、更柔的三档 |

- 字体：`--font: "Bahnschrift", "Segoe UI Variable", "Segoe UI", "Microsoft YaHei UI", "Microsoft YaHei", sans-serif`；等宽 `--mono: "Cascadia Mono", "Consolas", monospace`。`body` 14px。字重常用 600–850 建立层级。
- 背景：浅色是灰绿底叠两团径向柔光；深色改为墨绿径向光。主壳大圆角，卡片圆角约 12–26px 区间，胶囊/开关用全圆角；阴影轻、边框细，避免一套界面出现过多不同厚度。
- 图标：`lucide-react`，常用 12–22px，描边图标；不同配置用 `ProfileIcon` 和语义色。
- 强调色使用原则：薄荷用于主操作/开启/当前；琥珀用于演示、睡眠、范围提醒；红仅错误/破坏性操作；不要所有卡片都高饱和。
- 动效：轻量透明度/位移/旋转，`prefers-reduced-motion` 已有部分保护。加载异步卡片应固定占位，避免布局跳动。
- 响应式：主壳在窄屏重排；关键断点分布在 `styles.css:5653/5661/5834/5920/6226/6279/6374` 和 `user-receiver.css:90/96` 等。改完至少在 1428×932、1792×966、约 1280 宽和窄窗检查横向溢出/遮挡。

## 8. 设计改动方法

1. **读现状**：打开对应截图、页面 JSX、`user-*.css` 和 `styles.css` 中同名区域。全局 CSS 有历史重复与高特异性覆盖，grep 类名确认最终赢家。
2. **优先组件化到页面层**：共享视觉可加/扩 `ui.tsx`，单页区块放页面或新组件；冻结接收器不抽取重构。
3. **变量驱动明暗**：颜色/阴影从变量或 `color-mix` 来；不用只在浅色可见的 rgba/白底。
4. **保留行为**：`aria-label`、按钮文本、开关角色、自动保存与确认行为是回归锚点。视觉重构可改 DOM/CSS，但同步更新 UI 测试应验证相同用户结果，不为通过而放宽断言。
5. **Mock 覆盖状态**：需要在截图展示不同设备/状态时，可在 `mockBridge.ts` 改演示数据或仅前端状态；真实类型和命令语义保持。不得往 Mock 加硬件写入调用。
6. **验证**：`npm run typecheck` → `npm run build` → 保留 dev 服务 → `npm run test:ui`。检查实际截图，不只依赖退出码。再查看 `git diff --stat`，避免把无关截图抖动混入。
7. **交接产出**：给出改动目标、改的文件、前后截图、明暗/窄屏覆盖、测试结果、已知未处理项。未获所有者明确要求不 commit/push/打包/发 Release。

## 9. 当前测试基线与易错点

- 基线 v0.23.5 的 UI 检查为 **140 项通过**、0 失败、0 控制台错误，Rust 核心 74 项通过（UI 设计不需要改 Rust）。UI 用例覆盖：启动/主题、设备外观与三档、DPI 编辑保存、自动切换候选/恢复/手动保持/矩阵、配置复位、按键映射、宏、活动、设置、深色主题、接收器只读冻结等。
- 测试可能修改 `screenshots/*.png` 与 `ui-report.json`，并消耗几十秒到数分钟；并发运行多个 `test:ui` 会争用同一浏览器/文件。
- `scripts/ui-check.mjs` 对很多类名/文本有断言，例如 `.receiver-official-notice button`、`.hero-auto-card`、`.device-info-card .stat-grid`、`.rule-form .field .input-with-icon input`。先读测试再改对应结构。
- 冻结接收器的否定断言：`.receiver-staging, .receiver-picked-actions, .receiver-apply-btn, .receiver-gallery-tools button, input[aria-label=导入自定义主图], input[aria-label=导入自定义随机图片]` 数量为 0，同时官方 HUB 提示存在。设计不得误删提示或重新显示这些控件。
- 主视觉的 `final-device.png` 是设备页顶部初始视口，`final-receiver.png` 会滚动到接收器卡片；`final-auto/profiles/settings/activity` 是其他页面基线。
- 之前修复的 DPI 首屏跳动、三档卡被拉伸、规则输入双层边框、接收器图片异步占位等是回归保护；除接收器冻结保留外，其他非接收器视觉方案可重新设计，但应验证/更新对应测试并说明取舍。

## 10. 给 GPT 的第一轮任务建议

所有者尚未指定新的视觉方向；接手后可先交付一份设计提案，不要立即大拆全部页面：

1. 跑起 Mock，通读五张页面与三个弹窗/编辑器的截图，整理一份“当前视觉问题清单”，按全局壳层、设备页、自动切换、配置、活动、设置分组。
2. 提出一套明确的视觉方向：保留/替换现有薄荷灰绿、圆润程度、信息密度、排版尺度；列 token/组件级改动，并给出至少设备页和配置页的改版线框或静态稿。
3. 确认冻结边界后，选一个低风险页面（建议“活动”或“设置”）做第一轮实现，验证亮/暗/窄屏与回归，形成可复制方法，再扩展到设备/自动切换/配置。
4. 若所有者要求重排设备页，仅动接收器槽之外的区域，并把冻结卡片连同官方 HUB 提示作为不可改的嵌入边界。
5. 回传：变更摘要、截图、测试结果、待决策项。涉及协议、写入、接收器外观或解冻的任何请求都交回项目所有者，不自行推进。

## 11. 术语与快速索引

- **HUAN / 万灵 / WLMOUSE**：品牌与设备系列；**Super WLHUB**：本应用品牌。仓库名/包名可能仍是 `huan-local-hub` 或旧名，以界面品牌为准。
- **板载配置 / onboard profile**：鼠标内三档硬件配置；“本地软件配置”是应用侧虚拟目标，不等同于板载写入。
- **自动切换**：前台应用规则触发临时目标，离开后恢复原选择；支持手动保持与防抖。
- **接收器（receiver）**：本任务冻结对象，所有专属配置去官方 HUB；不要把鼠标板载 DPI/宏/按键设计任务误归为接收器。
- **Mock**：浏览器内存演示，不访问真实 HID，不代表固件能力已被真机验证。
- 详细使用：[USAGE.md](USAGE.md)；项目总览：[README.md](../README.md)；接手规则：[AGENTS.md](../AGENTS.md)；事故边界：[V12_RECEIVER_WRITE_INCIDENT.md](V12_RECEIVER_WRITE_INCIDENT.md)。
