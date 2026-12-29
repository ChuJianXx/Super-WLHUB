# Super WLHUB v0.9.8

发布日期：2026-12-29

本版以 `v0.9.7` 为基础，为赛洛斯 V6S 加入可验证的 DPI 能力（100–50000、步进 1、5 档），并把 V6S 页面整体按万灵设计系统重做；同时修复一批设备选择器、卡片对齐与空宏默认状态问题。

## 1. 赛洛斯 V6S DPI 支持（PAWNext1 规格）

- 新增 `dpi_min` / `dpi_step` 能力字段：`ModelCapabilities` 增加 `dpi_min`（默认 50）、`dpi_step`（默认 50），13 个万灵目录型号与 BEAST X V2 保持 50 步进不变。
- `crates/huan-core/src/scyrox.rs`：V6S 能力固定为 `dpi_min = 100`、`dpi_max = 50000`、`dpi_step = 1`、`dpi_stages = 5`；写入校验使用常量 `V6S_DPI_MIN/MAX/STEP`，新增官方 `dpiPacket` 帧比对、范围/步进拒绝与能力声明回归测试。
- `crates/huan-core/src/models.rs`：新增 `validate_and_normalize_with_dpi(dpi_min, dpi_step)`，原 `validate_and_normalize()` 行为保持不变。
- `src/components/DpiValueInput.tsx`、`src/pages/ProfilesPage.tsx`、`src/types.ts`、`src/lib/mockBridge.ts`：DPI 下限/上限/步进按设备能力贯通，V6S 使用严格 100–50000 整数，弹窗与配置页互不串用。
- 真机可逆验证工具 `crates/huan-core/src/bin/v6s_dpi_verify.rs`：仅操作未启用槽并恢复，逐字节对比官方 2.5 `dpiPacket`；真机回读 50000 与 49999 均写入成功，99/50001 被拒绝。证据链见 `docs/V6S_DPI_PAWNEXT1.md`。

## 2. V6S 页面按万灵系整体重做

- **设备页**：`PageHeader` → `device-hero` 左右分栏（外观选择 4 配色、顶部连接状态行、品牌/配置/固件）→ 指标网格 → 「编辑当前配置」+「自动切换」整卡开关 → 四档板载配置卡（等宽等高、可点卡片切换、图标可自定义）。移除压在鼠标图案上的连接角标，改用顶部状态行。
- **配置页**：四档 `profile-tab` + 保存状态 +「自定义外观」/「去官网配置」→ 编辑器工具栏 → 左「按键映射」卡（鼠标图示 + 6 热点 + 两级弹窗）/ 右「DPI 与回报率」卡（5 档按 3+2 居中，线段式输入步进 1）→ 「传感器与按键响应」（LOD / 休眠分段、消抖 / 角度滑杆、4 个 `ToggleTile`）→ 「板载宏」（槽位 tabs、录制条、步骤编辑、保存/删除确认与绑定行）。
- `src/components/V6sButtonMap.tsx`（新增）：沿用万灵 `ButtonMapper` 两级弹窗交互，只暴露 V6S 实际支持的鼠标动作与宏绑定。
- `src/components/ProfileMetaDialog.tsx`：开放可选 `onSave` / `footnote` 与四列标签；V6S 使用同一「配置展示外观」弹窗，别名/颜色/图标保存到本机 `wlhub.scyrox-v6s.profileMeta.v1`（兼容迁移旧 `profileNames`），不改写鼠标配置。
- `src/lib/api.ts` 导出通用 `call`；`src/lib/mockBridge.ts` 增加 `?v6s=1` 浏览器预览入口与 V6S DPI、开关、配置切换、映射、宏与绑定 Mock（默认关闭，不影响原有三设备演示）。

## 3. 界面修复

- **设备选择器悬浮上边沿被裁切**：`.device-switcher-pills` 为横向滚动容器会裁剪垂直方向，移除 `.device-switch-pill:hover` 的 `translateY(-1px)` 并为滚动容器预留内边距，改用背景/边框反馈。
- **按钮文字行对齐（通病）**：`.device-auto-switch` 由 `line-height: 1` 改为 `normal`，万灵设备页与 V6S 设备页的「编辑当前配置」与「自动切换」文字、图标包围盒完全一致。
- **传感器卡**：角度调整改为与按键消抖一致的 `RangeField`（读数在右上）；LOD/休眠分段固定段高，四张卡片等高；DPI 与回报率卡 `justify-content: space-between`，回报率行贴底无大片留白。
- **空宏默认状态**：V6S 宏编辑器空槽不再预填按下/松开两条事件，显示空槽提示且无事件时禁用保存；后端空槽原本即返回 0 事件，无需改动 Rust。
- **响应式**：≤1220px 时 V6S 配置页顶部分两行，四档配置名在 1120 宽度下完整显示不截断。

## 4. 验证

- `cargo test --workspace --locked`：151 passed / 0 failed / 3 ignored（新增 DPI 范围、步进、能力声明与官方帧比对回归）。
- `cargo check --workspace --release --locked`：通过。
- `npm run typecheck`、`npm run build`、`node scripts/v6s-persistence-check.mjs`：通过。
- `scripts/ui-v6s-unified-check.mjs`：65/65；`scripts/ui-check.mjs`：142/142；`scripts/ui-key-editor-check.mjs`：71/71；`scripts/dpi-enter-check.mjs`：45/45；`scripts/ui-toggle-help-check.mjs`：32/32。
- 真机只读快照 `v6s_lab -- --pid 000c`：接收器 `395A:000C` 在线，DPI 保持 `[500, 1100, 100, 3200, 6400]` 未改写。

## 5. 已知边界

- 传感器物理型号在设备协议与仓库中无可读字段，官方 2.5 前端标注为 PAW3955；本版按 PAWNext1 类规格（100–50000、步进 1）实现，未把未能核验的物理型号写成结论。
- USBPcap 驱动需管理员权限，当前会话未能直接抓 USB 层 pcap；已用 HID 报告级 TX/RX 帧与官方 `dpiPacket` 逐字节比对替代，管理员复现命令见 `docs/V6S_DPI_PAWNEXT1.md`。
- 接收器图片写入保持只读；机型支持范围与实机/静态证据边界与 v0.9.7 一致。
