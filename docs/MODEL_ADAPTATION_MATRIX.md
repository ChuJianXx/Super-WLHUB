# 型号、固件平台与协议适配矩阵

状态：**盘点与平台家族分流完成；固件静态协议恢复取得阶段性结果，运行时适配采用逐型号许可。** “官方配置声明”只表示官方 HUB 的型号配置，不等于本 Hub 已完成该型号真机读写验证。

## 官方配置的外部行为证据

从已安装官方 WL MOUSE HUB 的 `app.asar` 静态提取 `web/Config/env-models.json`（AppVer 1.0.43，12 个型号）。所有 12 个型号都声明：

- `IsNewProtocol = 1`
- `IsSensorModelCmd = 0`
- `DPIMaxStageNum = 6`
- 三档配置概念下的 DPI、回报率、LOD、休眠、角度、按键组合、DPIXY、RGB 等能力由各型号字段分别约束。

派生摘要保存在逆向工作区 `wl-re/notes/official-env-models-summary.txt`，原始配置只在 `wl-re` 提取目录中作为参考数据，不复制进应用仓库。

| 官方型号 | 有线 PID | 8K/4K 接收器 PID | DPI 上限 | RGB 模式 | 备注 |
|---|---|---|---:|---|---|
| HUAN M / 幻 M | A859 | A863 | 30000 | 4,5 | 与 HUAN 共用 A863 接收器，必须读取鼠标身份区分 |
| HUAN / 幻 | A864 | A863 | 30000 | 4,5 | 当前 Hub 唯一实机开放型号 |
| BEAST MIAO | A867 | A866 | 30000 | 4,5 | |
| STRIDER / 行者 | A873 | A872 | 30000 | 4,5 | |
| YING / 影 | A875 | A874 | 30000 | 1,2,4,5 | |
| SWORD X / 剑 X | A879 | A878 | 30000 | 1,2,4,5 | |
| BEAST MINI | A886 | A885 | 26000 | 4,5 | |
| BEAST MINI PRO | A869 | A868 | 30000 | 4,5 | |
| BEAST MAX | A881 | A880 | 30000 | 4,5 | |
| BEAST X / 花兽 X | A884 | A883 | 26000 | 4,5 | 厂商固件包使用“花兽标准”命名 |
| BEAST X PRO | A871 | A870 | 30000 | 4,5 | 厂商固件包使用“花兽标准 PRO”命名 |
| BEAST G | A861 | A860 | 30000 | 4,5 | 还有 B861/B860 工厂变体；另提供 nRF54L15/L05 新版固件 |

官方配置还区分 1K 接收器（373E:0065）及无线直连 PID A882 等；本轮 29 个厂商包主要覆盖有线/8K 接收器路径，1K 通道不得仅凭该配置推断已验证。

厂商更新包内层 `Config.ini` 的 `[Nordic] NewPID` 又给出出包目标身份，已投影为 `wl-re/manifests/vendor-package-metadata.json`：

- BEAST X V2：接收器 `A856`（启动器 PID `B856`），鼠标 `A857`（启动器 PID `B857`）；这两个身份尚未出现在已安装官方 HUB 的 12 型号配置中。
- “幻M+ 8K+”鼠目标 `A859`；“幻S+ 8K+”鼠目标 `A864`；“幻S+幻M 8K接收器”目标 `A863`，与官方目录中 HUAN M / HUAN 的 PID 对应。
- 新版 1.1.4 解密后仅有 `model=WLmouse HUAN 8K, fw=00.01.01.04` 和无盐/带盐十六进制文件表；其 PID 需从固件身份响应进一步确认，不能仅凭旧版包名硬编码。
- 旧包配置里的 `ChipName=00052840` 在已实证为 RV32IC 的 305、Nordic nRF52 SDK 的 820、以及大固件 MH2435 包里都相同，显然是通用更新器模板字段，不能作为真实 MCU 架构证据；以反汇编与链接启动结构为准。

## 出包固件与平台分布

29 个厂商更新包已全部静态解包为 44 个镜像；每个包的 SHA-256、内层文件、解码起止地址、覆盖/空洞及原始哈希见 `wl-re/manifests/`。

| 类别 | 观察到的主控/平台线索 | 镜像数 | 静态结论 |
|---|---|---:|---|
| 2.4G Chip 系列鼠标 | ARM Thumb，经典向量表在镜像起始 | 9 | 多型号共用代码底稿，待命令表对比 |
| 305 系列鼠标/接收器 | RV32IC（BEAST G NEW4 鼠标、10 个接收器） | 11 | 非 Cortex-M，向量入口不是 ARM 表；需独立 RISC-V 适配 |
| 820 系列接收器 | ARM Thumb，Nordic nRF5 SDK 字符串 | 9 | 旧 Nordic SDK 接收器，与 305 组成同一包的双固件变体 |
| nRF54H 系列 | ARM Cortex-M33 启动序，CPUAPP/CPURAD 分区 | 10 | HUAN 新旧版本与幻 M/S 新版；接收器与鼠标分别恢复 |
| nRF54L/LM 系列 | 启动头、LM20/L15/L05 不同 Flash 布局 | 4 | BEAST G、BEAST X V2 新平台 |
| MH2435 | Cortex-M 大固件，FreeRTOS 风格调度、LVGL/触控/显示与启动更新组件 | 1 | BEAST X V2 接收器的**屏幕/UI 协处理器**，不是 USB HID 端点 |

平台不同不直接推出 HID 协议不同：例如 305 与 820 是同一型号接收器更新会话中的不同硬件批次镜像，而官方配置仍统一声明 `IsNewProtocol`。最终以固件命令分发、HID 报告描述符和真机只读握手交叉确认。

### 305/820：最终静态报告与未闭合边界

来源：`wl-re/notes/FW_LEGACY_305_820_PROTOCOL.md`（最终版）。复现资料：`fw_legacy_triage.py`、`fw_legacy_disasm.py`、`fw_legacy_305_protocol.py`；`extracted/fw_legacy_305_820/triage.json`、`sword305_protocol.json` 等。20/20 raw SHA 匹配，33 个 305 report slice 的 HID collection 平衡检查通过。

#### 305：USB↔RF 透明桥 + 独立本地 updater

- 11 个目标（10 个接收器 + BEAST G NEW4 鼠标）全部核验 USB Device Descriptor：VID `36A7`、各 PID 与厂商包元数据一致。统一 84 字节配置为三个 HID 接口、均 INT IN、无 OUT 端点；接口 2 的 20 字节描述符定义 64 字节 Feature Report ID 0、Usage Page `0xFFFF`。描述符在内存排布 `A4/5F/pad/14`，接口引用顺序为 `5F/A4/14`。除 BEAST G 接收器外，其余 10 个明文产品串已定位。
- 2025-05 八个紧凑接收器（SWORD X、BEAST X、STRIDER、BEAST MAX、MIAO、MINI、MINI PRO、BEAST X PRO）是近克隆：16 字节 shingle Jaccard `0.987926–0.993997`，等长对仅差 7–23 字节。共享 updater `cmd81` 族版本 `01 00 02 <minor>` 的 `<minor>`：SWORD X 10、MAX 7、MIAO 6、MINI 5、MINI PRO 7、BEAST X PRO 6、BEAST X 6、STRIDER 15。YING 与 2026 BEAST G 接收器/鼠标布局独立，不能把 SWORD RVA 外推到它们。
- **正常模式不是本地功能协议解释器。** SWORD 的 64 字节 Feature SET_REPORT 路径在 `buf[0]=A0` 后分支：仅当 `buf[1]==buf[2]==0` 时进入本地 updater；`buf[4]==B0` 进入 bridge；其余 normal。normal 将普通 vendor Feature payload 打包为 8/10 字节 SPI 帧转发外部 RF 子系统，bridge 将完整 64 字节载荷打包为 84 字节 SPI 事务。故普通配置、鼠标功能及 RF 响应语义应由 RF 侧/上游协议解释，不能从 updater 命令表推断。
- 本地 updater 的状态为 `A1` 完成、`A2` 失败、`A3` 不支持；已恢复 family `00` 的状态/复位/回读/版本命令，以及 family `FF` 的控制、下载、MMIO/Flash 读回与持久化校验路径。它们服务于固件升级/回读，不是应向普通鼠标发送的配置写命令；本轮不调用真实 updater 或刷写固件。

#### 820：SDK/启动布局已确定，HID 上层仍未恢复

- 9 个接收器为 ARM Thumb、旧 Nordic nRF5 SDK/nrfx；代码分组显示 MAX/MiniPro/STRIDER 互差 3–4 字节，MIAO/BEASTXPro/BEASTX 互差 3 字节，两组间有显著差异；BEAST MINI 为明显 outlier（与主组 Jaccard ≤0.026）。
- SWORD loader 从 flash `0x28000` 读取 `0x65B` 字节到 RAM，检查头 `0x65` 与偏移 `+0x63` 的 16 位校验和，不合法则回退内嵌模板；随后读取 `0x32B` 的 record B 并作 `0x32` 头/`+0x30` 校验。9 个镜像的模板地址/长度/PID 已归档；先前误认为 VID/PID 表的 `0xC858` 实际位于 record B 的 `+0x23`。
- **最终 addendum 已落盘**，覆盖原报告中把 `app_usbd/nrfx` 符号/路径出现当作自身可枚举链的旧推断。证据：`wl-re/notes/FW_LEGACY_820_HOST_ADDENDUM.md`（217 行）、`scripts/fw_legacy_820_host_audit.py`、`extracted/fw_legacy_305_820/820_host_audit.json` 与 `820_reset_ram_initial.bin`（308 字节）；原 Round6 报告保留不改。
- 深度范围仅 SWORD 820。`[observed]` reset 经 `0x73dc→0x7614→0x7200 stub→main 0x9068`，main 的 17 个直接 BL 为正常时钟、配置、RF、GPIO 与应用主循环，未识别到 USB enable/`app_usbd`/`nrfx_usbd_init` 初始化。启动表 `0x746c` 的 `0x7490` 是 IAR RLE，把 Flash `0xca74..0xcab7` 的 68 字节解码为 RAM `0x20000000..0x20000133` 的 308 字节；`0x7950` 是第二个启动项，把 `0x20000134..0x20003537` 清零。端点配置数组 `0x20002498/0x200024e0` 都在清零区，恢复初值唯一代码指针为事件入队回调 `0x7f09`。
- `[derived，高置信但有界]` app_usbd 事件消费者有条件的可达路径：`main→c33c（RAM 门）→8124（radio TX 仓内泵队列）→7ed0→7c48`，只说明可消费事件，不证明完成 USB 初始化或枚举。当前倾向这些 `app_usbd/nrfx_usbd` 函数属于链接残留。
- `[unresolved]` CFG 只覆盖 SWORD 的 4,205 条可达指令、141 个不同直接 call target，仍有 16 个未解间接点；它不是全程序形式化证明。其余八个 820 只完成 Round6 RAW 级筛查，没有声称同等逐函数覆盖。最终 Device/Config/HID Report 字节、端点类别、USB host→device 命令入口与命令号都不合成、不猜。下一步需完整 bootloader/全 flash/旁挂 USB 桥固件或被动总线 trace，并检查端点配置与 `0x40027000..0x40027fff` USBD aperture 的可达写。
- 适配结论：不能拿 305 的 HID 映射冒充 820，也不能凭静态链接符号把 820 加入 USB 发现或只读命令白名单。若 820 实际只是与 305 并存的 RF/伴随镜像，需由具体板卡与完整固件证据决定，当前不开放。

### MH2435：更新包里的第二颗协处理器

来源：`wl-re/notes/FW_MH2435_PROTOCOL.md`（工作稿，脚本与部分细节仍在补齐）。

- 1,081,372 字节镜像映射在 `0x08011000`，初始栈 `0x20140000`，复位路径经过 SystemInit/VTOR/FPU 初始化与 ARMCC/armlink 风格运行库进入 `main`。指令是 **ARMv7E-M Thumb-2 + FPU**；SVC/PendSV/SysTick 保存恢复路径、`Tmr Svc` 和 `LVGL` 任务创建共同构成 FreeRTOS 强证据。厂商市场资料所写“32-bit RISC”不代表该镜像的指令集。
- 镜像主体是 LVGL、触控、显示与图像资源，没有 USB HID 栈或设备描述符；`36A7:A856` 属于同一更新包中的 nRF54LM20 USB 固件。厂商配置将 MH2435 列为额外文件，因此适配 BEAST X V2 时须区分两个 MCU，不能把该大镜像当接收器 HID 固件刷入。
- MH2435 本地也使用相同的 `req[4]=group / req[5]=cmd / req[6..]=arg` 命令帧，成功 `0xA1`、失败或忙 `0xA2`、未知 `0xA3`。已定位本地处理器支持 group 0 的 `00/80/81`，其中 `81` 写入版本字节 `00 00 0F 00` 对应 `0.0.15.0`，并存在 group `05/C0/D0/FF` 扩展。
- 已解码的 28 个有效 group/cmd 中，group 05 有 `00,04,05,06,07,09,0A,0C,80,86,88,89,8A,8C`；原厂对公共社区修改版使用的 `cmd 0x20` 画面块返回 unknown。`04 CD` 前缀与 192/208 字节媒体负载属于社区 patch，不能作为原厂行为。
- 该 UI 镜像内部有 20 条 `MHSR` 资源记录，CRC32 20/20 匹配，合计 486,891 字节；包含 3 张 320×170 JPEG（语言页、无名图、启动画面）及图标/多语言资源。它们属于 MH2435 屏幕侧，不等同于 HUAN 接收器 LCD 图片槽。社区外部 HID OTA 旁证尚未从 MH2435 raw 直接证实，更不是本轮固件刷写许可。

### nRF54H：CPURAD 对外提供 HID 协议线程

来源：`wl-re/notes/FW_HUAN54_PROTOCOL.md`（最终静态版 572 行，附断言通过的 `scripts/artifacts/huan54-summary.json`、原始 ELF 构造与复现脚本）。

- **镜像角色**：10 个 nRF54H 目标中，7 个 USB 镜像（3 份 CPURAD + 4 份 Mouse）具有完全相同的 20 字节 Vendor Feature 描述符 `06 ff ff 09 00 a1 01 09 00 15 00 25 01 75 08 95 40 b1 02 c0`：Usage Page `0xFFFF`、64×8-bit、无 Report ID。两份 CPUAPP 没有 USB/HID 代码。
- Receiver 1.1.4 的 `1.hex`（CPUAPP，VA `0x0E03A800`，Reset `0x0E040805`）与旧包 0.1.0.12 CPUAPP 原始字节及 HEX 均相同。`2.hex` 是 CPURAD（VA `0x0E0B1000`，Reset `0x0E0B5F6D`），与旧 CPURAD 不同，存在构建、RAM 地址和版本响应变化；不能因为 CPUAPP 相同就认定整套固件未变。
- CPURAD 1.1.4 的 SET/GET 回调 VA 为 `0x0E0B362C/0x0E0B35E8`（以基址 `0x0E0B1000` 求 RVA `0x262C/0x25E8`），协议线程 VA `0x0E0B31D0`（RVA `0x21D0`），按 `G[4]` 分发 group 0/5/6 到 VA `0x0E0B2F0C/0x0E0B2488/0x0E0B2B98`。内部工作缓冲 `G=0x23006828`。
- **身份实测表**：全部 VID `36A7`；Receiver PID `A863`、bcdDevice `0401`；普通 Mouse PID `A864`、bcd `0401`；M Mouse PID `A859`、bcd `0402`、产品串 `WLMOUSE HUAN M`。`cmd81` 返回六字节 `[版本四字节][PID 大端]`：Receiver 1.1.4 自报 `00 01 01 04 A8 63`（固件串行化 `0.1.1.4`，使用包版本 `00.01.01.04`）；旧 CPURAD 0.1.0.12 为 `00 01 00 0C A8 63`；Mouse 1.1.4 为 `00 01 01 04 A8 64`；M 0.1.0.12 为 `00 01 00 0C A8 59`。Receiver 另有配对鼠标 PID/VID 字段，由 group 0 `0B/8B` 读写。
- **状态机**：线程处理前 `G[0]=A0`；本地处理器未主动改状态则收尾 `A1`；参数/范围错 `A2`、未知命令或组 `A3`、转发长度错 `A4`。本地路径未见写终局 `02`。`G[2]==2` 进入独立转发分支，不等于本地命令成功。
- **图片写入是 group 5 `cmd 0x00`**：零偏移头包建立 13 字节记录（大小 BE、宽 BE、高 BE、类型），宽高不超过 360；首图基址 `region+0x800`，后续按前图大小对齐 `0x800`，写管理页计数。非零偏移包映射 `dst=current_base-9+BE32(address)`，载荷自 `G[10]`、长度为 `G[3]-4`，经 `0x800` 页缓存写入；跨页先写旧页再读新页合并。官方 `getImageDataTo2DArray` 的头包 `G[3]=13`、数据包 `G[3]=36`、地址 `9+(u-1)*32` 与固件逐字段吻合。
- **`cmd 0x04`** 选择上下文 13/14，对应区域 `0xE117800..0xE15AFFF` 与 `0xE15B000..0xE1FEFFF`；重置会话，读管理页→scratch 首字节置 `FF`→写回，错误类型 `A2`。**`cmd 0x05`** 读管理页 scratch→将记录计数作为收尾标记→写回，响应载荷 `BE EF 00 00` 后再走平台收尾，最终 `A1`。
- **`cmd 0x80` 是 flush 后读回，不是原始写入**：先写出 pending 页，再取 `len=G[6]`、`off=BE32(G[7..10])`，校验 `off+len<=total[0x230067FC]`，随后 READ 到响应并忽略其返回。官方 `getImageToFw` 发 `len=0,off=9`，作用为刷出末页并触发零长读校验。`cmd07` 返回图片计数，`cmd08` 读记录，`cmd09` 标记失效页头。
- **风险边界**：静态路径发现 `cmd00` 数据页/索引多处边界不足、底层写入错误可能被忽略，且这些异常路径没有在真机触发；主机 ACK 不能单独证明 Flash 持久化。保留服务层写前备份、逐槽回读、原始字节比较与失败恢复，异常输入不得用于真机探测。
- **尚存未知**：RAM thunk `0x2300181D`（GET 回传）与 `0x2300244D`（`G[2]==2` 转发）精确行为、前导 Report ID 的 `hidIndex`、`0xE0C5A9C` 注册者、ctx13/14 底层介质与写入错误是否吞掉、CPUAPP 内部职责及 Mouse 完整命令矩阵。当前严格写入仅接受 `A1`；`02` 保留为非错误早退假设，不作为完成态。

### nRF54H / LM20 / L15 / L05：同一经典 WM 命令族的平台分化

来源：`wl-re/notes/FW_NORDIC_L_PROTOCOL.md` 与可复现脚本 `wl-re/scripts/nordic_l_static.py`。

- 四者均为 ARMv8-M Mainline/Thumb-2。BEAST X V2 LM20 接收器/鼠标镜像直接以向量表开头，USB 描述符分别包含 `36A7:A856` 与 `36A7:A857`，产品字符串为 `WLMOUSE BEAST X V2 8K RECEIVER` / `WLMOUSE BEAST X V2`。L15/L05 带 `96F3B83D` 启动头、向量表位于 `+0x800`。
- 四个镜像都已恢复协议线程及 64 字节收发缓冲。`GET group 0 cmd 0x81` 响应均为 `[00,00,fw2,fw3,pid_hi,pid_lo]`：LM20 接收器为 `0.0.15.0/A856`，LM20 鼠标为 `0.0.15.0/A857`，L15 鼠标为 `0.0.2.18/A861`，L05 接收器为 `0.0.2.18/A860`。这些 PID 同时与厂商包元数据、官方 BEAST G 能力表及 LM20 描述符互相印证。
- 后续独立对照 HUAN CPURAD 1.1.4 的 group 0 处理器后确认：HUAN 与该系列共享 64 字节帧、`A0→A1` 收尾及 `A2/A3/A4` 错误语义、基础身份布局和多项配置 handler，并非毫无关系的新封装。HUAN 的有效 group 0 集合是 SET `{00,02,0A,0B,0C,15,1D}`、GET `{80,81,82,8A,8B,8C,95,9D}`；它不在 group 0 提供 `05/85`，LM20 接收器还多出 `A6`。

| 能力（group 0） | HUAN CPURAD | L05 接收器 | LM20 接收器 | L15 鼠标 | LM20 鼠标 |
|---|---|---|---|---|---|
| `00` 控制；`80/81` 状态与身份 | 有 | 有 | 有 | 有 | 有 |
| `02/82` 22 字节公共配置 | 有 | 有 | 有 | 有 | 有 |
| `05/85` 活动档 | — | 有 | 有 | 有 | 有 |
| `15/95` 短缓冲；`1D/9D` 32 字节块 | 有 | `1D/9D` 无 | 有 | 有 | 有 |
| `0A/8A`、`0B/8B`、`0C/8C` | 有 | 有 | 有 | `8A` 同号异义 | `8A` 同号异义 |
| `06/86`、`07/87`、`08/88` 逐档参数 | — | — | — | 有 | 有 |
| 更多鼠标扩展 | — | — | — | `83/8E/8F/9B/9C` 等 | `83/8E/9B/9C/A4` 等，另有 `24/A4/26/A6` |

- 同一线上字段结构可以映射到不同 RAM 布局：`0B/8B` 的 5 字节子块在 L05 是紧凑 `C+0x29/C+0x2B`，在 LM20 接收器是 `C+0x49/C+0x4B`，在 HUAN 是对齐 `C+0x4A/C+0x4C`。这些是固件内部偏移，PC 端只能依赖线上字节定义，不能写死设备 RAM 偏移。
- **相同命令号不保证相同语义**：`0x8A` 在 HUAN、LM20、L05 接收器是读写收存配置 dword；在 L15/LM20 鼠标却是读 MMIO `0xFFC00304`。LM20 接收器对应硬件字另改为 `A6`。因此适配层需要“型号/平台/通道 → 支持集合与字段布局”的数据驱动分发，不能仅凭命令号全局放开。
- `SET group0 cmd0x00` 的 `p[6]=B0/A0/C0` 控制参数包含复位、测试模式或模板装载等高风险路径；这些不是普通用户配置，静态定位不等于动态验证，不进入第一阶段只读或可逆写白名单。
- 目前详细到 handler 的主要是 group 0；鼠标 group 1–4、HUAN 图片/存储 group 5 与设备/RF group 6 仍需逐项收敛。目录里统一的 `IsNewProtocol=1` 不代表可以直接复制 HUAN 的全部写入路径。

### 官方方法名与固件路由的交叉映射

最终静态报告将官方 HUB 方法和固件 handler 进一步对齐；以下是适配器能力表的候选依据，仍需真实设备逐项只读确认：

| 功能/官方方法线索 | 固件 group/cmd | 已观察的平台差异 |
|---|---|---|
| 固件版本、设备 PID/VID | group 0 `81`、`8B` | `81` 六字节布局共用；`8B` 线上五字节字段同形但内部 RAM 对齐不同 |
| EID/SN 附属块 | group 0 `02/82` | HUAN、L05/LM20 接收器、L15/LM20 鼠标均有 22 字节块，存储偏移各异 |
| 活动档 `get/setProfileID` | group 0 `05/85` | 四份 L 系列支持；HUAN group 0 无，使用其它扩展 |
| 休眠、消抖 | mouse group 0 `07/87`、`08/88` | L15、LM20 鼠标逐档；接收器没有该分支 |
| 重置档位、读取档名 | mouse group 0 `0D`、`0E/8E` | 集中在鼠标扩展；不应向接收器盲发 |
| 电量 `getBatPer` | group 0 `83` | 两种鼠标镜像支持；仍应由官方能力/通道决定 |
| RF 地址 `getRFAddr` | mouse group 0 `8A` | 鼠标读 `0xFFC00304` 原始字；receiver/HUAN 同号是配置 dword，LM20 接收器硬件字改 `A6` |
| Dongle 类型、接收器 EID | group 0 `15/95` | 多个平台有 handler，但官方方法语义还依赖调用上下文，不能仅按“有 handler”推断任意值可写 |
| 回报率、LOD、AngleSnap/AngleTune、MotionSync、TrackingMode、HyperMode、RippleControl、DPIXY、DPI | mouse group 1 | L15 与 LM20 字段步长、偏移及部分扩展命令不同 |
| DPI Indicator | group 2 `04/84` 等 | 两鼠标官方方法存在，但固件路由未支持的项目已明确标出，不据官方 UI 假定设备已实现 |
| 按键组合 | mouse group 3 | 官方按钮组合功能；具体按键映射/序列仍按官方 `KeyBindingSeq`、接收器转发 ID 约束 |
| 宏命令/数据 | mouse group 4 | 两种鼠标有有效 SET/GET 集合；容量、编码、回读仍需逐型号验证 |
| 图片/存储、设备/RF | HUAN group 5、6 | 属于 HUAN 扩展；L 系列接收器主要顶层 group 0（及个别 B0 路由），不能按 HUAN 表盲发 |

差异示例：LM20 鼠标 polling 字段位于逐档 `E+0x58`，L15 位于 `E+0x37`；LM20 比 L15 多 `GetDPIMax 8C`、`getActiveDPISpecial 97`。因此后续适配器应以报告 `wl-re/notes/FW_NORDIC_L_PROTOCOL.md` 与 `analysis/nordic_l_static_summary.json` 为逐命令证据源，不在 UI 层猜测命令码。

## 当前真实代码：官方目录型号已启用同一新协议

所有者确认不采购其它实体设备，并授权直接采用公开实现中已经得出结论且与官方目录/本地固件互证的协议来适配。当前实现：

- `device.rs::open_catalog` 枚举12款官方目录型号及 BEAST X V2 的有线/8K接收器PID，以 report-type-2 鼠标握手区分型号及角色；`open_best` 保留 HUAN-only，仅接收器图片路径继续使用。
- `read_snapshot` 按握手型号输出名称、通道与固件；后端记录随扫描迁移 `model_key/display_name`，不再固定为 HUAN。
- 配置切换/应用/重置、宏读写、备份恢复等正常协议操作使用 `open_catalog`。官方目录12型号与 V2 的 `adapter_policy` 均为 `ProtocolSupported`（HUAN 为 `VerifiedHuanOnly`）；每项操作仍按目录能力、渠道与现有校验/备份/回读保护。
- 接收器图片事务与 `receiver_state` 只对 HUAN 开放；其它型号即使配置文件可读写，也不会被授予 HUAN 私有图片写命令。未知型号仍拒绝真实写入。
- HUAN A863/A864 做过本机实物验证；其它型号的产品启用依据是官方 HUB 同一新协议配置、公开 WLMouse 客户端的实际命令实现和本地固件家族证据，后续以真实用户设备反馈修正。

### 目录发现、身份解析与 HUAN 实机验证

- `catalog` 提供有线/接收器 PID 分类与 `(物理 product PID, report-type-2 鼠标握手 PID) → (型号, 通道角色)` 解析；12型号全部有单测，含共享 `A863` 由鼠标 `A864/A859` 区分 HUAN/HUAN M、错配与未知 PID 拒绝。
- `HuanHid::open_catalog` 与明确只读诊断别名 `open_catalog_readonly` 都枚举官方目录型号。生产扫描、配置与宏的正常会话用前者；接收器图片仍走 HUAN-only 的无线通道入口。
- 实机只读复核（2026-12-24）：当前 Windows 会话仅连接 `VID_36A7&PID_A863` 接收器，没有其它目录型号可验证。只读诊断 `huan-catalog-readonly-check` 仅调用 `open_catalog_readonly + read_snapshot`，成功返回：型号 `HUAN 8K`、通道 `receiver`、transport PID `A863`、握手鼠标 PID `A864`、鼠标/接收器固件均 `0.1.1.4`、3 档配置、电量 75%、0 条警告。原始 `open_best` 路径也成功；交替采样时两条路径都出现过暂时性可选字段“不可用”警告，随后均恢复，无迹象表明目录枚举选中了错误接口。未发送任何写命令。证据保存在 `wl-re/notes/huan-catalog-readonly-20261224.jsonlog`。

### 机器可读的型号—平台—许可策略

`crates/huan-core/src/adapter_policy.rs` 把固件家族证据与运行时放开程度分开，并由 Rust 单测绑定到官方目录：

| 官方型号组 | 有线出包平台 | 接收器出包平台 | 快照许可 | 真实写入许可 |
|---|---|---|---|---|
| HUAN | nRF54H 鼠标应用（含旧 0.0.8.14 与新版1.1.4） | nRF54H CPURAD（CPUAPP 无 HID） | `Verified`，实体 A863/A864 已验证 | `VerifiedHuanOnly` |
| HUAN M | nRF54H CPURAD 鼠标应用 | nRF54H CPURAD | `ProtocolSupported` | `ProtocolSupported` |
| MIAO、STRIDER、YING、SWORD X、BEAST MINI、MINI PRO、MAX、X、X PRO 九款 | 2.4G Chip 鼠标应用 | 每款同包提供 305 RV32 与 820 nRF52 SDK 两个接收器变体 | `ProtocolSupported` | `ProtocolSupported` |
| BEAST G | 305 RV32 旧版 + nRF54L15 新版 | 305 RV32 + nRF54L05 新版 | `ProtocolSupported` | `ProtocolSupported` |
| BEAST X V2（公开协议新增目录） | nRF54LM20 64B主Feature鼠标应用 | nRF54LM20 64B主Feature接收器；另有512B扩展 | `ProtocolSupported` | `ProtocolSupported`，基础鼠标设置 |

- 九款的 305 正常模式是 USB↔RF 透明桥，配置请求最终由 RF 侧鼠标处理；820 可能是伴随/链接残留，不将 820 作为独立 USB发现入口。协议适配沿用官方新协议和公开 WLMouse 客户端，而非把 updater 命令当普通配置。
- HUAN M 与 BEAST G 等共享 PID、多固件批次的事实保留在策略中；不会仅凭接收器 PID 或包名把其当 HUAN。
- **V2已纳入目录**：`beast-x-v2` 以有线A857/接收器A856接入发现与公共新协议，DPI上限50000、3档、每档最多6阶段、7种回报率、DPI灯色/配置名/按键重映射。基础鼠标设置来自公开生产客户端；512B扩展屏幕、专有精确LOD/BHop/动态DPI UI尚未并入此目录基础能力，不冒称完成。MH2435是显示协处理器，不是独立USB目标。
- **Round14精确值层**：新增 `beast_x_v2.rs`，独立实现并测试精确LOD(14档+Standard/Precise)、BHop(方向/0..750ms)、有符号Y-X传感器位置、动态DPI(1..12点/倍率百分之一整数)。动态DPI写体与读回包不同头部已验证，截断/越界拒绝；尚未接入真实HID写入或UI。详见 `docs/BEAST_X_V2_PROTOCOL.md`。
- **Round15传输层**：`HuanHid`新增V2专属读写方法，仅握手型号V2可调用；写入后读回精确比较，`Verification`区分回读不一致，A3仅表示功能不可用。V2响应`02`成功状态以模型为门控，HUAN等继续严格A1。方法尚未接Service/UI，也未在真机发送。
- **Round16修复真实保存边界**：通用归一化上限改为协议可达50000，再由每型号能力验证拒绝超限，V2 50000 DPI不再被通用30000误挡；V2粗调LOD写入显式带Standard模式，精确LOD/其它专属仍由专属方法。新增完整profile前置请求帧构造并供HID方法复用，精确断言动态DPI写体与读回包差异。核心107项测试通过；专属Service/UI仍未连接。
- **Round17应用层接通**：`ProfileSettings.beastXv2`随完整快照读取，进入JSON备份、语义比较、diff写入与恢复。V2扩展变化绕开快速路径，使用自动备份、仅变化项写入、各自回读与恢复。前端仅V2显示简洁专属卡（精确LOD/模式、BHop、传感器X/Y、动态DPI开关及只读点数）；DPI校验按型号上限。真实V2硬件响应/恢复尚未实测，HUAN不执行扩展命令。
- **Round18界面验证**：测试专用注入的第四台V2 Mock设备走配置页自动保存，专属卡真实渲染与交互7/7通过；模板校验DPI上限、扩展范围、非V2拒绝与语义相等已补齐。截图确认无重叠/重复小字，BHop关闭后隐藏方向/窗口，动态开关视觉与状态一致。普通主UI141/141、接收器12/12，无V2硬件验证声明。
- **Round19曲线编辑**：动态DPI从只读点数升级为紧凑弹窗编辑1..12点，速度/倍率端口校验、添加删除、取消不写、应用进入自动保存；浏览器专项12/12，跨设备返回保留250速度/8.00倍率，截图归档。仍为Mock往返与字节规则，非V2真机验收。
- **Round20字段契约加固**：发现并修复serde将可选扩展序列化为`beastXV2`而TS读取`beastXv2`的不一致，显式rename锁定。新增旧配置缺字段兼容、V2JSON往返、语义差异、非法倍率拒绝测试；Rust111项通过，实体HUAN序列化探针精确输出`beastXv2:null`、0警告。
- **Round21读取帧对齐**：仅V2的活动配置/数量、DPI阶段/活动阶段、XY、回报率、LOD、消抖、休眠、角度及布尔开关等GET改为公开客户端的`[profile]`参数和声明返回长度；HUAN路径不变。Rust111项、全目标无警告，实体HUAN新探针fw0.1.1.4/3档/0警告。尚未V2实体验收。
- **Round23测试型号读取路径**：将公开客户端的精确profile读取帧与`A1/02`成功语义从V2推广到所有非HUAN目录型号，使外部测试者YING、Beast G Mini等按公开实现路径交互；HUAN旧路径实测无回归。重编R23测试包等待真实回执，非HUAN尚未实测。
- **Round24 V2屏幕只读帧层**：新增`beast_x_v2_screen.rs`独立解析512B屏幕状态/流式chunk帧，严格区分成功、未就绪、不支持及越界枚举；4组测试通过，总115。仅纯协议基础，未接HID/图片上传/UI，不影响R23测试包或HUAN实测路径。
- **Round25 V2屏幕库存纯解析**：新增数量、存储头、格式/尺寸/总预算、496/51字节分块几何与载荷提取校验，拒绝未知格式及截断；6组屏幕测试、Rust总117通过。仍不接真实HID或上传删除UI，R23测试包未变。
- 服务层 `ensure_real_device_writable` 查询 `adapter_policy::real_writes_allowed`：13款目录型号的配置/宏路径为 `VerifiedHuanOnly` 或 `ProtocolSupported`；未知 key 继续拒绝。不替代操作级能力、备份、回读、无线通道检查。
- 当前 Rust **100 / 100**：策略/目录键/PID绑定、13型号启写及V2握手识别、未知型号拒绝、平台分流、GET角色特异性与Chip读候选等测试通过。

### 按固件平台与端点拆分的 group 0 只读入口

`adapter_policy::group0_read_surface(platform, endpoint)` 只返回特定固件平台与 USB 端点角色的已发现 GET handler；`group0_get_whitelisted` 对未知平台/角色、未列命令或最高位为 0 的 SET 命令一律返回 false。它不是“命令号 ≥ 0x80 都安全”的推断，也不能跨平台套用。

这里的 `handled_get` 表示固件分发到了高半区 handler。Round12 根据公开生产客户端线索回查九份 raw，纠正了此前误读：2.4G Chip 的 `group0 0x82` 从型号信息 staging 复制到响应，是读；低位配对 `0x02` 才写入 staging 并置 dirty。所有命令仍按平台/端点解释。

| 固件平台 / USB 端点 | 静态恢复的 group 0 GET 命令号 |
|---|---|
| nRF54LM20 接收器（BEAST X V2 A856，最终 Nordic 镜像） | `80 81 82 85 8A 8B 8C 95 9D A6` |
| nRF54LM20 鼠标（BEAST X V2 A857） | `80 81 82 83 85 86 87 88 8A 8E 95 9B 9C 9D A4 A6` |
| nRF54L15 鼠标（BEAST G A861 新版） | `80 81 82 83 85 86 87 88 8A 8E 8F 95 9B 9C 9D` |
| nRF54L05 接收器（BEAST G A860 新版） | `80 81 82 85 8A 8B 8C 95` |
| nRF54H CPURAD 接收器（HUAN 0.1.0.12/0.1.1.4 同族） | `80 81 82 8A 8B 8C 95 9D` |

证据来源分别为 `wl-re/analysis/nordic_l_static_summary.json`（四镜像 route0 的 `handled_get`）与 HUAN54 最终汇总的 group0 路由。此表用于静态逐平台解释，不把其冒充完整能力表；鼠标 group 1–4 的字段差异及 HUAN 鼠标/其它平台未列端点仍需逐项对应。公开 WLMouse 客户端的通用页/命令实现为官方目录正常配置与宏读写提供旁证；不能把某平台的数值布局直接套到另一个平台。

### Beast X V2 LM20 接收器：64B主通道 + 512B扩展Feature（Round12最终）

公开线索触发对本地 `raw/e90d002a4d269124_...bin`（fw0.0.15.0，base `0x15000`）复扫，追加证据 `wl-re/notes/FW_NORDIC_L_512_CHANNEL_ADDENDUM.md`、`scripts/nordic_l_lm20_hid_512_audit.py` 与 `analysis/nordic_l_lm20_hid_512_audit.json`。此前“只有一份64B描述符”是漏检。

- **D0 512B Feature**：RVA `0x17318..0x17338` / VA `0x2c318..0x2c338`，33B，page `FFFF`/Usage1，ReportSize8；一份报告由 `255+255+2=512` 三个 Feature 字段组成，无Report ID、无padding。旧扫描只找单一Count=512故漏掉。
- **D1 64B Feature**：RVA `0x17339` / VA `0x2c339`，20B，pageFFFF/Usage0，单字段64B，无Report ID。D5/D6是pageFFA0/pageFFFF各8B Input（ID4/ID5），不是Feature。
- **固件注册与实际数据路**：初始化 VA `0x15d90` 直接登记64B feature槽与512B feature_ext槽。GET 64B helper `0x17804`；GET 512B helper `0x17944` 从同步保护的RAM `0x2000cc04..0x2000ce03` 复制给host。SET512 helper `0x17848` 有busy/elapsed门、清零/拷贝并在 `0x173c8` 以type3/len512投入 `200052a4` 的PTC SPIM池；路径属真实固件调用，不依赖外部项目才生成描述符。`0x2ef44`疑为回包生产者尚未绑定调用者。
- **证据边界**：固件这层只证到SPIM PTC，不把它直接命名LCD/某个图片命令；“LCD sibling”用途来自公开硬件/客户端，需逐条对照后才可开放图片或自定义显示。接口编号依宿主而变，不从公开代码硬套 `bInterfaceNumber`。此双通道为 V2（A856）事实，不自动外推到 HUAN 或其它接收器。
- 公开 `wl-dongle-media` 的自制 MH2435 屏幕固件才增加LCD命令 `0x20`；它是可编程性的第三方线索，不是原厂stock命令表。

### 九款 2.4G Chip 鼠标应用：最终静态恢复

来源：`wl-re/notes/FW_CHIP_MICE_PROTOCOL.md`（含 Round8/12 addendum）、`FW_CHIP_GROUP0_82_CROSSCHECK.md`、`scripts/fw_chip_common.py`、`fw_chip_protocol.py`、`fw_chip_round8.py`、`fw_chip_group0_82_crosscheck.py`、`analysis/chip_mice_summary.json`（schema v3，9镜像）。九份 raw 的 SHA/尺寸/manifest绑定、dispatcher直接BL与0x82六指令序列均经脚本断言；只做离线静态分析。

- **共同实现**：ARM Thumb/Thumb-2 Cortex-M 小端应用，起始 VA `0x6000`；九份 USB Device Descriptor 均为 VID `36A7`、bcdDevice `0260`、EP0 64，PID 对应 MAX A881、MINI A886、MINI PRO A869、BEAST X A884、X PRO A871、MIAO A867、STRIDER A873、SWORD X A879、YING A875。配置模板动态改写为 84 字节、3 接口、100mA；推导为标准鼠标 IN `81`、复合键盘/媒体 IN `82`、厂商 IN `83`，均 interrupt IN，interval 的 RAM 值仍未闭合。
- **共同 HID 报告**：九份鼠标 91B、复合 163B、厂商 20B report descriptor 字节完全一致。厂商报告为 page `FFFF`、Feature Data(Var,Abs)、无 Report ID、64B；复合描述符含 consumer/system/keyboard 与 page `FFA0`/`FFFF` 各 8B vendor input，无 Feature。该形状与 HUAN 的现有 64B Vendor Feature 通道相似，但不能因此假定命令载荷或响应布局相同。
- **Feature 到命令缓冲的入口（Round8 最终 addendum，已固化）**：Round7 把 `SET_REPORT(wValueHi=3, Feature)` 与 Output 分支混淆；旧“staging→B 未闭合”结论正式撤回。SWORD `sub_E74C` 在 `0xE756/0xE758` 取 setup 的 `wValueHi` 并先比较 2：只有 **Output(`wValueHi=2`)** 使用 `node+32` 的接口专属缓冲（接口2 node `0x1cee0` → pair `0x1ced0={0x20009A84,0x41}`，载荷 `0x20009A85..C4`），回调 `sub_E810(event2)`。**Feature(`wValueHi=3`)** 在 `0xE7BC` 之后分支，直接读取 SWORD `0x1D154` 的六字表 `e811,0,20005c94,40,0,e82f`：Feature OUT 完成项 `0xe811`、数据指针 `B=0x20005C94`、长度 `0x40`、flags 0、完成项 `0xe82f`。`0xE7DC` 把 `{B,0x40,0}` 交给 `sub_96CC → sub_12B24`，后者把 B 登记为 USB EP0 OUT 目标并设置完成回调 `sub_E82E→sub_E99C(node,event4)`；成功回调仅置 pending `[0x20003C58]=1` 并覆盖 `B[0]=A0`，不拷贝、不推队列。故 Feature OUT 的 D1..D63 本来就落在 B1..B63，随后 main 的 `sub_147E0` 读取 B 分发。九份 raw 各自 `cmd_buf`/回调表经独立脚本逐字节验证，无一指向 `0x20009A84` Output staging。软件/端点描述符层已闭合，不存在缺失的间接拷贝。
- **独立 class-0 硬件接收入口**：IRQ `sub_6C2C→sub_1BAC4` 的 state6 经校验后 `sub_174A0` 分段成帧，`sub_1778C` 写入 6 槽、每项 66B 的 ring0（base `0x20009386`）；`sub_1C678` 出队后只有 class0 经 `sub_15A54` 原样复制到 B 并置 pending，class1 走另一 handler。它与 event4 无调用边，是并行硬件接收入口，不是 Feature OUT 的中间环节。
- **仍保留的动态边界**：上述是指令、九份原始表和软件调用图证据，未实际执行固件。静态只证明 B 指针登记为 OUT 描述符且回调已设置；event4 之前芯片/DMA 是否已把 host 的 D0..D63 共 64 字节写满 B，需要在可控硬件夹具中于写 `A0` 前断点读取 B[1..63] 并单步验证分发。没有实体 Chip 鼠标，不把它写成动态已通过。配对接收器转发、命令实际响应/硬件副作用/持久化也未经真机确认；候选表不接真实写入。
- **最终交付**：`wl-re/notes/FW_CHIP_MICE_PROTOCOL.md` 追加 Round8 addendum；`scripts/fw_chip_round8.py`、`analysis/chip_mice_round8_addendum.json`（schema `wl-re.chip-mice-round8-addendum.v1`）独立重算九表、30 个锚点 SHA 与关键 BL；`scripts/fw_chip_protocol.py` 修正后重生成 `analysis/chip_mice_summary.json` v2，Feature/Output 字段分开并撤回旧 unresolved，三个 Python 文件 py_compile 与两生成脚本均 exit 0。
- **已恢复的 B 路径**：B 布局为状态、forward flag、长度、group、opcode、参数/响应；dispatcher 为真实多路表并进入五个 group handler。另有 group1 活动配置写后的延迟任务队列和间接回调面，与普通 opcode switch 分开登记。各镜像函数锚点、size、SHA-256、入口汇编及 RAM 地址差异在 JSON，不把 SWORD 地址外推到重排型号。
- **命令语义已代码化**：`chip_mouse_policy.rs` 的 `variant_for_model` 覆盖九款并分 FullCommon（MAX/X PRO/SWORD/YING/STRIDER/MINI PRO）、Miao、Compact（MINI/BEAST X）；`candidate_read_opcodes/is_candidate_read` 给出经固件与公开客户端核对的读集合。官方目录正常配置/宏操作采用公共协议和操作级能力校验，不直接调用这些未分型号打包的底层表。

| group | FullCommon / Miao / Compact 的静态候选读命令 |
|---|---|
| 0 | 共同 `80 81 82 83 84 85 86 87 88 89 8A 8E`；仅 MIAO 另加 `95`。`82` 为读型号信息 staging；低位配对 `02` 是写 staging 并置 dirty，不收录。 |
| 1 | Full 与 MIAO：`80..8E,93,94`；Compact：`80..8D,93,94`，缺 `8E`。低位写/config/commit 不收录。 |
| 2 | `80,81,82`；`83` 识别为 no-op，不列为读候选。 |
| 3 | `80,81`。 |
| 4 | `80,81,83,84,85,86`；`82` 为 no-op 不列入，个别动态布局在报告/JSON 标未知，未外推。 |

MIAO 的 B 路径另有 group0 低位 `15` 与高位 `95` 读写对，且身份响应存在长度7但末字节未初始化的静态异常。不把该异常响应当稳定功能；九款官方目录型号的普通配置/宏按统一新协议适配，接收器私有图片仍只对 HUAN 开放。

## 实机回传补充：花兽 v1 / BEAST MINI（2026-12-24）

- 实测无线：`BEAST MINI 8K`，receiver A885 → mouse A886，固件`1.0.2.5`。有线同型号A886，后续r35报告已取得。r32最初因`g1 0x94`每档A3触发warning gate跳过写入；r35仅对该型号忽略“角度调整读取失败”这一已知可选缺失后，其它功能得到真实往返数据。
- **角度微调不生效**：实机`g1 0x94`读回A3。测试者在官方HUB手动设10°，重新进入官方HUB自动回到0°；10°时的原始抓包仍未读到10。先前compact静态地址`g1:0x14/0x94 ↔ profile+0x20004074`不能外推为当前1.0.2.5无线固件有效能力。结论是暂不呈现可写角度微调，保持不支持/只读真实值，不伪造0°为有效读数。
- **花兽 v1 系列（nRF52840平台）有线仅支持最高1K回报率**。后续UI在做有线模式回报率控件/校验时必须按通道限到公开支持列表的最高1000Hz，不得沿用其它新型号有线上到8K的选项；无线8K能力另行按实际通道区分。此条为待改UI/能力校验要求，不表示本文件已完成该控件改动。
- YING（nRF52840）：无线宏综合分块在r32超时，仅YING宏写入暂缓；其它nRF54型号宏测试继续。滚轮灯效依然只对HUAN开放写入。
- BEAST G有线r32在写`g1 0x0D [profile, false]`后首包确为A1，随后短暂可读，再出现全命令A0且原句柄重试无法清除。传输层新增的恢复仅在多次尝试仍为`ProtocolError::Busy`时生效：在保留已识别身份与追踪状态的同时，用同一VID/传输PID重新打开`FFFF/0000`接口，按120/250/500/1000/2000/3000ms有限退避，仍忙才返回失败；A1、A3和校验错误不走此路。HUAN实体只读冒烟752帧、0FAIL；G有线真实恢复仍需回执，不能据静态或HUAN推断通过。
