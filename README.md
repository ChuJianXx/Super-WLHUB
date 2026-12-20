# Super WLHUB

面向万灵鼠标的本地配置中心。把板载配置、灯效、按键映射和宏录制放到一个桌面界面里，并可按前台应用自动切换配置。完全本地运行，无云端依赖。

![Super WLHUB 我的设备](screenshots/final-device.png)

## 功能

- **我的设备** — 读取型号、连接、电量、DPI、回报率、LOD 与三档配置；使用官方 HUB 的型号真实渲染图，可按型号切换外观，点击配置图标可自定义名称、颜色与图标。
- **配置** — DPI 六阶段与独立 XY、回报率、LOD、消抖、休眠、角度、传感器开关、滚轮灯效、按键映射、四槽宏与录制。修改自动写入并回读校验，普通交互约 90–100 ms。
- **按键映射** — 鼠标图对应五个按键的延伸控件，支持鼠标功能、键盘组合键、快捷功能、DPI、配置切换、宏绑定和禁用。
- **自动切换** — 按应用在前台时临时切换目标，离开后恢复原选择；支持每设备板载目标、本地软件配置与“快速开关”弹窗，停靠位置可选左上、右上、左下、右下。
- **设置** — 外观与启动、配置导入导出、官方 HUB 启动、设备备份与恢复。每台设备最多保留 3 份配置备份，连接时覆盖上一次连接备份；宏操作的独立备份不占用配置备份额度。
- **接收器屏幕（只读安全模式）** — 展示设备当前图片及 25 款万灵官方预设，可浏览、放大及使用屏幕/麦克风开关。v0.23.4 图片写入在真机出现写入报错与接收器周期断连，相关写入入口已全部撤回；详情见 [v0.23.5 紧急回滚说明](docs/RELEASE_NOTES_v0.23.5.md)。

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
3. 运行 `release/Super-WLHUB.exe`，或使用 `release/Super-WLHUB_0.23.5_x64-setup.exe` 安装。请勿使用已撤下的 v0.23.4 图片写入功能。
4. 在“我的设备”查看状态；在“配置”修改板载设置；在“自动切换”添加应用规则。

鼠标休眠时会保留最后读取的状态并显示“睡眠中 · 移动鼠标唤醒”，唤醒后自动刷新。首次启动或连接时自动备份当前配置；旧版数据目录继续沿用，已有设置和备份会保留并按新策略轮转。

详细操作见 [使用指南](docs/USAGE.md)。v0.23.0 的正式版交付见 [Super WLHUB 正式版报告](docs/V8_SUPER_WLHUB_USER_RELEASE.md)，v0.23.1 修复见 [v0.23.1 更新说明](docs/V9_DPI_LAYOUT_AND_MODEL_ARTWORK.md)，v0.23.3 见 [接收器图库与布局稳定说明](docs/V10_RECEIVER_GALLERY.md)，v0.23.5 见 [紧急只读回滚说明](docs/V12_RECEIVER_WRITE_INCIDENT.md) 与 [发布说明](docs/RELEASE_NOTES_v0.23.5.md)。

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
