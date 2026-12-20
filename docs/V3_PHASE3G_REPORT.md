# v3 阶段 3G 实施与验证报告：HUAN 接收器 LCD / 麦克风状态读写

版本：`0.9.0`  
前置：`0.8.0`（鼠标宏事件）。本阶段纠正了接收器 report type 0 的 HID 接口选择，成功读取并切换 HUAN 接收器 LCD/图像模式与麦克风状态，真实执行关闭→回读→恢复原值。

## 1. 接收器接口定位（纠正上一阶段探测）

上一阶段阶段 3D 在匹配 `usage_page == 0xFFFF` 时没有过滤 `usage() == 0`，打开的是 `MI_01&Col05` 复合接口，发送 feature report 返回 OS error 1。

对照 `HuanHid::open_best` 的筛选逻辑：接收器鼠标/厂商命令使用 **usage page `0xFFFF` 且 usage `0`** 的接口。正确接口为：

```text
A863 / MI_02 / Col?? usage_page=0xFFFF usage=0
path=\?\HID#VID_36A7&PID_A863&MI_02#...
```

在该接口以 report type 0 发送官方状态查询，收到 65 字节原始响应：

```text
dongleLcdState rt=0 raw=00 A1 00 00 01 05 86 FF 00...
audioMicState  rt=0 raw=00 A1 00 00 01 06 80 FF 00...
```

HuanHid 的协议解析器对同一数据返回 canonical payload：

```text
dongleLcdState ok len=1 data="FF"
audioMicState  ok len=1 data="FF"
```

因此 `0xFF` 表示当前状态为真。此前 report type 2 查询返回 `A3` 不可用，符合“这两个命令只走接收器 report type 0”的判断。

## 2. 官方协议

| 状态 | 读取 | 写入 |
|---|---|---|
| 接收器 LCD / 图像模式 | report type 0, group 5, cmd `0x86`, 声明长度 1 | report type 0, group 5, cmd `0x06`, data=`[bool]`, 声明长度 1 |
| 接收器麦克风/音频 | report type 0, group 6, cmd `0x80`, 声明长度 1 | report type 0, group 6, cmd `0x00`, data=`[bool]`, 声明长度 1 |

写入值按照官方 UI：`0` 关闭、`1` 开启（`setDongleLcdState(i)` / `setAudioMicState(i)`，i=0/1）。

## 3. 已实现能力

### 3.1 HuanHid 方法

新增：

- `read_dongle_lcd_state() -> Result<Option<bool>>`
  - 仅在 `connection == "receiver"` 时发起；有线连接直接返回 `Ok(None)`；
  - 使用 `exchange_with_type_len(5, 0x86, &[], report_type=0, attempts=3, declared=Some(1))`；
  - 响应首字节非 0 → true；设备返回 A3 → None。
- `set_dongle_lcd_state(enabled)`：report type 0 / group 5 / cmd `0x06` / `[enabled]`，等待 260 ms；错误注释为“接收器 LCD 状态”。
- `read_audio_mic_state()`：report type 0 / group 6 / cmd `0x80`，同样的 receiver-only 与不可用处理。
- `set_audio_mic_state(enabled)`：report type 0 / group 6 / cmd `0x00` / `[enabled]`，等待 320 ms。

### 3.2 型号能力

`ModelCapabilities.receiver_state: bool` 由官方模型目录 `UIFolder.includes("HUAN")` 生成：

- HUAN、HUAN M（目录前两项，UIFolder 含 HUAN）为 `true`；
- 其余 10 个非 HUAN 家族型号为 `false`；
- `set_receiver_state` 对不支持型号直接拒绝；真实设备还必须处于 `receiver` 连接（有线返回不可用，不伪造状态）。

### 3.3 服务层安全流程

新增 `ReceiverState { supported, connection, lcd_enabled, mic_enabled }` 与：

- `read_receiver_state(device_id)`：
  - 不支持的型号 → `supported=false`、两项 None；
  - 演示 HUAN → 返回内存接收器状态（初始均 true，仅界面模拟）；
  - 真实 → HID 串行锁内读取两项状态，返回实际连接与布尔值。
- `set_receiver_state(device_id, kind="lcd"|"mic", enabled)`：
  - 校验型号能力、kind 与真实连接；
  - 真实流程：锁定 HID → 打开设备 → **先读原值** → 写入目标布尔 → 等待 300 ms → **重新读取**；
  - 回读与目标不一致：自动尝试恢复原值并返回错误；写失败时提示原值未改变或需核对；
  - 成功写活动日志：原值、新值、回读确认，标题如“已关闭接收器 LCD 状态（万灵幻 HUAN 8K）”；失败记录 error 活动；
  - 演示模式：修改内存布尔值、记录活动并返回新状态。
- 新增 Tauri 命令 `cmd_read_receiver_state`、`cmd_set_receiver_state`，参数为可选 `device_id`、`kind`、`enabled`。

### 3.4 设置页界面

“设置与备份”右侧新增“接收器 LCD 与麦克风”卡片，仅当选中设备能力 `receiverState=true` 且为真实接收器连接或演示 HUAN 时显示：

- **接收器 LCD / 图像模式** 开关：对应 group 5 读写；
- **接收器麦克风状态** 开关：对应 group 6 读写；
- 加载时读取实际状态；切换按钮期间禁用两个开关防止并发；成功后更新回显并刷新；失败时重新读取当前真实状态；
- 说明：切换前读原值、写后回读、不一致自动恢复；有线连接/其他型号不把该状态当作真实硬件值；演示模式只模拟界面开关；不更改鼠标音频 DPI 数值；
- mockBridge 增加演示接收器状态与容量校验，仅 HUAN 虚拟设备开放。

## 4. 真实设备验证：开关、回读、恢复

`huan-receiver-toggle-probe`（真实 HUAN 8K，接收器通道、活动配置 1、零警告）日志见 `docs/evidence/phase3g-receiver-state-toggle.log`：

```text
connection=receiver active=1 warnings=[]
LCD target=true  original=Ok(Some(true))  set=Ok(()) readback=Ok(Some(true))
LCD target=false original=Ok(Some(true))  set=Ok(()) readback=Ok(Some(false))
LCD restored=Ok(Some(true))
MIC target=true  original=Ok(Some(true))  set=Ok(()) readback=Ok(Some(true))
MIC target=false original=Ok(Some(true))  set=Ok(()) readback=Ok(Some(false))
MIC restored=Ok(Some(true))
```

结论：

- 读取两项原值为 true；
- 写入 true 幂等、读回 true；
- 写入 false 后读回 false；
- 恢复写入 true 后读回 true；
- 最终接收器 LCD 与麦克风状态均恢复为原始开启，零警告。

相关只读原始日志：

- `docs/evidence/phase3g-receiver-state-probe.log`：正确 `MI_02` usage-0 接口 report type 0 原始 65 字节响应；report type 2 返回 A3。
- `docs/evidence/phase3g-receiver-state-check.log`：HuanHid 解析器对两命令返回 `data="FF"`。
- `docs/evidence/phase3g-receiver-state-toggle.log`：上述开关/回读/恢复过程。

## 5. 自动化验证

### 5.1 Rust：59 项全部通过

```text
running 59 tests
...........................................................
test result: ok. 59 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

新增 `receiver_state_is_capability_gated_and_toggle_logged_in_demo_mode`：

- 演示 HUAN 初始 LCD/MIC 均 true；
- 关闭 LCD → 仅 LCD false，MIC 仍 true；
- 关闭 MIC → MIC false；未知 kind 拒绝；
- YING 能力 false → read 返回 unsupported，set 拒绝；
- 恢复两项 true 后活动日志存在接收器 LCD/麦克风状态记录；
- 原有 58 项全部保持通过。

### 5.2 Playwright：77 项全部通过，0 控制台错误

```json
{ "ok": true, "checks": 77, "passed": 77, "failedChecks": [], "consoleErrors": [] }
```

新增覆盖：

- 演示 HUAN 设置页显示接收器 LCD 与麦克风两个开关，初始均开启；
- 点击 LCD 开关 → aria-checked false，麦克风仍 true，提示包含“接收器 LCD 状态”；
- 再点 LCD → 恢复 true；
- 点击麦克风 → false；再点 → 恢复 true；
- 原有 72 项全部保持通过。

截图：`screenshots/12-settings.png`（包含接收器 LCD 与麦克风卡片及官方 HUB 卡片）。

## 6. 边界与后续

- 本阶段仅实现 **LCD/图像模式的启用状态布尔值** 与 **麦克风状态布尔值**；没有实现接收器 LCD 图片上传/裁剪/删除（`getImageInfo / setImageToFw / setDeleteUsrImage` 等较长流程），也没有实现 RF 配对、1K 接收器切换或接收器屏幕像素内容读取。
- 实机验证的是状态寄存器读写与回读；未对屏幕显示内容拍照核对，也未验证麦克风音频通路实际开关的声学效果。
- `0xFF` 原始值按非 0 归一为 true，写回使用官方 UI 的 0/1；`0xFF` 与 `1` 在设备内部是否还有额外含义未进一步调查。
- 演示模式的状态为内存模拟，不代表真实接收器；仅真实 receiver 连接与能力型号开放切换。
- 完整多灯区灯效、RF 配对、LCD 图片、1K 接收器与其余型号真机适配仍未完成，阶段 3 目标保持进行中。

| 产物 | 大小 | SHA-256 |
|---|---:|---|
| `release/HUAN-HUB-Local.exe`（便携版 v0.9.0） | 8,454,144 字节（约 8.06 MiB） | `92fc73ddcfbb602cbef4c8863a22a0d912f823ae66c46b2796ad9c6267edd622` |
| `release/HUAN-HUB-Local_0.9.0_x64-setup.exe`（NSIS 安装包） | 2,368,426 字节（约 2.26 MiB） | `90f8d192d7fbc68039d72731141f6aec3b98d26ba8409f2d96dbaadae899a461` |

其余发布文件（便携 ZIP、源码 ZIP）的 SHA-256 记录在 `release/SHA256SUMS.txt`。最终 v0.9.0 EXE 已完成启动烟测：进程响应正常，隔离数据目录首启连接真实 `2.4GHz · 8K 接收器`，当前配置 1，v2 数据正常写入。
