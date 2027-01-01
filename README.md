# Super WLHUB

[![License: MITNC-1.0](https://img.shields.io/badge/License-MITNC--1.0-red.svg)](LICENSE)

面向万灵鼠标的本地配置中心。把板载配置、灯效、按键映射和宏录制放到一个桌面界面里，并可按前台应用自动切换配置。完全本地运行，无云端依赖。

> [!IMPORTANT]
> **当前正式版：v0.9.12（由刃 PONG ZERO 真机整套测试通过；配置切换即时显示与回读误报修复）。** 本版在 v0.9.11 基础上：超级由刃配置切换点击后立即乐观显示目标标签，原站仍完整读取配置并在加载完成前保持编辑禁止；修复 SUPER 接收器切换后约半秒内 `0x85` 回读返回 `0xA4` 导致 Hub 手动/自动切换误报“切换后回读结果无效”的问题（有界重试回读，从不重发 SET）。同时保留 v0.9.11 的切页读取修复、v0.9.10 的隐藏启动与万灵断电刷新修复、v0.9.9 的由刃 PONG ZERO 支持、v0.9.8 的赛洛斯 V6S DPI 与万灵系 UI。**接收器图片写入仍只读**，详情见 [v0.9.12 发布说明](docs/RELEASE_NOTES_v0.9.12.md)、[由刃适配说明](docs/OYREIN_ADAPTATION.md)、[v0.9.11 发布说明](docs/RELEASE_NOTES_v0.9.11.md) 与 [协作者规则](AGENTS.md)。

> [!NOTE]
> **由刃 PONG ZERO 支持范围（v0.9.12 正式发布）：** **项目所有者已完成整套真机测试并确认全部跑通**，覆盖只读、写入与恢复、自动切换/接管/恢复及既有功能回归。v0.9.12 优化配置切换体验：点击后页脚目标配置标签即时显示（原站 `switchProfile` 本地补丁，仅 UI 顺序；`busy`/SUPER 写保护与完整 `load()` 不变），并修复 SUPER 0.4.11 接收器切换后短暂 `0xA4` 导致 Hub 回读误报的问题（真机帧日志验证；不重发 SET）。完整记录见 [v0.9.12 发布说明](docs/RELEASE_NOTES_v0.9.12.md)、[由刃适配说明](docs/OYREIN_ADAPTATION.md)、[本地补丁记录](public/oyrein/LOCAL_PATCHES.md) 与 [真机验收记录](docs/OYREIN_ACCEPTANCE_CHECKLIST_v0.9.9.md)。

## 超级由刃（SuperOyrein）相关链接

- **上游项目首页（原站前端与协议实现）**：[Nuitfanee/superoyrein](https://github.com/Nuitfanee/superoyrein)
- **上游 Releases（SUPER 固件与版本发布）**：[Nuitfanee/superoyrein Releases](https://github.com/Nuitfanee/superoyrein/releases)
- **上游云端固件下载**：[蓝奏云下载页](https://wwbwg.lanzouv.com/b0szcm9he)（提取码：`1234`；嵌入页面点击该入口时会复制提取码并显示原站提示）
- **本项目的由刃适配文档**：[由刃 PONG ZERO 适配说明](docs/OYREIN_ADAPTATION.md) · [v0.9.12 发布说明](docs/RELEASE_NOTES_v0.9.12.md) · [本地补丁记录](public/oyrein/LOCAL_PATCHES.md) · [真机验收记录（v0.9.9）](docs/OYREIN_ACCEPTANCE_CHECKLIST_v0.9.9.md)

> 超级由刃原站前端按上游 MIT 许可随本项目分发；由刃固件、厂商升级器与刷写程序不随本项目提供，Hub 本身不下载或刷写固件。来源与许可见 [第三方材料说明](THIRD-PARTY-NOTICES.md)。

![Super WLHUB 我的设备](screenshots/final-device.png)

## 功能

- **我的设备** — 读取型号、连接、电量及六项传感器概览（当前 DPI、回报率、静默高度、消抖、休眠、角度调整）与三档配置；“编辑当前配置”右侧是同宽同高的自动切换胶囊开关，左侧为雷达小图标与固定标签，整张卡片可点击，开启整卡绿色、关闭为绿色描边透明底。使用官方 HUB 的型号真实渲染图，可按型号切换外观，点击配置图标可自定义名称、颜色与图标。
- **配置** — DPI 六阶段与独立 XY、回报率、LOD、消抖、休眠、角度、传感器开关、滚轮灯效、按键映射、四槽宏与录制。六张传感器开关卡按官方 HUB 顺序排列为“移动同步、高速模式、极速模式 / 波纹控制、直线修正、按键组合”，每项标题后有小问号，悬停或键盘聚焦时以淡入上移并带轻微缩放的过渡显示官方功能说明。键盘动作通过“键码编辑”弹窗直接捕获组合键，确认后行内仅显示摘要，不改变行高；阶段指示灯色在内嵌圆角行中保留均匀留白。修改自动写入并回读校验。
- **按键映射** — 官方风格两级交互：第一层围绕鼠标显示左键、前进侧键、后退侧键（左列）与中键、右键（右列）的当前映射；点击后在第二层选择目标。二级页面与键码编辑弹窗的返回按钮统一回到一级页面，弹窗进入与退出均有过渡动画，弹窗内不重复堆叠灰色描述小字。支持现有的鼠标键、键盘组合、快捷功能、DPI、板载配置、宏指令与禁用。宏指令三模式与官方 HUB 一致：`宏执行N次`（固定次数 1–255，类型 `0x10`）、`宏执行直至按键释放`（按住重复，类型 `0x11`）、`宏执行直至按键再次被按下`（再次按下停止，类型 `0x12`）。鼠标动作与宏步骤图标按实际左右/中/前后侧键高亮，并区分按下与松开。
- **自动切换** — 按应用在前台时临时切换目标，离开后恢复原选择；支持每设备板载目标、本地软件配置与“快速开关”弹窗，停靠位置可选左上、右上、左下、右下。总开关也可在系统托盘的原生勾选项“自动切换配置”中控制，✓ 表示启用；常规状态只保留短标题与固定字段，异常也仅保留短标题，不显示恢复失败原因或毫秒重试小字。没有任何在线设备时整页改为与配置页一致的连接引导，重连后直接恢复原页面。
- **设置** — 外观与启动、配置导入导出、官方 HUB 启动、设备备份与恢复。官方 HUB 入口位于左列底部，只负责检测并启动外部官方程序，不桥接或接管其HID。每台设备最多保留 3 份配置备份，连接时覆盖上一次连接备份；宏操作的独立备份不占用配置备份额度。
- **HUAN 接收器屏幕** — v0.9.8 **保持只读**：可读预览、导出与浏览预设，前端隐藏写入口，Rust服务拒绝应用图片、替换主图、恢复图片导出和清除主外关联。此前短时回读或所谓“真机可逆”结果不足以证明长期安全，实机仍复现写入后异常。接收器写入的研究与适配权限向所有贡献者开放，后续如何用完整证据重新开放见 [无线图片修复记录与开放适配说明](docs/RECEIVER_IMAGE_WIRELESS_REPAIR.md)。
- **BEAST X V2** — 在基础配置之上提供专属精确 LOD（0.7–2.0mm/标准或精准）、BHop 滚轮滤波、传感器位置与动态 DPI 曲线；专属卡保持紧凑，曲线在独立弹窗编辑，扩展随完整配置备份并进入差异回写。像素、时长与枚举规则见 [V2协议适配记录](docs/BEAST_X_V2_PROTOCOL.md)，真实V2硬件仍待测试反馈。

## 设备支持

| 类型 | 状态 |
|---|---|
| 万灵幻 HUAN 8K（有线 `36A7:A864` / 8K 接收器 `36A7:A863`） | 真机验证 |
| 官方 HUB 目录其余11款（含影 YING、BEAST G、花•兽 Mini 等） | 已启用发现、普通配置与宏；依据官方能力表、公开 WLMouse 生产客户端与本地固件静态交叉，非本项目逐型号实机验收 |
| BEAST X V2（有线 `36A7:A857` / 8K 接收器 `36A7:A856`） | 基础配置、专属精确LOD/BHop/传感器位置/动态DPI已接入并通过协议测试与Mock界面验证；非本项目实体验收，512B扩展屏幕仅协议解析基础 |
| 赛洛斯 Scyrox V6S（有线/接收器 `395A:000C`） | 独立 Provider：配置、精确 LOD、赛场模式、改键与宏的真机往返验证；v0.9.8 加入 DPI 100–50000 / 步进 1 / 5 档（PAWNext1 类规格）并按万灵设计系统重做页面 |
| 由刃 PONG ZERO（原厂/SUPER；USB 有线 `373E:0085` / 2.4 GHz 接收器 `373E:0086`） | v0.9.12 正式发布：内嵌原站前端并接入本地唯一 HID 管理；**项目所有者已完成整套真机测试并全部跑通**（只读、写入与恢复、自动切换与既有功能回归）；v0.9.12 配置切换点击即显示目标、修复回读误报，详见 [v0.9.12 发布说明](docs/RELEASE_NOTES_v0.9.12.md) 与 [真机验收记录](docs/OYREIN_ACCEPTANCE_CHECKLIST_v0.9.9.md) |
| 键盘 | 暂不支持 |

HUAN 8K 基础设置在本项目完成真机验证；其余目录型号与 V2 依据官方配置、公开生产客户端及本地固件静态证据启用。v0.9.9 不开放任何型号的接收器图片写入；贡献者可依照开放的适配规则补充证据和实现。

## 界面

| 自动切换 | 配置 |
|---|---|
| ![自动切换](screenshots/final-auto.png) | ![配置](screenshots/final-profiles.png) |

![设置](screenshots/final-settings.png)

## 使用

1. 关闭其它正在占用鼠标的配置工具。
2. 使用数据线直连鼠标，或插入已配对的兼容接收器并打开鼠标；一次优先只连接一只待配置设备。
3. 运行 `release/Super-WLHUB.exe`，或使用 `release/Super-WLHUB_0.9.12_x64-setup.exe` 安装（也可在 GitHub Release 下载安装器 / 便携 ZIP，并用 `SHA256SUMS.txt` 校验）。接收器图片在本版只读。
4. 在“我的设备”查看状态；在“配置”修改板载设置；在“自动切换”添加应用规则。

本地 `release/` 顶层只保留当前 v0.9.12 正式单文件 exe、安装器、便携 ZIP、许可与校验清单；旧版 0.9.7 / 0.9.8 / 0.9.9 / 0.9.10 / 0.9.11 安装包与便携包收在 `release/archive/`，整理前备份、旧候选、证据与日志在仓库外 `oyrein-artifacts/`（不随发行或提交）。v0.9.12 包含由刃 PONG ZERO 支持、配置切换即时标签与回读误报修复；安装包与便携版均包含原站前端资源（含 `public/oyrein/LOCAL_PATCHES.md` 记录的本地补丁）及 `LICENSE-SuperOyrein-MIT.txt` / `NOTICE-SuperOyrein.md`。v0.9.9 已完成整套真机测试，v0.9.12 为运行态补丁，验证范围与记录见 [v0.9.12 发布说明](docs/RELEASE_NOTES_v0.9.12.md) 与 [真机验收记录](docs/OYREIN_ACCEPTANCE_CHECKLIST_v0.9.9.md)。

鼠标休眠时会保留最后读取的状态并显示“睡眠中 · 移动鼠标唤醒”，唤醒后自动刷新。首次启动或连接时自动备份当前配置；旧版数据目录继续沿用，已有设置和备份会保留并按新策略轮转。

详细操作见 [使用指南](docs/USAGE.md)。当前正式版本见 [v0.9.12 发布说明](docs/RELEASE_NOTES_v0.9.12.md) 与 [由刃适配说明](docs/OYREIN_ADAPTATION.md)；上一版见 [v0.9.11 发布说明](docs/RELEASE_NOTES_v0.9.11.md)；[v0.9.1 发布说明](docs/RELEASE_NOTES_v0.9.1.md) 保留为回退前基线。v0.23.0–v0.9.9 的历史发布说明与事故证据保留在 `docs/`，不用于推断当前接收器写入范围或型号支持。

## UI 设计交接

- 接手入口：[docs/UI_DESIGN_HANDOFF.md](docs/UI_DESIGN_HANDOFF.md) — 技术栈、Mock 启动、页面/组件地图、设计令牌、截图、状态覆盖、测试方法与第一轮任务建议。
- 协作边界与当前状态：[AGENTS.md](AGENTS.md) — 接收器写入门禁、证据要求、型号适配约定、UI规范与发布规则。
- 初始交接压缩包：`handoff/Super-WLHUB-UI-Handoff-v0.23.5.zip`，包含当时的设计手册与基线截图，保留为交接快照。
- 历史交付：[UI_HANDOFF_FOLLOWUP.md](docs/UI_HANDOFF_FOLLOWUP.md) 保留早期界面验收记录。v0.27.2 的传感器卡片重排与提示见其发布说明；v0.27.3 的无线图片修复、全型号静态启用、V2扩展与字段契约测试见该版发布说明；v0.9.0 的实机抓包适配、通道能力门禁、Busy恢复与完整发布验证见 [v0.9.0 发布说明](docs/RELEASE_NOTES_v0.9.0.md)，当前基线见 [v0.9.12 发布说明](docs/RELEASE_NOTES_v0.9.12.md)。
- 界面内指引：“设置 → 官方 HUB”位于左列底部，支持自动检测、手动路径、保存与启动外部官方程序；“我的设备 → 接收器屏幕”在v0.9.8仅保留只读预览和状态控制。

## 开发与验证

- 前端：React + TypeScript + Vite
- 桌面：Tauri 2
- 核心：Rust，本地 HID 读写
- 许可证：[MITNC-1.0（MIT + NO CLAUDE License）](LICENSE)，SPDX：`LicenseRef-MITNC-1.0`。许可证正文取自 [the-shop/mitnc](https://github.com/the-shop/mitnc) 的 `main`（提交 `c60939f0d38bcd3368c16680de33d2cf96adb87a`），版权行按上游应用说明替换为本项目贡献者。

```powershell
npm run typecheck
npm run build
npm run test:ui
cargo test --workspace --locked
```

协议研究基于 [ChuJianXx/huan-wheel-light-fix](https://github.com/ChuJianXx/huan-wheel-light-fix) 与官方 HUB 的公开前端行为。Super WLHUB 是独立本地工具，非万灵官方发行版；固件升级请使用官方 HUB。
