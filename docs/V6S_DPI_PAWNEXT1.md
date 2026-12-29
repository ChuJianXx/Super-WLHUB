# 赛洛斯 V6S（PAWNext1 传感器）DPI 适配记录

日期：2026-12-29
设备：Scyrox V6S 2.4GHz 接收器 `395A:000C`，固件 `21.21`
实现位置：`crates/huan-core/src/scyrox.rs`、`crates/huan-core/src/catalog.rs`、`src/components/V6sProviderPage.tsx`

## 1. 既有证据核查

| 来源 | 结论 |
|---|---|
| `docs/RELEASE_NOTES_v0.9.3.md` | 已记录 DPI 档位数值、启用档数、活动档切换经过真机独立回读确认 |
| `crates/huan-core/src/bin/v6s_dpi_lab.rs` | 已有可逆 DPI 真机测试工具（读写并恢复） |
| `D:/GPT/工程/赛洛斯v6s优化固件/audit/DPI单项实机验收-20261219.md` | 记录旧离线设置站 1100 → 500 → 1100 用户实测往返，但未涉及 50000 上限、步进 1 或传感器标识 |
| 官方 S-Center 2.5 前端归档 `offline/vendor/2.5/products.js` | V6s（VID `0x395A`、鼠标 `0x000B`、接收器 `0x000C`）标 `sensor: "3955"`，并非 `pawnext1` |
| 旧版 `offline/vendor/legacy/sensor.json` | 传感器表为 3395 / 3311 / 3370 / 3335 / 3950 / 3955 / 8980，不含 `pawnext1` |
| 仓库与本地归档全文搜索 `pawnext` | 无任何匹配；V6S 协议快照也不存在可读的传感器型号字段 |

因此既有资料不足以确认 `pawnext1` 专属记录；本轮以官方 2.5 协议代码 + 本机真机可逆写入重新验证，并按「PAWNext1/3955 类传感器：100–50000 DPI、步进 1」固化能力。

## 2. 官方 DPI 指令与参数（S-Center 2.5 `protocol.js`）

官方 `dpiPacket(snapshot)` 输出完整 64 字节帧（含 report ID 8）：

```text
08 0A 00 0C <level> <count> <dpi0_lo dpi0_hi> ... <dpi4_lo dpi4_hi> 00 ... <checksum>
```

- report ID：`0x08`；type：`0x0A`（10，全表写入）；index：`0x00`；payload 长度：`0x0C`（12 字节 = 2 + 5×2）。
- `level` 为 0 基活动档，`count` 为启用档数（1–5），随后 5 个 DPI 值按小端 16 位排列。
- 末字节为 `sum(frame[0..63]) & 0xFF`。
- 官方 `validate`：每个 DPI 必须是 `100..=50000` 的整数（步进 1），`100`、`501`、`12345`、`49999`、`50000` 均通过；`99`、`50001` 被拒。

仓库现有 5 档 DPI 快照/写入与该帧结构一致；本轮将 100 / 50000 / 步进 1 抽为 `V6S_DPI_MIN`、`V6S_DPI_MAX`、`V6S_DPI_STEP` 常量并纳入型号能力表。

## 3. 本机真机可逆验证（HID 报告级抓包）

USBPcap 需要管理员权限打开 `\\.\USBPcap1`；当前会话为非管理员（`Access denied`），因此改用 HID 报告级抓包：记录每一次写入的完整 64 字节 TX 帧并与官方 `dpiPacket` 输出逐字节比对，随后由设备回读确认。

真机（接收器 `395A:000C`）基线：`activeProfile=2`、`activeDpiLevel=1`、`dpiStageCount=2`、`dpi=[500, 1100, 100, 3200, 6400]`。验证对象为未启用的第 3 存储槽（原值 `100`），不影响当前指针速度：

| 目标值 | TX 帧（type 10，前 16 字节 + 校验和） | 回读 | 耗时 |
|---:|---|---|---:|
| 50000 | `08 0A 00 0C 01 02 F4 01 4C 04 50 C3 80 0C 00 19 … 1E` | `50000`（success / changed / targetVerified） | ~554 ms |
| 49999 | `08 0A 00 0C 01 02 F4 01 4C 04 4F C3 80 0C 00 19 … 1D` | `49999`（success / changed / targetVerified） | ~557 ms |
| 恢复 100 | `08 0A 00 0C 01 02 F4 01 4C 04 64 00 80 0C 00 19 … 6F` | `100`（success / changed / targetVerified） | ~559 ms |

- 恢复原值后的 TX 帧与官方 `dpiPacket` 输出完全一致（校验和 `0x6F`）。
- `99` 与 `50001` 在发送前被拒绝（`DPI must be 100..=50000 in 1 steps`），不发出写命令。
- 最终快照与基线完全一致（忽略 `report_types` 顺序）。

复现工具：`cargo run -p huan-core --bin v6s_dpi_verify -- --allow-write`（只写未启用存储槽并恢复）。
管理员抓包（可选）：

```powershell
& "C:\Program Files\USBPcap\USBPcapCMD.exe" -d \\.\USBPcap1 -o v6s-dpi.pcap
# 另开终端触发上面的 v6s_dpi_verify 或官方 2.5 设置站，再按 Ctrl+C 结束抓包
& "C:\Program Files\Wireshark\tshark.exe" -r v6s-dpi.pcap -Y "usb.idVendor == 0x395a"
```

## 4. 代码落地

- `crates/huan-core/src/catalog.rs`：`ModelCapabilities` 新增 `dpi_min`（默认 50）与 `dpi_step`（默认 50）；`validate_profile_for_model` 按型号下限/步进校验。
- `crates/huan-core/src/models.rs`：新增 `validate_and_normalize_with_dpi(dpi_min, dpi_step)`，原 `validate_and_normalize()` 保持 HUAN 50/50 行为。
- `crates/huan-core/src/scyrox.rs`：`v6s_model_capabilities()` 为 V6S 声明 `dpi_min=100`、`dpi_max=50000`、`dpi_step=1`、`dpi_stages=5`；新增官方帧比对、范围/步进拒绝与能力声明单测。
- `src/components/DpiValueInput.tsx`：支持 `minDpi` / `maxDpi` / `dpiStep` / `clampBelowMin`；V6S 使用 100–50000、步进 1、严格下限。
- `src/pages/ProfilesPage.tsx`：DPI 校验与输入组件按型号能力（`dpiMin` / `dpiMax` / `dpiStep`）传参，HUAN 仍保持 50 步进。
- `src/components/V6sProviderPage.tsx` + `src/styles/v6s-provider.css`：V6S 页面整体照搬万灵（HUAN）页面结构与交互。设备页复用 `PageHeader` / `device-hero` / `ud-stage` / `ud-hero-status` / `ud-info` / `stat-grid`（6 项指标）/ `di-actions` / `quick-profile-card`（四档板载卡）；配置页复用 `profile-topline` / `profile-top-tabs` / `profile-save-status` / `editor-toolbar` / `profile-primary-row` / `button-map-card` / `dpi-primary-card` / `polling-row` / `sensor-card` / `toggle-grid` / `macro-*`。DPI 编辑对有线与无线通道统一开放；5 档按 3+2 居中排布，避免末行留空错位。
- `src/components/V6sButtonMap.tsx`：按万灵 `ButtonMapper` 的两级弹窗交互实现 V6S 按键映射（鼠标图示 + 6 个热点、当前映射卡、鼠标按键目标网格、宏绑定子视图）；只开放 V6S 实际支持的鼠标动作与宏绑定能力。
- `src/components/ui.tsx` / `src/styles.css`：`Segmented` / `ToggleTile` 支持禁用态；修复设备选择器 `.device-switcher-pills` 悬浮时上边沿被滚动容器裁切的问题（移除悬浮 `translateY`，为滚动容器预留内边距）。
- `src/lib/api.ts`：导出通用 `call`，V6S 页面与普通浏览器 Mock 走同一桥接层。
- `src/lib/mockBridge.ts`：新增 `__WLHUB_V6S_DEMO__` 与 `?v6s=1` 可选 V6S Mock 预览入口（默认关闭，不影响原有三设备演示）；Mock 会同步更新 DPI、按键映射、宏绑定/增删与设置，便于浏览器内直接调整 UI。
- `src/App.tsx`：向 V6S 设备页传入自动切换设置与切换回调，使主卡操作与万灵设备页一致。
- `src/components/ProfileMetaDialog.tsx`：开放可选的 `onSave` / `footnote`，供 V6S 复用万灵同款「配置展示外观」弹窗并以本机存储持久化（别名/主题色/图标不写入鼠标）。
- `scripts/ui-v6s-unified-check.mjs`：65 项 V6S UI 回归（万灵结构对标、对齐与遮挡检测、设备选择器悬浮裁切、按键/角度滑杆读数与四卡等高、DPI 卡纵向占满、DPI 100–50000 / 步进 1、映射弹窗、空宏默认无事件、绑定/删除、配置自定义外观、深色主题、1120 宽度），截图输出到 `screenshots/ui-v6s-redesign/`。
