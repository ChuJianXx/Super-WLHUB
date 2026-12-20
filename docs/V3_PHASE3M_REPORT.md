# v3 阶段 3M 报告：HUAN 优先路线与接收器主图编程

版本：`0.15.0`（新路线起点）

## 1. 路线变更

- 只对 **幻 HUAN 8K** 承诺完整功能与真机验证。
- 其他设备保留目录/能力门禁/服务与前端接口，由使用者自行编辑代码适配；不再以其余型号真机作为本版本阻塞。
- 取消 1K 接收器目标。
- 详见 `docs/ROUTE_V3_HUAN_FIRST.md`。

## 2. 官方接收器图片编程实现

官方前端链路：`setLocateImageLCD(2)` → `setImageToFw` → `getImageDataTo2DArray(0,w,h,type,data)` → `programByDataParamsForImage` 逐包 → `getImageToFw` → `setUpdateFinishState`。

已实现：

- `receiver_image::build_type1_program_packets`：
  - 首包：declared=13、group=5、cmd=0、总数据长度（u32 BE）、宽/高（u16 BE）、类型；
  - 每个数据包最多 32 字节：declared=4+chunk_len、偏移从 9 开始按 32 递增（u32 BE）、数据位于 packet[10..]；
  - 空数据/空尺寸/超过官方 650 KiB 总量拒绝；
  - 单元测试核对首包、全 32 字节块、尾块（70 字节→4 包）与越界规则。
- `HuanHid::program_receiver_image_raw`：
  - 仅接收器通道；
  - 定位 `group5 cmd0x04 [2]`；
  - 发送全部图片包，短轮询等待 A1 应答；
  - 排空 `cmd0x80 [0,0,0,0,9]` 后发送完成 `group5 cmd0x05`。
- `receiver_image::png_to_type1_rgb565`：PNG 8-bit RGB/RGBA/灰度（EXPAND+STRIP_16）→ 360×360 RGB565 大端；尺寸/格式错误拒绝。

## 3. 真机保守验证：原图片原位重写

`huan-image-restore-probe` 使用刚导出的原始 360×360 RGB565 备份，只重写图片 #1，不清空、不触碰图片 #2：

```text
before count=2
programmed packets=8101 elapsed=19.1s
after count=2 meta=[ReceiverImageInfo { index: 1, size: 259200, width: 360, height: 360, kind: 1 }, ReceiverImageInfo { index: 2, size: 76872, width: 224, height: 224, kind: 4 }]
readback bytes=259200 same_as_backup=true
IMAGE RESTORE PROBE PASSED
```

结论：

- 官方包布局与传输封装正确，真实接收器接受 8101 个包；
- 写入 259,200 字节约 19.1 s；
- 整包回读 259,200 字节与写入备份逐字节一致；
- 图片总数仍为 2，元数据保持；未执行删除。

## 4. 服务与设置页

- `replace_receiver_main_image(device_id, png)`：
  - 仅能力型号、真实接收器；演示拒绝真实写入；
  - PNG 转 RGB565；
  - 读取当前主图元数据与原始字节；
  - 将原主图写入应用数据目录 `receiver-images/pre-write-<时间>/image-1-1-before.raw`；
  - 编程新主图（当前只替换索引 1，类型1，360×360）；
  - 回读整包比较；写入失败或回读不一致时自动尝试重写原主图并回读；
  - 成功记录活动日志与原图备份路径。
- 设置页新增“替换主图 PNG”文件选择（上限 2 MiB）；显示回读确认与原主图备份路径；
- mockBridge 用格式检查的演示路径，不写真实硬件。

## 5. 测试与边界

- Rust 全量 63 项通过（receiver_image 模块 3 项）；TypeScript typecheck 通过。
- Playwright UI 走查 83 项通过、0 控制台错误；新增主图 PNG 替换 mock 断言。
- 真机已验证：原始 RGB565 主图原位置换与整包回读。
- 尚未真机执行：PNG→写入→回读完整服务链路（仅单元/界面 mock）；失败回滚注入；清空全部图片后的恢复；第二张类型4图片重写。
- 类型4 raw 起首不是 GIF/PNG/JPEG 魔数；官方上传路径对类型4使用 GIF 原始字节，因此当前删除全部用户图片仍可能丢失第二张图，`setDeleteUsrImage` 未在真机执行。
- HUAN 官方灯效仅目录声明 4/5，现有滚轮真实协议验证保留；RF 配对代码/双有线验证待继续。

| 产物 | 大小 | SHA-256 |
|---|---:|---|
| `release/HUAN-HUB-Local.exe`（便携版 v0.15.0） | 8,608,768 字节（约 8.21 MiB） | `06f638a6c850fdd29215a9b1912ac2daaacbc6fdac50b550cea2523530a92ffd` |
| `release/HUAN-HUB-Local_0.15.0_x64-setup.exe`（NSIS 安装包） | 2,421,518 字节（约 2.31 MiB） | `c2f0d170e84677824051b4495906c8c39889ba2a4d58a3db9bbb945d87ae6b48` |

其余发布文件的 SHA-256 记录在 `release/SHA256SUMS.txt`。v0.15.0 EXE 启动烟测通过：进程响应正常，隔离数据目录首启连接真实 8K 接收器，当前配置 1，v2 数据正常写入。
