# 由刃 PONG ZERO（原厂 / SUPER）适配说明

状态：**v0.9.14 正式发布；在 v0.9.12 项目所有者整套真机测试通过的基础上**，v0.9.10 修复隐藏启动后台监控与万灵断电刷新阻塞，v0.9.11 修复切页/隐藏后返回由刃页面读取失败，v0.9.12 优化配置切换为点击即乐观显示目标标签并修复 SUPER 接收器切换后短暂 0xA4 导致的回读误报，v0.9.13 新增每设备默认配置、由刃确认即返回与页面占用暂挂，v0.9.14 补齐自动切换页快速开关、弹窗与提示的退出动画（2027-01-02）。`release/` 与 GitHub Release `v0.9.14` 提供正式单文件 exe、NSIS 安装器与便携 ZIP，旧版 `release/` 产物收于 `release/archive/`。  
基线：v0.9.8；v0.9.9 为首次由刃正式发布，v0.9.10–v0.9.14 为运行态/界面补丁发布，`tag v0.9.14` 对应发布提交。

上游项目：[Nuitfanee/superoyrein](https://github.com/Nuitfanee/superoyrein) · [上游 Releases](https://github.com/Nuitfanee/superoyrein/releases) · [上游云端下载](https://wwbwg.lanzouv.com/b0szcm9he)（提取码 `1234`）。本项目 GitHub 首页与本说明均明确链接上游；固件、升级器与刷写程序不随本项目分发。

## 1. 适配范围

- 新增由刃 PONG ZERO 设备类型（原厂与 SUPER 共用这套本地适配层），设备标识为 `oyrein-pong-zero`。
- 通过内嵌的超级由刃（SuperOyrein）原站页面提供配置界面；项目没有另写一套替代 UI。
- 新增只读探测、板载配置 1..3 的手动切换入口，以及按前台应用自动切换/恢复的逻辑。
- 不打包、不刷写固件；原站页面的 GitHub / 发布页 / 云盘下载入口在系统浏览器打开，不由本应用下载或刷写，固件升级验证不在本次范围。
- 这次适配不改变万灵、赛洛斯 V6S 和接收器图片的既有能力边界。V6S 的自动切换仍走既有 legacy 路径，本版不宣称 V6S 已迁移到共用自动控制器。

## 2. 模块与数据流

| 位置 | 作用 |
|---|---|
| `crates/huan-core/src/oyrein.rs` | HID 接口枚举、Windows Feature Report 读写、PONG 帧编解码、0x85/0x05/0x83/0x86 命令、错误分类、协议单元测试 |
| `crates/huan-core/src/oyrein_session.rs` | `OyreinManager`：唯一 HID 持有者、可访问性状态、桥接租约、手动 epoch、设备信息投影 |
| `crates/huan-core/src/external_auto.rs` | 外部鼠标的规则匹配、防抖、失败退避、原槽恢复、状态投影；由刃自动路径使用，V6S 暂未迁移 |
| `crates/huan-core/src/service.rs` | 将 Oyrein 接入 `HubService`、场景规则校验、手动/自动切换、活动日志、演示模式隔离 |
| `src-tauri/src/lib.rs` | Tauri 命令：`cmd_oyrein_interfaces/open/close/send/receive`，以及按既有 `cmd_switch_profile` 分流设备类型 |
| `public/oyrein/` | 上游原站构建资源、同源桥 `bridge.js`、`UPSTREAM.sha256` 来源校验清单 |
| `src/components/OyreinProviderPage.tsx` | 父壳中的 iframe 宿主、同源 `postMessage` 校验、接口选择模态 |
| `src/styles/oyrein-provider.css` | 最小宿主布局；原站页自己的主题、字体和交互保持不变 |
| `src/App.tsx`、`src/pages/AutoPage.tsx`、`src/components/RuleDialog.tsx` | 由刃卡片、自动切换侧栏 1..3 手动入口、规则目标只暴露板载 1..3 |

数据流：

1. 父壳只在设备页可见时挂载原站 iframe；iframe 加载 `/oyrein/index.html`。
2. `bridge.js` 在嵌入模式下接管 `navigator.hid`，通过同源 `postMessage` 向父壳发 RPC。
3. 父壳只接受来自该 iframe、同源、符合消息形状的请求，并只转发白名单内的 5 个 Tauri 命令；双接口时通过模态选择一项，返回所选接口 id。
4. 所有请求最终进入 `OyreinManager` 的唯一 HID 通道，原站页面、自动控制器和 Hub 手动按钮不会各有独立句柄。

### 2.1 原站资源来源与改动

- 上游：[Nuitfanee/superoyrein](https://github.com/Nuitfanee/superoyrein)，pin `0b192df3db7f2c8548a6e502ab42ba90ac0dad0d`，MIT，`Copyright (c) 2026 Nuitfanee`。
- 上游原始文件、校验与逐文件清单见 `public/oyrein/UPSTREAM.sha256`。
- 打包进 `public/oyrein` 的改动仅限于：资源和样式中的 `/assets/` 前缀改为 `/oyrein/assets/`；加入经典脚本 `bridge.js` 及启动等待友好处理；HID 管理器在嵌入模式下指向本地桥。原站业务状态机、协议逻辑和页面结构未重写。
- 许可和声明副本 `LICENSE-SuperOyrein-MIT.txt`、`NOTICE-SuperOyrein.md` 随 `release/`、便携 ZIP 与 `release/Super-WLHUB-portable/` 分发，并已补充到 `THIRD-PARTY-NOTICES.md`。

## 3. HID 传输与协议修复

### 3.1 Windows Feature Report 控制码

之前使用的控制码把 HID 功能号写成了 `0x191/0x192`，Windows HID 类驱动立即返回 `ERROR_INVALID_FUNCTION`，导致真实设备似乎“枚举到但永远读不到”。现在按 Windows SDK `hidclass.h` 使用功能号 100：

- `IOCTL_HID_SET_FEATURE = (0xB << 16) | (100 << 2) | 1 = 0xB0191`
- `IOCTL_HID_GET_FEATURE = (0xB << 16) | (100 << 2) | 2 = 0xB0192`

### 3.2 Feature Report 应答帧

- 设备报告为 64 字节、report id 0；协议载荷从索引 1 开始。
- 实测 Windows 类驱动在 65/66 字节缓冲区读取时返回 count 64，且 `buf[0] == 0`，有效 64 字节载荷位于 `buf[1..65]`。
- `parse_feature_reply` 在 `read >= 64 && buf[0] == 0` 时取 `buf[1..65]`；另保留 `read == 64 && buf[0] != 0` 的回退分支，避免把 count 或首字节误当载荷偏移。
- 回归测试：`feature_reply_framing_matches_the_observed_windows_class_behaviour`。

### 3.3 命令与超时

| 命令（group 0） | 请求 | 应答 | 用途 |
|---|---|---|---|
| `0x85` | 目标端点 + 命令 | 1 字节槽位 1..3 | 读取当前板载配置 |
| `0x05` | 目标端点 + 槽位 1..3 | `A0` pending 可重复；ack 接受 `A1/0x05/slot` 直接回显或 `A1/0x85/slot`；随后独立读 `0x85` | 切换板载配置；仅发送一次 SET |
| `0x81` | 本地端 target 0 + length 16 | 4 字节生产版本 + PID（接收器 7 字节含状态尾字节；鼠标 6 字节） | 读取鼠标/接收器自身固件版本；Unsupported/Invalid 时不阻断在线并缓存该接口“版本不可用”，显式刷新或换接口再试 |
| `0x86` | 目标端点 + 命令 | 1 字节容量 1..3 | 读取设备声明的板载配置数量 |

读取使用有界的 Feature GET；读取超时不会发送额外 SET。`0x85`、`0x81`、`0x86` 的轮询在等待 pending/stale 应答时只重读；`0x05` 写请求只发送一次，随后等待被 pin 前端 `Ql` 认可的关联 ack（SET 直接回显 `A1/0/0x05/slot` 或特殊 `A1/0/0x85/slot`），再用一次独立 `0x85` 读回确认。回读不一致或超时归为 `Unconfirmed`，不会自动重发同一应用上的写请求。

### 3.3.1 2026-12-31 用户真机反馈后的修复

- **切换慢且先报错、稍后又成功**：活动记录显示手动切换到配置 3/1/3 均在约 1.5 s 后报“切换应答未到达”，但稍后轮询看到的实际配置已经改变。只读抓帧显示 SUPER 0.4.11 接收器对 `0x05` 的应答为 `a0 00 02 01 00 05 02 ...`（pending），约 51 ms 后是 `a1 00 02 01 00 05 02 ...`（SET 直接回显），随后重复 `A1/0x05/slot`；设备真实完成了切换，旧实现只认 `A1/0x85/slot` 才导致超时报错。现已按 pin 前端 `Ql` 语义同时接受两种 ack（长度必须为 1、同一端点/槽位），仍坚持一次 SET + 一次独立回读；桥接租约的手动接管检测也同步接受两种 ack。
- **固件版本显示 `—`**：`product_version_request_for` 原先用 `endpoint.target()`；对接收器而言 target 2 是转发给鼠标的版本（6 字节、PID `0x0085`），却被当作接收器自身 7 字节 `0x0086` 应答校验。pin 前端 `jl` 使用 target 0 读本地端点版本。现在请求固定 target 0；真机 SUPER 0.4.11 接收器只读返回 `a1 00 00 07 00 81 00 00 04 0b 00 86 01 ...`，解析为 `0.0.4.11`，鼠标自身生产版本 `0.0.0.7` 仍由 target 2 `0x81` 读取；不把该版本字节与 `0x83` 电量应答混用。
- **原厂无线模式下功能正常但版本读不到**：与上一条同根因；原厂接收器的本地版本同样在 target 0 上，旧 target 2 请求返回的是未绑定鼠标或鼠标版本，长度/PID 不匹配后显示 `—`。现在使用本地 target 0 后不再重复每 900 ms 无效请求：版本读取失败（Unsupported/Invalid）时记录该接口“固件不可用”，直到接口改变或用户显式刷新再尝试；在线功能不因此被阻断。
- **SUPER 模式无线接收器 hub 读不到 / 原站显示读取失败**：原站页面每次请求/接收有 10 s 窗口，且一次交换的写与读之间可能超过旧后台 `probe()` 的 300 ms 静默阈值；旧后台 probe 在页面可见时插入读请求，会抢走页面应答，页面显示“读取失败”。现在父壳在由刃页进入可见状态时立即通过 `cmd_oyrein_page_active(active)` 通知 Rust；页面可见时后台 `probe()` 与自动/手动 typed 路径都让出 HID 通道（返回缓存或 Busy），不再抢数据；离开页面/切到自动切换页立即释放门控。真机复现时的同一硬件在原站页面内能进入 SUPER 模式并正确读取按键映射与配置，问题位于 Hub 内部轮询与页面交换并发（也解释了用户截图中同一时刻 Hub 报读取失败但原站可用）。父壳通知不再等待 iframe ready，消除初始加载时的竞争窗口。

### 3.4 端点与当前测试设备

- 原厂/SUPER 共用 `VID 0x373E`；当前代码识别的配置接口为 `PID 0x0085`（USB 有线）与 `PID 0x0086`（2.4 GHz 接收器）。只枚举 Feature report 0、64 字节的配置集合，不暴露普通键鼠输入集合。
- 同时枚举到两个接口时优先有线鼠标。
- 真机只读记录：
  - 早期连接 USB 有线 `373e:0085`：`Online/Mouse`，活动配置 1，固件 `0.0.0.7`，电量 100%；原站页面成功读取按键映射与配置页。
  - 2026-12-31 15:20 接收器 `373e:0086`（SUPER 0.4.11）：只读探测 `active_profile=1`、`profile_count=3`；本地 target 0 的 `0x81` 返回 `0.0.4.11`；绑定 `0x8B` 显示已绑定鼠标 `373e:0085`；SUPER 扩展 GET 读得鼠标 `0.0.4.2`、接收器 `0.0.4.2`，不支持能力时不会阻断。此阶段前一轮固件字段为空是 target 选择错误。
   - 2026-12-31 15:20 切换 SET 抓帧（接收器 target 2）：第一次写槽 2 的第 0 帧为 `A0` pending，第 1 帧起为 `A1/0x05/02` 回显；停止后独立 `read_active` 返回 `Ok(2)`；随后单次 SET 槽 1 并独立回读 `Ok(1)` 恢复。该次临时诊断脚本仅执行上述两次单次 SET+恢复，随后删除；日志位于 `oyrein-artifacts/evidence/native/`：`switch-timing-probe-1.log`、`receiver-super-readonly-diagnostic-2.log`、`local-firmware-probe.log`（只读 target 0 版本）。
   - 2026-12-31 15:59 测试候选在真实 Tauri 启动：当真实接收器处于“尚未绑定由刃鼠标”（NotLinked）时，由刃卡片仍显示，选中时给出真实错误“接收器尚未绑定由刃鼠标”，没有伪造在线设备。这是因为用户此刻在切换/充电鼠标导致绑定暂不可用，不是固件版本读取失败；此前已绑定的 2.4 GHz 与有线 100% 状态截图仍保留。
   - 2026-12-31 18:25 用户在日常数据目录中启动测试候选，并由原站页面成功手动切换配置 `2 → 1 → 2 → 1 → 3`（活动记录 `10:25:55Z`–`10:26:17Z`）；这属于原站页面发起的真实手动切换，不等同于 Hub 自动切换或最终正式 exe 的完整 UI 写入结算。正式 exe 由同一源码在 18:30 以 `--bundles nsis` 重新构建（`tauri.conf.json` 正式版描述变更），本适配层代码与测试候选一致。

## 4. 状态与错误语义

- 枚举不到任何接口才是 `Absent`；枚举到了但第一次读取超时，现在显示为 `Unreachable` 并带上具体错误，而不是静默显示“未连接且无错误”。
- 在线状态下单次探测失败不立即闪烁离线；连续两次失败才进入 `Unreachable`，保留实际枚举到的接口身份并把 `active_profile` 置空。
- 接口身份变化、变为 `Absent` 时清除旧的固件和容量缓存；恢复在线时重新读取所需字段。设备报告的容量进入 `OyreinSnapshot.profile_count`，并投影到 `DeviceInfo.profile_count`；读写边界仍严格为 1..3。
- 原站页脚 `01 / 04`（标准模式）或 `01 / 05`（SUPER 模式，多一个 SUPER 导航页）计的是导航页数 `T.pages`，不是板载配置槽位数；`profileCount()` 的 `0x86` 真机返回值为 3，界面配置选择值也仍是 1..3。不要把页脚分页数字当作容量依据。
- 逐帧抓取确认 `0x81` target 0 是端点自身版本；target 2 为转发的鼠标版本。`0x83` 为 battery（`[charge, percent]`），不是 `0x81` 的替代项。

## 5. 单 HID 所有权与自动切换

- `OyreinManager` 持有一个 `gate`（唯一打开句柄）与一个 `BridgeLease`（桥接会话）；同一时刻只允许一个桥接 token。新增 `page_active` 门控：嵌入页出现在设备/配置页期间（由 `OyreinProviderPage` 的 `active` 通过 `cmd_oyrein_page_active` 立即上报），后台 `probe()` 不发任何 HID 请求，自动/manual typed 路径（`read_active`、`switch_active`）返回 `Busy`，不会读走页面等待中的 ack；页面隐藏时门控立刻解除，后台下次轮询恢复。这样页面自己的 10 s 交换窗口可以跨越本 app 的短轮询周期。
- 页面离开/隐藏时父壳发送 `active:false`，桥返回 `hasFocus=false` 且 `getDevices()` 为空；恢复同一页面不重建 iframe。页面、后台轮询、自动控制器共享同一 manager。
- 自动控制使用 `external_auto::evaluate`：只在规则命中或需要恢复时读取设备；候选应用需经过设置的 `debounce_ms`；首次自动切换记录原槽，离开应用、自动开关关闭或回到自身时尝试恢复；失败记录活动并按 3 秒窗口退避。
- 手动切换（Hub 或原站页面）会推进手动 epoch 并采用新的基线。手动写入 `Unconfirmed` 时保留当前应用基线、不自动重发；后续独立读取成功后，把读到的真实槽位作为观察结果；同一应用不自动改写。
- 由刃规则与场景持久化只接受板载 `onboard:1..3` 或 `keep`；本地软件配置不适用于由刃，规则下拉不提供本地槽或第 4 槽。
- 原站桥 `cmd_oyrein_receive` 的超时返回全零 64 字节帧（与 WebHID pending 轮询语义一致），不等同于硬件失败；没有用假数据冒充真实设备读取。演示模式下真实由刃 HID 通道被禁用，且不会把模拟数据伪装成外部真实设备卡片。
- **外部链接**：原站 GitHub 项目/发布/更新说明链接（`target="_blank"`）由 `bridge.js` 捕获，通过同源 RPC `open-external` 交给 Rust `cmd_oyrein_open_external` 以 Windows 系统默认浏览器打开，不在 WebView 里新开窗口。云盘下载用同一通道：`bridge.js` 在嵌入模式中阻止该 anchor 的默认导航，按原站 UX 复制提取码 `1234` 到系统剪贴板并显示与页面语言对应的原文提示（中文“云盘提取码 1234 已复制到剪贴板。”；英文“Access code 1234 was copied to your clipboard.”），然后调用系统浏览器打开 `https://wwbwg.lanzouv.com/b0szcm9he`；若剪贴板失败，则显示原文错误提示且不打开。Rust 命令只放行 `github.com`、`api.github.com`、`wwbwg.lanzouv.com` 的 HTTPS URL，拒绝引号/空白/控制字符；不下载、不执行任何固件文件。父壳仍保留白名单命令校验。Tauri 主窗口改由 `WebviewWindowBuilder::from_config` 创建并带 top-level `on_navigation`：任何非本地 https 顶层导航被取消并转交系统浏览器，避免误导航。

### 5.1 v0.9.10 原生窗口可见性与有界 HID 修复

- 原生窗口可见性由 Tauri 在启动隐藏/最小化/托盘隐藏/恢复时同步到 `OyreinManager`，页面活动门控为 React `active` 与原生窗口可见的合取；隐藏时让出通道，后台 `probe()` 不再被隐藏 iframe 锁死（v0.9.11 起隐藏只让出通道并保留存活 iframe 的桥接 token，见 §5.2）。
- 万灵 `HuanHid` 在 Windows 改用 600 ms 有界 `OVERLAPPED DeviceIoControl` Feature Report 读写（超时后 `CancelIoEx` 并按有界窗口排空），避免 `hidapi` 无限等待导致 `hid_lock` 永久占用、自动切换页仍显示在线与刷新转圈。
- 自动切换页按 `sleeping` 显示“休眠或离线”；详见 `docs/RELEASE_NOTES_v0.9.10.md`。

### 5.2 v0.9.11 桥接租约生命周期修复

- 修复 v0.9.10 回归：`set_page_active(false)` 与 `set_window_visible(false)` 不再 `lease.take()` + `cancel`。切到自动切换页或其他 WLHUB 页、最小化/托盘隐藏时，iframe 仍挂载且超级由刃会话仍打开，只让出 HID 通道（有效门控为假）并保留桥接 token；后台 `probe()` / `read_active()` / `switch_active()` 按租约静默窗口接管。返回设备/配置页后后台再次让出，原站用同一 token 在 `focus` 时重新探测成功，不再“读取失败”，自动切换在页面让出通道（自动切换页、其他非由刃页、窗口隐藏/最小化/托盘隐藏）后恢复。
- 新增 `cmd_oyrein_page_reset`（`HubService::oyrein_reset_page_session` → `OyreinManager::disconnect_bridge`）：仅 `OyreinProviderPage` 真正卸载/重新挂载或演示隔离时撤销旧租约，避免新 iframe 的 `cmd_oyrein_open` 被旧 token 以 `Busy` 拒绝；`OyreinProviderPage` 在 mount/unmount 调用，UI 假宿主同步支持。`bridge_open` 的“同一时刻仅一个会话”约束不变。
- 设计边界不变：设备/配置页（超级由刃原站页面）可见时后台状态探测与自动切换让出 HID（缓存 / `Busy`）；切到自动切换页、其他非由刃页、窗口隐藏/最小化/托盘隐藏后自动切换接管；返回可见页面后再次让出。v0.9.10 的隐藏启动与万灵有界 Feature I/O 修复保留。
- 回归：`cargo test --workspace --offline` **197 passed / 0 failed / 3 ignored**（新增 view-switch token 保留与自动切换接管、隐藏窗口租约保留、iframe 实例 reset、服务层用户路径）；UI 21/21、bridge 18/18、V6S guard 通过。详见 `docs/RELEASE_NOTES_v0.9.11.md`。

### 5.3 v0.9.12 配置切换即时标签与切换后回读稳定窗口

- **超级由刃页面切换体验**：原站 `Ld.switchProfile` 的本地补丁（见 `public/oyrein/LOCAL_PATCHES.md`；`UPSTREAM.sha256` 已更新分发文件哈希）只在 `run("切换中", ...)` 的既有 `busy` 门控内调整 UI 顺序：进入切换后先把 `this.draft.id` 设为目标槽位并 `update()`（页脚配置选择器立即显示目标）；随后仍执行原有的 `native.setProfile(e)`（SET + ack + 0x85 回读）与完整 `load(t,false,this.device)`。若 SET/加载失败、提前返回或 `draft` 未替换，`finally` 把 `draft.id` 恢复为当前 `device.profile.id` 并 `update()`。协议报文、读取范围/顺序、`transaction` 的 `profileChanged`/`needsProfileRead`/`profileRevision`、SUPER 读写确认回读和 `blocked`/`busy` 门控均未改动；完整 `load()` 完成前编辑/SUPER 写入保持被阻止，不会用旧配置数据写入新激活配置。
- **Hub 手动/自动切换误报修复（真机 SUPER 0.4.11 接收器抓帧）**：接收器在 SET `0x05` 回显被接受后，约 0.4–0.5 秒内立即发来的 `0x85` 回读会返回 `0xA4`（NotLinked，尚未恢复），期间设备已实际切换；约 0.5 秒后读取返回 `0xA1` 与新槽位。`oyrein.rs::read_active_profile_after_switch` 将此过渡期 `NotLinked` 视为未就绪并继续轮询（40 次，每次 50ms；第 10/19/28 次重发 `0x85` 读请求，从不重发 SET），其他协议错误立即失败，窗口耗尽按回读超时报告。`oyrein_session.rs` 桥接层新增 `BRIDGE_SWITCH_SETTLE = 1.2s`：仅对桥观察到 SET ack 后、仍处于 pending 读回读（0x85）的回复屏蔽过渡 `0xA4`（页面继续轮询；窗口内至多每 350ms 重发一次读请求），窗口外原样交还页面。真机日志：修复前 42ms 报“切换后回读结果无效”，修复后 553.8ms 返回成功并成功恢复原槽，全程仅发送一次 SET。
- **验证**：`cargo test --workspace --offline` **200 passed / 0 failed / 3 ignored**（新增 `switch_readback_tolerates_transitional_not_linked_after_set_echo`、`switch_readback_gives_up_after_the_bounded_settling_window`、`bridge_readback_shields_transitional_not_linked_after_switch_ack`）；UI fixture **22/22**（新增原站配置切换乐观标签与 busy/inert 门控回归，15ms 假 HID 延迟下标签 ~80ms、完整加载 ~2344ms）；bridge 18/18、V6S guard、typecheck/build 通过。详见 `docs/RELEASE_NOTES_v0.9.12.md`。

### 5.4 v0.9.13 设备默认配置与确认即返回

- **每设备默认配置**：`Store.deviceDefaults` 持久化每台设备的板载默认配置，`DeviceInfo.defaultTarget` 下发到前端；自动切换页的设备运行卡片新增“默认配置”下拉。命中应用场景时按场景绑定；未命中或退出应用时使用默认配置；未设置时继续沿用原 `auto-origin` 逻辑。场景中明确选择 Keep 时保持当前，不强制切回默认。旧 `DeviceRecord.fallback` 不迁移为默认配置，避免旧数据意外生效。HUAN、V6S、由刃统一接入。
- **由刃确认即返回**：`oyrein.rs::switch_active_profile_acked_for` 发一次 SET，收到匹配的设备确认（`A1/0x05/slot` 或特殊 `A1/0x85/slot`）即返回，不再同步等待切换后的 `0x85` 回读。`OyreinManager::switch_active` 使用该路径；成功后 1.2 秒内 `read_active` / `probe` 返回已确认槽位的缓存，随后由 900 ms 监控探测完成独立回读。桥接原站页面仍使用完整 ack + 回读与 v0.9.12 的 `BRIDGE_SWITCH_SETTLE` 屏蔽，从不重发 SET。
- **页面占用暂挂**：由刃设备/配置页占用 HID 时，自动评估不再静默丢弃，而是把运行视图设为 `pending`（前端显示“切换等待中”）并记录一次“由刃配置页占用中，自动切换暂挂”；页面让出通道后自动继续。`external_auto::evaluation_due` 将 `pending` 视为待重试状态。
- **防抖与规则弹窗**：自动切换页切换防抖新增 100 ms / 150 ms 档位，新安装默认 150 ms（已有用户保存值保留）；规则弹窗删除重复说明小字，“默认配置”字段和下拉命名统一。
- **验证**：`cargo test --workspace --offline` **207 passed / 0 failed / 3 ignored**（新增确认即返回、默认配置解析/持久化/退出恢复、页面占用暂挂测试）；主 UI **142/142**、由刃 UI **22/22**、bridge **18/18**、V6S guard、typecheck/build 通过。由刃真机帧依据仍为 v0.9.12 的 SUPER 0.4.11 捕获（确认回显约 50 ms，过渡 `0xA4` 约 0.4–0.5 s）；本版未新增真机长测。详见 `docs/RELEASE_NOTES_v0.9.13.md`。

### 5.5 v0.9.14 自动切换页关闭过渡动画

- **快速开关面板**：`quickVisible` / `quickClosing` 在关闭后保留 180ms，应用 `uaQuickOut` 后卸载；关闭阶段禁用指针事件，重新打开取消待关闭计时；布局轨道在关闭动画结束后再回弹。
- **Modal / RuleDialog / ConfirmDialog**：共用 `Modal` 默认 `exitAnimation=true`，关闭阶段保留 DOM 并加 `is-closing`，160ms 后卸载；遮罩 `fadeOut`、卡片 `modalOut`。
- **Toast**：逐项 `closing` 先播 180ms `toastOut` 再移除；自动关闭与手动点关闭均走退出动画。
- **验证**：主 UI **143/143**（新增快速开关关闭过渡检查）、由刃 UI **22/22**；typecheck/build 通过；行为探针确认 `uaQuickOut` / `modalOut` / `toastOut` 及关闭期间不可交互。由刃 HID 与自动切换逻辑未修改，沿用 v0.9.13 Rust 回归。详见 `docs/RELEASE_NOTES_v0.9.14.md`。

## 6. CSP 与原生宿主

Tauri 2 会把配置中的 CSP 作为响应头附加到内嵌 HTML 资源。原配置的 `frame-ancestors 'none'` 会阻止同源父壳嵌入 `/oyrein/index.html`，表现为 WebView2 错误页。本适配将其改为：

```text
frame-ancestors 'self'
```

其他指令（`default-src 'self'`、`script-src 'self'`、`style-src 'self' 'unsafe-inline'`、`font-src 'self' data:`、`img-src 'self' blob: data:`、`object-src 'none'`、`base-uri 'self'`）保持不变；`connect-src` 额外仅放行 `https://api.github.com`，供原站的 GitHub Release 更新检查（原站 `Dd()` 的 `fetch`）；不开放任意网络来源。测试候选已在真实 Tauri/WebView2 中确认主窗口与 iframe 完整渲染；正式 exe 由同一代码与配置构建，启动冒烟结果见 §7.2。

## 7. 验证记录

### 7.1 离线自动检查（最终代码）

- `cargo test --workspace --offline`：**191 passed / 0 failed / 3 ignored**（新增 page-active 门控、`0x05` 回显 ack、本地 target 0 版本与错误长度/错误 PID 回归）。
- v0.9.10：`cargo test --workspace --offline`：**194 passed / 0 failed / 3 ignored**（新增隐藏窗口门控、遗留桥接租约释放、服务层隐藏启动恢复三组回归）；UI 21/21、bridge 18/18、V6S persistence guard 通过。
- v0.9.11：`cargo test --workspace --offline`：**197 passed / 0 failed / 3 ignored**（新增 view-switch token 保留与自动切换接管、隐藏窗口租约保留、iframe 实例 reset、服务层用户路径回归）；UI 21/21、bridge 18/18、V6S persistence guard 通过。
- v0.9.12：`cargo test --workspace --offline`：**200 passed / 0 failed / 3 ignored**；UI 22/22、bridge 18/18、V6S persistence guard 通过；真机 SUPER 0.4.11 接收器切换/回读探测见 §5.3（日志 `oyrein-artifacts/logs/v0.9.9/oyrein-switch-debug-0912.log` 与 `oyrein-switch-debug-fixed-0912.log`）。
- v0.9.13：`cargo test --workspace --offline`：**207 passed / 0 failed / 3 ignored**；主 UI 142/142、由刃 UI 22/22、bridge 18/18、V6S persistence guard、typecheck/build 通过；实现与边界见 §5.4 与 `docs/RELEASE_NOTES_v0.9.13.md`。
- v0.9.14：主 UI **143/143**、由刃 UI **22/22**、typecheck/build 通过；Rust 逻辑未修改，沿用 v0.9.13 的 207 passed / 0 failed / 3 ignored；实现与边界见 §5.5 与 `docs/RELEASE_NOTES_v0.9.14.md`。
- `cargo check --manifest-path src-tauri/Cargo.toml --offline`：通过。
- `npm run typecheck`：通过。
- `npm run build`：通过（仅有既有 chunk 大于 500 kB 的 Rollup 提示）。
- `node scripts/oyrein-bridge-check.mjs`：**18/18**（新增 GitHub target=_blank 系统外链、云盘复制提取码提示+外链、iframe 不导航）。
- `node scripts/oyrein-ui-check.mjs`：**21/21**，退出码 0（Edge headless + 假 Tauri host `__TAURI_INTERNALS__.invoke` + 假 HID 帧；不是硬件测试）。覆盖：壳加载、iframe/桥、字体图片、两个视口无嵌套双滚动、菜单切换保持窗口、自动页三档入口、一次切换仅一次调用、失败不重发、规则只允许 `keep + onboard 1..3`、隐藏/恢复、双接口模态选中后打开所选接口。
- 测试脚本的“自动配置”断言按实际原站 DOM 修正为检查“配置 01”文本与“切换配置”控件；双接口模态断言按原站独立发现机制修正为“模态出现、选择接收器后打开所选接收器接口”（原站发现流程会额外打开已授权鼠标，不属于选择器替换）。这些是对测试假设的修正，不是绕过失败的实现问题。

### 7.2 真机冒烟

测试候选 `7c198b6f…` 验证了真实只读渲染；修复后的测试候选 `d8cb9434…` 在隔离数据目录启动真实 Tauri 应用并做了 target-0 只读固件探测。正式发布 exe（`bf9a5c38…`）由同一代码重新构建，另行完成构建产物、安装器（7z 解包逐文件比对，内嵌 exe 与独立 exe 仅 3 个字节的 `TAURI_BUNDLE_TYPE` 标记不同）、便携包与发布文件校验。**项目所有者已完成 v0.9.9 的整套真机测试并确认全部跑通（2026-12-31 晚）**，覆盖 A、B、C 全部验收项目；下列测试候选与只读诊断记录保留为技术证据：

- 设备切换栏显示万灵与由刃；由刃标题/状态为在线，原站 iframe 完整加载。
- 已绑定时真实硬件枚举为 `373e:0086` 接收器；原站页显示“8K 接收器 在线 100%”，进入后显示真实按键映射、导航与配置 `01 / 04`（标准）或带 SUPER 页的 `01 / 05`。修复后真机只读 `0x81` target0 返回接收器自身版本 `0.0.4.11`；原厂仅功能正常、版本字段不可读的旧现象已定位并修复。
- 这些操作只触发读取与连接；没有执行配置切换、映射修改、参数写入、固件升级或宏写入。

证据位于仓库外的 `oyrein-artifacts/evidence/native/`：`EVIDENCE.md`、`profile-count-readonly-probe.log`、`final-candidate-0.9.9-oyrein-device-list.webp`、`final-candidate-0.9.9-oyrein-receiver-keymap.webp` 等；更早有线 `0085` 的截图/日志也保留在该目录。构建/测试/发布日志在 `oyrein-artifacts/logs/v0.9.9/`，旧候选快照、上游参考与整理前备份分别在 `oyrein-artifacts/candidates/`、`upstream/`、`backups/`。

### 7.3 真机全量验收与剩余边界

- **真机全量验收通过（2026-12-31 晚）**：项目所有者确认 v0.9.9 已在真实环境完成整套测试且全部跑通，覆盖只读状态与原站渲染、Hub 手动切换、原站保存与恢复、自动切换/接管/恢复、外链下载与既有功能回归。完整验收项目见 `docs/OYREIN_ACCEPTANCE_CHECKLIST_v0.9.9.md`。
- 没有在第二个由刃型号或另一套系统上验证；当前真实证据来自一套硬件在不同连接方式下的状态。
- 修复前的接收器固件 `—` 系 target 2 误读；修复后真实 SUPER 接收器 target 0 读得 `0.0.4.11`；原厂（未刷 SUPER）版本字段同根因修正，纳入用户整套真机测试。
- 已正式构建 NSIS 安装器与便携 ZIP（见 §8）；安装器由 Tauri `--bundles nsis` 生成，另附独立 exe。安装器已用 7z 校验类型、版本和内嵌 exe，便携包已做解压/完整性校验；干净机器全新安装/卸载的安装布局测试未单列记录。
- 未对官方固件升级功能做刷写测试；外链仅在系统默认浏览器打开上游 GitHub/云盘页面，应用本身不下载、不刷写固件；真实桌面外链打开已纳入用户整套真机测试。

## 8. 正式发布产物

发布目录：仓库内 `release/`（gitignored；仅当前 v0.9.14 正式文件放在顶层，旧版 0.9.7–0.9.13 安装包、便携包与预览构建移入 `release/archive/` 保留）；GitHub Release：[v0.9.14](https://github.com/ChuJianXx/Super-WLHUB/releases/tag/v0.9.14)，历史版本见 [v0.9.13](https://github.com/ChuJianXx/Super-WLHUB/releases/tag/v0.9.13) 与 [v0.9.12](https://github.com/ChuJianXx/Super-WLHUB/releases/tag/v0.9.12)。

- `Super-WLHUB.exe`（独立单文件）：FileVersion/ProductVersion 0.9.14；大小与 SHA-256 见 `release/SHA256SUMS.txt` 与 GitHub Release 资产。
- `Super-WLHUB_0.9.14_x64-setup.exe`（NSIS 安装器，本地与 GitHub 资产统一为连字符命名）：ProductVersion 0.9.14；大小与 SHA-256 见 `release/SHA256SUMS.txt`。
- `Super-WLHUB_0.9.14_windows_x64_portable.zip`：便携包，含 `Super-WLHUB.exe`、`README.md`、`LICENSE`、`LICENSE-SuperOyrein-MIT.txt`、`NOTICE-SuperOyrein.md`、`THIRD-PARTY-NOTICES.md` 与 `docs/`（`USAGE.md`、`OYREIN_ADAPTATION.md`、`RELEASE_NOTES_v0.9.14.md`、`OYREIN_ACCEPTANCE_CHECKLIST_v0.9.9.md`）；ZIP 的大小与 SHA-256 见 `release/SHA256SUMS.txt` 和 GitHub Release 资产。
- `release/SHA256SUMS.txt`：正式发行文件 SHA-256 清单；同目录 `LICENSE`、`LICENSE-SuperOyrein-MIT.txt`、`NOTICE-SuperOyrein.md`、`THIRD-PARTY-NOTICES.md` 与 `release/Super-WLHUB-portable/` 同步。
- 构建命令：`node node_modules/@tauri-apps/cli/tauri.js build --bundles nsis`（使用项目 `beforeBuildCommand` 完成 `npm run typecheck` 与 `npm run build`；未修改版本号）。
