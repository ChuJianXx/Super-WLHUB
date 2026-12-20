# V3 Phase 3Y：HUAN 8K RF 配对真机验证（v0.21.2）

日期：2026-12-21  
设备：幻 HUAN 8K；鼠标 36A7:A864 有线接入，同时 8K 接收器 36A7:A863 在线  
用户明确指示：“同步做真机配对吧”  
性质：真实配对写入；双端 USBPcap 录制；断线后无线稳定性监控

## 1. 双有线前置

`huan-rf-readiness-probe` 只读检测到两端同时可打开：

```text
wired mouse RF address: 198.157.249.123
receiver RF address:    198.157.249.123
receiver firmware probe report_type=0 declared=16 -> 0.1.1.4
receiver firmware probe report_type=1 declared=16 -> 0.1.1.4 (parser corrected)
```

RF 地址原始四字节为 `C6 9D F9 7B`。鼠标与接收器固件读取均正常。

## 2. 首次真机尝试暴露 type1 解析缺陷

v0.21.1 已修正请求字节：第一阶段发送 `report type 1 / 声明长度 16 / group0 / cmd0x81`。但通用 `parse_response` 只允许正常响应的 report type 0 或 2，而接收器在配对重启/type1 查询时实际返回：

```text
A1 00 01 06 00 81 00 01 01 04 A8 63 …
```

即状态 A1、report type 01、返回声明长度 06、group0、cmd81、固件 `00 01 01 04` = `0.1.1.4`、PID `A863`。通用解析器报“响应类型不匹配 0x01”，导致第一阶段等待超时。安全保护随后成功发送 `c0(0)` 退出配对状态，没有切换鼠标类型，两端仍在线。

该失败记录说明安全清理路径真实可用，也证明仅修改请求而不修正读取解析不足以完成配对。

## 3. v0.21.2 解析修正

- 新增 `parse_pairing_firmware_response(raw)`：使用 `canonical_response` 去除可能的前导 report ID，按官方原始布局校验 group0/cmd0x81 与声明长度，读取前 4 字节固件与随后 PID；不套用通用 report type 0/2 限制。
- `read_pairing_firmware_version(t)` 改用该解析器；仍拒绝空版本或 `0.0.0.0`。
- 加入真实 type1 响应帧与 WebHID 前导 report ID 0 两种形式的回归测试。
- 新增只读诊断 `huan-rf-readiness-probe`：只读固件/地址，不写地址、不写 PID、不发送 c0、不切换类型。

Rust 单元测试：**66 项通过**。

## 4. 最终真机配对结果

使用重新编译的诊断二进制 `huan-rf-pair-service-check.exe`，设置单次实验开关 `HUAN_ENABLE_EXPERIMENTAL_PAIRING=1`，捕获 USBPcap1（接收器）与 USBPcap3（有线鼠标）。

结果：

```text
[svc] 已按官方流程完成 RF 配对请求；请确认鼠标无线连接恢复后重新读取设备状态
RF PAIR SERVICE CHECK PASSED
```

### 接收器侧 trace

文件：`D:\huan-build\pair-v0212b-rx.pcap`  
大小：64,876 字节  
SHA-256：`e9a5f9e8d5653a227d9fd5a943f8ccfeb16d3b49646e5049f435002b855a8084`

| 帧 | 相对时间 | SET_REPORT 请求（前 14 字节） | 说明 |
|---:|---:|---|---|
| 55 | 1.107 s | `00 00 01 04 00 8A …` | 读取接收器 RF 地址 |
| 59 | 1.358 s | `00 00 01 04 00 0A C6 9D F9 7B` | 写入鼠标 RF 地址 |
| 63 | 1.609 s | `00 00 00 06 00 0B 02 01 36 A7 A8 64` | 写入鼠标 VID/PID |
| 67 | 2.311 s | `00 00 01 00 00 00 C0 …` | `defaultDevice…c0(1)` 进入配对重启 |
| 533 | 4.444 s | `00 00 01 10 00 81 …` | 第一阶段就绪探针：type1 / declared16 |
| 537 | 4.545 s | `00 00 00 00 00 00 C0 …` | 收到有效 type1 固件后发送 `c0(0)` 退出 |
| 1003 | 6.724 s | `00 00 00 10 00 81 …` | 第二阶段就绪探针：type0 / declared16 |

关键响应：

```text
帧536 t=4.544868  a1000106008100010104a863…  -> 0.1.1.4 / PID A863
帧1006 t=6.825514 a1000006008100010104a863…  -> 0.1.1.4 / PID A863
```

两个阶段均第一次轮询即成功，没有提前发送 `c0(0)`。第一阶段与第二阶段使用不同 report type，返回声明长度均为 6，与官方原始读取逻辑一致。

### 鼠标侧 trace

文件：`D:\huan-build\pair-v0212b-mouse.pcap`  
大小：90,794 字节  
SHA-256：`482594a5c5e8848e5d4ec01c1c81e647b6fc51b573405e9dd992c41716ef434c`

| 帧 | 相对时间 | 内容 |
|---:|---:|---|
| 55 | 0.849 s | 读取鼠标 RF 地址 `8A` |
| 1491 | 6.819603 s | `SET_REPORT`：`00 00 02 01 00 0F 03 …`，鼠标切换到 8K 模式 3 |
| 1494 | 7.020606 s | `GET_REPORT` 响应：`A3 00 02 01 00 0F 03 …` |

`A3` 回显了正确命令与模式。随后单独重复相同切换请求共 6 次均返回 A3，但拔掉数据线后接收器正常恢复 2.4GHz 无线通道，说明该固件在已配对的受控场景下即使返回 A3，切换仍实际生效或先前状态已足够；不能把 A3 单独判为配对失败。官方自身也会重试后忽略该返回并显示 PairOK。

## 5. 拔线后无线稳定性

00:37:06 用户拔掉数据线；监控在后台连续调用真机快照，记录通道、鼠标/接收器固件、电量与警告。完整监控到 00:41:11，窗口 240 秒：

```text
monitor_complete seconds=240 samples=41 bad_samples=0 connections=receiver
00:37:17 connection=receiver mouse_fw=0.1.1.4 receiver_fw=0.1.1.4 receiver_available=True battery=100 warnings=0
...
00:41:11 connection=receiver mouse_fw=0.1.1.4 receiver_fw=0.1.1.4 receiver_available=True battery=100 warnings=0
```

41 个样本全部正常；没有出现 NOT_CONNECTED、接收器固件丢失或警告。00:42:34 再次独立快照仍为 receiver / 0.1.1.4 / 0.1.1.4 / receiver_available=true / battery=100 / warnings=0，距离拔线超过 5 分钟。历史上约每分钟一次的周期断连未复现。

## 6. 当前安全状态

- 真机配对、双端抓包、拔线恢复和 4 分钟稳定性观察全部通过；v0.21.2 已移除服务的默认环境暂停，并在设置页恢复 **“RF 配对（双有线）”** 按钮；
- UI 增加二次确认，明确要求两端有线、写入期间短暂断开、异常时在官方 HUB 恢复接收器默认；
- UI 回归 93 项通过（包含入口可用、确认文案、确认后成功提示与忙碌恢复）；实现层面仍只对真实 HUAN、双句柄可用时发送命令；
- 证据 trace 与日志位于 `D:\huan-build\pair-v0212b-*`；
- 历史 v0.20.0 曾造成周期断连；本次不复用它，而以 v0.21.2 的阶段探针、严格回显及超时 c0(0) 清理为准。

## 7. 证据文件

- [配对成功与关键帧摘要](evidence/phase3y-rf-pair-success.log)
- [拔线后无线稳定性 41 个样本](evidence/phase3y-rf-wireless-monitor.log)
- [v0.21.2 真机界面：无线在线且“RF 配对（双有线）”入口已恢复](evidence/phase3y-real-ui-v0.21.2.webp)
- 原始双端 trace：`D:\huan-build\pair-v0212b-rx.pcap`、`D:\huan-build\pair-v0212b-mouse.pcap`
- 首次 type1 解析失败与安全清理的原始记录：`D:\huan-build\pair-v0211-rx.pcap`
