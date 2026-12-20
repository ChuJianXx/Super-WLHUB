# v3 阶段 3L 实施与验证报告：类型 1 接收器图片的本地 PNG 预览导出

版本：`0.14.0`  
前置：`0.13.0`（快速只读导出）。本阶段对已只读导出的原始图片进行离线格式分析，确认类型 1 为 **大端 RGB565、自上而下行序**，并在本地导出时追加 PNG 预览文件；不向接收器上传或修改任何内容。

## 1. 格式分析

真实接收器图片 #1 元数据：kind=1、360×360、259,200 字节 = 360 × 360 × 2 字节，恰好是 16 位 RGB565。

- 离线用 Python 分别按小端 RGB565 与大端 RGB565 解码生成预览：
  - 小端结果颜色/画面错乱；
  - **大端 RGB565 得到清晰正确的动漫人物插画**，360×360 完整画面，无错位或花屏。
- 证明 type 1 原始布局为 `u16 big-endian RGB565`，每像素高 5 位红、中 6 位绿、低 5 位蓝，top-down。
- 类型 4（224×224、76,872 字节）不是 `w*h*2` 大小，未确认格式；继续只保留 raw，不猜测解码。

## 2. 已实现能力

### 2.1 Rust 本地解码器

新增模块 `huan_core::receiver_image`：

```rust
pub fn encode_type1_png(payload: &[u8], width: u16, height: u16) -> Result<Vec<u8>, String>
```

- 校验 width/height 非零，payload 长度必须严格等于 `width*height*2`；
- 逐像素大端 RGB565 → RGB888：5 位分量按 `(v*255 + max/2) / max` 四舍五入扩展；
- 使用 Rust `png` crate 写出 8-bit RGB PNG；
- 纯本地离线转换，不接触 HID。

Cargo 新增 `png = "0.17"` 依赖（huan-core）。

### 2.2 服务层导出

`HubService::export_receiver_images` 在写入 `image-<index>-<kind>.raw` 后：

- 若 `kind == 1` 且 `payload.len() == width*height*2`：
  - 调用 `encode_type1_png` 生成 PNG；
  - 同目录写入 `image-<index>-<kind>.png`；
  - 导出记录的 `png_path` 指向该文件；
- 其他类型（kind 4）不生成 PNG，`png_path=None`，原始 raw 照常保存；
- 解码失败时返回错误，不伪造预览；原始 raw 仍已在此之前写入本地备份；
- 活动日志仍为“已只读导出接收器图片 N 张”，未增加接收器写入。

`ReceiverImageExport` 新增可选 `png_path: Option<String>`（serde camelCase `pngPath`）。

### 2.3 界面

- 设置页导出结果显示：
  - `已导出 #1 → ...image-1-1.raw；PNG 预览 → ...image-1-1.png`
  - 类型 4 仅显示 raw 路径；
- mockBridge 的两条演示导出一项带模拟 PNG 路径、一项为 null；
- 不提供回写接收器的预览上传。

## 3. 真实设备管线验证

以 `huan-image-export-probe` 走完整 HID 快速导出 + 本地 PNG 转换：

```text
image 1 PNG preview: 205039 bytes path=D:\huan-build\v3j-images\image-1.png
image 1 exported: 259200 bytes, 360x360, kind=1, elapsed=11.6s,
  head=[BD, 19, BD, 19, BD, 19, C5, 18, CD, 18, C5, 18, BD, 19, BD, 19],
  tail=[6E, 9B, 66, 9B, 76, 5B, 7E, 9B, 7E, BB, 86, 9A, 6E, 9A, 66, 5B]
image 2 exported: 76872 bytes, 224x224, kind=4, elapsed=3.5s, ...
IMAGE EXPORT PROBE PASSED
```

- 原始 raw 的 SHA-256 仍与慢速基准完全一致：
  - image-1.raw：`0a969d91dad4d42655997a607cf96e7c5dab8e1413b8175f13e17751ca2cd662`
  - image-2.raw：`ac1d1e141907ebb5d23a8eb6fbb1f978ca9b4bbd2c68623a90bdb9f31ac03706`
- Rust 生成的 PNG：
  - 路径 `D:\huan-build\v3j-images\image-1.png`
  - 大小 205,039 字节
  - SHA-256 `26d71b2bd5d22c1e72e0f8ad977fd6412c89358d4b46de798681cb0d82a4c1e8`
  - 已打开查看：清晰、方向正确、颜色正常的动漫插画，与离线 Python 大端 RGB565 解码预览内容一致。
- 类型 4 图片未生成 PNG；其 raw 文件仍完整。
- 日志：`docs/evidence/phase3l-image-png-export.log`（另见 `phase3k-image-export-fast.log` 快速导出基准）。

## 4. 自动化验证

- Rust：**61 项全部通过**。
  - 新增 `rgb565_big_endian_decodes_to_rgb_png`：红/绿/蓝/白四像素大端 RGB565 解码为有效 PNG 签名；尺寸不匹配或零尺寸返回错误。
  - 修复过程中修正了 8 位乘法溢出（改为 u16 中间计算）。
- Playwright：**82 项全部通过，0 控制台错误**；导出结果检查更新为同时包含 `image-1-1.raw` 与 `image-1-1.png` 路径。
- v0.14.0 EXE 构建与启动烟测见产物表。

## 5. 边界与后续

- 只解码类型 1（RGB565 大端）；类型 4 仍未确认，不生成预览。
- PNG 是导出时的本地离线转换产物，不上传回接收器，也不代表设备端实际显示亮度/色彩校准；没有修改接收器图片。
- 仍为只读导出，没有实现上传、裁剪、删除或设备端图片显示；图片原始备份始终保留。
- RF 配对、1K 接收器、真实多灯区多效果协议、宏回放物理验证与其余型号真机适配仍未完成；阶段 3 目标保持进行中。

| 产物 | 大小 | SHA-256 |
|---|---:|---|
| `release/HUAN-HUB-Local.exe`（便携版 v0.14.0） | 8,536,576 字节（约 8.14 MiB） | `9ccc537ce3a874b2dafc8f284df4f7ff4a5f07fb763b2d1917459b2d2aaf9abf` |
| `release/HUAN-HUB-Local_0.14.0_x64-setup.exe`（NSIS 安装包） | 2,400,899 字节（约 2.29 MiB） | `8478755272364df7282f0d88fdbc80dd5e20b02ec5f6ccb3d16b5592d00a85bf` |

其余发布文件（便携 ZIP、源码 ZIP）的 SHA-256 记录在 `release/SHA256SUMS.txt`。最终 v0.14.0 EXE 已完成启动烟测：进程响应正常，隔离数据目录首启连接真实 `2.4GHz · 8K 接收器`，当前配置 1，v2 数据正常写入。
