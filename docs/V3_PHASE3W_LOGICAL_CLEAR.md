# V3 Phase 3W：官方主/随机表情逻辑清除入口（v0.21.0）

日期：2026-12-21  
设备：幻 HUAN 8K，2.4GHz 接收器 `36A7:A863`，鼠标/接收器固件均 `0.1.1.4`  
前置证据：[v3V 官方删除 trace](V3_PHASE3V_OFFICIAL_DELETE_TRACE.md)

## 1. 修正内容

### 底层命令与官方字节对齐

原先 `HuanHid::clear_receiver_images` 在 `cmd0x09` 前额外发送 `group5/cmd0x04 data[02]`，并未出现在官方删除 trace 中，而且只检查通信成功。

v0.21.0 改为 `clear_receiver_image_expressions()`：

- 仅允许接收器通道调用；
- 只发送官方 `SET_REPORT`：report type `0`、声明长度 `1`、group `5`、cmd `0x09`、data `[02]`；
- 无额外 locate 或后置写命令；
- 严格检查回显 payload 必须为 `[02]`，否则报错而不是假装成功；
- 返回回显值，供服务和活动记录使用。

该命令在固件 `0.1.1.4` 的语义是清除官方主表情/随机表情的激活状态，不是物理擦除原始图片槽。

### 服务与活动记录

新增 `HubService::clear_receiver_image_expressions`：

- 仅对真实 HUAN 8K 接收器能力开放；演示模式不会执行真实命令；
- 获取 HID 互斥锁后调用底层方法；
- 成功后记录活动：官方 `cmd0x09 data[02]` 回显 `[02]`，并注明“原始图片槽未擦除”；
- 返回提示：

> 已清除主/随机表情关联（官方逻辑删除）；接收器回显 [02]。原始图片槽未被擦除，仍可导出。

### Tauri / 前端 / mock

- 新增 Tauri 命令 `cmd_clear_receiver_image_expressions` 并注册；
- `api.clearReceiverImageExpressions` 调用该命令；
- 设置页接收器卡片新增 **“清除表情关联（逻辑）”**；
- 点击后先弹确认框，明确写出：官方 `cmd0x09 data[02]`、只清除激活状态、不擦除原始槽、不能用于清除隐私数据或释放存储；
- 成功后显示回显 `[02]` 和原始槽保留提示，图片元数据列表保持显示，不伪装为物理删除；
- 与其他图片操作共享忙碌互斥；
- 浏览器 mockBridge 返回同等演示结果与活动记录，不修改真实硬件。

## 2. 真机受控验证

运行新诊断 `huan-image-clear-restore-probe`，同时以 USBPcap1 录制完整过程。

输出摘要：

```text
before meta=[#1 259200/360x360/kind1, #2 76872/224x224/kind4]
official cmd0x09 data=[02] echo=[02] elapsed=0.0s
after logical clear count=2 meta=[same two images]
raw_slots_preserved=true
OFFICIAL LOGICAL CLEAR PROBE PASSED: echo=[02], stored raw image bytes unchanged
```

诊断在清除前后分别读取两张图片的全部原始字节，逐字节比较相等；两张图未重写。

### HID 抓包核对

文件：`D:\huan-build\local-logical-clear-trace.pcap`  
大小：2,497,892 字节  
SHA-256：`8d3127908285f8063df8ec58f1be757aa9b5320d2bfad52c85b9755d6de2aefc`

关键帧：

| 帧 | 相对时间 | 内容 |
|---:|---:|---|
| 75 | 2.246385 s | host → receiver：`SET_REPORT`，`00 00 00 01 05 09 02 00…`（64 字节） |
| 76 | 2.246928 s | `SET_REPORT Response` |
| 77 | 2.289075 s | host → receiver：`GET_REPORT Request` |
| 78 | 2.289428 s | receiver → host：`A1 00 00 01 05 09 02 00…`，回显 `[02]` |
| 79 | 3.089834 s | 诊断开始清除后只读回查 `getImageInfo` |
| 82 | 3.133057 s | `getImageInfo` 响应 `A1 … 07 02 FF …`，激活/逻辑表情信息为空 |

命令统计：在 `cmd0x09` 前只有启动握手与读取图片的 `cmd07/cmd88`，没有 `cmd0x04`；`cmd0x09` 之后是回显读取及诊断的只读检查。

证据日志：[phase3w-local-logical-clear.log](evidence/phase3w-local-logical-clear.log)。

## 3. 回归测试

- TypeScript `npm run typecheck`：通过；
- Rust `cargo test -p huan-core --lib`：64 项通过；
- Playwright `npm run test:ui`：**90 项通过、0 失败、0 控制台错误**；
  - 新增确认框文案与不擦除声明检查；
  - 新增确认后回显 `[02]`、原始槽保留提示检查；
  - 新增逻辑清除后原始图片元数据仍显示 2 张检查；
- 官方 HUB 与 USBPcap 测试结束后均已关闭；新版桌面程序重新打开供真机 UI 验证。

### v0.21.0 真机桌面端到端 UI 验证

使用重新构建并打包后的 `release/HUAN-HUB-Local.exe`（文件版本 0.21.0）在真实无线接收器上实际点击：

1. 设置页接收器卡片显示“清除表情关联（逻辑）”按钮及完整的原始槽保留说明；
2. 点击后弹出确认框，明确写明将发送官方 `cmd0x09 data[02]`、只清除主/随机表情激活状态、不会擦除已存原始图片槽、不能用于清除隐私或释放存储；
3. 点击“清除表情关联”后，卡片结果区与 toast 均显示：

   > 已清除主/随机表情关联（官方逻辑删除）；接收器回显 [02]。原始图片槽未被擦除，仍可导出。

4. 操作后页面仍显示原始图片元数据 2 张（#1 360×360/类型1，#2 224×224/类型4），没有伪装为物理删除。

真实界面截图：[phase3w-real-ui.webp](evidence/phase3w-real-ui.webp)。

## 4. 当前边界

- 该入口仅供有需要清除官方主/随机表情激活状态的用户使用；
- 它不会删除备份文件，也不会清除接收器内原始图片槽；本页的原始图片列表继续显示是正确行为；
- 若未来需要真正的原始槽物理擦除/存储回收，仍需厂商额外命令或固件能力；
- RF 自动配对仍为实验暂停状态，v0.21.0 未改变该安全限制。
