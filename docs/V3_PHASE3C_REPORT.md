# v3 阶段 3C 实施与验证报告：板载宏基础编辑

版本：`0.5.0`  
前置：`0.4.0`（阶段 3B 按键映射）。本阶段在真实 HUAN 8K 上完成了空宏槽的分配、分块写入、名称写入、整包回读、删除清理，以及服务层“写入/删除前自动备份 → 回读校验 → 从备份恢复宏槽”的端到端验证。

## 1. 官方协议证据（group 4）

| 功能 | 官方方法 | 请求 | 响应/说明 |
|---|---|---|---|
| 查询宏容量 | `GetMacroDataSize` | `(4, 0x81, [0, slot], 声明 6)` | 非空宏返回 `data[2..6]` 大端 u32 字节数；空槽固件返回忙状态，本实现归一为 0 |
| 读取宏名称 | `getMacroName` | `(4, 0x86, [slot, 56], 声明 58)` | `[slot, 缓冲长度, GBK/UTF-16 字节, 0 填充]`；去除尾部 0 后解码，空槽返回空字符串 |
| 写入宏名称 | `setMacroName` | `(4, 0x06, [slot, len, GBK bytes...], len+2)` | 复用配置名的 GBK/UTF-8 安全校验：1–24 字符、最多 56 编码字节 |
| 分配宏容量 | `AllocateMacroDataSize` | `(4, 0x01, [0, slot, size_u32_be], 声明 6)` | 分配/重置目标槽的字节容量 |
| 写宏数据块 | `SetMacroData` | `(4, 0x03, [0, slot, offset_u32_be, len, bytes...], 5+len? 实为 7+len)` | 官方每块最多 51 字节；本实现每块 50 字节，数据 `[0, slot, offset4, len, chunk]` 共 7+len |
| 读宏数据块 | `GetMacroData` | `(4, 0x83, [0, slot, offset_u32_be, len], 声明 7+len)` | 响应前 7 字节为头，`data[7..7+len]` 为数据块 |
| 列出已用槽 | `getMacroIDListInfo(4)` | `(4, 0x85, [0, 4], 声明 8)` | 实机空槽 `00 00 00 00`；写入后 `00 01 00 00 00 04`（data[4..6] 出现槽位 4 的 ID） |
| 删除宏 | `DeleteMacro` | `(4, 0x02, [0, slot], 声明 2)` | 等待后回读名称/容量确认槽位为空 |

### 1.1 宏事件字节码（官方读取器 `AC` 中的已证实子集）

| 操作码 | 含义 | 字节布局 |
|---:|---|---|
| 2 | 键盘按下 | `[2, hidKeyCode]` |
| 3 | 键盘松开 | `[3, hidKeyCode]` |
| 32 | 1 字节延时 | `[32, ms_u8]`，1–255 ms |
| 33 | 2 字节延时 | `[33, ms_hi, ms_lo]`，256–65535 ms |
| 34 | 3 字节延时 | `[34, ms_hi2, ms_hi, ms_lo]`（读取器支持；编辑器当前上限 60000 ms，因此写入不会产生此档） |
| 35 | 4 字节延时 | 官方读取器支持；本版本不主动生成，读取到将标为不可编辑的原始宏 |

官方读取器还识别 `opcode 1`（鼠标按键相对编码）、`opcode 16`（滚轮上下）及带 `Yf` 映射的 opcode 9/10。本版本没有充分验证这些事件的录制编码，因此 **不猜测、不生成**它们；真实读取到这类事件时整槽标记为只读原始宏，UI 保留原数据和名称，不提供覆盖保存。宏绑定（按键动作 type 16/17/18）已在 v0.4 数据模型中支持，但本阶段 UI 仍未将宏作为可选按键动作开放编辑。

## 2. 真实设备探测与验证

设备：HUAN 8K，固件 `0.1.1.4`，`2.4GHz · 8K 接收器`，活动配置 1，零警告。

### 2.1 原始协议探测：`MACRO PROBE PASSED`

日志：`docs/evidence/phase3c-macro-device-probe.log`。只在空槽 4 操作，结束时删除并确认槽位/列表恢复为空。

```text
[before] slot 1..4 name=Ok("") size=Ok(0)
[before] id list raw=Ok("00 00 00 00")
[macro] using empty slot 4
[macro] write result=Ok(())
[after write] size raw=Ok("00 04 00 00 00 0A")
[after write] size=Ok(10) readback=Ok(("测试宏", "02 06 03 06 20 32 02 04 03 04"))
[after write] id list raw=Ok("00 01 00 00 00 04")
[cleanup] delete result=Ok(())
[after delete] name=Ok("") size=Ok(0)
[after delete] id list raw=Ok("00 00 00 00")
MACRO PROBE PASSED
```

写入的 10 字节宏为：C 按下、C 松开、延时 50 ms、A 按下、A 松开；写入名称“测试宏”。设备原样回读名称和全部字节，删除后容量回到 0、名称空、已用列表恢复全零。

### 2.2 服务层端到端：`MACRO SERVICE CHECK PASSED`

二进制 `huan-macro-service-check` 使用真实 `HubService::open(..., false)` 与隔离数据目录 `D:\huan-build\macro-service-check-data`，不启用自动切换线程。日志：`docs/evidence/phase3c-macro-service-check.log`。

```text
[svc] before=[(1, "", 0), (2, "", 0), (3, "", 0), (4, "", 0)]
[svc] after write slot=1 name="测试宏回读" size=13 steps=[KeyDown { key: 6 }, Delay { ms: 80 }, KeyUp { key: 6 }, Delay { ms: 300 }, KeyDown { key: 4 }, KeyUp { key: 4 }] raw=02 06 20 50 03 06 21 01 2C 02 04 03 04
[svc] write backup=backup-… size=8483
[svc] delete backup=backup-… size=8623
[svc] restored slot=1 name="测试宏回读" size=13 steps=[...同上...]
MACRO SERVICE CHECK PASSED
```

验证流程：

1. 读取四槽，确认全空；
2. `write_macro` 写入 13 字节事件（C 按下、80 ms、C 松开、300 ms、A 按下、A 松开）和名称，服务层回读步骤/字节一致；
3. 自动生成写入前宏备份；
4. `delete_macro` 后槽位名称/容量回读为空；
5. 自动生成删除前宏备份；
6. `restore_backup(删除前备份)` 恢复原宏，读取名称/步骤一致；
7. 再次删除清理，最终槽位为空。

最终真实设备：活动配置 1、电量 100%、零警告；四个宏槽均为空。

## 3. 已实现能力

### 3.1 Rust 数据模型与编解码

- `MacroStep`：`keyDown { key }`、`keyUp { key }`、`delay { ms }`。
- `encode_macro_steps`：校验收支非空、最多 128 条、键码 1..=255、延时 1..=60000 ms；按官方最小长度选择 opcode 32/33（1/2 字节延时）；总负载上限 1024 字节（`MAX_MACRO_PAYLOAD`）。
- `decode_macro_steps`：解析 opcode 2/3/32/33/34；遇未知操作码返回错误。`MacroSlot` 对未知事件保留 `raw` 并标记 `editable=false`。
- `MacroSlot { slot, name, size, steps, raw, editable }` 作为 Tauri 返回 DTO（`raw` 同时方便证据与调试）。
- `MacroSlotBackup { device_id, slot, name, payload }` 写入 `BackupFile.macro_backup`（普通配置备份为 `None`，旧备份文件反序列化兼容）。

### 3.2 HuanHid 协议方法

- `read_macro_size`、`read_macro_name`、`write_macro_name`、`allocate_macro`、`write_macro_chunk`、`read_macro_chunk`、`read_macro_raw`、`write_macro_raw`、`delete_macro`。
- 空槽 `GetMacroDataSize` 收到 Busy 映射为 `Ok(0)`；名称载荷去尾部 0 后用配置名同一 GBK/UTF-16 解码器。
- `write_macro_raw` 校验名称与负载，分配目标容量、按 50 字节分块写入、等待后写名称；不触碰其他宏槽。

### 3.3 服务层安全流程

- **`read_macros(device_id)`**：真实设备锁定 HID 后读取四槽名称/容量/完整字节；演示设备读取内存槽表。每槽独立标记可编辑性。
- **`write_macro(device_id, slot, name, steps)`**：
  - 校验槽位、名称、事件与负载上限；
  - 演示模式：保存旧宏与三档快照备份、更新内存槽表、写活动日志；
  - 真实模式：完整读取设备快照与目标槽原名称/原字节 → 创建带 `macro_backup` 的备份 → 写入 → 等待 → 重读名称和全部字节逐项比对；
  - 写入失败或回读不一致：自动回滚（旧槽为空则删除，非空则原名称/原字节写回），返回错误与备份号；
  - 成功活动日志含槽位、名称、字节数与回读确认。
- **`delete_macro(device_id, slot)`**：先备份旧宏与原配置；真实设备删除后回读名称/负载确认为空，失败尝试回滚；空槽删除仍保留备份并记录。
- **`restore_backup(id)`** 扩展：
  - 真实备份若含 `macro_backup`，在恢复三档配置同时恢复对应宏槽（空则删除、非空则重写），随后回读校验名称/字节；
  - 演示备份同样恢复内存宏槽；
  - 恢复前仍自动创建新的配置安全备份。
- 活动日志、备份列表与现有配置备份共用目录和上限，备份文件记录宏原始负载（JSON 字节数组）。

### 3.4 Tauri 与界面

新增命令：`cmd_read_macros`、`cmd_write_macro`、`cmd_delete_macro`。

配置中心底部新增“板载宏”卡片：

- 四个槽位标签，显示槽位号、名称、字节数或“空槽”；
- 宏名称输入（1–24 字符）；
- 事件列表：按键按下 / 按键松开（HID 键名下拉）、延时（1–60000 ms 数字输入），每步可删除；
- 添加快捷操作：“添加按键（按下 + 松开）”、“添加延时 200 ms”；
- 实时显示估算字节数 / 1024；
- 保存宏：调用写入并回读刷新；删除宏：二次确认；还原修改：回到上次从设备读取的步骤/名称；
- 不支持原始事件码的宏显示只读提示，只允许删除，不提供覆盖保存；
- 切换宏槽时若未保存内容会直接丢弃（当前版本无未保存宏切换确认，请注意先保存或还原）；切换设备时重新读取槽表。
- 演示 mockBridge 同步实现四槽内存宏、事件编码校验、写入/删除/备份活动记录，用于浏览器预览与 UI 走查。

## 4. 验证

### 4.1 Rust 测试：57 项全部通过

```text
running 57 tests
.........................................................
test result: ok. 57 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

新增：

- `macro_event_codec_matches_official_opcodes`：C 按下、50 ms、C 松开、300 ms、60000 ms 编码为 `02 06 20 32 03 06 21 01 2C 21 EA 60`；延迟 opcode34 `[34,1,0,0]` 解码为 65536 ms；未知 opcode16 拒绝；空事件、0 ms、60001 ms、键码 0 拒绝。
- 演示服务：写入宏 A → 覆盖宏 B → 删除 → 校验非法槽位/空名称/空事件拒绝 → 从写入前备份恢复 A（名称/步骤一致）→ 从最初空槽备份恢复为空；备份文件带宏原始负载。
- 原有 55 项全部保持通过。

### 4.2 真实 HUAN 证据

见第 2 节：`MACRO PROBE PASSED` 与 `MACRO SERVICE CHECK PASSED`。真实写入、回读、删除、备份恢复全部在空槽进行并最终清理为空槽；未修改任何原有非空宏（设备原本四槽皆空），未触碰其他配置或按键。

### 4.3 Playwright：65 项全部通过，0 控制台错误

```json
{ "ok": true, "checks": 65, "passed": 65, "failedChecks": [], "consoleErrors": [] }
```

新增覆盖：

- 宏编辑器显示四个槽位；
- 选择宏 4，填写名称“办公宏”，选择键 C，添加“按下 + 松开”，添加 200 ms 延时；
- 事件列表显示 3 步且延时输入为 200；
- 保存后名称、步骤、键码回读一致；槽位标签显示“办公宏 · 6 字节”；
- 切换到空槽 1 编辑器清空；切回槽 4 重新读取已保存事件；
- 删除并确认后槽位标签回到“空槽”，名称与事件清空；
- 原有 58 项全部保持通过。

截图：`screenshots/22-macro-editor.png`、`screenshots/23-macro-multi-slot.png`。

## 5. 边界与后续

- 当前宏只支持键盘按下/松开与延时；**鼠标按键事件、滚轮事件、绝对坐标移动、带录制映射的特殊码未实现**。带这些事件的已有宏只读保留，不可覆盖。
- 未做宏回放/按键注入测试；尚未在实体鼠标上通过侧键触发宏验证操作系统实际收到的按键序列。已确认真实固件接受事件字节、原样回读与恢复，以及官方读取器对 opcode 2/3/32/33/34 的语义。
- 宏槽为整机共享，不随板载配置切换；本地软件配置不包含宏，恢复板载配置不会修改宏槽。
- 宏名称/事件上限（1024 字节）为本实现保守上限，固件理论容量未逐一压测；实际容量上限待更多测试。
- 接收器三颗按键、完整多灯区灯效、接收器 LCD/麦克风/RF 配对、1K 接收器与固件升级入口仍未完成；其余 11 型号仍为目录/离线演示。

| 产物 | 大小 | SHA-256 |
|---|---:|---|
| `release/HUAN-HUB-Local.exe`（便携版 v0.5.0） | 8,406,528 字节（约 8.02 MiB） | `83f66194dbae168fbd32f661e255f99fd0c8741c9284a87a138724c3e7a49f00` |
| `release/HUAN-HUB-Local_0.5.0_x64-setup.exe`（NSIS 安装包） | 2,359,006 字节（约 2.25 MiB） | `1c21a8b6e6bc045bf9b454a58ce0526ce71e7b1f44cd07ac8abc52e9c37c85b7` |

其余发布文件（便携 ZIP、源码 ZIP）的 SHA-256 记录在 `release/SHA256SUMS.txt`。最终 v0.5.0 EXE 已完成启动烟测：进程响应正常，隔离数据目录首启连接真实 `2.4GHz · 8K 接收器`，当前配置 1，电池 100%，零警告，v2 数据正常写入。
