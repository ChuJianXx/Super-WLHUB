# v3 阶段 3S 报告：从最近导出恢复全部接收器图片——服务与界面真机通过

版本：`0.19.0`

## 1. 新功能

`HubService::restore_receiver_images_from_latest_export(device_id)`：

1. 只允许真实 HUAN 8K（演示和其他型号拒绝）；
2. 在应用数据目录 `receiver-images/export-*` 中查找最近一份同时包含 `image-1-1.raw` 与 `image-2-4.raw` 的导出备份；
3. 校验大小分别是已确认的 259,200 与 76,872 字节；
4. HID 锁内读取当前全部图片，保存为 `receiver-images/pre-restore-<时间>/image-<索引>-<类型>-before.raw`；备份失败则停止；
5. 用同一官方多图会话重写两张图片（定位一次→逐张上传/排空→完成一次）；
6. 恢复后核对图片总数与逐张完整字节；
7. 写入失败或回读不一致时尝试重新写回恢复前保存的原图，并报告结果与备份路径；
8. 成功记录活动：来源导出目录、恢复前备份目录。

Tauri 新命令 `cmd_restore_receiver_images_from_latest_export`；API `restoreReceiverImagesFromLatestExport`；设置页接收器卡片新增 **“从最近导出恢复全部”** 按钮，仅 HUAN 显示，执行期间与其他图片/配对按钮互斥禁用；mockBridge 提供演示路径。

## 2. 真机服务级验证

`huan-all-image-service-check`，隔离数据目录 `D:\huan-build\v19-all-image-service-data`：

```text
[svc] exported count=2 items=[("...\\export-2026-12-20-15-08-24-1139902-\\image-1-1.raw", true, 259200), ("...\\image-2-4.raw", false, 76872)]
[svc] restore message=已恢复并回读验证 2 张图片；恢复前原图备份：D:\huan-build\v19-all-image-service-data\receiver-images\pre-restore-2026-12-20-15-08-39-428848-
[svc] after count=2 meta=[index1 259200 360x360 kind1, index2 76872 224x224 kind4]
[svc] pre_restore_files=[...\\image-1-1-before.raw ...\\image-2-4-before.raw] backup1_exists=true backup2_exists=true
ALL IMAGE SERVICE CHECK PASSED
```

- 先真实导出两张图片并生成类型1 PNG：259,200 字节 raw + 205,039 字节 PNG；类型4仅 raw 76,872 字节；
- 再从最近导出恢复两张，逐张回读一致；
- 恢复前当前主图与第二张图都已保存到 `pre-restore-*` 目录且文件存在；
- 恢复后总数仍为 2，元数据保持；
- 真实环境两张用户图片完整。

证据：`docs/evidence/phase3s-all-image-service.log`。

## 3. 回归

- Rust：64 项通过；
- Playwright：**88 项全部通过，0 控制台错误**；新增“从最近导出恢复全部”按钮点击、成功提示（演示路径）；
- TypeScript typecheck 通过；
- v0.19.0 构建与打包结果见产物表。

## 4. 边界

- “从最近导出恢复全部”当前针对 HUAN 已知的两图布局（主图 360×360 类型1 + 第二张 224×224 类型4）；其他布局拒绝。
- 没有提供“清空全部图片”按钮：官方清空命令在当前固件未擦除，见阶段 3Q；现有恢复前备份可作为未来覆盖/清空前的保护。
- 恢复失败自动回滚代码已实现但真实故障注入仍未测试。
- 真实双有线 RF 配对与宏物理回放仍未验证；其他型号自行适配，1K 不做。

## 5. 产物

| 产物 | 大小 | SHA-256 |
|---|---:|---|
| `release/HUAN-HUB-Local.exe`（便携版 v0.19.0） | 8,655,360 字节（约 8.25 MiB） | `5dfc2d3a2952a6de8d46f52c98dc5c5c7387f5dc5d19f53d84ce637e841e743d` |
| `release/HUAN-HUB-Local_0.19.0_x64-setup.exe`（NSIS 安装包） | 2,432,427 字节（约 2.32 MiB） | `b64d9fdbeee824e6adb167bdf7d9dd6b21f5d69f86694d7494c02abf238dbccb` |

其余发布文件 SHA-256 见 `release/SHA256SUMS.txt`。
