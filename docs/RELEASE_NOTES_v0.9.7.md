# Super WLHUB v0.9.7

发布日期：2026-12-28

本版以 `v0.9.6` 为基础，修复有线鼠标空宏槽与有线扫描耗时问题，并完成界面文案精简、二级页面返回与弹窗过渡动画统一，以及文档基线同步。

## 1. 修复有线空宏槽读取失败与配置页普通开关卡住

v0.9.2 只把无线空宏槽的 `A2/A4 (Busy)` 当作空槽，有线 HUAN 8K 空槽返回的 `A3 (Unavailable)` 仍会被当成错误，且 `read_macro_raw` 先读 `getMacroName`，导致配置页宏编辑器整批读取失败并占用 HID 锁。

- `read_macro_size` / `read_macro_name` 统一把无线 `Busy` 与有线 `Unavailable` 识别为空槽，使用有界探测，不进入写命令后的 6.87 s 恢复退避。
- `read_macro_raw` 改为先探测容量，空槽直接返回 `("", [])` 并跳过 `getMacroName`。
- 对上一条命令排队造成的迟到响应增加一次短重探测，避免偶发 `CommandMismatch` 让整批宏读取失败。

## 2. 有线扫描设备加速

当有线鼠标与传统 8K 接收器同时连接时，接收器鼠标通道常返回 `A4/Busy`。旧发现握手复用带 6.87 s 退避的写恢复路径，导致每次 `open_catalog` 无故等待约 11 秒。

- 发现阶段的 report type 2 / report type 0 握手改为有界 `exchange_attempts`，不再触发写恢复退避。
- 仅真实写命令保留 6.87 s Busy 恢复路径，恢复表抽为 `BUSY_RECOVERY_BACKOFF_MS` 常量并由单元测试锁定。

真机只读对照（有线 `36A7:A864` + 接收器 `36A7:A863`，4 个宏槽均为空）：

| 指标 | v0.9.6 基线 | v0.9.7 |
|---|---|---|
| `HuanHid::open_catalog` | 11.046 s | 0.699–0.786 s |
| `HubService::refresh_device` | 17.34 s | 4.29 s |
| `HubService::read_macros` | 11.21 s 后失败 | 1.88 s 成功，4 个空槽 |

新增只读诊断工具：`wlhub-enum-probe`、`wlhub-latency-probe`、`wlhub-service-probe`（不写入设备）。

## 3. 界面精简与二级页面返回/动画统一

- 删除键位绑定一二级弹窗中重复标题的灰色说明小字（如「滚轮、DPI、回报率、LOD 与扩展按键」「打开键码编辑，直接按下组合键」「点击直接更改」等），以及键码编辑弹窗的说明小字。
- 删除宏录制条的说明小字；保留当前映射摘要、输入校验与固件类型 `0x11/0x12` 差异等新信息。
- 「滚动、DPI 等鼠标功能」与「键码编辑」二级页面返回按钮统一回到一级「更改按键映射」页面，不再直接关闭或取消到主页面；键码编辑叠在一级弹窗之上，返回或确认后回到一级页面。
- `Modal` 支持可选 `exitAnimation`，绑定键位的一二级弹窗进入与退出均有过渡动画；二级弹窗打开时一级弹窗禁用 Escape/遮罩关闭，避免穿透。

## 4. 文档基线统一（H-3）

- `README.md`、`AGENTS.md`、`docs/ARCHITECTURE.md`、`src-tauri/tauri.conf.json` 统一到当前版本基线：补充赛洛斯 V6S 支持行、约 60 个命令桥、每设备 3 份普通备份 + 40 份宏备份、接收器图片只读描述。
- `AGENTS.md` 新增 UI 硬规则：弹窗与二级页面不堆叠重复灰色说明小字；二级页面返回统一回到一级页面；弹窗进入与退出均需过渡动画。

## 5. 验证

- `cargo test --workspace --locked`：147 passed / 0 failed / 3 ignored（新增 2 项空槽与探测上界回归）。
- `cargo check --workspace --release --locked`：通过，0 warnings。
- `npm run typecheck`、`npm run build`、`node scripts/v6s-persistence-check.mjs`：通过。
- `scripts/ui-check.mjs`：142/142；`scripts/ui-key-editor-check.mjs`：71/71。
- GitHub Actions `verify-windows`：通过。

## 6. 已知边界

- 本机 4 个宏槽均为空槽，非空宏槽的真实写入/回读未在本次验证中重新执行；`size > 0` 分支沿用原有名称与分块读取逻辑。
- 接收器图片写入保持只读。
- 机型支持范围与实机/静态证据边界与 v0.9.6 一致。
