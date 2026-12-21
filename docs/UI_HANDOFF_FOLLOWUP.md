# GPT UI/DPI 交付复核与收尾结果

接手输入：`D:\GPT\工程\UI\Super-WLHUB-UI-DPI-Delivery.zip` 与解压目录中的 `docs/CODEX_UI_DEEPSEEK_HANDOFF.md`。

结论：接受 GPT 已完成的两轮 UI、自定义 DPI 输入、右键菜单屏蔽与切设备保存顺序修复；源码已在当前工作树，没有重复套补丁。交接时撤回的三处附加修改已在本轮修复并验证，同时处理了复核中影响交互可信度与布局稳定的可复现问题。全部验证仅使用浏览器内存 Mock，未启动 Tauri、真实 HID、官方 HUB 或任何接收器写入，未修改接收器文件与 Rust。

## 本轮处理

| 问题 | 处理结果 | 主要位置 |
| --- | --- | --- |
| 关闭自动切换后，空闲设备卡仍写“守护中”，暂停说明被隐藏 | 新增设备卡状态派生：总开关关闭且底层为 `idle/observing` 时，统一显示“自动切换已暂停”；开启时才显示“守护中”。页头在暂停时显示“自动切换已暂停，仍可手动切换”。 | `src/pages/AutoPage.tsx` |
| 运行卡页脚保留两个空 `span`，`space-between` 留下无意义空白 | 仅在没有手动保持/最近切换信息时不渲染第二个节点。 | `src/pages/AutoPage.tsx` |
| 右键点击弹窗遮罩空白处误关闭弹窗 | 遮罩 `onMouseDown` 仅在主键（`button === 0`）且目标为遮罩本身时关闭；右键保留在应用内被屏蔽，左键关闭保持原行为。 | `src/components/ui.tsx` |
| 活动页最后一张时间线卡片缺少底边框 | 以更高特异性的最后分组规则恢复完整圆角边框；逐卡计算样式四边均为 `1px`。 | `src/styles/user-brand.css` |
| 非交互卡片悬停时位移/变色，暗示不存在的点击能力 | 指标卡、设置项位移、备份条目、活动记录、运行卡、场景容器不再整体位移或变色；按钮、开关、标签页等真实控件保留交互反馈。场景行同时压掉旧 `.rule-row:hover` 的阴影。 | `user-device.css`、`user-settings.css`、`user-brand.css`、`user-auto.css` |
| 快速开关打开后主卡变高、下方内容整体下移 | 快速开关改为纯浮层覆盖：不再为面板挤压页面 padding，也不重排 hero、运行卡、下方规则/本地配置列；关闭页面的几何在打开后保持不变。 | `src/styles/user-auto.css` 末尾浮层隔离规则 |
| 按键映射 3/4 控件被固定两列折行，行高在 62/115px 间跳动；改完列数后整卡仍比 DPI 卡高 45.6px | 根据直接控件数量使用 2/3/4 列网格，并把五条映射行由 62px 压缩到 **52.88px**（保留单行控件高度与间距）。实测按键映射卡与 DPI 卡均为 **368.375px**，顶边与底边完全一致；三列各 125px、四列各 92px，无横向溢出。 | `src/styles/user-profiles.css` |
| 活动配置卡被后置规则覆盖了圆角内描边 | 最后的外阴影规则同时保留原 inset 语义色描边。 | `src/styles/user-device.css` |
| 命中场景列直接显示 `demo-game` 等内部 ID | 先按 `matchedRuleId` 查当前规则并显示用户配置的进程名（去 `.exe`），仅找不到时回退原 ID。 | `src/pages/AutoPage.tsx` |
| 重复 CSS 声明 | 合并重复的 `.polling-segmented` 与 `.button-map-summary` 声明；只清理本轮确认重复项，未做无关大范围样式重写。 | `src/styles/user-profiles.css` |

新增专项脚本 `scripts/ui-handoff-fixes.mjs` 与报告/截图目录 `screenshots/ui-handoff-fixes/`，覆盖以下可复核结果：

- 快速开关在 **1428 / 1280 / 980** 宽打开前后，主卡、设备运行区、下方两栏的 `x/y/width/height` 最大差值均为 **0**（1428 原问题为主卡 134.39→198px、运行区下移 64px）。
- 自动切换开启时三张卡均“守护中”；关闭后三张卡均“自动切换已暂停”，恢复后回“守护中”。页脚只有非空节点。
- 遮罩右键不关闭、左键仍关闭；命中 `demo-game` 时界面显示进程名 `HuanDemo-Game`。
- 活动全部三张可见记录卡 `top/right/bottom/left = 1px`、圆角 14px。
- 指标卡、活动记录、运行卡、场景容器在 hover 前后底色/边框/阴影/位移符合上表；设置项和真实生成的备份条目无右移，`cursor:auto`。
- 在真实按键映射控件中把中键设为“锁定 DPI 阶段”、后退键设为“宏绑定”，产生 2/3/4 控件三类行：全部单行、高度均 52.88px；自动保存成功并实际产生设备备份。
- 在 1792、1600、1428、1366、1280、1200、1130、1121 八个并排宽度实测，按键映射卡与 DPI 卡高度均为 368.375px，底边差 0；1120 及以下保持上下排列。第二轮专项在 2180–760 的亮暗主题用例中新增并排等高等学校断言。

## 保留的既定边界

- 非法 DPI 输入（如 `0`）不会写入草稿；点击切换设备时该局部错误文本按既定规则丢弃，切设备继续。此交互策略在交接中被明确列为“未扩大处理”，本轮继续保持，专项脚本有现状断言。若产品希望“存在非法草稿时阻止离开/切换”，应作为独立需求设计错误草稿生命周期，不能把它与自动保存混为一谈。
- `.v2-control-note` 等已无节点的历史样式属于非行为性清洁项，本轮未删除，避免扩大回归面。
- 接收器的冻结提示与官方 HUB 去向保持原样；UI 工作没有重新开放任何接收器能力。
- 浏览器 Mock 结果不等同桌面 WebView2 或真机验收。未打包、未发版。

## 最终验证（2026-12-21）

| 套件 | 结果 |
| --- | --- |
| TypeScript `tsc --noEmit` + Vite production build | 通过 |
| 主 UI 回归 `scripts/ui-check.mjs` | **141 / 141**，0 控制台错误 |
| DPI 输入 `scripts/dpi-enter-check.mjs` | **45 / 45**，0 控制台错误 |
| 右键与切设备 `scripts/context-menu-check.mjs` | **36 / 36**，0 控制台错误；遮罩右键不关/左键关闭两项均为新期望 |
| 第二轮多宽度/明暗 `scripts/ui-design-round2.mjs` | **64 / 64**，0 控制台错误 |
| 本轮交接收尾 `scripts/ui-handoff-fixes.mjs` | **21 / 21**，0 控制台错误 |
| v0.24.1 键码弹窗与 DPI 色块内收 `scripts/ui-key-editor-check.mjs` | **22 / 22**，0 控制台错误 |

合计 **329 项通过，0 失败，0 控制台错误**。报告分别位于 `screenshots/ui-report.json`、`screenshots/dpi-enter-fix/report.json`、`screenshots/context-menu-check/report.json`、`screenshots/ui-design-round2/report.json`、`screenshots/ui-handoff-fixes/report.json`、`screenshots/ui-key-editor-check/report.json`。

## v0.24.1 追加修复

- v0.24.0 已先发布按键映射与 DPI 卡等高版本；随后用户反馈选择“键盘按键”时行内修饰键会重新撑高映射行、阶段指示灯色块贴边。v0.24.1 将键盘动作改成独立的官方 HUB 风格“键码编辑”弹窗：直接捕获物理 Ctrl+C 等组合，支持勾选与键码回退；行内仅显示 `Ctrl + C` 摘要，确认前后均保持行高 52.875px、双卡 368.375px。
- DPI 阶段指示色所在圆角行由零横向内边距改为 14px；实测最右色块距内行右边 15px、距外卡右边 32px、距行顶 9px。详见 [v0.24.1 发布说明](RELEASE_NOTES_v0.24.1.md) 与 `screenshots/ui-key-editor-check/`。
