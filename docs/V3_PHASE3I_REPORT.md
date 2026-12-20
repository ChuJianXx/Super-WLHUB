# v3 阶段 3I 实施与验证报告：灯效按型号能力开放（离线演示范围）

版本：`0.11.0`  
前置：`0.10.0`（接收器图片元数据）。本阶段把灯效选择器从固定“常亮/呼吸/关闭”扩展为按官方模型目录的 `LightEffects` 能力列表生成，并明确区分已验证的真实 HID 路径与离线演示效果。**没有把模式 1/2 宣称为已实机验证。**

## 1. 官方证据

官方前端 `lightSelect` 由 `cardData.lightEffects` 构建，效果码与标签：

| 效果码 | 官方标签 | 本版本标签 |
|---:|---|---|
| 1 | Spectrum | 频谱 |
| 2 | Wave | 波浪 |
| 4 | SingleColor | 常亮 |
| 5 | BreathColor | 呼吸 |
| 6 | BatteryIndicator | 电量指示 |
| 0 | Disable | 关闭 |

官方模型目录：

- HUAN：`LightEffects = 4,5` → 仅常亮、呼吸、关闭；
- 影 YING：`LightEffects = 1,2,4,5` → 频谱、波浪、常亮、呼吸、关闭；
- BEAST X 等：`4,5`；
- 目录内没有型号声明 6（电量指示），因此本版本不会显示或写入模式 6。

官方 UI 对通用多效果使用另一套参数化写入（含 `lightDeviceID`、速度映射、模式 2 标志位与颜色数组），与本地 HUAN 已验证的 21 字节色表读改协议不同。该通用协议未在本机其他实体型号上验证，因此本阶段只做目录驱动的离线演示与能力校验。

## 2. 已实现能力

### 2.1 Rust 灯效校验

- `WheelLighting::validate_and_normalize` 允许官方效果码集合 `0,1,2,4,5,6`（仅格式层），不再硬编码仅 0/4/5。
- `catalog::validate_profile_for_model` 继续按每个型号 `capabilities.light_effects` 强制门控：
  - HUAN 提交模式 1 或 2 → 返回“不支持灯效模式”；
  - 影 YING 提交模式 2 → 可保存到演示快照（mock 设备），演示数据 `raw_effect[0]=2`、速度保留；
  - 影 YING 提交未声明的模式 6 → 拒绝。
- 真实 HID 通道仍仅 HUAN；已验证的 `write_profile_diff` 只面对 HUAN 的 4/5 模式，未替换真实滚轮协议。
- 演示设备模式 1/2 只是本地 `raw_effect` 预览数据，不发送到真实设备。

### 2.2 配置中心灯效 UI

- 根据当前设备 `capabilities.lightEffects` 生成选项，顺序按官方效果码：
  - HUAN：常亮、呼吸、关闭（与之前一致）；
  - 影 YING（演示）：频谱、波浪、常亮、呼吸、关闭。
- 状态文案、顶部摘要支持频谱/波浪/电量指示等标签；模式 1/2 的预览增加离线 CSS 色彩旋转/波浪动画（仅视觉预览）。
- 保存前 `validateDraft`、`save` 和 UI 警示统一改为“按当前型号官方效果列表”校验，修复了此前只硬编码 0/4/5 的双重检查。
- 选择离线演示模式（如 YING 的频谱/波浪）时，卡片标题与脚注明确说明：
  - 效果码与选项来自官方模型目录；
  - 仅在离线演示设备中保存为预览，不代表真实硬件写入协议；
  - 真实 HID 当前只验证 HUAN 的关闭/常亮/呼吸 21 字节滚轮协议。
- mockBridge 灯效校验改为 `mode==0 || caps.lightEffects.includes(mode)`；HUAN 演示仍只接受 4/5。

## 3. 验证

### 3.1 Rust：60 项全部通过

```text
running 60 tests
............................................................
test result: ok. 60 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

新增 `lighting_effect_codes_follow_each_models_official_capability_list`：

- 影 YING 演示配置设模式 2 波浪、速度 3 → 应用成功，快照 `mode=2, speed=3, raw_effect[0]=2`；
- HUAN 提交模式 1 → 拒绝，错误包含“不支持灯效模式”；
- 影 YING 提交目录未声明的模式 6 → 拒绝；
- 原有 59 项全部保持通过。

### 3.2 Playwright：81 项全部通过，0 控制台错误

```json
{ "ok": true, "checks": 81, "passed": 81, "failedChecks": [], "consoleErrors": [] }
```

新增覆盖：

- 在配置中心切到影 YING，灯效模式选项包含“频谱 / 波浪 / 常亮 / 呼吸”，不包含“电量指示”；
- 选择“波浪”并保存，提示成功且保存后活动选项回读为“波浪”；
- 切回幻 HUAN，灯效模式仍只有“常亮 / 呼吸 / 关闭”，不含频谱、波浪、电量指示；
- 原有 78 项全部保持通过。

截图：`screenshots/24-ying-wave-effects.png`（影 YING 离线演示波浪效果；界面脚注明确真实 HID 当前仅验证 HUAN 的已验证模式）。

## 4. 边界与后续

- 本阶段仅完成**目录驱动 UI 与离线演示数据**；模式 1 频谱、2 波浪、6 电量指示的真实 HID 协议（通用 `SetLightEffect` 参数、灯区/颜色数组/灯珠布局）尚未实现或实机验证。
- 真实设备当前仍仅支持 HUAN 滚轮灯区 0 的 0/4/5 模式；其他型号真实灯区/多 RGB 灯珠未适配。
- 影 YING 演示波形只是 CSS 视觉预览，不代表实际灯效或硬件行为。
- 完整多灯区/多灯珠/多效果真机适配、RF 配对、1K 接收器、LCD 图片上传/删除与宏回放物理验证仍未完成；阶段 3 目标保持进行中。

| 产物 | 大小 | SHA-256 |
|---|---:|---|
| `release/HUAN-HUB-Local.exe`（便携版 v0.11.0） | 8,465,920 字节（约 8.07 MiB） | `10ff06276e5fd87859b058cda3fda4636f6a052aec8f8d18a59d984354b61f03` |
| `release/HUAN-HUB-Local_0.11.0_x64-setup.exe`（NSIS 安装包） | 2,374,343 字节（约 2.26 MiB） | `41fe927ff5ed83f54221ac60654f8b4b0a25e6a3e3b348252da82bd9b7452097` |

其余发布文件（便携 ZIP、源码 ZIP）的 SHA-256 记录在 `release/SHA256SUMS.txt`。最终 v0.11.0 EXE 已完成启动烟测：进程响应正常，隔离数据目录首启连接真实 `2.4GHz · 8K 接收器`，当前配置 1，v2 数据正常写入。
