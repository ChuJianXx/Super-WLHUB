# V3 Phase 3X：RF 配对官方 1.0.43 时序静态核对与就绪探针修正（v0.21.1）

日期：2026-12-21  
性质：只读静态审计 + 代码修正 + 离线测试；本轮没有执行 RF 写入。自动配对仍默认暂停。

## 1. 审计来源

官方已安装 `WL_MOUSE_HUB 1.0.43` 的打包前端，经此前审计解包到 `D:\GPT\工程\鼠标固件\analysis\hub`：

| 文件 | 大小 | SHA-256 | 用途 |
|---|---:|---|---|
| `index-BFA1OI-b.js` | 625,776 | `589e7184e3b4cf9729119c132b2db992d9836bb3ec431e47553106d5cfe48dd8` | 官方配对调用链（偏移约 442788） |
| `index-vmVmqQk-.js` | 1,849,597 | `8ccce2159a5e77a4e31e2c6935c1854c7795fd701f6bedf41309ac1cfa6fad6e` | HID helper 方法定义 |

官方型号表 `env-models.json` 中 HUAN：有线 `36A7:A864`、8K 接收器 `36A7:A863`；`Receiver4K8KPID=A863`，`Receiver4KPID/_4KDongle` 空，`_1KDongle` 空，`_8KDongle=A863`。因此 HUAN 走 8K 分支，`switchDongleType(2,3)`，不走 1K 的 `(2,1)/(2,4)`。

## 2. 官方配对调用链（逐项）

从 `index-BFA1OI-b.js` 偏移约 442788 的 `hb` 函数按顺序还原：

1. `l,i = targetDevDongle.setReportDevice.vendorId,productId`；`o,a = targetDevMouse.setReportDevice.vendorId,productId`。
2. 按型号表核对鼠标设备 PID 与接收器 PID 属于同一型号的 Receiver4K8K/Receiver1K 等；HUAN 得到 8K 分支。
3. `b = await targetDevMouse.hidHelper.getRFAddr()`。
4. `await targetDevDongle.hidHelper.mySleep(50)`。
5. `await targetDevDongle.hidHelper.getRFAddr()`；**返回值虽未使用，但此读取会为接收器 helper 校准响应布局 `hidIndex`**。
6. `sleep(50)`。
7. `await targetDevDongle.hidHelper.setRFAddr(1,b)`；实现为 report type 1、声明长度 4、group0、cmd `0x0A`、地址 4 字节，发送后等待 200 ms。
8. `sleep(50)`。
9. `await targetDevDongle.hidHelper.writeMousePIDToDongle(0,o,a)`；实现为 report type 0、声明长度 6、group0、cmd `0x0B`、data `[02,01,VID_hi,VID_lo,PID_hi,PID_lo]`；这里 `o,a` 是**有线鼠标报告设备的十进制 VID/PID**。发送后等待 200 ms。
10. `sleep(500)`。
11. `await targetDevDongle.hidHelper.defaultDevice4_7_02_c0(1)`：64 字节原始报告，`r[2]=1,r[3]=0,r[4]=0,r[5]=0,r[6]=0xC0`，等待 commonDelay（30 ms）。
12. `sleep(2000)`。
13. 最多 100 次：`openDeviceByVIDPID(l,i)` 重新取得接收器报告设备；成功时调用 `getFirmwareVersionDeviceID(1)`。若返回字符串含 `0.0.0.0` 则 `sleep(50)` 继续，否则跳出；重开失败也 sleep50。
14. 调用 `defaultDevice4_7_02_c0(0)`：同样结构但 `r[2]=0`。
15. `sleep(2000)`。
16. 再次最多 100 次重新取得接收器并调用 `getFirmwareVersionDeviceID(0)`；`0.0.0.0` 则 sleep50 继续，否则跳出。
17. 鼠标 helper 执行 `switchDongleType(2,3)`；底层发送 report type 2、声明长度 1、group0、cmd `0x0F`、data `[03]`，等待 200 ms。
18. 官方把提示设为 `PairOK`。

### 关键方法定义

`getFirmwareVersionDeviceID(t)` 位于 HID helper：

```text
r[2] = t          // report type：第一次 1，第二次 0
r[3] = 16         // 声明长度 16，不是普通握手的 0
r[4] = 0          // group 0（默认零）
r[5] = 0x81       // cmd getFirmwareVersion
sendFeatureReport；sleep(100)；receiveFeatureReport
依据响应中的 cmd 位置校准 hidIndex，返回固件版本字符串；异常返回 "0.0.0.0"
```

`openDeviceByVIDPID(l,i)` 从当前 `hid.getDevices()` 重新找接收器 VID/PID，并同时选择 feature report 与读取 report 设备。官方 timeout 循环结束后没有额外抛出错误检查。

## 3. 旧 v0.20.0 实现与官方偏差

| 项目 | 官方 | 旧本地实现 | 影响 |
|---|---|---|---|
| 读取鼠标地址 → 读取接收器地址 | 中间 sleep50 | 中间没有显式等待 | 时序偏差，较小 |
| 写地址后到写 PID | sleep50 | sleep50 | 一致 |
| 第一阶段重启就绪探针 | `getFirmwareVersionDeviceID(1)`：report type 1、声明长度 16、cmd0x81 | `exchange_with_type(0,0x81,[],0,1)`：report type 0、声明长度 0 | **可能把接收器旧状态误判为已就绪** |
| 第二阶段退出配对后的就绪探针 | `getFirmwareVersionDeviceID(0)`：report type 0、声明长度 16 | 同样用 type0、声明长度 0 | 与官方不同 |
| 探针判定 | 固件字符串不是 `0.0.0.0` | 解析握手并要求 PID=A863 | 重启早期布局不同，可能过严或匹配错状态 |
| 第一阶段超时 | 官方仍会发送 c0(0) | 本地直接返回 Err，未发送 c0(0) | 极端情况下会让接收器停在配对状态 |
| 读取阶段地址 | 明确读取接收器地址以校准布局 | 确实调用但丢弃返回值 | 语义相当 |
| PID 参数 | 鼠标报告设备 VID/PID | `VENDOR_ID,PID_WIRED` 常量 | 对 HUAN 相同 |

### 最强候选根因（尚未实机证明）

旧等待探针在接收器进入重启/配对阶段时使用了错误的 report type 与声明长度。若它在重启尚未完成时返回了可解析的普通握手，服务会过早发送 `c0(0)`，进而提前执行鼠标类型切换，接收器可能留下异常持久状态；之后官方重新配对未清除、接收器恢复默认后稳定，与这一假设相符。

目前不能把该假设写成已证实根因：需要双有线条件下用 USBPcap 录制官方配对与修正后实现的重启帧，比较接收器实际回包和最终持久状态。因此 v0.21.1 **不重新开放配对按钮或自动写入**。

## 4. v0.21.1 已实施修正

- `device.rs` 新增纯函数 `build_pairing_firmware_probe(report_type)`，严格构造 `[0,0,report_type,16,0,0x81,...]`。
- 新增 `read_pairing_firmware_version(report_type)`：发送上述请求、等待 100 ms、读取并解析 group0/cmd0x81，拒绝空版本或 `0.0.0.0`。
- 原 `wait_receiver_ready` 改为 `wait_receiver_firmware_ready(report_type)`：每轮重新打开接收器并调用对应阶段探针，最多 100×50 ms。
- `pair_huan_receiver` 时序改为：读取鼠标 → 50 ms → 读取接收器 → 50 ms → 写地址 → 50 ms → 写鼠标 VID/PID → 500 ms → c0(1) → 丢弃旧句柄 → 2000 ms → 等待 type1/len16 → c0(0) → 丢弃 → 2000 ms → 等待 type0/len16 → 鼠标 switch(2,3)。
- 第一阶段等待超时时，先重新打开接收器并尽力发送 `c0(0)` 退出配对状态，再返回明确错误，不继续切鼠标类型。
- 自动配对默认暂停规则保持不变：没有 `HUAN_ENABLE_EXPERIMENTAL_PAIRING=1` 时服务直接拒绝，设置页入口保持禁用。

## 5. 验证

- `cargo test -q -p huan-core --lib`：**65 项通过**，新增官方配对探针帧布局测试；
- `cargo check -q -p huan-hub-local`：通过；
- 本轮只读检查 PnP：仅接收器 `A863` 在线，`A864` 有线鼠标未接入；没有执行任何 RF 写命令；
- 构建/发布 v0.21.1 见发布产物与 README。

## 6. 下一次真机验证条件

需要用户把 HUAN 鼠标数据线插回且接收器同时在线（`A864 + A863`），先执行只读版本探测并抓 USBPcap；只有确认官方/修正实现在 type1/len16 阶段的响应与恢复序列后才考虑受控重新开放自动配对。在此之前继续使用官方 HUB 配对。
