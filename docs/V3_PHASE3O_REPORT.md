# v3 阶段 3O 报告：PNG 主图替换服务级真机验证通过

版本：`0.17.0`

## 1. 真机链路

无线鼠标连接恢复后（接收器通道、固件 0.1.1.4、活动配置 1、电量 98%、零警告），执行 `huan-main-image-service-check`：

```text
[svc] before images=Ok(2)
[svc] replaced=ReceiverImageWriteResult { index: 1, size: 259200, width: 360, height: 360, backup_path: "D:\\huan-build\\v17-png-service-data\\receiver-images\\pre-write-2026-12-20-14-54-10-8545755-\\image-1-1-before.raw", readback_verified: true }
[svc] backup_equals_original=true readback_verified=true images_after=Ok(2)
MAIN IMAGE SERVICE CHECK PASSED
```

测试输入为从原主图导出的真实 360×360 PNG；服务完整执行：

1. 读取当前图片元数据，确认主图为 360×360 类型1 RGB565；
2. 读取当前主图原始 259,200 字节；
3. 在隔离数据目录写入 `pre-write-<时间>/image-1-1-before.raw`；
4. PNG 解码为 RGB888，再编码为大端 RGB565；
5. 按官方 32 字节包布局写入主图（8101 包）；
6. 整包回读比较新主图；
7. 返回 `readback_verified=true`，记录活动日志；
8. 图片总数仍为 2，第二张图片未触碰。

## 2. 哈希与备份

- 写入前真实主图备份：259,200 字节；
- SHA-256：`0a969d91dad4d42655997a607cf96e7c5dab8e1413b8175f13e17751ca2cd662`；
- 与 v0.12 慢速导出、v0.13 快速导出基准完全一致；
- 本次由 PNG 重新编码回写的 RGB565 与原始 raw 逐字节一致，证明 expand→PNG→RGB565 编码在真实主图上闭环一致。

证据：`docs/evidence/phase3o-main-image-service.log`。

## 3. 验证状态更新

- 阶段 3M 遗留的“PNG→写入→回读服务级真机链路未验证”现已通过；
- 写入前备份保存并逐字节验证；
- 真实写入失败/回读不一致自动回滚代码已存在，但尚未做故障注入实测；
- 清空全部图片仍会影响第二张类型4图片，未在真机执行；当前只支持替换主图；
- RF 配对代码与重枚举等待已实现，但真实双有线配对写入仍未验证；
- 其他型号只保留接口自行适配；不实现 1K 接收器。

## 4. 构建

Rust 63 项测试保持通过；v0.17.0 构建、打包与 GitHub 推送结果见提交记录和 `release/SHA256SUMS.txt`。本轮代码主要新增真实服务检验二进制与文档，未改变生产写入协议。

| 产物 | 大小 | SHA-256 |
|---|---:|---|
| `release/HUAN-HUB-Local.exe`（便携版 v0.17.0） | 8,627,712 字节（约 8.23 MiB） | `256e9cbe5ef423c65440e2f74175aaec4882ec848c2810af447c75ac8d2c2423` |
| `release/HUAN-HUB-Local_0.17.0_x64-setup.exe`（NSIS 安装包） | 2,426,371 字节（约 2.31 MiB） | `f323b62e1efde3e1215c773ace79b573a0baf8aa89fc8b6c67603c1ed5d7739a` |

其余发布文件 SHA-256 见 `release/SHA256SUMS.txt`。
