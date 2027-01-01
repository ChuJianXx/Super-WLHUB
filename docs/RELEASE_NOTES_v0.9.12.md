# Super WLHUB v0.9.12 — 由刃配置切换即时显示与回读误报修复

发布日期：2027-01-02  
状态：**正式补丁发布**；基于 v0.9.11，修复由刃 PONG ZERO 配置切换体验与 Hub 手动/自动切换的回读误报。不新增功能，不改变接收器图片只读门禁。

## 1. 修复的问题

### 1.1 超级由刃配置切换约 1 秒延迟

- 原因：原站页面 `switchProfile` 在 `run("切换中", ...)` 中先执行 `native.setProfile(e)`（SET + ack + 0x85 回读），再**同步等待完整 `load()`**（约 28–30 次串行 Feature Report 交换，每次至少等待 20ms，总计约 1 秒），`load()` 完成后 `this.device`/`this.draft` 才更新，页脚“配置 0x”标签才变化。
- 修复（本地补丁，见 `public/oyrein/LOCAL_PATCHES.md`）：只调整原站 `switchProfile` 回调里的 UI 呈现顺序——进入切换后先乐观地把 `this.draft.id` 设为目标槽位并 `update()`，页脚配置选择器立即显示目标；随后仍在同一 `busy="切换中"` 临界区内执行原有的 `native.setProfile(e)` 与完整 `load(t, false, this.device)`。若 SET/加载失败、提前返回或未替换 `draft`，`finally` 把 `draft.id` 恢复为当前 `device.profile.id` 并 `update()`，随后沿用原错误处理。
- 未改动：HID 报文、`setProfile` 的 SET+ack+回读、`load` 的读取范围与顺序、`transaction` 的 `profileChanged`/`needsProfileRead`/`profileRevision` 写保护、所有 SUPER 读写的确认与回读逻辑。`busy="切换中"` 保持到完整 `load()` 结束，加载完成前编辑/SUPER 写入继续被阻止，不会用旧配置数据写入新激活配置。
- 行为：点击后页脚目标配置标签立即显示；目标配置详情/可编辑状态仍在后台完整读取完成后生效（约 1 秒，与 v0.9.11 相同）。

### 1.2 Hub 手动/自动切换误报“切换指令已发送一次，但未确认生效：切换后回读结果无效”

- 现象：在“自动切换 → 手动选择板载配置”点击切换（或自动规则触发）时弹出该错误，但设备约半秒后实际已切到目标配置。
- 根因（真机抓帧，日志 `oyrein-artifacts/logs/v0.9.9/oyrein-switch-debug-0912.log`）：SUPER 0.4.11 接收器在 SET `0x05` 的直接回显被接受后，**约 0.4–0.5 秒内**立即发来的 `0x85` 回读请求会返回 `0xA4`（not linked，尚未恢复）；约 0.5 秒后再次读取即返回 `0xA1` 与新槽位。`switch_active_profile_for` 把 `read_active_profile_for` 返回的 `NotLinked` 映射为 “切换后回读结果无效”，导致 SET 已生效却提示失败。
- 修复：
  - `oyrein.rs` 新增 `read_active_profile_after_switch`：切换后的回读把 `NotLinked (0xA4)` 视为短暂未就绪，在有限窗口内继续轮询（40 次，每次等待 50ms；第 10/19/28 次重发 `0x85` 读取请求，**从不重发 SET**）；其他协议错误仍立即失败。若窗口耗尽则按“回读超时”报告，不再误报。
  - `oyrein_session.rs` 桥接层：在页面通过桥完成 SET 确认后开启 1.2 秒稳定窗口；窗口内把返回给页面 `0x85` 读请求的过渡期 `0xA4` 隐藏为 pending（页面继续轮询），并于窗口老化后至多每 350ms 重发一次读请求；从不改写/重发 SET。窗口外的 `0xA4` 原样交还页面。

## 2. 真机与自动化验证

- 真机（SUPER 0.4.11 接收器 `373E:0086`，本机）：
  - 修复前：SET 3→1，`a1/0x05/1` 回显后立即 `0x85` 回读得到 `a4`，42ms 即报 `Unconfirmed("切换后回读结果无效")`；500ms 后单独读取为 `Ok(1)`。
  - 修复后：同一路径在连续 `a4` 后于约 554ms 成功返回 `Ok(1)`（`manual_epoch=1`），随后成功恢复到原槽 3；全程只发送一次 SET。
  - 页面风格桥接探测：SET pending → ack 回显 → 20ms 后 `0x85` 回读，73ms 返回 `a1/0x85/目标槽`，成功并恢复原槽。
- 本地测试：`cargo test --workspace --offline` **200 passed / 0 failed / 3 ignored**
  - 新增 `oyrein::tests::switch_readback_tolerates_transitional_not_linked_after_set_echo`
  - 新增 `oyrein::tests::switch_readback_gives_up_after_the_bounded_settling_window`
  - 新增 `oyrein_session::tests::bridge_readback_shields_transitional_not_linked_after_switch_ack`
  - UI 夹具新增“原站配置切换：点击后立即乐观显示目标标签，SET/全量 load 期间保持 busy/inert，完成后才释放”：在每条假 HID 收发注入 15ms 延迟时，标签约 80ms 切到“配置 02”，完整加载约 2344ms 后解除 busy。
- `cargo check --manifest-path src-tauri/Cargo.toml --offline`：通过
- `npm run typecheck`、`npm run build`：通过
- `node scripts/oyrein-ui-check.mjs`：**22/22**
- `node scripts/oyrein-bridge-check.mjs`：**18/18**
- `node scripts/v6s-persistence-check.mjs`：通过
- PR CI 与合并后 main CI 全部通过。

## 3. 边界与说明

- 由刃配置**详情内容**仍然来自每次切换后的完整 `load()`；本版只让配置标签/选中态即时显示，未采用缓存指针替换（万灵式）或跳过回读（官网式）来伪造数据。SUPER 写入保护、`blocked`/`busy` 门控与事务层校验保持原样。
- 由刃硬件只验证了这一套真实 SUPER 0.4.11 接收器；其他固件若在切换后超过 1.2 秒仍返回 `0xA4`，桥接层会按真实未连接交还页面处理。
- 原站前端为本地补丁版：仅 `public/oyrein/assets/index-DP1afpFZ.js` 的 `switchProfile` UI 顺序改动，原始上游 SHA-256、补丁后 SHA-256 与改动点记录在 `public/oyrein/LOCAL_PATCHES.md` 与 `public/oyrein/UPSTREAM.sha256`。
- v0.9.10/v0.9.11 的隐藏启动监控、桥接租约生命周期、万灵 600ms 有界 Feature I/O 修复全部保留。

## 4. 正式产物

GitHub Release：[v0.9.12](https://github.com/ChuJianXx/Super-WLHUB/releases/tag/v0.9.12) 与本地 `release/`（gitignored）：独立 `Super-WLHUB.exe`、NSIS 安装器、便携 ZIP、`SHA256SUMS.txt` 与许可/声明文件。旧版 0.9.7 / 0.9.8 / 0.9.9 / 0.9.10 / 0.9.11 产物保留在 `release/archive/`。大小与 SHA-256 以 `release/SHA256SUMS.txt` 与 GitHub Release 资产为准（文档随包分发，不在包内写死自身哈希）。
