# Beast X V2 协议适配记录

## 已启用：基础鼠标设置

`catalog::find_by_key("beast-x-v2")` 与 `adapter_policy` 已登记 A857 有线、A856 接收器，平台 nRF54LM20。统一目录使用 64B 主 Feature；公共客户端和本地 LM20 raw 都明确它有独立于 512B 扩展通道的职责。

基础能力：3 配置、6 阶段、DPI 50..50000、七种公开回报率、配置名、DPI 灯色和按键重映射。普通配置与宏沿用统一新协议备份/回读/恢复边界。不会因为 V2 可配置就向它发送 HUAN 私有接收器图片命令。

## Round14：精确值编解码层

`crates/huan-core/src/beast_x_v2.rs` 独立实现公开 `WLmouseBeastXV2` 客户端的精确字节规则，不复制 AGPL 源码。当前不连接真实 HID 写入或界面，后续专属控件可直接调用并扩展。

| 项目 | Rust 接口 | 已固化规则 |
|---|---|---|
| 精确 LOD | `encode_lod_tenths` / `decode_lod_tenths` / `LodMode` | 以十分之一毫米计0.7..2.0：0.7..0.9=`87..89`，1.0=`01`，1.1..1.9=`11..19`，2.0=`02`。模式码 Standard=`3`、Precise=`11`，零与保留码不冒充有效读数。 |
| BHop 滚轮滤波 | `encode_bhop` / `decode_bhop` | Off/Both/Up/Down=`0/1/2/3`；4字节为`[dir,0,window_hi,window_lo]`；窗口0..750ms大端。读group0 `A4`、写`24`，profile前置。 |
| 传感器位置 | `encode_sensor_position` / `decode_sensor_position` | X/Y各−5..+5整数；线上`[y,x]`二补码，Y在前。group1读`95`、写`15`；全回包`[profile,y,x]`。 |
| 动态 DPI 曲线 | `encode_dynamic_dpi` / `decode_dynamic_dpi` | 1..12点，每点speed0..250大端16位，倍率按百分之一整数10..800即0.10..8.00。无效/截断回包拒绝，不能将残缺曲线写回设备。 |

### 写体与读回包不混用

动态DPI由公开实现暴露了真实协议差异：

- 写体（不含前置profile）是`[enabled,0,count,每点4字节...]`；
- 读回包是`[profile,enabled,0,0,0,count,每点4字节...]`。

公开测试先写体编码，再显式重建读回包来验证，因此编码器的第三字节count不可直接当读回包解析。Rust读解码按回包头严格检查，测试覆盖两者分离。公开客户端的曲线读请求声明长度较小而编码允许12点，实际不同固件能返回几点评测尚未动态确认；本轮仅固化字节层，不据此发送真实写入。

## Round15：接入真实 HID 适配层

`HuanHid` 现已有仅 V2 可调用的传输方法，全部先用 `require_beast_x_v2()` 检查握手型号，再校验 profile：

| 设置 | 读取 | 写入后确认 |
|---|---|---|
| 精确 LOD | `read_beast_x_v2_lod` group1 `88`，回复`[profile,height,mode]` | `write_beast_x_v2_lod` 经group1 `08`发送高度与模式，再读回精确比较 |
| BHop | `read_beast_x_v2_bhop` group0 `A4` | `write_beast_x_v2_bhop` 经group0 `24`，回读方向与窗口一致才成功 |
| 传感器位置 | `read_beast_x_v2_sensor_position` group1 `95` | `write_beast_x_v2_sensor_position` 经group1 `15`，读回X/Y精确一致 |
| 动态 DPI | `read_beast_x_v2_dynamic_dpi` group1 `9A` | `write_beast_x_v2_dynamic_dpi` 经group1 `1A`，回读enabled、点数与每个speed/倍率完全一致 |

读接口将设备明确返回的`A3`保留为`None`/不可用；通信错误向上抛出；格式无效、截断、越界返回数据错误，不伪装成空值。写入使用统一exchange严格匹配group/command、重试和超时，再等待并回读；不一致返回`Verification`，调用方不得报告成功。

**V2响应状态兼容**：公开生产客户端和官方网页资料说明WLMouse V2除`A1`外也使用`02`作为成功状态。`protocol::parse_response_beast_x_v2`仅在`HuanHid.model_key=="beast-x-v2"`时采用，支持raw首字节02及前导报告ID0后的02；HUAN与其它型号继续严格只认`A1`，接收器图片事务不受影响。单测验证了02只在V2解析成功、A3仍不可用、命令错配仍拒绝以及严格解析器不退化。

这些HID方法目前尚未被Service/Tauri命令/UI调用；本机无V2，未发送任何V2命令，不能宣称为真机通过。下一层需要建立备份、快照字段与简洁的专属控制区，不能绕过Service直接从前端调用Rust传输方法。

## Round16：修正基础保存路径并固化完整请求帧

1. **V2 50000 DPI实际可达**：此前通用 `validate_and_normalize` 先以30000拒绝，导致目录虽声明50000、真实保存却先报错。现分离 `DPI_PROTOCOL_MAX=50000` 与默认UI上限 `DPI_MAX=30000`：通用层允许协议可达上限，`validate_profile_for_model` 再执行各型号真实上限。新增测试证明V2接受50000、50050拒绝、BEAST X仍以型号上限26000拒绝。
2. **V2粗调LOD正确携带模式字节**：统一配置写路径在V2改LOD时现在发送group1 `08` 的`[profile,height,Standard=3]`；不改LOD时不会重写模式，因此不会把此前读出的Precise意外改掉。精确高度/模式仍由V2专属方法负责。
3. **完整请求帧已单测**：新增 `lod_write_payload`、`bhop_write_payload`、`sensor_position_write_payload`、`dynamic_dpi_write_payload`，HuanHid方法复用它们。覆盖profile前置、三字节LOD、五字节BHop、Y-X有符号位置、动态DPI `[profile,enabled,0,count,...]` 与非法profile拒绝，避免传输层手工拼装偏移出错。

Rust核心测试现为107项（原总数加2组新测试）；其它目录型号仍由各自型号上限约束。

## Round17：进入配置快照、备份与专属界面

- `ProfileSettings.beastXv2` 是可选扩展快照，仅握手V2的完整读取成功时填充；其它型号与旧本地配置保持`None/null`，不会产生扩展写入。JSON沿用camelCase，旧备份无需迁移。
- `read_profile` 在V2上额外读取精确LOD、BHop、传感器位置和动态DPI；返回不完整/异常则保留`None`并产生警告，不以猜测的默认值写回。
- 后端 `validate_and_normalize` 对所有扩展范围严格验证；`validate_profile_for_model` 对非V2携带扩展快照直接拒绝。`semantically_equal` 与变更字段识别包含扩展；备份会随完整配置保存扩展值。
- 写配置差异时，V2扩展快照拥有精确LOD写入，避免基础粗调再覆盖；仅变化项执行对应传输方法，各自写后回读。扩展变化禁走快速路径，改走已有写前自动备份、完整diff、回读与恢复备份流程。恢复备份会验证并恢复扩展字段。
- 前端类型加入可选 `beastXv2`；配置编辑器只在真实快照存在时显示简洁“BEAST X V2 专属”卡片：精确高度/标准或精准模式、BHop方向与窗口、传感器X/Y、动态DPI开关（曲线点数只读显示，本期不提供点编辑）。无大段说明，不向非V2显示。
- DPI前端校验使用当前型号 `capabilities.dpiMax`，不再固定30000，因此V2 50000真实可保存；其它型号仍按各自上限。

**验证边界**：新增序列化、范围拒错、非V2拒绝及完整HUAN/核心回归。未接V2实体，因此真实读取响应、设备保存一致性与备份恢复尚未在V2硬件验收；HUAN不执行任何扩展读取或写入。

## Round18：V2专属界面渲染与Mock往返验证

- Mock补充V2能力与严格校验：DPI通用输入可到50000，再由型号上限约束；V2扩展逐项校验LOD、BHop、传感器位置、动态DPI，非V2携带扩展会拒绝；语义相等包含扩展，备份沿用完整快照。
- 仅测试脚本设置`globalThis.__WLHUB_V2_DEMO__`时，Mock额外加入第四台V2演示设备；正常启动仍只有原三台，不改变普通演示及主UI测试。
- 新 `scripts/ui-beast-x-v2-check.mjs` 用真实浏览器Mock完成 **7/7**：专属卡仅V2出现、初始值正确呈现、无重复说明小字、标准模式及两个开关修改走自动保存、切回HUAN时卡片消失、再切回V2修改保留、无console/pageerror。截图 `screenshots/ui-beast-x-v2/v2-settings.png` 与 `v2-settings-edited.png` 经目视检查：卡内只有控件和值，无教学段；关闭BHop后相应控件隐藏，动态DPI开关和点数清晰。
- 主UI **141/141**、接收器专项 **12/12** 在未注入V2夹具时继续通过。该证据是Mock界面与状态往返验证，不是V2真实HID写入验证。

## Round19：动态DPI曲线点编辑补齐

- 新 `BeastXv2CurveDialog` 使用现有Modal/Button视觉，不增加卡片小字。专属卡保留开关与当前点数，“编辑曲线 · N 个速度点”打开紧凑速度/倍率两列表格。
- 支持1..12点、添加/删除、整数速度0..250、倍率0.10..8.00最多两位小数；弹窗内校验并阻止越界应用，取消不改变配置。点以现有`ratioHundredths`整数提交，不引入浮点协议舍入。
- 提交后只更新draft中的`beastXv2.dynamicDpi.points`，沿用Mock/真实路径自动保存、版本diff、回写及回读确认。Round17“点数只读显示”由本期替代。

浏览器Mock专项扩至 **12/12**：三初始点/两位小数呈现、越界速度阻止应用、编辑第三点至250/8.00、添加第四点后删除、提交自动保存、切换设备再返回后仍为3点且第三点250/8.00；弹窗关闭不自动写入。新增目视归档 `screenshots/ui-beast-x-v2/v2-curve-dialog.png`，弹窗过渡完成后实心、不重叠，只有必要的列名和操作。主UI141/141继续通过，无console/pageerror。真实V2硬件仍未实测。

## Round20：跨语言字段契约与旧数据兼容验证

新增Rust持久化回归测试发现并修复了真实接口契约问题：普通`rename_all="camelCase"`会把`beast_x_v2`序列化为`beastXV2`，而前端类型一直读取`beastXv2`。现用显式`rename="beastXv2"`锁定该键名；否则真实设备带扩展的快照到前端时将无法显示。

- 旧配置/备份完全缺少扩展字段时反序列化为`None`，与默认非扩展配置语义相等；普通型号序列化明确为`beastXv2:null`。
- 带扩展V2配置经JSON往返保持完整，语义差异能识别扩展有无、BHop方向或动态DPI倍率变化；非法倍率801被归一化校验拒绝。
- Rust全工作区 **111 passed / 0 failed**，41测试目标，无警告；typecheck/build通过。
- 重新构建的实体HUAN A863探针实测固件0.1.1.4、3档、0警告；原始序列化JSON精确包含`"beastXv2": null`，不存在错误大小写变体。旧HUAN配置未被扩展污染。

## Round21：V2读取请求按公开客户端逐字段对齐

公开V2客户端的多数profile GET只发送`[profile]`，并把期望返回长度写入请求声明字节；此前的通用HUAN读取路径部分命令带尾随零参数、未设置该长度。这些差异未必导致宽容固件失败，但不适合作为已启用V2的真实读取路径。

`HuanHid`现在按握手型号分流，仅V2改用公开客户端的精确读取帧：

| 字段 | 命令 | V2请求/声明返回长度 |
|---|---|---|
| 活动配置/配置数量 | group0 `85` / `86` | 无参数，声明1 |
| DPI阶段列表 | group1 `81` | `[profile]`，声明10 |
| 活动DPI阶段 | group1 `82` | `[profile]`，声明2 |
| 独立XY | group1 `8D` | `[profile]`，声明2 |
| 回报率 | group1 `80` | `[profile]`，声明2 |
| LOD（通用读取） | group1 `88` | `[profile]`，声明3；精确值仍使用专属解码 |
| 消抖 | group0 `88` | `[profile]`，声明2 |
| 休眠 | group0 `87` | `[profile]`，声明3 |
| 角度调整 | group1 `94` | `[profile]`，声明2 |
| 角度/移动同步/高速/波纹/极速配置布尔项 | 各现用group | V2只送首参数profile，声明2，保留原响应字段验证 |

标准写入命令的参数字节原本已匹配公开实现；专属BHop/位置/动态DPI/LOD继续由各自已验证payload构造器发送。非V2不进入任何新分支，保持HUAN真实设备路径。

**验证**：Rust全工作区111项通过、all-targets无警告；新构建实体HUAN探针仍为fw0.1.1.4/3档/0警告/扩展null。无V2实体，本节是公开客户端帧形状对齐与回归，不是V2硬件收包成功声明。

## Round23：公开读取帧推广至所有非HUAN目录型号

Round21只给V2使用公开客户端的精确`[profile]`与声明长度；但OpenMouse生产客户端的同一规则覆盖其它新一代WLMouse型号。为使远程测试者手中的YING、Beast G Mini等按公开协议路径读取，`HuanHid::uses_public_profile_framing()`现对握手后所有`model_key != "huan"`生效，包括官方目录其它11款与V2。

- 活动配置/数量、DPI阶段/活动阶段、XY、回报率、LOD、消抖、休眠、角度调整与布尔项使用公开客户端的请求参数/声明长度。
- 非HUAN的普通配置响应接受公开实现列明的`A1/02`成功状态；A3仍不可用、错命令仍拒绝。
- HUAN保持已验证旧路径与严格A1；V2扩展读写、HUAN私有接收器图片事务不变。
- Rust111项、全目标无警告；实体HUAN探针仍fw0.1.1.4/3档/0警告。非HUAN真实硬件表现等待测试者记录，不冒称已实测。

## Round24：512B屏幕只读帧基础

新增 `beast_x_v2_screen.rs`，仅实现独立、可单测的512B扩展屏幕只读帧层，**未打开HID、未上传/删除图片、未改屏幕设置或UI，也未重新打包测试者EXE**：

- 帧头：target接收器0、page5、512字节Feature逻辑载荷、host前缀Report ID0；声明返回长度独立于参数长度（流式图片读取使用`0xFF`）。
- 严格解析：接受公开实现的`A1`与`02`成功；A2明确Unsupported，A0/A3保留NotReady，不伪装成成功空数据；错page/错command拒绝，状态检查不与数据内容混淆。
- 只读常量与解码：屏幕开关`86`、默认屏`8A`（mouse-stats/usb-monitor/media仅接受1..3）、双击`8C`只接受0/1；登记图片数量`07`与chunk `88`的公开形态。屏幕320×170、最多6槽、总预算13MiB、512通道读取chunk496字节等将用作后续适配约束。
- 4组新测试覆盖512帧头/边界、`A1/02`、前缀零、错命令/页、A2/A0/A3、枚举越界、流式`0xFF`返回长度；不将隐藏未知枚举静默映射成默认。

**边界**：本轮纯字节与解析层，512单独HID sibling的实际打开、设备生产回包、库存图片读取/显示、上传和恢复均未接产品；`wl-dongle-media`的自制cmd20不属于本层。测试者用R23包保持上一轮构建不变。

Rust全工作区本轮 **115 passed / 0 failed**、all-targets无警告；HUAN真实通道未改。

## Round25：512B屏幕库存解析与边界

在只读帧层新增公开客户端的库存解析，仍未打开新HID、未执行真实读取/写入：

- `decode_image_count`：group5 `07`，读取回复data[1]；0/FF为空，防御迭代上限8，并保留目录设计最多6槽与公开客户端观察上限的区别，不把20静默当20张。
- `decode_image_header`：`88 [0,slot]`返回大端总字节数、宽高、格式。只接受320×170、非零且不超过13MiB，以及公开枚举RGB565=`1`/PNG=`2`/JPEG=`3`/GIF=`4`；未知格式不默认当RGB565。
- `chunk_count_for_size`：按512通道496字节或64回退51字节计算完整块数；零/超总预算拒绝。
- `extract_chunk_payload`：只取chunk回复前6字节之后的规定长度，检查通道最大块、声明流式FF/64 fallback、非零长度与截断。

新增2组库存测试，Rust全工作区 **117 passed / 0 failed**、all-targets无警告、diff-check通过。仍是纯协议基础：没有图片上传、删除、展示、HID sibling选择或产品UI调用，不将自定义MH2435固件协议混入；R23测试者包未改变。

## 仍待适配

- V2扩展在真实硬件的实测校准，以及512B屏幕。
- 512B扩展Feature屏幕：通道与PTC SPIM路径到RAM已静态恢复，图片命令、stock格式与显示状态仍需独立协议适配；自制屏幕固件命令不混入。
- 其它公开实现与本地固件差异须回到实际响应/公开测试逐项核对。模块测试只证明精确值编解码和拒绝异常输入，不代表真实V2已执行写入。
