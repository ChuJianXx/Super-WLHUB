# v3 阶段 3N 报告：HUAN 8K RF 配对官方流程接入（前置检查已验证，配对写入待双有线实测）

版本：`0.16.1`  
新路线：仅幻 HUAN 8K；其他型号保留接口自行适配；不实现 1K 接收器。

## 1. 官方流程复用

官方 HUB 配对顺序：

1. 校验鼠标 PID 与接收器 8K PID 匹配；
2. `getRFAddr()` 读取鼠标 RF 地址；
3. `getRFAddr()` 读取接收器原地址；
4. `setRFAddr(1, mouseAddress)` 写入接收器；
5. `writeMousePIDToDongle(0, vid, pid)` 写入鼠标 VID/PID；
6. `defaultDevice4_7_02_c0(1)` 接收器进入重启/配对状态；
7. 重新枚举等待；
8. `defaultDevice4_7_02_c0(0)` 退出；
9. `switchDongleType(2, 3)` 鼠标切换到 8K 接收器类型（4K/8K 模式 3；1K 不在本项目范围）。

已提取的包细节：

- `getRFAddr`：report type 1、group 0、cmd `0x8A`、声明长度 4，返回 4 字节地址；
- `setRFAddr(t, addr)`：report type `t=1`、group 0、cmd `0x0A`、4 字节地址；
- `writeMousePIDToDongle(t,vid,pid)`：report type `t=0`、group 0、cmd `0x0B`、data `[2,1,vid_be_u16,pid_be_u16]`、声明 6；
- `switchDongleType(t,mode)`：report type `t=2`、group 0、cmd `0x0F`、data `[mode]`、声明 1；
- `defaultDevice4_7_02_c0(t)`：原始 feature 包 report type `t`、group 0、cmd 0、data `[0xC0]`、声明 0，无等待应答。

## 2. 已实现代码

### HuanHid

- `open_for_pairing() -> Result<(wired, receiver)>`：
  - 仅打开 VID `36A7`、usage page `0xFFFF`、usage `0` 的 `A864` 有线鼠标与 `A863` 8K 接收器；
  - **两个句柄都成功打开后才返回**；缺任一时不发送任何命令。
- `get_rf_addr()`、`set_rf_addr(address)`；
- `write_mouse_pid_to_dongle(report_type, vid, pid)`；
- `switch_dongle_type(report_type, mode)`；
- `default_device_4_7_02_c0(report_type)`。

### 服务

`HubService::pair_huan_receiver(device_id)`：

- 只允许 `model_key == "huan"` 的真实设备；其他型号、演示模式拒绝；
- HID 串行锁内调用 `open_for_pairing()`；缺少双有线句柄立即返回明确前置条件错误，不写入；
- 按官方顺序读地址、写接收器地址、写 PID、进入/退出配对状态、鼠标切换 8K 类型；
- 成功写活动日志（不记录密钥，仅记录 4 字节 RF 地址与原操作说明）。
- Tauri `cmd_pair_huan_receiver`；设置页接收器卡片增加 **“RF 配对（双有线）”** 按钮，仅 HUAN 显示。

v0.16.0 初版把官方“重启后重新枚举并等待固件版本”的阶段简化为固定等待 2 秒后继续使用原句柄。v0.16.1 补强：

- `HuanHid::open_receiver_standalone()`：配对重启后只重新打开 8K 接收器；
- `is_receiver_ready()`：发送只读固件握手（report type 0 / group 0 / cmd `0x81`）并确认设备 PID 为 A863；
- `wait_receiver_ready()`：重新枚举期间最多 100 次、每次间隔 50 ms 轮询；
- 服务在发送进入配对状态 `…c0(1)` 后关闭旧句柄、等待 2 秒并重新枚举确认，再发送退出 `…c0(0)`，再次关闭旧句柄、等待 2 秒、重新枚举确认，最后鼠标切换 8K 接收器类型；
- 若重启后接收器重新枚举或固件握手超时，返回明确错误，不会把旧句柄当作已恢复。

**真实双有线配对写入、重枚举和无线恢复仍未实测。**

## 3. 验证

- Rust 全量 63 项通过；TypeScript typecheck 通过；
- Playwright 走查 **85 项通过、0 控制台错误**；新增：HUAN 设置页存在 RF 配对入口；演示 mock 返回完成提示；
- 真实设备前置检查（只读枚举）：当前仅无线接收器通道，日志：

```text
PAIRING PRECONDITION NOT MET: RF 配对需要鼠标通过数据线直连并供电；当前未检测到 HUAN 有线鼠标（36A7:A864）
```

  验证了双有线缺失时会在写入前停止；没有向真实设备发送 RF 写入、PID 写入、重启或类型切换命令。

证据：`docs/evidence/phase3n-rf-pairing-precheck.log`。

**后续设备状态**：precheck 后、构建 v0.16.0 的最终启动烟测与再次 `huan-snapshot` 均显示“检测到 HUAN 8K 接收器（固件 0.1.1.4），但未检测到已配对的 HUAN 鼠标”。本轮没有发送 RF/重启/切换写入；precheck 只打开并关闭了接收器 HID 句柄。尚不能确定是鼠标休眠、无线断开还是打开接口造成；需要实际移动鼠标或重新上电确认。在连接恢复前，不对配对保持或真实 RF 写入作通过结论。

## 4. 边界

- **真实配对执行、地址回读、重启后重新连接与无线恢复尚未验证**；当前为官方流程代码接入 + 安全前置检查 + 演示 UI。
- 需要鼠标用数据线直连同时接收器插 USB；若后续实测固件重枚举导致句柄失效，应补上官方 `openDeviceByVIDPID` 重试与 `getFirmwareVersionDeviceID` 就绪轮询。
- 接收器清空全部用户图片、第二张类型4恢复仍未真机执行；1K 接收器已取消。
- 其他设备无真机承诺，保留接口自行适配。

| 产物 | 大小 | SHA-256 |
|---|---:|---|
| `release/HUAN-HUB-Local.exe`（便携版 v0.16.1） | 8,628,736 字节（约 8.23 MiB） | `6392141e9d9d23ebfe80c0f64349de50a3b03cab8a6c0a90086ec81680d8a16b` |
| `release/HUAN-HUB-Local_0.16.1_x64-setup.exe`（NSIS 安装包） | 2,425,898 字节（约 2.31 MiB） | `1ed66a8e6dd2a93395d2ce7ec806aedecefa36d6be2a8eff5794d53a9fb22465` |

v0.16.0 EXE 启动烟测：进程响应正常并写入 v2 数据；本次启动时真实接收器可见但未检测到无线鼠标，不能作为真机连接通过记录。其余发布文件 SHA-256 见 `release/SHA256SUMS.txt`。
