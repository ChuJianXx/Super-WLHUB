# v3 阶段 3T 报告：HUAN 8K RF 配对真实执行通过（写入与重枚举）

版本：`0.20.0`

## 1. 双有线只读核对

用户完成双有线接入后，`HuanHid::open_for_pairing()` 同时打开 A864 有线鼠标与 A863 接收器。捕获原始 `getRFAddr` 应答：

```text
mouse    read=65 raw=00 A1 00 01 04 00 8A C6 9D F9 7B ...
receiver read=65 raw=00 A1 00 01 04 00 8A C6 9D F9 7B ...
```

两者 RF 地址均为 `C6 9D F9 7B`。该应答不是普通标准帧，已修正 `get_rf_addr`：在原始帧位置 5/6 定位 cmd `0x8A`，读取随后 4 字节地址。

## 2. 写入命令修正

- `setRFAddr`、`writeMousePIDToDongle`：改为直接 feature 帧发送，等待 200 ms 后验证 A1 状态与 cmd 回显，最多 3 次；
- `switchDongleType`：真实应答为  
  `00 A3 00 02 01 00 0F 03 …`  
  命令回显 `0x0F`、状态 `A3`。官方 `switchDongleType` 调用 `retrySetGetWithDelay` 后直接返回，不把该状态视为错误。本地改为确认 cmd 回显即完成，与官方一致。

## 3. 真实执行

第一次完整执行已完成地址/PID 写入、配对重启、两次重新枚举，但在 switch 应答校验处报错。修正应答处理后重新执行：

```text
[svc] 已按官方流程完成 RF 配对请求；请确认鼠标无线连接恢复后重新读取设备状态
RF PAIR SERVICE CHECK PASSED
```

实际顺序：

1. 读取鼠标与接收器 RF 地址；
2. `setRFAddr(1, mouseAddress)`；
3. `writeMousePIDToDongle(0, 0x36A7, 0xA864)`；
4. 接收器进入配对状态；
5. 关闭旧句柄，等待并重新枚举至固件握手就绪；
6. 退出配对状态；
7. 再次重枚举至就绪；
8. 鼠标 `switchDongleType(2,3)`。

## 4. 验证边界

- 服务真实写入与重枚举流程通过；设备当前仍插着鼠标数据线，快照显示 `wired`、电量 100%、零警告；
- **拔掉鼠标数据线后的无线恢复/2.4GHz 接收器连接仍需用户物理拔线后确认**；
- 配对地址与设备配置未记录为密钥；原始 RF 地址仅作配对调试输出；
- 其他型号不执行自动配对；不实现 1K。

证据：`docs/evidence/phase3t-rf-pair-service.log`、`docs/evidence/phase3t-rf-switch-probe.log`。

| 产物 | 大小 | SHA-256 |
|---|---:|---|
| `release/HUAN-HUB-Local.exe`（便携版 v0.20.0） | 8,656,896 字节（约 8.26 MiB） | `e75ffd4a48c8d7500bf14b27cbcbda444cb6b5dbcef8f5d416c43449b3b3add4` |
| `release/HUAN-HUB-Local_0.20.0_x64-setup.exe`（NSIS 安装包） | 2,433,225 字节（约 2.32 MiB） | `8469e3386099160dabe1e5bd8c090743ee1a1a41957f0722131877eab4a57d1b` |
