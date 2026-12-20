# v3 阶段 3P 报告：两张接收器图片同一会话原位恢复通过；清空命令未在 HUAN 固件生效

版本：`0.17.1`

## 1. 双图同会话写入

官方上传循环先定位一次（`setLocateImageLCD(2)`），逐张 `setImageToFw` 后 `getImageToFw`，最后发送一次 `setUpdateFinishState`。此前实现每张图片各自定位/完成；本阶段新增：

- `HuanHid::program_receiver_images_raw(&[(w,h,kind,data)])`
  - 一次定位；
  - 每张图片按官方 32 字节包写入，写完后发送 `group5 cmd0x80` 排空；
  - 全部图片完成后只发送一次 `group5 cmd0x05`；
  - `program_receiver_image_raw` 保留为单图包装。

## 2. 真机两图原位恢复

`huan-image-restore-all-probe`，不清空，只写入两张图片的自身备份：

```text
before meta=[index1 259200 360x360 kind1, index2 76872 224x224 kind4]
programmed two-image session packets=10505 elapsed=24.5s
after meta=[index1 259200 360x360 kind1, index2 76872 224x224 kind4]
image1 bytes=259200 same=true image2 bytes=76872 same=true
TWO IMAGE RESTORE PROBE PASSED
```

结论：

- 第二张类型 4 的原始 76,872 字节可作为第二张图片在同一会话中重新编程；
- 两张图片回读均与原始备份逐字节一致；
- 元数据数量与尺寸/类型保持 2 张；
- 证明双图恢复路径本身可行。

证据：`docs/evidence/phase3p-two-image-restore.log`。

## 3. 清空命令真机尝试：未生效，现有图片保持

`huan-image-clear-restore-probe` 发送官方 `setDeleteUsrImage`：

```text
group5 cmd0x09, report type0, data [2], declared 1
```

尝试了三种发送方式：

1. 单次发送 + 50 ms 后读取一次；
2. 通用 `exchange_with_type_len`（最多 30 次尝试、处理 Busy）；
3. 先 `setLocateImageLCD(2)` 再发送清空并处理重试。

三次真实结果均为：清空后 `readImageInfo` 仍返回 2 张、两张元数据不变。随后仍重新写入两张原始备份，回读均逐字节一致，设备图片未丢失。

```text
after clear count=2 meta=[index1 259200 360x360 kind1, index2 76872 224x224 kind4] elapsed=1.0s
restore programmed packets=10505 elapsed=24.8s
after restore count=2 ... image1_same=true image2_same=true
```

因此：

- `HuanHid::clear_receiver_images` 仅作为官方命令发送的实验封装保留，**未接入服务/UI**；
- 不把“清空成功”作为已实现能力；当前 HUAN 8K 固件（0.1.1.4）对当前发送方式未删除用户图片；
- 可能原因包括固件忽略该命令、命令语义与官方 UI 当前资源不一致、还有未提取的前置状态/完成步骤；需要继续抓官方 HUB 实际调用或固件响应分析。不能通过猜测重试扩大写入。
- 现有两张用户图片完整；双图恢复已实测通过，为未来解除清空提供恢复保障。

证据：`docs/evidence/phase3p-clear-attempt.log`（探测程序因期望 count=0 未满足而退出 1，日志明确显示清空未生效且双图恢复一致）。

## 4. 边界

- 当前正式 UI 仍只提供主图 PNG 替换；双图恢复目前为诊断/底层方法，尚未接入“从备份恢复全部图片”按钮；
- 清空全部图片功能仍不宣称完成；
- 真实双有线 RF 配对写入仍待验证；
- 其他型号保留接口自行适配；不实现 1K 接收器。

| 产物 | 大小 | SHA-256 |
|---|---:|---|
| `release/HUAN-HUB-Local.exe`（便携版 v0.17.1） | 8,629,248 字节（约 8.23 MiB） | `3dfe249af3c931e62fb39f5a3217b98827754a494b2c89f8cd954476f6668e98` |
| `release/HUAN-HUB-Local_0.17.1_x64-setup.exe`（NSIS 安装包） | 2,426,114 字节（约 2.31 MiB） | `0714171c6719398c742929ee14ea8f45e4ce11a6698f6b90a43f48625525a18e` |

其余发布文件 SHA-256 见 `release/SHA256SUMS.txt`。
