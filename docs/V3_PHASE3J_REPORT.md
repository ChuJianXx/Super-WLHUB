# v3 阶段 3J 实施与验证报告：接收器已存 LCD 图片只读原始导出

版本：`0.12.0`  
前置：`0.11.0`（灯效目录能力/离线演示）。本阶段在已确认的图片元数据基础上，实现官方 51 字节分块读取，真实导出 HUAN 接收器中两张已存图片的原始字节到本地备份目录；全程只读，不上传、不删除、不修改接收器。

## 1. 官方分块读取协议

官方前端 `getImageInfo` 读取图片内容：

```text
report type = 0
group = 5
cmd = 0x88 (136)
请求数据 = [1, imageIndex, offset_u32_be]   # 6 字节
声明长度 = chunkLen + 6                     # 每块最大 51 字节
响应：canonical payload 前 6 字节为块头，随后 chunkLen 字节为图片原始数据
```

元数据仍通过 `data=[0, index]` 声明 11 字节读取（阶段 3H 已完成）。图片总字节数来自元数据 `size_u32`。

## 2. 已实现能力

### 2.1 HuanHid

新增 `read_receiver_image(index) -> (ReceiverImageInfo, Vec<u8>)`：

- 仅接收器通道可读；
- 先读 11 字节元数据，二次校验总大小合理（≤2 MiB 保护）；
- 按 offset 0, 51, 102 … 分块读取，每块长度 `min(51, 剩余)`；
- 严格检查每块响应长度 ≥ `6 + len`，取 `response[6..6+len]` 拼接到原始字节；
- 最终返回元数据与实际字节，调用方校验 `payload.len() == meta.size`。

### 2.2 数据模型与服务

- 新增 `ReceiverImageExport { index,size,width,height,kind,path }`。
- `HubService::export_receiver_images(device_id)`：
  - 非 HUAN 能力/演示模式返回空列表（演示模式不读取真实硬件）；
  - HID 串行锁内打开真实接收器，读取元数据清单；
  - 在应用数据目录 `receiver-images/export-<UTC时间>/` 下逐张写入 `image-<index>-<kind>.raw`；
  - 每张校验实际字节数等于元数据大小，否则返回错误；
  - 记录活动日志：“已只读导出接收器图片 N 张”，注明备份目录与“未向接收器写入/删除任何图片”；
  - 返回导出列表。
- 新 Tauri 命令 `cmd_export_receiver_images`。

### 2.3 设置页

接收器卡片图片清单标题行新增按钮 **“导出原始备份”**：

- 仅在真实 HUAN 接收器且存在已存图片元数据时可用；
- 点击后调用导出命令，提示导出的张数；
- 在清单下方逐项显示 `已导出 #索引 → 本地 raw 文件路径`；
- 标注只读，不上传或删除图片；
- 演示 mockBridge 返回两个模拟导出路径用于界面走查，不写真实文件。

## 3. 真实设备验证

`huan-image-export-probe`，活动配置 1，接收器通道，只读导出到 `D:\huan-build\v3j-images`：

```text
image 1 exported: 259200 bytes, 360x360, kind=1, elapsed=219.8s,
  head=[BD, 19, BD, 19, BD, 19, C5, 18, CD, 18, C5, 18, BD, 19, BD, 19],
  tail=[6E, 9B, 66, 9B, 76, 5B, 7E, 9B, 7E, BB, 86, 9A, 6E, 9A, 66, 5B]
image 2 exported: 76872 bytes, 224x224, kind=4, elapsed=65.3s,
  head=[BD, 19, BD, 18, BD, 18, BD, 19, BD, 19, B4, F9, CD, 38, F5, 97],
  tail=[F6, FB, F6, DB, F6, DB, F6, DB, F6, DB, F6, BB, F6, FB, F6, DB]
IMAGE EXPORT PROBE PASSED
```

文件哈希（本地原始备份）：

| 图片 | 大小 | SHA-256 |
|---|---:|---|
| `image-1.raw` | 259,200 字节 | `0a969d91dad4d42655997a607cf96e7c5dab8e1413b8175f13e17751ca2cd662` |
| `image-2.raw` | 76,872 字节 | `ac1d1e141907ebb5d23a8eb6fbb1f978ca9b4bbd2c68623a90bdb9f31ac03706` |

说明：

- 实际导出字节数严格等于阶段 3H 元数据大小；
- 导出过程只调用官方读取命令；未调用 `setDeleteUsrImage`、`setImageToFw` 等写入接口；
- 当前使用 HuanHid 的通用串行 feature-report 交换（每次含 30 ms 基础延迟），导出一张 259 KB 图片耗时约 220 s、76 KB 图片约 65 s，总计约 285 s。功能正确但速度较慢，后续需要专用的快速分块循环来优化；
- 设备活动配置仍为 1、接收器通道、电量 100%、零警告。

日志：`docs/evidence/phase3j-receiver-image-export.log`。

## 4. 自动化验证

### 4.1 Rust：60 项全部通过

```text
running 60 tests
............................................................
test result: ok. 60 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

接收器测试追加：演示 HUAN `export_receiver_images` 返回空列表，不访问真实 HID，不写伪造导出文件。原有 59 项保持通过。

### 4.2 Playwright：82 项全部通过，0 控制台错误

```json
{ "ok": true, "checks": 82, "passed": 82, "failedChecks": [], "consoleErrors": [] }
```

新增：接收器卡片点击“导出原始备份”后返回两条模拟导出路径，`.receiver-export-result` 包含 `image-1-1.raw`，提示出现“已只读导出接收器图片 2 张”。原有 81 项全部保持通过。

截图：`screenshots/12-settings.png`（更新后的接收器卡片，含导出按钮与结果区域；实际运行时会显示真实导出路径）。

## 5. 边界与后续

- 本阶段仅**只读导出**原始字节；**未实现图片上传、裁剪、删除、解码显示或缩略图**。没有对接收器写入任何图片数据。
- 原始字节格式未解码：类型 1 的 360×360×2=259,200 字节与 RGB565 大小吻合，但尚未验证像素排列；类型 4 的 76,872 字节为其他/压缩布局，未确认格式。不在界面中猜测显示图片。
- 导出速度约 285 s（慢速 feature-report 通用循环），后续需专用快速循环优化；导出期间占用 HID 锁，自动切换会等待。
- 没有自动恢复/回滚需求，因为这是纯读取操作；本地备份目录生成后不自动删除。
- RF 配对、1K 接收器、图片上传/删除、真实多灯区多效果协议、宏回放物理验证与其余型号真机适配仍未完成；阶段 3 目标保持进行中。

| 产物 | 大小 | SHA-256 |
|---|---:|---|
| `release/HUAN-HUB-Local.exe`（便携版 v0.12.0） | 8,480,256 字节（约 8.09 MiB） | `6a8470bc55a29a1b9e2bc91f9a67ebbe613bbaac28fbe326d6eff13245d9cd85` |
| `release/HUAN-HUB-Local_0.12.0_x64-setup.exe`（NSIS 安装包） | 2,373,175 字节（约 2.26 MiB） | `098cc208ce3a7f9df5b3d790962624c6b7ad67d965fc184e8e6f02b47d43824f` |

其余发布文件（便携 ZIP、源码 ZIP）的 SHA-256 记录在 `release/SHA256SUMS.txt`。最终 v0.12.0 EXE 已完成启动烟测：进程响应正常，隔离数据目录首启连接真实 `2.4GHz · 8K 接收器`，当前配置 1，v2 数据正常写入。
