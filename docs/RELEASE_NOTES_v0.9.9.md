# Super WLHUB v0.9.9 — 由刃 PONG ZERO（原厂 / SUPER）适配

日期：2026-12-31  
状态：**已正式发布；项目所有者已完成整套真机测试并确认全部跑通**（2026-12-31 晚）。基于 v0.9.8，`tag v0.9.9`、GitHub Release 与 `release/` 正式安装器 / 便携 ZIP / 单文件 exe 同步；当前发行文件位于 `release/` 顶层，0.9.7、0.9.8 历史安装包和便携包移入 `release/archive/` 保留（哈希不变）。

上游项目：[Nuitfanee/superoyrein](https://github.com/Nuitfanee/superoyrein) · [上游 Releases](https://github.com/Nuitfanee/superoyrein/releases) · [上游云端下载](https://wwbwg.lanzouv.com/b0szcm9he)（提取码 `1234`）。

## 1. 主要变化

### 由刃 PONG ZERO 支持

- 新增 `oyrein-pong-zero` 设备类型，识别 `373E:0085`（USB 有线）与 `373E:0086`（2.4 GHz 接收器）的 Feature report 0 / 64 字节配置接口。
- 内嵌超级由刃原站页面（pin `0b192df3db7f2c8548a6e502ab42ba90ac0dad0d`，MIT，Copyright (c) 2026 Nuitfanee），保持原站 UI 与交互；通过同源 `bridge.js` 接入本地唯一 HID manager，没有另写替代 UI。GitHub 项目/发布/更新链接与云端固件下载入口通过系统默认浏览器打开；应用不下载/不刷写。仓库 README 首页与 GitHub 仓库主页链接至上游项目、Releases 与云端下载页。
- 由刃设备卡片、原站配置页、三档板载配置的手动入口、自动切换规则仅允许 `keep` 与 `onboard:1..3`；不提供由刃本地软件配置或第 4 槽。
- 自动切换使用共用外部设备状态机 `external_auto.rs`：候选防抖、首次切换记录原槽、离开应用/暂停后恢复、手动接管保留基线、`Unconfirmed` 不自动重发并在 3 秒后做有界重试、活动日志写入同一 store。V6S 的既有自动路径未在本版迁移。

### 真机发现的传输问题修复

- **HID 控制码**：Windows SDK 功能号 100 对应 `0xB0191`（SET_FEATURE）和 `0xB0192`（GET_FEATURE）；修正之前错误的 `0x191/0x192`。修正后真实有线 `0085` 首次读到活动配置 1、固件 `0.0.0.7` 与电量 100%（原站读取）。
- **64 字节应答帧**：Windows 读取返回 count=64 且 `buf[0]` 为 report id 0 时，实际 64 字节载荷从 `buf[1..65]` 开始；新增 `parse_feature_reply` 并覆盖单元测试。
- **读取超时**：0x85/0x81/0x86 的超时不再被当作终止性错误，pending/stale 只重读；写入仍只发送一次 SET，确认后独立回读；`Unconfirmed` 不重发。
- **首次探测可见性**：已枚举但首次读取失败不再静默标成 `Absent/errorNone`，而是 `Unreachable` 并显示具体错误；在线单次丢失保持在线，连续两次失败才转 `Unreachable` 并保留接口身份。
- **配置容量读取**：新增 `0x86` 读取，1..3 校验，`OyreinSnapshot.profile_count` 与 `DeviceInfo.profile_count` 使用设备报告值；旧容量在接口切换/不在线清除。原站页脚显示的 `01 / 04`（标准模式）或 `01 / 05`（SUPER 模式）是导航页计数 `T.pages`，不是板载槽位数量；写边界仍为 1..3。
- **CSP**：`src-tauri/tauri.conf.json` 的 `frame-ancestors 'none'` 改为 `'self'`，允许同源父壳内嵌原站 HTML；其他 CSP 指令不变。

### 用户真机反馈后的追加修复

- **切换慢 / 先报错后成功**：真机抓帧证实 SUPER 0.4.11 接收器对 `0x05` SET 先回 `A0` pending，再回 `A1/0/0x05/<slot>` 直接回显（之后重复同一回显）。旧代码只接受 `A1/0/0x85/<slot>`，于是设备已切换但约 1.5 s 后报“切换应答未到达”，后台下轮探测又看到已切换。现在 typed 与桥接手动确认都接受两种与请求一致的 ack（长度、端点、槽位必须匹配），仍只发送一次 SET 并以独立 `0x85` 回读确认，不自动重发。
- **固件版本读不到（`—`）**：旧代码对接收器用 `target = endpoint.target() = 2` 发 `0x81`；该路由转发的是**鼠标**版本（6 字节、PID `0x0085`），却按接收器自身版本（7 字节、PID `0x0086`）校验。已按 pin 前端 `jl(..., 0)` 改为本地 target `0`。真实 SUPER 0.4.11 接收器只读返回 `a1 00 00 07 00 81 00 00 04 0b 00 86 01 ...` 即 `0.0.4.11`；此前有线鼠标版本 `0.0.0.7` 阅读路径（target 2）仍保留。未刷 SUPER 的原厂接收器功能正常但版本字段缺失是同根因：旧请求返回的不是本地版本；失败版本的重复尝试现在按接口缓存，接口改变或显式刷新时才重试，不影响在线功能。
- **无线页在 Hub 中偶现读取失败、原站页面正常**：旧后台 `probe()` 每 900 ms 运行，仅在 300 ms 静默后即可插入 GET；原站页面一次交换的写和读之间可超过该阈值，其内部超时窗口为 10 s。探针会读走页面正在等的 ack，页面显示“读取失败”。新 `page_active` 门控由 `OyreinProviderPage` 在由刃页可见时**立即**上报 Rust（不等待 iframe ready），期间后台 `probe()` 返回缓存、自动/手动 typed 操作返回 Busy，不碰 HID；离开设备/配置页立刻释放。原站自己的长交换不再被后台打断。
- **外部链接与下载**：`bridge.js` 在嵌入页捕获 GitHub 项目 / Releases / 更新说明等 `target="_blank"` 链接，调用父壳 `open-external` → Rust `cmd_oyrein_open_external` 用系统默认浏览器打开（不以 WebView 新窗口显示）。云盘下载入口按原站交互：先复制提取码 `1234`（`navigator.clipboard.writeText`），显示原文提示（中文“云盘提取码 1234 已复制到剪贴板。” / 英文对应），再由系统浏览器打开 `https://wwbwg.lanzouv.com/b0szcm9he`；剪贴板失败时只显示原文错误提示并不打开。Rust 只接受三域名 HTTPS：`github.com`、`api.github.com`、`wwbwg.lanzouv.com`，拒绝其他协议/字符。`connect-src` 仅额外放行 `https://api.github.com` 以恢复原站 GitHub Release 更新检查。
- **主窗口导航**：`tauri.conf.json` 主窗口 `create:false`，`lib.rs` 通过 `WebviewWindowBuilder::from_config` + `on_navigation` 创建；顶层 https 导航取消并转交系统浏览器，防止意外把应用自身导航离开本地页面。

### 界面与隔离

- `OyreinProviderPage.tsx`：真实 iframe 宿主、同源 postMessage 校验、HID 命令白名单、单会话租约、双接口选择模态。
- `oyrein-provider.css`：壳内由刃页改为单列 flex 填充剩余高度，避免宿主与 iframe 双重纵向滚动；原站主题与布局由原站自己控制。
- `AutoPage.tsx`、`RuleDialog.tsx`、`App.tsx`：由刃侧栏仅显示板载三档与当前状态；规则目标不出现本地配置/第 4 槽；无真实接口时不伪造在线卡片。
- 演示模式拒绝打开真实由刃 HID 通道；没有把虚拟 HID 帧当真实设备数据。

### 许可与版本

- `Cargo.toml`、`package.json`、`package-lock.json`、`src-tauri/tauri.conf.json`、`Cargo.lock` 对应条目升至 `0.9.9`。
- 增加 SuperOyrein 的 MIT 许可副本与 NOTICE；`THIRD-PARTY-NOTICES.md` 补充原站前端来源、改动范围和原权利人声明。

## 2. 发布验证结果

- `cargo test --workspace --offline`：**191 passed / 0 failed / 3 ignored**。
- `cargo check --manifest-path src-tauri/Cargo.toml --offline`：通过。
- `npm run typecheck`、`npm run build`：通过。
- `node scripts/oyrein-bridge-check.mjs`：**18/18**（新增 GitHub/云盘外链检查）。
- `node scripts/oyrein-ui-check.mjs`：**21/21**（Edge headless 假宿主 + 假 HID 帧；非硬件验证）。
- 正式发布构建 `node node_modules/@tauri-apps/cli/tauri.js build --bundles nsis` 成功，生成 NSIS 安装器；随后生成便携 ZIP 与发行文件 SHA-256 清单并校验。
- 真机只读：
  - 有线 `373e:0085`（前一轮候选）：`Online`，活动配置 1，固件 `0.0.0.7`，原站页面显示按键映射/配置页。
  - 接收器 `373e:0086`（修复前只读探针）：`Online`，活动配置 1、`profile_count=3`，旧 target-2 版本 `—`。
  - 同一接收器（SUPER 0.4.11，修复后）：`0x81` target 0 返回接收器自身版本 `0.0.4.11`；`0x8B` 绑定显示已绑定鼠标 `373e:0085`；只读 SUPER `0x96` GET 读得鼠标/接收器 SUPER 版本 `0.0.4.2`（version GET 为 3 字节 SUPER 版本；原厂 `0x81` 版本为 4 字节生产版本，两者区分）。配置抓帧：两次单次 SET（2 后 1）均收到 `A1/0x05/slot` 回显，独立读回 `Ok(2)`/`Ok(1)` 并恢复起始槽。
  - 测试候选 `7c198b6f…` 在真实 Tauri/WebView2 中显示由刃卡片与原站 iframe；修复后测试候选 `d8cb9434…` 也启动真实 Tauri 主窗口，并隔离确认当接收器处于 NotLinked 时出现真实“接收器尚未绑定由刃鼠标”错误，未伪造在线。正式 exe（`bf9a5c38…`）由同一代码重新构建，版本资源、安装器、便携包与校验和另行核对；尝试对其单独启动时，因用户测试候选已在场，单实例插件按设计把 `--show` 转交现有实例并退出正式进程，未启动第二个 HID owner，也未终止用户进程；正式 exe 独立窗口冒烟因此未完成（详见适配说明 §7.2）。
  - 2026-12-31 晚项目所有者确认已在实际环境完成整套真机测试并全部跑通（只读、写入与恢复、Hub 手动切换、自动切换/接管/恢复、外链下载与原站保存、既有功能回归）；验收记录见 `docs/OYREIN_ACCEPTANCE_CHECKLIST_v0.9.9.md`。

## 3. 真机验收结论与边界

- **项目所有者真机验收通过（2026-12-31 晚）**：用户在其实际环境中对 v0.9.9 的由刃 PONG ZERO 适配完成整套真机测试并确认全部跑通，覆盖只读状态/原站渲染、写入与恢复、Hub 手动切换、自动切换/接管/恢复、外链下载与原站保存、既有万灵/V6S/接收器只读回归。验收项目与记录见 `docs/OYREIN_ACCEPTANCE_CHECKLIST_v0.9.9.md`。
- 没有验证第二套物理设备或第二个由刃型号；当前证据来自一套真实硬件在不同连接方式下的只读观察。
- 接收器固件版本旧路径误读已修正为本地 target 0；SUPER 0.4.11 真机读得 `0.0.4.11`；原厂（未刷 SUPER）版本字段同根因已修正并纳入用户真机全量测试。SUPER 扩展 GET 识别到的 SUPER 版本为 `0.0.4.2`（三字节），不等同于生产固件四字节版本 `0.0.4.11`，也不与 `0x83` 电量混淆。
- NSIS 安装器与便携 ZIP 已随正式版构建；安装器由 Tauri `--bundles nsis` 生成，尚未在干净机器上做全新安装/卸载测试；便携包已做解压/完整性校验。
- 原站“升级 SUPER 固件”的 GitHub/云盘链接已改为系统浏览器打开（离线 bridge fixture 验证了复制提取码/提示/调用外链，真实桌面外链已纳入用户真机全量测试）；应用自身没有集成刷写流程，也未对固件刷写做测试。真实上游页面和下载文件不在本仓库内，其可达性由用户网络环境决定。
- 历史版本与现有万灵/V6S/接收器只读边界不变；`release/` 中的 0.9.7、0.9.8 历史文件移入 `release/archive/` 保留，原件与哈希未变。

## 4. 正式产物

本地目录：仓库内 `release/`（gitignored）；GitHub Release：[v0.9.9](https://github.com/ChuJianXx/Super-WLHUB/releases/tag/v0.9.9)

- `Super-WLHUB.exe`（独立单文件）：16,381,440 字节，版本 0.9.9，SHA-256 `bf9a5c381df4e399467ea21d75926880afa8c189ec27adb38e0aa0e5c4a490d2`
- `Super-WLHUB_0.9.9_x64-setup.exe`（NSIS 安装器；GitHub 上传名以发布页资产列表为准）：9,165,510 字节，版本 0.9.9，SHA-256 `fdfcd1948798a60351eb69a5495ddcae676495be2c00abcb96d6a7ef495940d5`
- `Super-WLHUB_0.9.9_windows_x64_portable.zip`：便携版含 exe、README、许可/声明与 `docs/`（`USAGE.md`、由刃适配说明、v0.9.9 发布说明、真机验收记录）；ZIP 大小/SHA-256 以 `release/SHA256SUMS.txt` 与 GitHub Release 资产为准（文档随包/嵌入自身会改变 ZIP 哈希，故不在包内文档写死）
- `SHA256SUMS.txt` 与 `release/` / `release/Super-WLHUB-portable/` 中的 `LICENSE`、`LICENSE-SuperOyrein-MIT.txt`、`NOTICE-SuperOyrein.md`、`THIRD-PARTY-NOTICES.md`。
