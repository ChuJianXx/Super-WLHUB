# Super WLHUB v0.9.11 — 修复由刃切页后读取失败与自动切换失效

发布日期：2027-01-01  
状态：**正式补丁发布**；基于 v0.9.10，仅修复 v0.9.10 引入的由刃桥接租约生命周期回归，不新增功能，不改变接收器图片只读门禁。

## 1. 现象

由刃 PONG ZERO 在设备页 / 配置页（超级由刃详细配置页）切到 WLHUB 的“自动切换”页，再回到设备页或配置页时：

- 超级由刃顶部显示 **“读取失败”**；
- 自动切换规则也无法生效；
- 退回超级由刃的设备选择页（第一级界面）后不再进入详细配置页，自动切换恢复。

## 2. 根因

v0.9.10 为解决“隐藏启动时后台探测被页面活动门控挂起”，在 `OyreinManager::set_page_active(false)` 与 `set_window_visible(false)` 中直接执行了桥接租约的 `lease.take() + cancel`。但切入“自动切换”页或最小化/托盘隐藏时，`OyreinProviderPage` 只是把 iframe 设为隐藏，**iframe 仍挂着，超级由刃的会话与打开的设备句柄仍然存活**，其 `LocalHidDevice.__token` 保持不变。

于是形成三连击：

1. 切到自动切换页 → Rust 撤销了页面正在使用的桥接 token；离开期间后台探测与自动切换确实可以接管通道。
2. 返回设备/配置页 → React 重新上报 `page_active=true`，后台 `probe()` 返回缓存、`read_active()/switch_active()` 返回 `Busy`（页面可见时让出 HID 的设计门控）。
3. 超级由刃收到 host `focus` 后用旧 token 重新探测 → Rust 返回“由刃会话已关闭” → 原站进入 `failed` 状态（“读取失败”）。因为页面可见门控为真，后台自动切换又拿不到通道，所以自动切换不生效。退回设备选择页时原站会 `close()` 并重新授权/重连，拿到新 token，页面与自动切换才恢复。

最小化/托盘隐藏后恢复也存在同一问题（隐藏时 token 被撤销，恢复后原站会话读失败）。

## 3. 修复

- **切页与隐藏只让出通道，不再撤销存活桥接会话**：`set_page_active` 只更新页面归属；`set_window_visible` 只更新原生可见性。有效门控仍为“React 页面 active 且原生窗口可见”。
- 页面让出后，后台 `probe()/read_active()/switch_active()` 按既有租约静默窗口（`AUTO_QUIET_MS`、`pending_switch` 宽限）自然接管通道；返回页面后后台再次让出，原站继续使用同一 token 读取，不再断连。
- 新增显式页面实例生命周期：`cmd_oyrein_page_reset`（`HubService::oyrein_reset_page_session` → `OyreinManager::disconnect_bridge`）。只有 `OyreinProviderPage` 真正卸载或重新挂载（iframe 实例消失/重载）以及演示模式隔离时才撤销旧租约，避免新的 iframe 被旧 token 的 `bridge_open` 以 `Busy` 卡住。
- v0.9.10 的隐藏启动修复保持不变：启动隐藏、最小化、托盘隐藏时 `window_visible=false`，页面门控立即失效，后台探测/自动切换在租约静默窗口后继续。Windows 万灵 Feature Report 的 600 ms 有界重叠 I/O 保持不变。

## 4. 行为边界（设计与验收口径）

- 超级由刃 **设备/配置页可见时**，HID 交换通道由原站页面独占，后台状态探测与自动切换规则让出（返回 `Busy`/缓存），这是为避免后台探测抢走原站应答而保留的设计（与 v0.9.9 一致）。自动切换在以下情形接管：WLHUB 位于“自动切换”页或其他非由刃页、窗口隐藏/最小化/托盘隐藏、由刃页面切走或关闭。从这些状态返回设备/配置页后，原站读取恢复，但后台自动切换在页面可见期间仍按设计让出；离开该页面后自动切换恢复。
- v0.9.10 的已知边界（仅一套真实由刃硬件、NSIS 干净卸载/安装布局未单列、固件刷写未测试）不变。
- 本轮验证为单元/夹具层面（见下）；项目所有者安装 v0.9.11 后应在真机复测“设备/配置页 → 自动切换页 → 设备/配置页”原站页面不再读取失败、最小化/恢复后原站仍可读、切到自动切换页/最小化后自动切换正常。

## 5. 验证

- `cargo test --workspace --offline`：**197 passed / 0 failed / 3 ignored**
  - 新增 `oyrein_session::tests::view_switch_keeps_live_bridge_token_and_auto_lane_resumes_on_return`
  - 新增 `oyrein_session::tests::hiding_window_yields_lane_but_keeps_live_bridge_session_resumable`（替换 v0.9.10 的“隐藏即撤销租约”断言）
  - 新增 `oyrein_session::tests::page_instance_reset_releases_only_the_old_iframe_session`
  - 新增 `service::tests::oyrein_view_switch_keeps_bridge_token_and_lets_auto_switch_resume`（覆盖“设备页持有会话 → 切到自动切换页 → 自动切换成功 → 回到设备页旧 token 仍可读”）
- `cargo check --manifest-path src-tauri/Cargo.toml --offline`：通过
- `npm run typecheck`、`npm run build`：通过
- `node scripts/oyrein-ui-check.mjs`：**21/21**（新增 `cmd_oyrein_page_reset` 假宿主处理）
- `node scripts/oyrein-bridge-check.mjs`：**18/18**
- `node scripts/v6s-persistence-check.mjs`：通过
- PR CI 与合并后 main CI 全部通过。

## 6. 正式产物

GitHub Release：[v0.9.11](https://github.com/ChuJianXx/Super-WLHUB/releases/tag/v0.9.11) 与本地 `release/`（gitignored）：独立 `Super-WLHUB.exe`、NSIS 安装器、便携 ZIP、`SHA256SUMS.txt` 与许可/声明文件。旧版 0.9.7 / 0.9.8 / 0.9.9 / 0.9.10 产物保留在 `release/archive/`。大小与 SHA-256 以 `release/SHA256SUMS.txt` 与 GitHub Release 资产为准（文档随包分发，不在包内写死自身哈希）。
