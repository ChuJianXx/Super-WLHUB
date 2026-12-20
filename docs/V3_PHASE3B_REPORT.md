# v3 阶段 3B 实施与验证报告：板载按键映射

版本：`0.4.0`  
前置：`0.3.1`（阶段 3A 配置名/DPI 色表/重置 + 接收器电量修复）。本阶段继续按“官方 HID/UI 证据 → 只读探测 → 非活动档写入 → 回读 → 恢复”的顺序推进。

## 1. 官方协议证据

### 1.1 读取按键

官方 `GetButton`（鼠标按键）与 `GetButtonByDeviceID`（接收器按键）：

```text
report type = 2（鼠标按键）
group = 3
cmd = 0x80
读取查询负载 = [profile, buttonCode, 0, 0xFF, 10]
声明长度 = 15
```

响应 15 字节数据布局（实机验证）：

```text
data[0] = profile
data[1] = 请求的 buttonCode
data[2] = 0
data[3] = 动作类型 typeCode
data[4] = 动作负载长度 payloadLen
data[5..5+payloadLen] = 动作负载
```

不支持/不存在的物理槽位返回 `typeCode = 0xFF, payloadLen = 10, payload=全 0`。

### 1.2 写入按键

官方 `SetButton`：

```text
report type = 2
group = 3
cmd = 0x00
负载 = [profile, buttonCode, 0, typeCode, payloadLen, payload...]
声明长度 = 5 + payloadLen
```

### 1.3 动作类型（官方枚举 `q1e`）与编码

| 动作 | typeCode | 负载 |
|---|---:|---|
| 禁用 | 0 | 空 |
| 鼠标按键 | 1 | `[mouseCode]` |
| 双击（保留为未知） | 2 | 官方 UI 示例 `[1,1,2,0,100]`，本版本原样保留、不主动编辑 |
| 键盘按键 | 4 | `[modifiers, hidKeyCode]` |
| 多媒体 / 快捷功能 | 5 | `[usage_hi, usage_lo]` |
| DPI 功能 | 7 | `[function]`；锁定阶段时 `[5, stage_hi, stage_lo]` |
| 板载配置切换 | 8 | `[direction]` |
| 回报率功能 | 13 | `[direction]` |
| LOD 功能 | 14 | `[direction]` |
| 宏 I / II / III 绑定 | 16 / 17 / 18 | 宏 I：`[slot_hi, slot_lo, repeats]`；II/III：`[slot_hi, slot_lo]` |
| 未知/未来动作 | 其他 | 原始 `typeCode + payload` 完整保留 |

键盘修饰键（官方 `eAe`）：`Ctrl=1, Shift=2, Alt=4, Win=8, RCtrl=16, RShift=32, RAlt=64, RWin=128`。本版本 UI 提供左侧 Ctrl/Shift/Alt/Win 组合，保留其余位。

鼠标功能代码（官方 `G1e` 节选）：`Left=1, Right=2, Middle=3, Backward=4, Forward=5, Button6=6..Button8=8, ScrollUp=16, ScrollDown=17, DPIUp=18, DPIDown=19, DPILoopUp=20, DPILoopDown=21, PRLoopUp=28, PRLoopDown=29, PRUp=30, PRDown=31, LODUp=33, LODDown=34, LODLoopUp=35, LODLoopDown=36, DongleBtn1=48, DongleBtn2=49, DongleBtn3=50`。

DPI 功能（`Y1e`）：`DPIStageUp=1, DPIStageDown=2, DPIStageLock=5, DPIStageCycleUp=6, DPIStageCycleDown=7`。

## 2. 真实设备只读探测（HUAN 8K，固件 0.1.1.4，8K 接收器）

对配置 1 的槽位 1..12 以 `[1, code, 0, 255, 10]` 查询：

```text
code=1 raw=[01 01 00 01 01 01 00 00 00 00 00 00 00 00 00]   MouseButton Left
code=2 raw=[01 02 00 01 01 02 00 00 00 00 00 00 00 00 00]   MouseButton Right
code=3 raw=[01 03 00 01 01 03 00 00 00 00 00 00 00 00 00]   MouseButton Middle
code=4 raw=[01 04 00 01 01 04 00 00 00 00 00 00 00 00 00]   MouseButton Backward
code=5 raw=[01 05 00 01 01 05 00 00 00 00 00 00 00 00 00]   MouseButton Forward
code=6..12 raw=[01 code 00 FF 0A 00...00]                   固件不支持
```

三档全量读取还发现 **配置 2 原来已经有用户自定义映射**：

```text
profile 2 buttons:
  code 1 MouseButton { code: 1 }
  code 2 MouseButton { code: 2 }
  code 3 MouseButton { code: 3 }
  code 4 Keyboard { modifiers: 0, key: 32 }
  code 5 Keyboard { modifiers: 0, key: 30 }
```

实现将这些未知/既有的键盘映射按真实内容读出、保存、参与语义比较，而不是用默认五键覆盖。配置 1 和配置 3 均为标准五键默认映射。

宏只读探测：`getMacroIDListInfo(4)` 在当前设备返回 `raw=[00 00 00 00]`（四个槽均为空），没有对宏做任何写入。宏存储/事件编码仍留待后续阶段。

## 3. 已实现能力

### 3.1 Rust 数据模型

- `ButtonAction` 标签联合：
  `disabled`、`mouseButton`、`keyboard`、`consumer`、`dpi`、`profile`、`pollingRate`、`lod`、`macro`、`unknown{typeCode,payload}`。
- `ButtonMapping { buttonCode, action }`；`ProfileSettings.buttons: Vec<ButtonMapping>`，serde 缺省为空表示“旧备份/旧本地配置未采集按键，不得改写”。
- `default_button_mappings()` 为槽位 1..5 生成默认鼠标左/右/中/后/前映射。
- `validate_and_normalize`：
  - 非空方案必须完整包含物理槽位 1..=5 且无重复，自动按槽位排序；
  - 鼠标代码必须属于官方枚举子集；
  - 键盘键码非 0；多媒体用途码非 0；DPI 功能与锁定阶段范围校验；方向 1..=4；宏模式/槽位/循环次数校验；未知类型负载上限 32 字节；
  - 强制至少一个按键保持 `MouseButton { code: 1 }`（左键），官方 UI 也有同样保护；
  - 空方案保持为空，用于旧版本数据向后兼容。
- `semantically_equal` 纳入 `buttons`；服务层 `changed_fields` 在目标方案非空且不同时加入“按键映射”。

### 3.2 设备协议层

- `HuanHid::read_button(profile, buttonCode)`：发送官方查询并解析 15 字节响应。
- `HuanHid::read_buttons(profile)`：读取槽位 1..=5；读取失败时 `profile.buttons` 清空并记录警告，明确区分“未知状态”与“默认状态”，避免写入时误覆盖。
- `HuanHid::write_button(profile, mapping)`：编码官方 SetButton 请求，等待 120 ms。
- `read_profile` / `read_profile_only` 现在包含读取按键；`write_profile_diff` 只对发生变化的按键发送写命令：
  - 目标 `buttons` 为空（旧版备份/旧本地配置）时完全跳过按键写入；
  - 真实快照和新建本地配置均包含完整五键；保存配置、套用本地配置、恢复基线、恢复默认都自然覆盖按键。
- `HuanHid::read_snapshot` 读取三档时每档增加五个按键读取；实机读取零警告。

### 3.3 型号能力

- `ModelCapabilities.button_remap: bool`，12 型号从官方 UI/目录族能力统一标记为 `true`；`validate_profile_for_model` 对不支持型号拒绝非空按键方案。
- 真实 HID 通道仍仅 HUAN；其他型号按键映射目前为目录能力 + 演示虚拟设备验证，未做真机验证。

### 3.4 配置中心界面

新增“按键映射”卡片（`src/components/ButtonMapper.tsx`）：

- 五行物理按键：左键、右键、中键（滚轮按下）、后退侧键、前进侧键；每行显示物理槽位。
- 动作类型可选：
  1. 鼠标按键 / 系统鼠标功能（含滚轮、DPI、回报率、LOD、接收器键代码）；
  2. 键盘按键，可组合左侧 Ctrl / Shift / Alt / Win；
  3. 多媒体 / 快捷功能（播放暂停、上下曲、音量、静音、计算器、我的电脑、邮件、浏览器、主页、刷新、应用切换、复制/剪切/粘贴）；
  4. DPI 功能（+ / − / 循环上 / 循环下 / 锁定到指定阶段 1–6）；
  5. 板载配置切换方向；
  6. 禁用此键。
- 读取到但本版本不编辑的动作（宏绑定、回报率/LOD 方向、未来原始类型、双击示例）显示为只读“保留固件原始动作”，而不是丢弃；用户切换到其他动作后才会重写该键。
- 前端 `validateButtonMappings` 在保存前做同样的槽位完整性与左键保护校验；后端再次强制校验。
- 按键变化计入“有未保存修改”，随配置草稿一起保存、备份、回读；恢复默认会恢复五键默认映射。

## 4. 验证

### 4.1 Rust 测试：55 项全部通过

```text
running 55 tests
.......................................................
test result: ok. 55 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

新增：

- 官方 GetButton 响应解析：鼠标默认、键盘 Ctrl+C、多媒体 VolumeUp（0x00CD=205）、DPI 锁定阶段 5/2、宏绑定 I 槽 1 循环 3 次；不支持类型 0xFF 拒绝；未知双击动作 `type2 payload [1,1,2,0,100]` 原样保留并重新编码一致。
- 请求编码：SetButton 配置 2 槽位 4 键盘 Ctrl+C → `[02,04,00,04,02,01,06]`。
- 校验：五键完整/排序；缺少槽位、重复槽位拒绝；去掉唯一左键拒绝；DPI 锁阶段缺失/越界拒绝；未知负载 >32 字节拒绝。
- 服务集成：演示设备应用含按键修改的草稿→写入快照并创建备份；无左键草稿被拒绝且原映射不变；`reset_profile` 恢复默认五键。
- 原有 52 项全部保持通过。

### 4.2 真实 HUAN 按键写入/回读/恢复：`PHASE3B BUTTON CHECK PASSED`

`cargo run -p huan-core --bin huan-phase3b-check`，活动配置 1（不动），仅在非活动配置 3 的 **前进侧键（槽位 5）** 上操作。日志见 `docs/evidence/phase3b-button-check.log`。

```text
connected=receiver active=1 warnings=[]
[phase3b] original button 5 = MouseButton { code: 5 }
[phase3b] disabled: accepted and read back Disabled
           raw=[03 05 00 00 00 00 00 00 00 00 00 00 00 00 00]
[phase3b] keyboard Ctrl+C: accepted and read back Keyboard { modifiers: 1, key: 6 }
           raw=[03 05 00 04 02 01 06 00 00 00 00 00 00 00 00]
[phase3b] consumer VolumeUp: accepted and read back Consumer { usage: 233 }
           raw=[03 05 00 05 02 00 E9 00 00 00 00 00 00 00 00]
[phase3b] DPI cycle up: accepted and read back Dpi { function: 6, stage: None }
           raw=[03 05 00 07 01 06 00 00 00 00 00 00 00 00 00]
[phase3b] restored button5=MouseButton { code: 5 } warnings=[]
PHASE3B BUTTON CHECK PASSED
```

恢复通过完整 `write_profile_diff(current, original)` 完成，最终 `semantically_equal` 为真；配置 3 全部字段与按键回到原始状态。配置 2 的既有键盘映射未被修改。

### 4.3 全字段回归

`huan-live-check --full` 在按键读取纳入快照后再次通过：

```text
[full] verified all changed fields, readback warnings=0
[full] verified complete restoration of config 3
FULL LIVE CHECK PASSED
```

最终设备：接收器通道、活动配置 1、电量 100%、零警告；配置 2 既有映射保留，配置 3 恢复默认。

### 4.4 Playwright：58 项全部通过，0 控制台错误

```json
{ "ok": true, "checks": 58, "passed": 58, "failedChecks": [], "consoleErrors": [] }
```

新增覆盖：

- 按键面板显示 5 个物理按键；默认后退侧键为鼠标后退；
- 将后退侧键改为键盘按键，勾选 Ctrl，选择键码 C；
- 连同板载名称、DPI 色表、回报率、直线修正、滚轮灯一起保存；
- 保存后回读按键类型 `keyboard`、Ctrl 选中、键码 `6`；
- 恢复默认后按键回到 `mouseButton/4`，未保存标记清零，备份列表非空；
- 原有 53 项全部保持通过。

截图：`screenshots/18-button-mapping.png`、`screenshots/09-profiles-saved.png`、`screenshots/17-profile-reset.png`。

## 5. 边界与后续

- 本阶段验证的是 HUAN 8K 五颗标准可映射按键；接收器三颗按键（键表设备 ID 来自型号目录）尚未真机验证，不开放 UI 写入。
- 键盘/多媒体动作的物理执行（按下后操作系统是否收到 Ctrl+C / 音量+）未由自动化注入验证；已验证官方编码、设备接受、回读一致和完整恢复。
- 双击类型 2、部分厂商特殊动作不在可编辑范围；读取时原样保留。
- 宏绑定结构（类型 16/17/18）已在数据模型与解析/编码中支持并测试，但 **宏数据本身的槽位分配、事件编码、读写与删除尚未实现**，因此 UI 不提供宏创建/编辑，也不对真实宏槽写入。
- 完整多灯区灯效、接收器 LCD/麦克风/RF 配对与固件升级入口仍待后续组合推进。

| 产物 | 大小 | SHA-256 |
|---|---:|---|
| `release/HUAN-HUB-Local.exe`（便携版 v0.4.0） | 8,322,048 字节（约 7.94 MiB） | `519deb866b2c6d715e54b936d4aba5fbb65e60d206baad38a26dccd16f728bf2` |
| `release/HUAN-HUB-Local_0.4.0_x64-setup.exe`（NSIS 安装包） | 2,337,574 字节（约 2.23 MiB） | `14546b9bd220ad2fd9d8306a80387cb8f1613e45e76ea2d8211d18b85648f83a` |

其余发布文件（便携 ZIP、源码 ZIP）的 SHA-256 记录在 `release/SHA256SUMS.txt`。最终 v0.4.0 EXE 已做启动烟测：进程响应正常，隔离数据目录首启成功连接真实 `2.4GHz · 8K 接收器`，当前配置 1，v2 数据正常写入。最终真机快照：`batteryPercent=100, charging=false, warnings=0`；配置 2 的两颗键盘映射仍为 `keyboard`，配置 1/3 为默认五键。
