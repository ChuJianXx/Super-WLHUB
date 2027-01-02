# Super WLHUB v0.9.14 — 自动切换页关闭过渡动画修复

发布日期：2027-01-02  
状态：**正式补丁发布**；基于 v0.9.13。本版仅修复界面关闭过渡动画，不改变自动切换、设备默认配置或 HID 写入逻辑。

## 1. 修复的问题

自动切换页及共用组件中，部分浮层只有打开时的进入动画，关闭时立即卸载/消失：

1. **快速开关面板**：此前由 `{quickOpen && createPortal(...)}` 条件渲染，点击关闭/按 Esc/点击外部后立即卸载；只有 `uaQuickIn` 进入动画。
2. **应用场景编辑弹窗**：`RuleDialog` 使用 `Modal` 时未开启退出动画，取消/关闭/保存后立即卸载。
3. **删除场景与删除本地配置确认框**：`ConfirmDialog` 包装的 `Modal` 默认 `exitAnimation=false`，关闭立即消失。
4. **页面提示 Toast**：自动消失或点击关闭按钮时直接从数组移除；只有 `toastIn` 进入动画。

## 2. 修改内容

- **快速开关面板**：新增 `quickVisible` / `quickClosing` 存在状态；关闭后保留 `180ms` 关闭阶段，应用 `is-closing` 与 `uaQuickOut`（淡出、轻微上移/缩放）后卸载；关闭阶段 `pointer-events: none`，不会误触。重新打开会取消待关闭计时。左侧/右侧占用轨道在关闭期间保持到动画结束再回弹，避免布局跳动。
- **Modal / RuleDialog / ConfirmDialog**：`Modal` 默认启用 `exitAnimation`（160ms，遮罩 `fadeOut` + 卡片 `modalOut`）；关闭时保留原 DOM 并加 `is-closing`，动画结束后卸载。`RuleDialog` 及自动切换页两个删除确认框随共用组件自动获得退出动画；关闭阶段按钮禁用，防止重复操作。进入/退出均遵循 `prefers-reduced-motion`。
- **Toast**：新增每项 `closing` 状态，点击关闭或定时到期先进入 `180ms` 的 `toastOut`（淡出、下移），再从列表移除；关闭阶段禁用关闭按钮；自动提示与错误提示保持原有停留时长。
- **自动切换页**：不改布局和功能；新增退出动画仅作用于快速开关面板以及该页打开的弹窗与提示。

## 3. 验证结果

- `npm run typecheck`、`npm run build`：通过。
- `npm run test:ui`：**143 / 143**（新增“快速开关关闭带过渡动画”检查；快速开关关闭时观察到 `uaQuickOut`，随后正常卸载）。
- `scripts/oyrein-ui-check.mjs`：**22 / 22**。
- 额外行为探针（Mock UI，非硬件）：
  - 快速开关关闭中 `animationName=uaQuickOut`、`pointer-events=none`，动画结束后元素卸载。
  - 应用场景弹窗关闭中 `animationName=modalOut`，结束后 `.modal-card` 卸载。
  - Toast 关闭中 `animationName=toastOut`、`pointer-events=none`，结束后移除。
- Rust 逻辑本版未修改，沿用 v0.9.13：`cargo test --workspace --offline` 207 passed / 0 failed / 3 ignored。

## 4. 正式产物

GitHub Release：`Super WLHUB v0.9.14 — 自动切换页关闭过渡动画修复` 与本地 `release/`（gitignored）：独立 `Super-WLHUB.exe`、NSIS 安装器、便携 ZIP、`SHA256SUMS.txt` 与许可/声明文件。旧版产物保留在 `release/archive/`。大小与 SHA-256 以 `release/SHA256SUMS.txt` 与 GitHub Release 资产为准。
