# 总流程与执行状态

> 目标：以 `ChuJianXx/huan-wheel-light-fix` 的协议研究和本机已完成的 HUAN-HUB 为基础，实现一个 Rust 后端、原厂风格界面的本地万灵配置中心，支持类似雷柏 / ATK HUB 的按应用自动切换配置。

## 流程一：基线与证据盘点（已完成）

- 读取基础仓库的 README、滚动灯效诊断页、协议证据与离线测试。
- 检查已完成 Electron 成品的壳、静态资源和加载方式；确认其核心为厂商 Web 前端 + WebHID。
- 从已安装的 HUAN-HUB 模型中确认目标机型能力：`HUAN` 有线 `36A7:A864`、8K 接收器 `36A7:A863`、`IsNewProtocol=1`、6 个 DPI 阶段、最高 30000 DPI、回报率 125–8000 Hz、LOD `0.7/1/2 mm`、三项配置与滚轮灯区。
- 从公开前端 HID 类中提取实际命令、字段与返回结构，并与基础仓库的固件研究相互核对。
- 确认本机 HID 环境并实测：有线 A864 数据通道可用，A863 接收器固件通道可用，原厂 HUB 关闭后不占用设备。

产出：`docs/PROTOCOL.md`、本机便携工具链、`huan-probe` / `huan-snapshot` 诊断程序。

## 流程二：产品与技术架构（已完成）

- 桌面技术栈：**Tauri 2 + React 19 + TypeScript + Vite + Rust**。
- 核心逻辑放在独立 crate `huan-core`，不依赖 UI；桌面壳 `src-tauri` 只负责窗口、托盘、自启与命令桥。
- 设备层不长期占用句柄：每次逻辑操作按需打开并释放，天然适应有线/无线切换和断连重连。
- 后端统一管理：设备 I/O 互斥锁、后台设备监视线程、自动切换线程、持久化存储与事件日志。
- 软件支持“真实设备模式”和内存虚拟设备的“演示模式”，后者用于无硬件体验与自动化测试。

产出：`docs/ARCHITECTURE.md`、Cargo 工作区、Tauri 配置与命令列表。

## 流程三：万灵设备层（已完成，真实设备实测）

1. `36A7:A864` / `A863` 枚举，仅选择 `usage_page=0xFFFF, usage=0` 的 10064 特征接口（64 字节报告 + 报告 ID 0）。
2. 64 字节请求封包、响应去前缀、状态 `A1` 成功 / `A0,A2,A4` 忙 / `A3` 不可用处理与重试。
3. 握手读取固件版本与设备 PID，只接受返回 `A864` 的幻 HUAN；共用 A863 的幻 M 不会进入写入流程。
4. 读取：当前配置、配置数量、电池、DPI 六阶段与当前阶段、音频 DPI、独立 XY、回报率、LOD、消抖、休眠、角度调整、六项性能开关、三档滚轮灯效与亮度。
5. 写入：配置切换（组 0 命令 0x05）、DPI 阶段整体写入、当前阶段、回报率、LOD、消抖、休眠、角度、各开关、滚轮灯效 26 字节负载、亮度 3 字节负载；全部采用差异写入。
6. 写入策略：先读取三档当前状态并自动备份 → 仅发送变化字段 → 延时后回读目标配置 → 字段级比对 → 不一致即报错并保留备份。

实测结果：

- 读取：当前连接 A864，固件 `0.1.1.4`，三档全字段读回成功、零警告。
- 切换：配置 `1 → 2 → 1` 往返成功并逐次读回确认。
- 写入：在非活动配置 3 上临时写入消抖 `0 → 1 ms`，回读为 1；再写回 0，回读与原始配置语义完全一致。
- 灯效：独立验证三档滚轮灯区域 0 的实际色表；写入时保留 21 字节色表中的其余 18 字节。

## 流程四：配置自动切换引擎（已完成，单元 + 集成测试）

- Windows API 读取前台窗口的进程路径、PID、可执行文件名和窗口标题。
- 规则按列表顺序匹配：可执行文件名精确匹配（不区分大小写）+ 可选窗口标题关键词包含（不区分大小写）。
- 支持每条规则启用/停用、上下调整优先级、编辑备注；未命中时可选择保持当前配置或回落到指定配置。
- 防抖：候选进程持续稳定达到设定毫秒数才真正切换，避免 Alt-Tab 与浏览器标题变化造成频繁切换。
- 手动优先：在设备页手动切换后，对当前前台进程暂停自动纠正；前台进程变化后恢复自动匹配。
- 重连与失败重试：设备断开时规则保持就绪；连接恢复后自动应用；切换失败 3 秒后重试并限制错误日志频率。
- 忽略本程序自身为前台，避免设置时触发回落切换。
- 活动记录：自动切换、手动切换、规则变更、配置保存、备份恢复、导入导出、设备连接与错误均记录至本地。
- 原有问题修复：滚轮灯效四个读写函数明确按目标配置号下发，不再固定配置 1。

## 流程五：配置与数据管理（已完成）

- 本地持久化：`hub.json` 存规则、显示外观、设置与活动记录；原子写入并保留损坏文件备份。
- 设备备份：每次应用/恢复前自动生成完整三档设备快照，最多保留 40 份；支持列表、读回和整机三档恢复。
- 配置导入导出：JSON 包含设置、规则、三档本地展示外观；导入校验版本、范围、重复 ID 和条数上限；不会直接写设备。
- 三档显示外观：自定义别名、主题色、图标与备注；仅本地展示，不修改板载设备名。
- Windows 当前用户开机自启注册表项，可配置启动后最小化到托盘。

## 流程六：原版风格界面（已完成，浅色 + 深色）

- 视觉继承原 HUB：白色大圆角容器、顶部胶囊导航、浅灰设备卡、薄荷绿高亮、原 WLMOUSE 标识、粉白幻鼠标主视觉。
- 五个页面：
  1. **设备**：设备主卡、连接与固件信息、六项实时状态、三档配置快捷切换、自动切换状态、最近动态与本地保障。
  2. **自动切换**：实时运行状态与前台→目标配置流图、总开关、演示控制台、应用规则列表（启用、排序、增删改）、未命中回落选择。
  3. **配置**：三档配置侧栏、DPI 六阶段编辑器、独立 XY、七档回报率、LOD、消抖、休眠、角度调整、六项性能开关、滚轮灯效模式/颜色/亮度/速度/实时预览。
  4. **活动**：分类筛选、统计摘要、时间线、来源标签、配置胶囊、进程标签。
  5. **设置**：主题、托盘、开机自启/最小化、演示模式、配置导入导出、备份恢复、关于与数据目录。
- 所有破坏性操作使用自定义确认框；保存/导入/恢复有明确结果提示；无硬件时提供连接指引与一键演示模式。

## 流程七：构建、测试与交付（已完成）

- Rust 核心单元与演示集成测试：28 项全部通过（含 UTF-8 BOM 兼容与停用 DPI 槽位比较）。
- TypeScript 类型检查、Vite 生产构建：通过。
- Playwright 无头 Edge 完整走查：25 项检查全部通过，0 控制台错误，覆盖五页、自动切换、防抖调整、配置编辑保存、备份、规则增删排序、深浅主题、两个弹窗。
- Tauri 桌面壳 `cargo check`：MSVC 工具链通过。
- 正式 Release 可执行文件与 NSIS 安装包：Tauri 2.13.1 + MSVC 构建成功，产物 7.26 MB / 1.99 MiB。
- 实机非破坏性全字段往返：在真实配置 3 上写入 DPI/独立 XY/回报率/LOD/消抖/休眠/角度/六项开关/滚轮灯效/亮度并回读，零警告，随后完整还原；活动配置保持 1。
- 真实桌面端端到端：release 程序监听真实 Windows 前台窗口，`HuanAutoTarget.exe` 命中规则后真实鼠标切到配置 2；随后重新启动测试规则指向配置 1，自动切换恢复，最终活动配置为 1。
- 最终打包：便携版可执行文件、NSIS 安装包、便携 ZIP、源码 ZIP 与 SHA-256 清单输出到 `release/`。

## 第二阶段 v2（阶段 1–2 已完成，阶段 3–5 待推进）

按 [ROADMAP_V2.md](ROADMAP_V2.md) 实施：

### 阶段 1：多设备内核与官方型号目录（已完成）

- 官方 12 型号目录与按型号/通道校验落地；HUAN 标记 `verified`，其余 `protocol-ready`。
- 逻辑设备/通道模型、每设备外观/fallback/备份/软件配置会话、v1→v2 迁移与原文件备份落地。
- 三设备演示（幻 HUAN 8K、影 YING、花•兽 X）可同时在线，各自读取/切换/编辑/备份互不影响。

### 阶段 2：通用自动切换（已完成）

- 场景规则支持“全部设备/指定设备”、目标解析 `device > model > default > 设备 fallback`、板载与本地软件配置双目标。
- 每设备独立候选/防抖/重试/手动保持/日志；单设备失败不阻塞其他设备。
- 本地配置首次应用备份完整板载基线，退出本地模式或手动/板载切换时恢复基线。
- 自动切换页、每设备目标矩阵弹窗、顶部多设备切换器、本地配置管理完成。
- 验证：Rust 46 项全通过；Playwright 45 项全通过、0 控制台错误；真实 HUAN 接收器无线通道全字段往返通过；真实 v0.2.0 桌面端迁移 v1 配置并由场景自动驱动鼠标 `1→2→1`。

详见 [V2_PHASE1_2_REPORT.md](V2_PHASE1_2_REPORT.md)。

### 阶段 3A（v0.3，已完成）

- 官方 HID 证据：`getProfileList/getProfileName/setProfileName/resetProfile/GetDPIStageColors/SetDPIStageColors/getDPIIndicator/setDPIIndicator`。
- 板载配置名读写（GBK 写入，兼容 UTF-16LE 回读）、六个 DPI 阶段 RGB 色表读写、DPI 指示灯能力开关（当前 12 型号均不支持）。
- 配置中心集成板载名称、阶段色表与“恢复默认”确认操作；全部带完整三档备份、写入后回读、失败保留备份。
- 验证：Rust 51 项通过；Playwright 53 项通过、0 控制台错误；真机非活动配置 3 上完成中文名称、色表、单档重置与完整恢复；`huan-live-check --full` 纳入色表往返并通过。
- 报告：[V3_PHASE3A_REPORT.md](V3_PHASE3A_REPORT.md)。

### 阶段 3B（v0.4，已完成）

- 官方 `GetButton/SetButton`（group 3）：读取 15 字节按键响应，按 `[profile, buttonCode, 0, typeCode, payloadLen, payload...]` 写入。
- `ProfileSettings.buttons` 五键方案：鼠标功能、键盘组合键、多媒体快捷键、DPI 功能、配置切换、禁用；未知动作原样保留；强制至少一个左键。
- 配置中心“按键映射”编辑器；备份、回读校验、恢复默认、本地软件配置均覆盖按键。
- 真机：非活动配置 3 前进侧键写入禁用 / 键盘 Ctrl+C / 多媒体音量+ / DPI 循环上，全部回读一致，随后经完整差异恢复鼠标前进；配置 2 既有键盘映射读出并保留。
- 验证：Rust 55 项通过；Playwright 58 项通过、0 控制台错误；`huan-live-check --full` 继续通过。
- 报告：[V3_PHASE3B_REPORT.md](V3_PHASE3B_REPORT.md)。

### 阶段 3C（v0.5，已完成基础宏编辑）

- 官方宏协议 group 4：GetMacroDataSize / GetMacroData / setMacroData / AllocateMacroDataSize / getMacroName / setMacroName / DeleteMacro / getMacroIDListInfo。
- `MacroStep` 键盘按下/松开、延时（1–60000 ms）；编码 opcode 2/3/32/33，读取兼容 34；未知事件只读保留。
- 四槽板载宏编辑器、写入/删除前备份（含旧宏原始负载）、回读校验、失败自动回滚、备份恢复同时恢复宏槽；演示 mockBridge 同步支持。
- 真机：空槽 4 写入“测试宏”10 字节并回读、删除还原；服务层写入“测试宏回读”13 字节、写/删前备份、删除、从备份恢复、最终清理，`MACRO PROBE PASSED` 与 `MACRO SERVICE CHECK PASSED`。
- 验证：Rust 57 项、Playwright 65 项全部通过、0 控制台错误。
- 报告：[V3_PHASE3C_REPORT.md](V3_PHASE3C_REPORT.md)。

### 阶段 3D（v0.6，已完成）

- 宏事件新增滚轮上滚/下滚，编码 `[16,1]`/`[16,0]`；真实服务写入含滚轮的 17 字节宏、回读、删除、备份恢复、清理通过。
- 按键映射新增宏绑定 UI：模式宏 I/II/III、槽位 1–4、循环次数 1–255；真机非活动配置 3 前进侧键写入宏 I（槽 2×3）与宏 II（槽 3），回读一致并恢复为鼠标前进。
- 接收器三键只读探测：HUAN 的 report type 0/1/2、槽位 48/49/50 均返回不可用/不支持，官方键表为空，不开放；LCD/麦克风 report type 0 的正确 HID 通道尚未确认，未写入。
- 验证：Rust 57 项、Playwright 68 项通过、0 控制台错误；真实设备最终活动配置 1、电量 100%、零警告。
- 报告：[V3_PHASE3D_REPORT.md](V3_PHASE3D_REPORT.md)。

### 阶段 3E（v0.7，已完成官方升级入口桥接）

- `AppSettings.officialHubPath` 持久化（serde 兼容旧数据），校验绝对 `.exe` 路径、≤512 字符、空白归一为 None。
- `detect_official_hub` 检查已保存路径与常见安装目录；`launch_official_hub` 仅创建官方程序进程、记录活动日志；提供 Tauri 命令与设置页卡片（自动检测/保存路径/启动官方 HUB）。
- 测试：Rust 58 项通过（新增路径校验、错误路径、隔离 exe 夹具启动、活动记录）；Playwright 72 项通过、0 控制台错误。
- 本入口不刷写固件、不绕过官方升级器；原厂 GUI 未在自动化中实际执行升级。
- 报告：[V3_PHASE3E_REPORT.md](V3_PHASE3E_REPORT.md)。

### 阶段 3F（v0.8，已完成宏鼠标事件）

- 官方 opcode 1 累积掩码：左1/右2/中4/后退8/前进16；`MacroStep` 新增 MouseDown/MouseUp 与 `MacroMouseButton`；编码状态机拒绝重复按下、未按先松、结束未松开；解码拒绝多键同时变化/未知位并只读保留。
- 宏编辑器新增鼠标键选择、添加按下/松开、步骤显示；前端与 mockBridge 同步校验。
- 真机服务：23 字节宏含键盘 C/A、延时 80/300/20ms、滚轮上/下、鼠标左键按下→松开，写入、回读、删除、写/删前备份、从备份恢复、最终清理全部通过，`MACRO SERVICE CHECK PASSED`。
- 验证：Rust 58 项、Playwright 72 项全部通过、0 控制台错误；最终宏槽空、活动配置 1、零警告。
- 报告：[V3_PHASE3F_REPORT.md](V3_PHASE3F_REPORT.md)。

### 阶段 3G（v0.9，已完成接收器 LCD/麦克风布尔状态）

- 纠正 usage-0 接收器接口（A863 MI_02）；report type 0 / group 5 `getDongleLcdState` `0x86`、`setDongleLcdState` `0x06`；report type 0 / group 6 `getAudioMicState` `0x80`、`setAudioMicState` `0x00`。
- HuanHid 读写方法、能力 `receiver_state`（UIFolder 含 HUAN）、服务层读原值→写→回读→失败恢复与活动日志；Tauri 命令与设置页两个开关；演示 mockBridge 同步。
- 真机 `huan-receiver-toggle-probe`：LCD/MIC 原值 true，true 幂等、false 回读、恢复 true 全部通过；最终恢复开启、活动配置 1、零警告。
- 验证：Rust 59 项、Playwright 77 项全部通过、0 控制台错误。报告：[V3_PHASE3G_REPORT.md](V3_PHASE3G_REPORT.md)。

### 阶段 3H（v0.10，已完成接收器图片元数据只读清单）

- 正确 usage-0 接收器接口 report type 0：图片数量 `group5 cmd0x07 data[2]`（声明1）；元数据 `cmd0x88 [0,index]`（声明11）→ `[?,index,size_u32,width_u16,height_u16,kind]`。
- 真机读到 2 张：#1 360×360 / 259200 字节 / 类型1；#2 224×224 / 76872 字节 / 类型4；只读，无图像上传/删除/像素读取。
- HuanHid `read_receiver_images` → 服务 → Tauri `cmd_read_receiver_images` → 设置页只读清单；mock 提供两条样例；Rust 59 项、Playwright 78 项通过。
- 报告：[V3_PHASE3H_REPORT.md](V3_PHASE3H_REPORT.md)。

### 阶段 3I（v0.11，已完成灯效按型号能力开放·离线演示）

- 官方 LightEffects 标签：1 频谱 / 2 波浪 / 4 常亮 / 5 呼吸 / 6 电量指示 / 0 关闭；目录中 HUAN [4,5]、YING [1,2,4,5]。
- Rust WheelLighting 允许格式层效果码；catalog::validate_profile_for_model 按型号门控（HUAN 模式1/2 拒绝；YING 模式2 演示可保存；YING 模式6 拒绝）；真实 HID 路径未改，仍 HUAN 4/5。
- 配置中心选项按 capabilities.lightEffects 生成，YING 演示可选波浪并保存回读，界面明确模式1/2仅离线预览；HUAN 仍只开常亮/呼吸/关闭。
- 验证：Rust 60 项、Playwright 81 项全部通过、0 控制台错误；未进行模式1/2真实 HID 写入或真机验证。
- 报告：[V3_PHASE3I_REPORT.md](V3_PHASE3I_REPORT.md)。

### 阶段 3J（v0.12，已完成接收器图片只读原始导出）

- 官方分块读取 report type0/group5/cmd0x88，data=[1,index,offset_u32_be]，声明 chunkLen+6，响应 chunk 从 payload[6..]；每块最多 51 字节。
- HuanHid::read_receiver_image、服务 export_receiver_images（写 dataDir/receiver-images/export-时间戳/image-index-kind.raw、校验字节数、活动日志）、Tauri cmd_export_receiver_images、设置页“导出原始备份”按钮与路径显示。
- 真机只读导出两张：259,200 字节 SHA-256 0a969d91…2cd662；76,872 字节 SHA-256 ac1d1e14…ac03706；耗时 219.8s + 65.3s；未写入/删除接收器。
- 验证：Rust 60 项、Playwright 82 项通过、0 控制台错误。报告：[V3_PHASE3J_REPORT.md](V3_PHASE3J_REPORT.md)。

### 阶段 3K（v0.13，已完成图片导出快速路径）

- `receiver_chunk_fast`：一次发送官方 cmd0x88 分块请求，1 ms 间隔最多 40 次轮询；核对响应 `[1,index,offset_u32_be]` 块头，失败回退慢速 `raw_read_with_type`。
- 真机导出耗时 #1 259,200 字节由 219.8s 降至 11.1s；#2 76,872 字节由 65.3s 降至 3.4s；合计≈285s→14.5s（≈19.7×），两份 SHA-256 与慢速基准完全一致。
- 无 UI/配置结构变更；Rust 60、Playwright 82 保持通过；发布 v0.13.0。报告：[V3_PHASE3K_REPORT.md](V3_PHASE3K_REPORT.md)。

### 阶段 3L（v0.14，已完成类型1图片本地 PNG 预览）

- 离线分析确认类型1为 big-endian RGB565、360×360、top-down（259200=360×360×2）。
- 新模块 receiver_image::encode_type1_png，png crate 写 RGB888 PNG；服务导出 kind1 同时写 image-index-kind.png 并返回 png_path；类型4仍 raw-only；UI 显示 raw + PNG 路径。
- 真机管线：image-1.png 205039 字节 SHA-256 26d71b2b…4c1e8，目视确认为清晰正确动漫插画；raw 哈希与 v0.13 基准一致；Rust 61项、Playwright 82项通过。报告：[V3_PHASE3L_REPORT.md](V3_PHASE3L_REPORT.md)。
- 阶段 3M（v0.15，新路线起点）：只对幻 HUAN 8K 承诺完整功能，其他型号保留适配接口，取消 1K 接收器目标。官方 32 字节图片编程包与真机主图原位重写（259,200 字节，8101 包约 19.1s，整包回读一致）；PNG→RGB565、写前备份、失败回滚服务与设置页接入；Rust 63、Playwright 83 通过。清空全部图片/第二张类型4恢复与 RF 配对尚未真机验证。报告：[V3_PHASE3M_REPORT.md](V3_PHASE3M_REPORT.md)。
- 阶段 3N（v0.16，RF 配对代码接入）：官方 getRFAddr/setRFAddr/writeMousePIDToDongle/defaultDevice4_7_02_c0/switchDongleType 顺序；双有线句柄前置检查，缺有线鼠标时不发写入；设置页 RF 配对入口与 mock；真实设备已验证前置拒绝，Rust 63、Playwright 85 通过。真实双有线写入/重启重连待验证。报告：[V3_PHASE3N_REPORT.md](V3_PHASE3N_REPORT.md)。
- 阶段 3O（v0.17，PNG 主图服务级真机验证）：鼠标重连后真实服务执行 PNG→RGB565、写前备份、真实写入8101包、整包回读；`readback_verified=true`，备份与原始 raw 逐字节一致，图片数保持2。真实回滚注入、清空全部/第二张类型4恢复、双有线 RF 配对仍待验证。报告：[V3_PHASE3O_REPORT.md](V3_PHASE3O_REPORT.md)。
- 阶段 3P（v0.17.1，双图同会话恢复）：program_receiver_images_raw 定位一次、逐张上传/排空、最后完成一次；真机两图 10,505 包 24.5s 原位重写，#1/#2 回读逐字节一致、数量2。setDeleteUsrImage 单次/带忙重试/先定位三种探测均未删除当前固件图片；清空未开放，图片完整。报告：[V3_PHASE3P_REPORT.md](V3_PHASE3P_REPORT.md)。
- 阶段 3Q（清空取证，不改版本）：清空命令应答成功 payload=[02]，完成状态 payload=[BE]，LCD/MIC 均 true；之后元数据仍2张，主图259200字节与原始备份逐字节一致，确认当前固件未擦除；未接入UI，未盲试更多写入。报告：[V3_PHASE3Q_REPORT.md](V3_PHASE3Q_REPORT.md)。
- 阶段 3R（v0.18.0，宏修饰键）：官方 bC 编码 opcode9/10 + 8 个修饰键掩码；Rust/TS/mock/UI 支持按下/松开修饰键，含 Ctrl+C 组合；真机空槽写入 `09 01 02 06 03 06 0A 01` 回读一致并清理；Rust64、Playwright87通过。报告：[V3_PHASE3R_REPORT.md](V3_PHASE3R_REPORT.md)。
- 阶段 3S（v0.19.0，全图备份恢复）：服务查找最近export原始备份→校验两图大小→保存当前两图pre-restore备份→同会话重写两图→逐张回读；失败尝试写回原图。真机服务级导出→恢复全部通过，两前备份文件存在；UI按钮+mock；Rust64、Playwright88通过。报告：[V3_PHASE3S_REPORT.md](V3_PHASE3S_REPORT.md)。

### 后续（进行中）

- 阶段 3 剩余：真实多灯区/多灯珠/多效果 HID 协议与真机验证（当前仅目录驱动离线演示）、宏回放实际物理触发验证、接收器 LCD 图片上传/删除/RF 配对、1K 接收器与多型号真机验证。接收器 LCD/麦克风布尔状态、图片元数据只读清单、官方升级入口桥接已完成，阶段 4 官方资源同步/安全合并另行推进。
- 阶段 4：官方更新合并通道（包采集、AST 能力差异、安全目录合并、锁文件/回退）与官方固件升级器桥接。
- 阶段 5：真实多型号 HID 适配、逐型号实机验证与 v2 全量发布。
