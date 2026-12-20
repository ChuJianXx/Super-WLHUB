# V3 Phase 3V：官方 HUB 清空图片完整 USB/HID Trace 结论

日期：2026-12-21（Asia/Shanghai）  
设备：幻 HUAN 8K，接收器 PID `A863`，鼠标与接收器固件均为 `0.1.1.4`  
官方程序：`D:\万灵\WL MOUSE HUB\WL MOUSE HUB.exe`，WL_MOUSE_HUB `1.0.43`  
捕获：USBPcap 1.5.4.0，`\\.\USBPcap1`（接收器根集线器 `USB\ROOT_HUB30\5&2F3A59F0&0&0`），全设备、注入描述符、snaplen 65535。未安装或运行 HUAN HUB Local。

## 1. 结论

1. 官方“删除”按钮在有图片时发送的命令是唯一的：

   ```text
   SET_REPORT (bmRequestType 0x21)
   data_fragment = 00 00 00 01 05 09 02 00 ...  (64 bytes)
   ```

   即 report type `0`、declared length `1`、group `5`、cmd `0x09`、data `[02]`，其余补零。没有额外的前置命令、分区擦除命令、确认命令或后续写入。

2. 官方随即读取同一命令的响应：

   ```text
   HID Data = A1 00 00 01 05 09 02 00 ...  (64 bytes)
   ```

   即状态 `A1`、回显 `cmd 09`、payload `[02]`。这与本项目此前的 `cmd0x09 [02]` / 完成状态 `[BE]` 观察是同一官方命令，不是另一套隐藏协议。

3. **命令清除了官方 HUB 的“主表情/随机表情”激活状态，但没有擦除接收器里的两个原始图片槽。** 删除后官方页面的主表情、随机表情区域立即变为空；关闭官方程序后只读导出仍得到两张完整图片，大小与 SHA-256 均与删除前备份完全一致。

4. 官方删除后没有再次 `getImageInfo` 验证设备上的原始槽。官方 UI 不等同于安全擦除或物理存储回收；在固件 `0.1.1.4` 上不能把“页面已清空”表述为“Flash 已擦除”。

## 2. 第一次捕获：恢复接收器默认后的空状态

文件：`D:\huan-build\official-clear-trace.pcap`  
大小：799,812 字节  
SHA-256：`6c3cc48bd0835cef27f646e9895621a666cafe7cebb0ef1638d05a2a6451131e`

| 帧 | 相对时间 | 方向 | 内容 |
|---:|---:|---|---|
| 14433 | 31.968413 s | host → receiver | `SET_REPORT`：group 5 / cmd `07` / data `[02]`，查询图片信息 |
| 14440 | 31.985773 s | receiver → host | `GET_REPORT` 响应 `A1 00 00 01 05 07 02 FF …` |
| 16693 | 42.385332 s | host → receiver | `SET_REPORT`：group 5 / cmd `09` / data `[02]` |
| 16696 | 42.385332 s 后约 0.4 s | receiver → host | `GET_REPORT` 响应 `A1 00 00 01 05 09 02 …` |

官方页面当时尚未恢复图片：主表情与随机表情槽为空。恢复接收器默认没有清除原始存储槽（后续只读仍可读出两图），但重置了官方侧的逻辑选择/显示状态。

## 3. 第二次捕获：先用备份恢复两图，再执行有内容的官方删除

恢复操作：

```text
before meta = image1 259200 bytes 360x360 kind1; image2 76872 bytes 224x224 kind4
programmed two-image session packets=10505 elapsed=24.4s
after meta = same two images
image1 bytes=259200 same=true
image2 bytes=76872 same=true
TWO IMAGE RESTORE PROBE PASSED
```

随后重新启动官方 HUB 1.0.43，进入接收器屏幕设置并等待加载。官方页面显示主表情彩色缩略图、随机表情槽内容，证明这次不是空状态。

文件：`D:\huan-build\official-clear-populated-trace.pcap`  
大小：4,394,842 字节  
包数：74,612  
捕获时长：113.441944 s  
SHA-256：`ab10997c054a6cc479b91083aac0a9b4033fe9352f314fda9ee41939c02fc2b6`

关键控制流量：

```text
1     x rt=00 group=05 cmd=07  frame 24673  t=65.114 s  getImageInfo
6593  x rt=00 group=05 cmd=88  frames 24681..53763  t=65.131..73.018 s
                                  读取图片数据时的分块取数请求
1     x rt=00 group=05 cmd=09  frame 54061  t=80.282957 s  data [02]
```

具体帧：

| 帧 | 相对时间 | 方向 | 内容或 HID Data |
|---:|---:|---|---|
| 54061 | 80.282957 s | host → receiver | `SET_REPORT`，`usb.data_fragment = 0000000105090200…` |
| 54062 | 80.283473 s | receiver → host | `SET_REPORT Response` |
| 54195 | 80.995222 s | host → receiver | `GET_REPORT Request` |
| 54196 | 80.995595 s | receiver → host | `a100000105090200…`，回显 cmd09，payload `[02]` |

删除命令之后捕获中再无任何 `SET_REPORT` 写入，也没有再次查询 `getImageInfo`。只有正常 interrupt IN 状态/输入报告。

官方界面观察：

- 确认对话框文字：“是否删除设备内所有主表情与随机表情的全部图片”；
- 点击确认前：主表情显示彩色缩略图，随机表情槽已有内容；
- 官方回应 `[02]` 约 0.7 s 后：两个表情区域变为空，只保留 `+` 占位符；
- 页面中央绿色圆形数字 `2` 的状态标记持续显示至少约 25 s；官方未做删除后的设备端重读；
- 关闭官方 HUB 后，本项目诊断程序仍可读取接收器并导出图片。

## 4. 删除后的独立只读校验

在关闭官方 HUB 后执行 `huan-image-export-probe`，导出到 `D:\huan-build\after-official-delete-export`。日志见 `docs/evidence/phase3v-official-delete-populated.log`。

| 项目 | 删除后设备只读 | 原始备份 SHA-256 | 比对 |
|---|---|---|---|
| 图片数量 | `imageInfo count raw=[02]` | 2 张 | 相同 |
| 图1 | 259,200 字节，360×360，kind 1 | `0a969d91dad4d42655997a607cf96e7c5dab8e1413b8175f13e17751ca2cd662` | 完全一致 |
| 图2 | 76,872 字节，224×224，kind 4 | `ac1d1e141907ebb5d23a8eb6fbb1f978ca9b4bbd2c68623a90bdb9f31ac03706` | 完全一致 |

原始备份：`D:\huan-build\v3j-images\image-1.raw`、`image-2.raw`。  
第二次删除后的导出：`D:\huan-build\after-official-delete-export\image-1.raw`、`image-2.raw`。

读取到的完整图片字节未变化；这不是“删除失败导致 HUB 端图片仍显示”，而是官方界面与固件原始存储槽之间的语义差异。当前证据不能区分固件内部是仅解除逻辑映射、保留可恢复对象，还是真正失效数据；可以确定的是设备仍返回两张完整、可读的自定义图片对象。

## 5. 对项目实现的影响

- 此前“官方可能有额外清空前置步骤/另一条擦除命令”的推测可以排除；官方有图状态实际发送的仍是 `cmd0x09 data[02]`，本项目的包字节与之吻合。
- 若项目目标是复刻官方 UI，应将该功能准确命名为“清除主/随机表情（官方逻辑删除）”，发送 `cmd0x09 [02]` 后只清除本地的官方表达式选择状态，不能把它标为“物理擦除全部图片”或据此断言原始槽已被清除。
- 若项目目标是真正擦除存储槽，需要厂商提供另一条擦除/回收命令或固件行为说明；现有官方 1.0.43 界面并未演示该能力。
- 之前矩阵中的“清空全部用户图片未完成”应改为“官方逻辑删除已取证；原始槽不擦除”。

## 6. 环境记录

本次为安装抓包环境完成了以下操作（均已验证）：

- Wireshark 5.0.1 安装；官方简体中文资源生效；
- Npcap 1.88 安装；
- USBPcap 1.5.4.0 安装，`USBPcapCMD.exe` 放入 Wireshark `extcap`；
- 重启后 USBPcap1–4 可用，`USBPcap1` 描述符确认 `36A7:A863` 接收器；
- 官方 HUB 启动时需从环境移除 `ELECTRON_RUN_AS_NODE=1`，否则它被 Electron 当作 Node 进程直接退出；
- 抓包和官方 HUB 操作均在用户已拔掉鼠标数据线、接收器无线在线时进行；
- 证据文本：`docs/evidence/phase3v-official-delete-empty.log`、`phase3v-official-delete-populated.log`。
