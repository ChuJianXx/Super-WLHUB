# v3 阶段 3R 报告：宏修饰键 opcode 9/10 实现与真机回读

版本：`0.18.0`

## 1. 官方证据

从官方 HUB 前端宏编码函数 `bC()` 中提取：

- 普通键按下/松开：opcode `2` / `3` + HID 键码；
- **修饰键按下：opcode `9` + 修饰键掩码**；
- **修饰键松开：opcode `10` + 修饰键掩码**；
- 修饰键掩码来自官方枚举：
  - `L_Ctrl=1`、`L_Shift=2`、`L_Alt=4`、`L_GUI=8`
  - `R_Ctrl=16`、`R_Shift=32`、`R_Alt=64`、`R_GUI=128`
- 左/右 Win 均映射到 GUI 对应位；每次事件只携带一个掩码位。

## 2. 已实现

### Rust

`MacroStep` 新增：

```rust
ModifierDown { modifier: u8 }
ModifierUp { modifier: u8 }
```

- 编码 `ModifierDown → [9, modifier]`，`ModifierUp → [10, modifier]`；
- 校验只允许 8 个官方单一位：1/2/4/8/16/32/64/128；
- 解码支持 opcode 9/10，拒绝截断、0、多位组合及未知位；
- 保持原有事件长度、数量、鼠标掩码与总负载限制。

新增单测 `official_opcode_9_and_10_round_trip_all_modifier_bits`：

- 8 个掩码位逐一编码为 `[9,bit,10,bit]` 并解码还原；
- 非法掩码 0、3、0x81、255 编码/解码均拒绝；
- 截断事件拒绝。

### 前端与 mock

- `MacroStep` TypeScript 联合类型增加 `modifierDown/modifierUp`；
- mockBridge 按同一规则编码 opcode 9/10；
- 宏编辑器新增修饰键下拉（左/右 Ctrl、Shift、Alt、Win）与“按下修饰键”“松开修饰键”按钮；
- 步骤列表显示修饰键按下/松开名称、操作码 9/10 与数值掩码；
- 可组合真实组合键：按下 Ctrl → 添加普通键按下/松开 → 松开 Ctrl；普通键“添加按键（按下 + 松开）”可嵌入两个修饰事件之间。

## 3. 真机验证

`huan-macro-modifier-check` 使用隔离数据目录，打开真实服务，寻找空宏槽（本次为槽 1），写入官方 Ctrl+C 序列：

```text
steps = ModifierDown(1), KeyDown(0x06), KeyUp(0x06), ModifierUp(1)
expected raw = 09 01 02 06 03 06 0A 01
```

真实设备结果：

```text
[svc] slot=1 name="修饰键测试" size=8 raw=09 01 02 06 03 06 0A 01
[svc] slot cleaned name="" size=0
MACRO MODIFIER CHECK PASSED
```

说明：

- 真实固件接受 opcode 9/10 与单一位掩码；
- 整包回读字节、步骤与名称一致；
- 写入后已删除测试宏，槽位回读为空；
- 未做实体按键回放验证，因此只确认协议写入、回读与清理，不宣称系统实际收到 Ctrl+C。

证据：`docs/evidence/phase3r-macro-modifier.log`。

## 4. 回归

- Rust：**64 项全部通过**；
- Playwright：**87 项全部通过，0 控制台错误**；
- 新增 UI 断言：选择右 Ctrl，添加按下/松开后显示“修饰键按下 · 右 Ctrl”、操作码 9/10；保存后为 8 步 16 字节；随后删除清理；
- TypeScript typecheck 通过；
- v0.18.0 生产构建与打包结果见产物表。

## 5. 边界

- 真机验证的是空宏槽写入、整包回读和清理；物理侧键触发后的输入效果仍需人工/物理验证。
- 其他事件操作码（例如长延时 opcode 35）未开放写入；解码仍只读保留未支持内容。
- 清空全部图片命令在当前固件未实际擦除，仍未开放；其他型号不承诺真机支持，1K 接收器不做。

| 产物 | 大小 | SHA-256 |
|---|---:|---|
| `release/HUAN-HUB-Local.exe`（便携版 v0.18.0） | 8,638,464 字节（约 8.24 MiB） | `f1788db4e2b4dae168f3bf67404ce0a47ca5a988aa352a9d8c2dc29c48a96409` |
| `release/HUAN-HUB-Local_0.18.0_x64-setup.exe`（NSIS 安装包） | 2,428,721 字节（约 2.32 MiB） | `a6e1cedfad64145646a3e5b406edb36f4cb93031739f913bc2324c411aec94cf` |

其余发布文件 SHA-256 见 `release/SHA256SUMS.txt`。
