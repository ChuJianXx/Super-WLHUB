# Super WLHUB v0.9.10 — 隐藏启动监控与万灵断电刷新修复

发布日期：2027-01-01  
状态：**正式补丁发布**；基于 v0.9.9，仅修复隐藏启动/托盘后台监控与鼠标断电后的刷新阻塞，不新增由刃功能，不改变接收器图片只读门禁。

## 1. 修复的问题

### 1.1 自启动静默后台时由刃已扫到鼠标，Hub 仍显示未连接

- 原因：由刃原站 iframe 的页面活动门控 `page_active` 由 React 的当前页/设备选择推断，隐藏启动或托盘隐藏时原生窗口不可见，但 WebView 文档仍可能保持 active，`page_active` 会长期置真，使后台 `oyrein-monitor` 的 `probe()` 只返回缓存，不再更新 presence。
- 修复：
  - Rust 新增原生窗口可见性状态，启动隐藏、最小化、托盘隐藏、恢复显示均同步到 `OyreinManager`；有效页面门控为「React 页面 active 且原生窗口可见」。
  - 隐藏窗口时立即释放遗留的桥接会话租约并取消挂起呼叫，后台探测无需等待重新打开窗口。
  - 前端监听 Rust 的 `oyrein-window-visible` / `oyrein-window-hidden` 事件并查询 `cmd_oyrein_window_visible_state`；未显示窗口时不挂载/激活由刃 iframe。
  - 新增 Tauri 命令 `cmd_oyrein_window_visible`、`cmd_oyrein_window_visible_state`。

### 1.2 关掉鼠标开关后 Hub 仍显示连接，点“重新读取设备状态”一直转圈

- 原因：`hidapi` 2.6.7 的 Windows `IOCTL_HID_GET_FEATURE` 在 `GetOverlappedResultEx` 使用 `INFINITE` 等待。万灵鼠标关机后，后台 `huan-device-monitor` 的一次 Feature Report 读取可能永久阻塞并持有 `hid_lock`；`cmd_refresh_device` 再调用 `scan_real(true)` 时阻塞在 `hid_lock.lock()`，其最新快照仍停留在关机前的在线状态，自动切换页仍显示“在线”。重新开关鼠标后阻塞的读取完成，恢复原状。
- 修复：
  - Windows 下万灵 `HuanHid` 以 `CreateFileW` + `OVERLAPPED DeviceIoControl` 实现 600 ms 有界 Feature Report 读写，超时后 `CancelIoEx` 并有界排空；保留 hidapi 的 report ID/长度布局与 `hidapi::HidError` 接口，非 Windows 保持原实现。
  - `scan_real` 的读取与 `open_catalog_readonly` 重发现均在有限时间内返回；鼠标断电时 `is_sleep_error` 进入休眠分支，不再持有 `hid_lock` 永久阻塞刷新。
  - 自动切换页按 `device.sleeping` 显示琥珀色“休眠或离线”与“休眠或离线”状态点，不再误报“在线/守护中”。

## 2. 验证结果

- `cargo test --workspace --offline`：**194 passed / 0 failed / 3 ignored**（新增原生隐藏窗口门控、遗留桥接租约释放、服务层隐藏启动恢复三组回归测试）。
- `cargo check --manifest-path src-tauri/Cargo.toml --offline`：通过。
- `npm run typecheck`、`npm run build`：通过。
- `node scripts/oyrein-ui-check.mjs`：**21/21**（已补充 `cmd_oyrein_window_visible_state` / `cmd_oyrein_window_visible` 假宿主处理）。
- `node scripts/oyrein-bridge-check.mjs`：**18/18**。
- `node scripts/v6s-persistence-check.mjs`：通过。
- 新增只读真机诊断（仓库外 `oyrein-artifacts/logs/v0.9.9/bugfix-probe.log`）：
  - 隐藏窗口 + 页面请求 active 时，后台 4.2 s 内读到由刃 `Online`、活动配置 3、固件 `0.0.4.11`，`devices=[("huan-8k", false), ("oyrein-pong-zero", true)]`；显示窗口后可见性正常切换。
  - 万灵接收器在鼠标关机时 `HuanHid::open_catalog` 781 ms 内有界返回“检测到万灵接收器（固件 0.1.1.4），但未检测到已配对的受支持鼠标…”，不再无限阻塞。
- 用户运行中的 v0.9.9 进程未被终止；v0.9.10 需重启安装后生效。

## 3. 与 v0.9.9 的关系

v0.9.9 的全部由刃 PONG ZERO 真机验收结论继续有效，详见 `docs/RELEASE_NOTES_v0.9.9.md` 与 `docs/OYREIN_ACCEPTANCE_CHECKLIST_v0.9.9.md`。v0.9.10 为补丁版，不改动由刃协议、原站前端资源、自动切换规则与许可声明。

## 4. 正式产物

当前正式版本见 GitHub Release [v0.9.10](https://github.com/ChuJianXx/Super-WLHUB/releases/tag/v0.9.10) 与本地 `release/`（gitignored）：独立 `Super-WLHUB.exe`、NSIS 安装器、便携 ZIP、`SHA256SUMS.txt` 与许可/声明文件。旧版 0.9.7 / 0.9.8 / 0.9.9 保留于 `release/archive/`。ZIP 大小/SHA-256 以 `release/SHA256SUMS.txt` 与 GitHub Release 资产为准（文档随包分发，故不在包内文档写死自身哈希）。
