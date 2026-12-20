# v3 阶段 3A 实施与验证报告：板载配置名、DPI 阶段色表与单档重置

版本：`0.3.1`（阶段 3A 首发 `0.3.0`；`0.3.1` 修复接收器电量读取并补充后续功能协议证据）  
范围：阶段 3 的第一组官方能力。按“官方 HID/UI 证据 → 实机只读探测 → 非活动档写入往返 → 恢复 → 集成到多设备架构与界面”的流程实施。

## 1. 官方证据

从本机官方 HUB 主 JS 的 HID 类提取 138 个方法名，第一阶段落地以下具有明确官方实现与实机响应的功能：

| 功能 | 官方方法 | 请求（group, cmd, data, 声明长度） | 响应解析 |
|---|---|---|---|
| 配置数量 | `getProfileList` | `(0, 0x86, [], 1)` | `data[0]` = 配置数，HUAN 返回 3 |
| 读取配置名 | `getProfileName` | `(0, 0x8E, [profile], 58)` | `data[0]=profile`、`data[1]=len`、`data[2..2+len]`；先按 UTF-16LE NUL 模式判断，再 GBK/UTF-16LE 解码 |
| 写入配置名 | `setProfileName` | `(0, 0x0E, [profile, len, GBK bytes...], len+2)` | 官方以 GBK 编码，长度 = 名称字节数 + 2 |
| 恢复单档默认 | `resetProfile` | `(0, 0x0D, [profile], 1)` | 写应答；服务层等待后重读配置并备份 |
| 读取 DPI 色表 | `GetDPIStageColors` | `(2, 0x81, [profile], 19)` | `data=[profile, r,g,b × 6]` |
| 写入 DPI 色表 | `SetDPIStageColors` | `(2, 0x01, [profile, r,g,b × 6], 19)` | 写应答；回读 19 字节核对 |
| 读取 DPI 指示灯 | `getDPIIndicator` | `(2, 0x84, [profile], 2)` | `data=[profile, enabled]`；当前 HUAN 返回 `A3` 不可用，映射为 `None` |
| 写入 DPI 指示灯 | `setDPIIndicator` | `(2, 0x04, [profile, enabled], 2)` | 仅在能力表声明支持时允许，禁止静默写入 |

> 官方 UI 的 DPI 颜色解包代码从 `GetDPIStageColors` 响应的第 1 个数据字节开始读取 `DPIMaxStageNum × 3` 字节，与实机 19 字节响应 `[profile, r,g,b×6]` 一致。

### 1.1 实机只读探测原始结果

`cargo run -p huan-core --bin huan-extra-probe`，设备连接 `2.4GHz · 8K 接收器`，固件 `0.1.1.4`：

```text
profileCount raw=[03]
profile 1 name raw=[01 12 50 00 72 00 6F 00 66 00 69 00 6C 00 65 00 20 00 31 00]
dpiColors raw=[01 FF 00 00 00 00 FF 00 FF 00 FF FF 00 00 FF FF FF 00 FF]
dpiIndicator error=设备返回不可用状态
```

- 三个配置的默认名称分别为 `Profile 1` / `Profile 2` / `Profile 3`，原始字节为 UTF-16LE。
- 三个配置默认 DPI 色表均为 `#FF0000, #0000FF, #00FF00, #FFFF00, #00FFFF, #FF00FF`（红、蓝、绿、黄、青、品红）。
- HUAN 8K 的 `getDPIIndicator` 返回 `A3`；与官方模型表 `DPIIndicatorEnable=0` 一致。当前 12 型号目录全部标记 `dpiIndicator=false`，UI 不提供可写假开关。

## 2. 已实现能力

### 2.1 Rust 设备与协议层

- `ProfileSettings` 新增 `dpi_stage_colors: Vec<String>`（六色 `#RRGGBB`，旧数据缺省自动填官方默认色表）与 `dpi_indicator: bool`。
- `validate_and_normalize`：色表必须 6 个有效颜色并规范为大写；`semantically_equal` 纳入两个新字段；服务层 `changed_fields` 增加“DPI 阶段指示灯色 / DPI 指示灯”。
- `HuanHid` 新增：
  - `read_profile_count`、`read_profile_name`、`write_profile_name`；
  - `reset_profile`；
  - `read_dpi_colors`、`write_dpi_colors`；
  - `read_dpi_indicator`（不支持时 `None`）、`write_dpi_indicator`。
- 名称编解码：
  - 写入：GBK 编码，最多 24 字符且编码后 ≤56 字节；拒绝空值、控制字符与 GBK 不可表示字符。
  - 读取：默认英文 `Profile N` 的 UTF-16LE 响应与中文 GBK 响应均能解码；实机 `测试-Temp` 回读原始字节 `B2 E2 CA D4 2D 54 65 6D 70` 正确。
- `read_profile` / `read_profile_only` 自动附带读取板载名称、DPI 色表、DPI 指示灯（不可用不记警告）；因此保存后的回读校验、备份与自动切换目标比较都能覆盖色表。
- `write_profile_diff` 在色表/指示灯不同时发送对应写命令；`reset_profile` 与名称写入为独立方法，不会因旧 v1 备份里默认的 `device_name="配置 N"` 而误改设备名称。
- 实机全字段 `huan-live-check --full` 已加入 DPI 阶段色表的临时写入、回读、恢复验证。

### 2.2 型号目录能力

- `ModelCapabilities` 增加 `profile_names`、`dpi_stage_colors`、`dpi_indicator`。
- 12 型号：`profile_names=true`、`dpi_stage_colors=true`；`dpi_indicator` 来自官方模型表 `DPIIndicatorEnable`（当前全部 false）。
- `validate_profile_for_model` 对不支持指示灯的型号拒绝 `dpiIndicator=true`，并阻止写入。

### 2.3 服务层安全流程

- **重命名 `rename_profile(device_id, profile, name)`**
  - 演示设备：创建该设备完整三档备份 → 修改 Mock 名称 → 活动日志记录。
  - 真实设备：打开 HID → 完整读取并创建修改前备份 → 写入 GBK 名称 → 等待 → 回读名称 → 不一致则返回错误和备份号；一致则更新该设备快照并记录活动。
  - 每设备独立归属性沿用 v2 `device_id`，日志包含设备显示名。
- **恢复单档默认 `reset_profile(device_id, profile)`**
  - 若该设备正在使用本地软件配置：先完整恢复本地配置前的原始板载快照，避免重置工作槽后基线语义混乱。
  - 演示/真实两种路径都先自动创建完整设备备份，再调用设备 `resetProfile`，重新读取目标配置并更新缓存。
  - 只重置指定槽位，不触碰其他档位；适用于非活动档，也允许活动档（界面明确二次确认）。
- **新 Tauri 命令**：`cmd_rename_profile`、`cmd_reset_profile`，现有 `cmd_apply_profile` 等保持兼容。

### 2.4 配置中心界面

- 编辑器顶部新增 **板载名称** 输入框（实际写入设备，最多 24 字符）；与本地别名“名称与外观”区分说明。
- 名称变化与参数变化共同计入“有未保存修改”；保存时先写名称（如改变），再执行配置差异写入；名称写入与配置保存各有独立备份/日志。
- DPI 与回报率卡片新增 **阶段指示灯色** 六色选择器：颜色写入板载 DPI 阶段色表，未启用阶段的颜色同样保留；相对参数编辑走同一草稿与保存/回读流程。
- 编辑器工具栏新增 **恢复默认** 按钮及确认框，明确会重置当前档位的 DPI、回报率、开关、灯效、名称、DPI 色表，并说明写入前自动创建三档备份。
- 浏览器预览 mockBridge 同步支持名称、色表、指示灯能力校验、恢复默认与备份记录。

## 3. 验证

### 3.1 Rust 测试：51 项全部通过

```text
running 51 tests
...................................................
test result: ok. 51 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

新增重点：

- 解析实机 UTF-16LE `Profile 1` 载荷与 GBK `测试-Temp` 载荷；编码写回字节逐项相等；拒绝空、过长、控制字符。
- 解析实机 19 字节 DPI 颜色载荷；错误长度、错误配置号拒绝；`ProfileSettings` 颜色规范化与语义比较；指示灯能力拒绝。
- Mock 设备重命名、重置默认名称/色表/消抖/阶段数，以及非法槽位保护。
- 服务集成：重命名产生备份且只改目标槽位；DPI 色表与消抖保存并回读；恢复默认产生备份、回到设备默认值且其他槽位不受影响。

### 3.2 前端 UI 走查：53 项全部通过，0 控制台错误

`npm run typecheck`、`npm run build`、`node scripts/ui-check.mjs`（三虚拟设备 mock）：

```json
{ "ok": true, "checks": 53, "passed": 53, "failedChecks": [], "consoleErrors": [] }
```

新增覆盖：

- 配置中心从设备读取板载名称 `配置 1`，六个 DPI 阶段颜色控件存在；
- 将名称改为 `竞技主配置`、阶段 1 色改为 `#112233`，连同回报率 8K、直线修正、呼吸灯、颜色修改一起保存；
- 保存后名称与阶段色均回读保留；未保存标记清零，备份列表非空；
- 点击恢复默认并确认，名称回到 `配置 1`、阶段 1 色回到 `#FF0000`，未保存标记清零，提示成功；
- v2 的 45 项场景/多设备/本地配置等回归仍全部通过。

截图：`screenshots/08-profiles-initial.png`、`09-profiles-saved.png`、`17-profile-reset.png`。

### 3.3 真实 HUAN 8K：阶段 3A 非破坏性检查

`cargo run -p huan-core --bin huan-phase3-check`，连接 `2.4GHz · 8K 接收器`，活动配置 1；只在**非活动配置 3** 上操作并在结束时完整恢复。原始日志见 `docs/evidence/phase3a-real-check.log`。

```text
connected=receiver active=1 warnings=[]
profile 1 name="Profile 1" colors=["#FF0000", "#0000FF", "#00FF00", "#FFFF00", "#00FFFF", "#FF00FF"] indicator=false
profile 3 name="Profile 3" colors=[...same defaults...] indicator=false
[phase3] dpi indicator read: Ok(None)
[phase3] renamed raw=[03 09 B2 E2 CA D4 2D 54 65 6D 70] decoded="测试-Temp"
[phase3] colors readback=["#112233", "#445566", "#778899", "#AABBCC", "#DDEEFF", "#123456"]
[phase3] temp profile readback name="测试-Temp" colors=[...] warnings=[]
[phase3] after reset: name="Profile 3" colors=[default palette] dpiCount=6 polling=1000 debounce=0 warnings=[]
[phase3] after restore name="Profile 3" colors=[default palette] warnings=[]
PHASE3 CHECK PASSED
```

验证结论：

- 板载名称读取与 GBK 中文写入成功，回读一致；
- DPI 阶段色表六色写入与回读一致；
- 设备支持读取 DPI 指示灯状态查询，但 HUAN 固件返回不可用；不写入；
- 单档 `resetProfile` 成功，配置 3 回到固件默认值；
- 原始配置（含名称、色表、DPI、回报率、消抖、灯效等全部字段）完整恢复，无差异。

随后 `huan-live-check --full` 再次通过，新的色表临时值也已纳入全字段往返：

```text
[full] verified all changed fields, readback warnings=0
[full] verified complete restoration of config 3
FULL LIVE CHECK PASSED
```

最终设备状态：活动配置保持 1，非活动配置 3 的原始内容已恢复，回读零警告。

## 4. 阶段 3 尚待完成

本次为阶段 3A；以下功能按路线图继续推进，不在本版本宣称完成：

1. **完整灯效**：HUAN 的滚轮灯区 0 已实现；其他型号的灯区布局、效果码（影/剑 X 的 1,2,4,5）与扩展颜色表需继续按官方 UI/固件证据核对。
2. **按键映射与组合键**：官方 `GetButton/SetButton/GetButtonByDeviceID/SetButtonByDeviceID` 的键表结构与 12 型号键位、接收器键表、组合键配置仍需提取和实机验证；当前仅保留已实现的“按键组合”开关。
3. **宏**：官方宏分配/分块写入/读取/名称/删除方法已定位，但事件编码与容量/分块需实机在非活动/临时宏槽验证后开放，避免破坏用户宏。
4. **接收器专属**：接收器灯光、屏幕/LCD 图片、RF 配对、1K 接收器切换与配对流程。
5. **固件升级入口与官方更新合并通道**：阶段 4 范围，当前未实现。
6. **其余 11 型号真实 HID 通信**：仍以官方目录/离线仿真为主，需逐型号硬件适配与验证。

## 5. v0.3.1 增量：接收器电量正确读取与协议证据补充

### 5.1 官方 `getBatPer` 协议修复

复核官方 HID 类发现 `getBatPer` 使用：

```text
请求：report type = 2，group = 0，cmd = 0x83，声明长度 2，无负载
响应：data[0] = 充电标志（1 表示充电），data[1] = 电量百分比 0–100
```

此前实现误用了 `group 1 / cmd 0x83`，在 `2.4GHz · 8K 接收器` 通道上得到不可用，界面只能显示“电量待读取”，而模拟接口又让演示模式看起来正常。本版本改为官方 `exchange_sized(0, 0x83, &[], 2)` 并新增纯解析函数 `parse_battery_response`。

真实 HUAN 8K（固件 `0.1.1.4`，接收器通道）原始响应：

```text
battery group0 0x83: raw=[00 64]
```

即 `charging=false`、`batteryPercent=100`。修复后真实 `huan-snapshot` 输出片段（完整副本 `docs/evidence/phase3a-battery-snapshot.json`）：

```json
{
  "model": "HUAN 8K",
  "connection": "receiver",
  "connectionLabel": "2.4GHz · 8K 接收器",
  "firmware": "0.1.1.4",
  "batteryPercent": 100,
  "charging": false
}
```

说明：官方 UI 在“充电且 100%”时显示 99% 以区别于未充电满电；本程序保留设备字面值，不人为改写。

### 5.2 新增验证

- Rust 测试由 51 增至 **52 项全部通过**，新增 `parses_official_battery_payload` 覆盖 `[0,100]`、`[1,100]`、`[0,60]`、越界 101、过短与空响应。
- 真实接收器通道 `huan-snapshot` 确认 `batteryPercent: 100`；设备仍为活动配置 1、零警告。
- 同期进行只读探测：`group1 / cmd 0x8F` 返回传感器型号编号 `02`；`getSN/getEID` 在接收器通道返回 `FF` 填充/空序列，未作为稳定标识开放；不写入任何设备设置。

### 5.3 为下一轮记录的证据

- **按键**：官方 `GetButton/SetButton`（group 3，cmd `0x80/0x00`）及 `GetButtonByDeviceID/SetButtonByDeviceID`；UI 按 Left/Right/Middle/Backward/Forward 与接收器 DPI/回报率/LOD 按钮调用，响应为整包原始数据，需逐字节解析键表，尚未开放写入。
- **宏**：官方宏命令使用 group 4：`getMacroIDListInfo(4)`（`0x85`）取 4 个宏槽 ID，`getMacroName`（`0x86`）取名称，`GetMacroDataSize/GetMacroData/AllocateMacroDataSize/SetMacroData/DeleteMacro` 为分块数据；当前仅定位证据，未对真实设备宏槽做任何写入。
- **接收器专属**：`getDongleLcdState/setDongleLcdState` 使用 group 5 cmd `0x86/0x06`，`getAudioMicState/setAudioMicState` 使用 group 6 cmd `0x80/0x00`，且官方以 report type 0 直发接收器；图像/配对/RF 地址为更长流程，待独立传输层实现后再开放。

| 产物 | 大小 | SHA-256 |
|---|---:|---|
| `release/HUAN-HUB-Local.exe`（便携版 v0.3.1） | 8,228,864 字节（约 7.85 MiB） | `936ed5ba7399c766ab8291c9fd9411ac2d3e5ab62254bef0493433aaecf6fdc5` |
| `release/HUAN-HUB-Local_0.3.1_x64-setup.exe`（NSIS 安装包） | 2,316,566 字节（约 2.21 MiB） | `fef7b68ae297f1702c4a2f126617128597ee251de60449c2e005299a72b154e7` |

其余发布文件（便携 ZIP、源码 ZIP）的 SHA-256 记录在 `release/SHA256SUMS.txt`。最终 v0.3.1 EXE 已完成启动烟测：进程响应正常，隔离数据目录首启成功连接真实 `2.4GHz · 8K 接收器`，当前配置 1，v2 数据正常写入。
