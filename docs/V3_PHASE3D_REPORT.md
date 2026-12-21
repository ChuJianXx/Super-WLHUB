# v3 阶段 3D 实施与验证报告：宏滚轮事件、按键宏绑定、接收器能力探测

版本：`0.6.0`  
前置：`0.5.0`（四槽板载宏基础编辑）。本阶段把宏编辑器扩展到滚轮、把宏绑定正式开放到按键映射，并完成接收器按键/状态通道的只读能力探测。

## 1. 宏滚轮事件

官方 UI 宏读取器 `AC` 对操作码 `16` 的解码：

```text
[16, 1] → 滚轮上滚
[16, 0] → 滚轮下滚
```

实现：

- Rust `MacroStep` 新增 `ScrollUp` / `ScrollDown`，serde 标签为 `scrollUp` / `scrollDown`。
- `encode_macro_steps`：分别输出 `[16, 1]`、`[16, 0]`，每条 2 字节。
- `decode_macro_steps`：识别 opcode 16；载荷第 2 字节为 1 时上滚，其余按官方读取器规则归为下滚。
- 宏编辑器新增“添加滚轮上滚”“添加滚轮下滚”按钮；步骤列表显示滚轮方向与“操作码 16 · 2 字节”，可单独删除。
- 原有鼠标按键 opcode 1（相对上次鼠标码的按下/松开编码）仍未猜测实现；读到该码时整槽保持只读原始宏。

### 真实设备验证：滚轮事件写入/恢复

`huan-macro-service-check`（真实 `HubService` + 隔离数据目录，空槽 1）写入 17 字节：

```text
raw=02 06 20 50 03 06 21 01 2C 02 04 03 04 10 01 10 00
```

对应步骤：

```text
KeyDown C → Delay 80 → KeyUp C → Delay 300 → KeyDown A → KeyUp A → ScrollUp → ScrollDown
```

服务层回读步骤与原始 17 字节一致；写入前备份、删除后空槽回读、删除前备份、从备份恢复（仍为 17 字节/相同步骤）、最终删除清理全部通过：

```text
[svc] after write slot=1 name="测试宏回读" size=17 steps=[... ScrollUp, ScrollDown] raw=02 06 20 50 03 06 21 01 2C 02 04 03 04 10 01 10 00
[svc] restored slot=1 name="测试宏回读" size=17 steps=[... ScrollUp, ScrollDown]
MACRO SERVICE CHECK PASSED
```

日志：`docs/evidence/phase3d-macro-scroll-check.log`。

## 2. 按键绑定宏

官方按键动作类型：

| 类型 | 名称 | 负载（已实机回读） |
|---:|---|---|
| 16 (0x10) | 宏 I，可设循环次数 | `[slot_hi, slot_lo, repeats]` |
| 17 (0x11) | 宏 II | `[slot_hi, slot_lo]` |
| 18 (0x12) | 宏 III | `[slot_hi, slot_lo]` |

按键映射界面新增“宏绑定（槽位 1–4）”动作：

- 选择绑定模式。**v0.25.0 根据官方前端 `Macro1/2/3` 文案与构造纠正**：`0x10` 为“宏执行N次”，`0x11` 为“宏执行直至按键释放”，`0x12` 为“宏执行直至按键再次被按下”；后两者并非“单次播放”。历史原始记录保留如下，当前说明见 `RELEASE_NOTES_v0.25.0.md`。
- 选择宏槽位 1–4；
- 宏 I 可选循环次数 1–255（常用 1/2/3/4/5/8/10/16/32 预设，读取到的其他合法值也会保留）；
- 前端与 Rust 校验模式 1..=3、槽位 1..=4、循环次数 1..=255；模式 II/III 将循环次数归一为 1；
- 绑定随板载配置保存、备份、回读、恢复默认与本地软件配置生效；宏槽本身仍为整机共享。

### 真实设备验证：宏绑定写入/回读/恢复

在非活动配置 3 的前进侧键（槽位 5）上追加测试，活动配置 1 不动：

```text
[phase3b] macro I slot 2 repeat 3: accepted and read back ButtonMapping { button_code: 5, action: Macro { mode: 1, slot: 2, repeats: 3 } }
           raw=[03 05 00 10 03 00 02 03 00 00 00 00 00 00 00]
[phase3b] macro II slot 3: accepted and read back ButtonMapping { button_code: 5, action: Macro { mode: 2, slot: 3, repeats: 1 } }
           raw=[03 05 00 11 02 00 03 00 00 00 00 00 00 00 00]
[phase3b] restored button5=ButtonMapping { button_code: 5, action: MouseButton { code: 5 } } warnings=[]
PHASE3B BUTTON CHECK PASSED
```

设备接受宏 I（type 0x10，负载长度 3：槽位 `00 02`、循环 `03`）与宏 II（type 0x11，长度 2：槽位 `00 03`），回读一致，并已通过完整差异恢复为鼠标前进。日志：`docs/evidence/phase3d-button-macro-bind.log`。

> 注意：已验证固件接受并回存宏绑定、回读字节一致；**未自动注入实体按键验证宏在鼠标上实际回放效果**。宏执行层仍属后续验证范围。

## 3. 接收器能力探测

### 3.1 接收器三颗按键（HUAN 不支持）

官方 `GetButtonByDeviceID` 的接收器按键使用 `ReceiverKeyBindingDeviceID`（HUAN 目录值为 `0x01`）。`huan-receiver-probe` 只读探测槽位 48/49/50、三档配置、report type 0/1/2：

```text
rt=1 P1..P3 code=48/49/50 → 设备返回不可用状态（A3）
rt=0 P1..P3 code=48/49/50 → 设备返回不可用状态（A3）
rt=2 P1 code=48 raw=[01 30 00 FF 0A 00...]   # typeCode=0xFF 不支持
rt=2 P1 code=49 raw=[01 31 00 FF 0A 00...]
rt=2 P1 code=50 raw=[01 32 00 FF 0A 00...]
```

对照官方模型表：HUAN 的 `KeyBindingSeqReceiver` 为空、`ReceiverKeyBindingDeviceID=0x01`。结论：**HUAN 8K 当前固件不提供接收器三颗按键重映射**，与目录能力一致；不为 HUAN 开放这三个槽位。其他型号接收器键表仍待逐型号真机验证。

### 3.2 接收器屏幕/麦克风状态（尚未开放）

官方 UI 对 UIFolder 含 HUAN 的型号调用：

```text
getDongleLcdState  : report type 0, group 5, cmd 0x86, 声明长度 1 → 取响应字节
setDongleLcdState  : report type 0, group 5, cmd 0x06, data=[enabled], 声明 1
getAudioMicState   : report type 0, group 6, cmd 0x80, 声明长度 1
setAudioMicState   : report type 0, group 6, cmd 0x00, data=[enabled], 声明 1
```

尝试在接收器复合接口 `VID_36A7&PID_A863&MI_01&Col05` 上以 report type 0/2 发送 feature report 返回 `函数不正确 (os error 1)`；该接口不是这些命令可用的 feature-report 通道。当前未确认正确的接收器输出报告接口/传输方式，因此 **未实现 LCD 或麦克风状态写入**，避免对错误接口或未知状态造成不可预期影响。下一步需结合官方 `setReport/getReport` 对 report type 0 的底层打包方式（可能为 output/input report 或不同 HID collection）继续分析。

## 4. 验证汇总

- Rust 测试：**57 项全部通过**（更新宏编解码测试加入滚轮往返、保留鼠标 opcode1 拒绝断言；其余 56 项保持通过）。
- Playwright：**68 项全部通过，0 控制台错误**。
  - 新增：前进侧键改为宏 I 槽位 2 循环 3 次，保存后四字段回读一致；恢复默认后回到鼠标前进；
  - 新增：宏 4 添加滚轮上滚步骤，事件列表 4 步、估算/回读 8 字节、切槽重读保留 4 步、删除清空；
  - 原有 65 项全部保持通过。
- 真实设备：
  - 17 字节含滚轮宏写入、回读、删除、备份恢复、清理：`MACRO SERVICE CHECK PASSED`；
  - 非活动配置 3 宏 I / 宏 II 绑定写入、回读、恢复默认按键：`PHASE3B BUTTON CHECK PASSED`；
  - 最终活动配置 1、接收器通道、电量 100%、零警告；宏槽清理为空，配置 3 恢复原状。

截图：`screenshots/22-macro-editor.png`（含滚轮步骤）与更新后的 `screenshots/18-button-mapping.png`。

## 5. 边界与后续

- 鼠标按键宏事件（opcode 1 相对编码）、带映射的特殊键码（opcode 9/10）未实现；已有此类事件的宏只读保留。
- 宏回放实际触发效果未做物理注入验证；已验证事件数据、绑定数据被固件接受并原样回存。
- HUAN 接收器三颗按键固件不支持；其他型号未验证。
- 接收器 LCD/麦克风状态命令已定位，但 report type 0 的正确底层传输接口尚未确认，写入保持关闭。
- 完整多灯区/多灯效、接收器 LCD/屏幕/RF 配对、官方固件升级入口仍待后续；总体目标保持进行中。

| 产物 | 大小 | SHA-256 |
|---|---:|---|
| `release/HUAN-HUB-Local.exe`（便携版 v0.6.0） | 8,402,944 字节（约 8.01 MiB） | `b9f5e2f63d7ff812653cc04b01f4ad41c537ddf8437be389b5f7a275c9320858` |
| `release/HUAN-HUB-Local_0.6.0_x64-setup.exe`（NSIS 安装包） | 2,357,572 字节（约 2.25 MiB） | `201ffee35e16d80fd606542427e4990ca45bc65be1de5c7ee6410ead3f6b8c8f` |

其余发布文件（便携 ZIP、源码 ZIP）的 SHA-256 记录在 `release/SHA256SUMS.txt`。最终 v0.6.0 EXE 已完成启动烟测：进程响应正常，隔离数据目录首启连接真实 `2.4GHz · 8K 接收器`，当前配置 1，v2 数据正常写入。
