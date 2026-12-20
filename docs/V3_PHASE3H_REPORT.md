# v3 阶段 3H 实施与验证报告：接收器 LCD 已存图片元数据只读清单

版本：`0.10.0`  
前置：`0.9.0`（接收器 LCD/麦克风布尔状态）。本阶段沿正确 usage-0 接收器接口与 report type 0 通道，实现了官方接收器已存用户图片的**元数据只读清单**，不读取图片原始像素、不上传、不删除、不修改接收器内容。

## 1. 官方协议与真实响应

官方前端 `getImageInfo` 使用：

```text
读取图片数量：report type 0, group 5, cmd 0x07, data=[2], 声明长度 1
读取单张元数据：report type 0, group 5, cmd 0x88, data=[0, index], 声明长度 11
```

真实 HUAN 8K 接收器（固件 0.1.1.4，活动配置 1）原始响应，日志 `docs/evidence/phase3h-receiver-image-probe.log`：

```text
imageInfo count raw=[02]
image 1 meta=[00 01 00 03 F4 80 01 68 01 68 01]
image 2 meta=[00 02 00 01 2C 48 00 E0 00 E0 04]
```

按官方字段偏移解析（元数据 11 字节：`[00, index, size_u32_be, width_u16_be, height_u16_be, kind]`）：

| 图片 | 大小（字节） | 宽 × 高 | 类型码 |
|---|---:|---:|---:|
| #1 | `0x0003F480` = 259,200（约 253.1 KiB） | 360 × 360 | 1 |
| #2 | `0x00012C48` = 76,872（约 75.1 KiB） | 224 × 224 | 4 |

两张图片均位于接收器内部存储，当前未读取或改动图像内容。

## 2. 已实现能力

### 2.1 Rust 数据模型与 HuanHid

- `ReceiverImageInfo { index: u8, size: u32, width: u16, height: u16, kind: u8 }`，serde camelCase。
- `HuanHid::read_receiver_images()`：
  - 仅在 `connection == "receiver"` 时执行，否则返回空列表；
  - 先读数量：`raw_read_with_type(0, 5, 0x07, &[2], Some(1))`；
  - 数量为 0 或 `0xFF` 返回空；最多读取前 8 张（与官方 UI 上限一致）；
  - 对每张读 `0x88` 元数据 11 字节，解析索引、大小、宽、高、类型；
  - 元数据响应过短或设备错误返回明确错误，不伪造数据。
- 只读方法，没有任何图片写入/删除方法被调用。

### 2.2 服务与 Tauri

- `HubService::read_receiver_images(device_id)`：
  - 不支持 `receiver_state` 能力的型号或演示设备返回空列表；
  - 真实 HUAN 接收器：HID 串行锁内读取元数据；错误包装为“读取接收器图片信息失败”。
- 新 Tauri 命令 `cmd_read_receiver_images`。

### 2.3 设置页显示

- 在“接收器 LCD 与麦克风”卡片内增加只读清单：
  - 标题“已存 LCD 图片元数据 · N 张”，标注“只读，不上传或删除图片”；
  - 每张显示 `#索引 · 宽×高 · 大小 · 类型码`；
  - 无元数据/演示模式显示说明；演示 mock 返回两条样例元数据（360×360 类型 1、224×224 类型 4），仅用于界面走查，不代表真实设备；
  - 加载状态与接收器状态一起读取；错误提示明确。

## 3. 验证

### 3.1 Rust：59 项全部通过

```text
running 59 tests
...........................................................
test result: ok. 59 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

接收器状态测试追加：演示 HUAN 与非 HUAN 型号的只读图片清单纯模拟/不支持时返回空，不触发真实 HID 写入。

### 3.2 Playwright：78 项全部通过，0 控制台错误

```json
{ "ok": true, "checks": 78, "passed": 78, "failedChecks": [], "consoleErrors": [] }
```

新增覆盖：接收器卡片中 `.receiver-image-item` 数量为 2，第一项包含 `360×360` 与 `类型 1`。原有 77 项全部保持通过。

### 3.3 真实设备与构建

- 真实接收器只读探测返回 2 张图片及上述元数据（未上传/删除）。
- v0.10.0 EXE 启动烟测：进程响应正常，隔离数据目录连接真实接收器，活动配置 1，v2 数据正常写入。
- 真实设备状态保持：接收器通道、活动配置 1、电量 100%、零警告。

截图：`screenshots/12-settings.png`（包含接收器只读图片清单）。

## 4. 边界与后续

- 仅元数据清单：**未实现 LCD 图片上传、裁剪、删除、缩略图显示或像素读取**；没有调用 `setImageToFw / setDeleteUsrImage / setLocateImageLCD` 等写入方法。
- 类型码 1/4 的具体图片格式（RGB565/JPEG/自定义）尚未确认，不在 UI 中猜测命名。
- 返回数量上限 8 与官方 UI 一致；超过 8 张的实际行为未验证。
- RF 配对、1K 接收器、完整多灯区灯效、宏回放物理触发与其余型号真机适配仍未完成，阶段 3 目标保持进行中。

| 产物 | 大小 | SHA-256 |
|---|---:|---|
| `release/HUAN-HUB-Local.exe`（便携版 v0.10.0） | 8,461,824 字节（约 8.07 MiB） | `418c3280dbd766e46130968caca2c8cb9be3385de22c5707da8e448af4ecb688` |
| `release/HUAN-HUB-Local_0.10.0_x64-setup.exe`（NSIS 安装包） | 2,372,706 字节（约 2.26 MiB） | `4cc645ab876823642f352cfd76e49da1cd8d5a9845923635d44d8076be29f548` |

其余发布文件（便携 ZIP、源码 ZIP）的 SHA-256 记录在 `release/SHA256SUMS.txt`。最终 v0.10.0 EXE 已完成启动烟测：进程响应正常，隔离数据目录首启连接真实 `2.4GHz · 8K 接收器`，当前配置 1，v2 数据正常写入。
