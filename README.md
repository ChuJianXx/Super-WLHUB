# Super WLHUB

面向万灵鼠标的本地配置中心。把板载配置、灯效、按键映射和宏录制放到一个桌面界面里，并可按前台应用自动切换配置。完全本地运行，无云端依赖。

> [!IMPORTANT]
> **项目阶段：UI 设计交接，幻接收器模块已冻结。** 后续只进行非接收器的界面与交互设计，不再开发、修复或改版幻接收器相关模块。屏幕图片、随机图、配对、固件升级等接收器专属功能**请前往万灵官方 HUB**。接手者先读 [GPT / 协作者规则](AGENTS.md) 与 [UI 设计交接手册](docs/UI_DESIGN_HANDOFF.md)。

![Super WLHUB 我的设备](screenshots/final-device.png)

## 功能

- **我的设备** — 读取型号、连接、电量、DPI、回报率、LOD 与三档配置；使用官方 HUB 的型号真实渲染图，可按型号切换外观，点击配置图标可自定义名称、颜色与图标。
- **配置** — DPI 六阶段与独立 XY、回报率、LOD、消抖、休眠、角度、传感器开关、滚轮灯效、按键映射、四槽宏与录制。键盘动作通过“键码编辑”弹窗直接捕获组合键，确认后行内仅显示摘要，不改变行高；阶段指示灯色在内嵌圆角行中保留均匀留白。修改自动写入并回读校验。
- **按键映射** — 鼠标图对应五个按键的延伸控件，支持鼠标功能、键盘组合键、快捷功能、DPI、配置切换、宏绑定和禁用。
- **自动切换** — 按应用在前台时临时切换目标，离开后恢复原选择；支持每设备板载目标、本地软件配置与“快速开关”弹窗，停靠位置可选左上、右上、左下、右下。
- **设置** — 外观与启动、配置导入导出、官方 HUB 启动、设备备份与恢复。每台设备最多保留 3 份配置备份，连接时覆盖上一次连接备份；宏操作的独立备份不占用配置备份额度。
- **接收器屏幕（已冻结，只读遗留）** — 仅保留当前只读预览、官方图库浏览与既有开关，并在卡片中明确提示“幻接收器模块暂停开发，请前往官方 HUB”。v0.23.4 图片写入已撤回，相关写入入口与后续迭代全部停止；详情见 [v0.23.5 紧急回滚说明](docs/RELEASE_NOTES_v0.23.5.md)。

## 设备支持

| 类型 | 状态 |
|---|---|
| 万灵幻 HUAN 8K（有线 `36A7:A864` / 8K 接收器 `36A7:A863`） | 真机验证 |
| 官方 HUB 1.0.43 目录其余鼠标型号 | 已保留型号目录、能力校验、配置模型与界面接口；按官方能力显示，不等同于完成真机验证 |
| 带屏幕接收器的其它型号（包括花兽 V2） | 当前官方目录未收录花兽 V2 的型号/PID 与能力，未启用入口；需补充官方型号资料并完成协议验证后接入 |
| 键盘 | 暂不支持 |

当前实物通道为 HUAN 8K。其它型号按能力表预留接口，不套用 HUAN 的限制，也不会把未验证型号标为实机支持。

## 界面

| 自动切换 | 配置 |
|---|---|
| ![自动切换](screenshots/final-auto.png) | ![配置](screenshots/final-profiles.png) |

![设置](screenshots/final-settings.png)

## 使用

1. 关闭其它正在占用鼠标的配置工具。
2. 使用数据线直连 HUAN 8K，或插入已配对的 8K 接收器并打开鼠标。
3. 运行 `release/Super-WLHUB.exe`，或使用 `release/Super-WLHUB_0.24.1_x64-setup.exe` 安装。请勿使用已撤下的 v0.23.4 图片写入功能。
4. 在“我的设备”查看状态；在“配置”修改板载设置；在“自动切换”添加应用规则。

鼠标休眠时会保留最后读取的状态并显示“睡眠中 · 移动鼠标唤醒”，唤醒后自动刷新。首次启动或连接时自动备份当前配置；旧版数据目录继续沿用，已有设置和备份会保留并按新策略轮转。

详细操作见 [使用指南](docs/USAGE.md)。v0.23.0 的正式版交付见 [Super WLHUB 正式版报告](docs/V8_SUPER_WLHUB_USER_RELEASE.md)，v0.23.1 修复见 [v0.23.1 更新说明](docs/V9_DPI_LAYOUT_AND_MODEL_ARTWORK.md)，v0.23.3 见 [接收器图库与布局稳定说明](docs/V10_RECEIVER_GALLERY.md)，v0.23.5 见 [紧急只读回滚说明](docs/V12_RECEIVER_WRITE_INCIDENT.md) 与 [发布说明](docs/RELEASE_NOTES_v0.23.5.md)。当前版本见 [v0.24.1 发布说明](docs/RELEASE_NOTES_v0.24.1.md)，上一版见 [v0.24.0](docs/RELEASE_NOTES_v0.24.0.md)。

## UI 设计交接

- 接手入口：[docs/UI_DESIGN_HANDOFF.md](docs/UI_DESIGN_HANDOFF.md) — 技术栈、Mock 启动、页面/组件地图、设计令牌、截图、状态覆盖、测试方法与第一轮任务建议。
- 协作边界：[AGENTS.md](AGENTS.md) — 幻接收器模块冻结、禁止写入验证、允许的 UI 范围、提交与发布约定。
- 初始交接压缩包：`handoff/Super-WLHUB-UI-Handoff-v0.23.5.zip`，包含当时的设计手册与基线截图，保留为交接快照。
- GPT 交付已返回并复核：[UI_HANDOFF_FOLLOWUP.md](docs/UI_HANDOFF_FOLLOWUP.md) — 接受两轮 UI、DPI 输入、右键与切设备保存改动；完成暂停状态、遮罩右键、活动边框、悬停可信度、快速开关重新布局与按键映射行高等收尾。v0.24.1 进一步把键盘动作改为键码编辑弹窗，所有动作（含键盘组合）保持按键映射行 52.875px、双卡 368.375px，并内收 DPI 阶段色块；合计 329 项 Browser Mock 验证通过。
- 界面内指引：“我的设备 → 接收器屏幕”的琥珀提示条说明模块暂停与官方 HUB 去向，并提供“前往官方 HUB”按钮；“设置 → 官方 HUB”保留路径检测与启动。

## 开发与验证

- 前端：React + TypeScript + Vite
- 桌面：Tauri 2
- 核心：Rust，本地 HID 读写
- 许可证：MIT

```powershell
npm run typecheck
npm run build
npm run test:ui
cargo test -p huan-core --lib
```

协议研究基于 [ChuJianXx/huan-wheel-light-fix](https://github.com/ChuJianXx/huan-wheel-light-fix) 与官方 HUB 的公开前端行为。Super WLHUB 是独立本地工具，非万灵官方发行版；固件升级请使用官方 HUB。
