# v2 阶段 1–2 实施与验证报告

版本：`0.2.0`（基于官方目录 `official-1.0.43`）  
范围：按 [ROADMAP_V2.md](ROADMAP_V2.md) 完成 **阶段 1 多设备内核** 与 **阶段 2 通用自动切换**；阶段 3 官方功能补齐、阶段 4 官方更新/固件合并通道、阶段 5 全型号真机验证仍为后续工作，不在本版本宣称完成。

## 1. 已交付能力

### 1.1 官方 12 型号目录

- `crates/huan-core/src/catalog.rs` + `catalog_models.inc.rs`：从官方 `env-models.json` 生成 12 个型号描述。字段包含中英文名、UI 文件夹、VID/PID（有线、8K 接收器、1K 接收器）、DPI 上限、DPI 阶段数、LOD 档位、有线/无线回报率档位、灯效目标设备与效果枚举、有线/接收器按键序列与接收器键表设备 ID、支持等级。
- `validate_profile_for_model`：通用校验之后按型号强制校验 DPI 上限、LOD、通道回报率、灯效模式；不静默裁剪。BEAST X / BEAST MINI 的 26000 DPI、LOD 1/2、与有线 1K–8K 限制均有单测。
- 当前 12 型号：HUAN、HUAN M、BEAST MIAO、STRIDER、影 YING、剑 X、BEAST MINI、BEAST MINI PRO、BEAST MAX、BEAST X、BEAST X PRO、BEAST G。
- 支持等级：HUAN 为 `verified`；其余为 `protocol-ready`（官方目录 + 离线仿真，不等同真机全量验证）。

### 1.2 设备与场景数据模型 v2

- `DeviceRecord`：逻辑设备 ID、目录型号、显示名、演示/真实模式、每设备 fallback、首选通道。
- `TargetSpec`：`onboard(slot)` / `local(profileId)` / `keep`。
- `SceneRule`：替代 v1 的 `AppRule(process → profile)`；包含进程/窗口标题匹配、作用域（全部设备 / 指定设备集合）、目标映射（`device:<id>`、`model:<key>`、`default`）与启用状态。
- `LocalProfile`：设备专属本地软件配置，完整参数快照；按型号能力校验。
- `SoftwareSession`：首次应用本地配置前的完整板载基线、工作槽、当前本地配置 ID；真实设备会话写入磁盘，用于异常重启后的恢复。
- 每设备独立 `profileMeta`（本地别名/主题色/图标/备注）。
- 持久化 schema v2：`hub.json` version 2；v1 迁移前保留原始文件为 `hub.v1-backup-<unix>.json`；活动日志继续保留 200 条，设备备份 40 份并按设备 ID 归属。
- 导入导出：v2 导出包含设备、场景、每设备展示外观、设备专属本地配置；导入同时接受 v1 导出并迁移（旧规则绑定到原 HUAN 设备）。

### 1.3 多设备内核与调度

- `HubService` 内部由单设备快照改为 `Vec<BackendDevice>`；每设备独立维护快照、错误、手动保持进程、软件配置会话、自动候选计时、失败重试、最后切换记录与 UI 运行视图。
- 演示模式启动三台不同型号虚拟设备：`demo-huan`（幻 HUAN 8K）、`demo-ying`（影 YING）、`demo-beastx`（花•兽 X）。它们各自具备三档配置与不同目录能力；BEAST X 验证 26000 DPI 上限、LOD 1/2 与有线回报率限制。
- 真实模式当前只扫描/管理 `huan-8k`（真实 HID 通道仍为 HUAN）；多设备真实扫描待阶段 3–5 扩展。
- 场景目标解析（`rules.rs`）：
  1. 第一条启用且对本设备生效的规则（设备专属作用域优先由规则顺序决定）；
  2. `device:<id>` 覆盖；
  3. `model:<modelKey>` 覆盖；
  4. `default`；
  5. 无规则命中时使用设备自己的 fallback（可指向板载配置、本地配置或保持）。
  规则内显式 `keep` 不会穿透到设备 fallback。
- 多设备执行：
  - 一次前台采样，为每台设备独立计算目标；
  - 每设备独立候选键、防抖计时、3 秒失败重试、错误日志节流；
  - 同设备串行写入；不同设备互不阻塞；
  - 手动切换只对当前设备设置 `manual_hold`，前台进程变化后仅解除该设备覆盖；
  - 每设备状态发布到 `AutoRuntime.devices`，选中设备镜像到旧版顶层字段兼容原有页面。
- 本地软件配置执行：
  - 第一次进入本地模式：读取（真实设备使用新鲜 HID 读取）并备份完整基线，记录工作槽为当前活动板载槽；
  - 应用：将本地配置写入工作槽，回读校验；Mock 同步更新快照；
  - 切换本地配置：复用同一工作槽，不重复备份基线；
  - 离开到板载目标或保持/手动：先完整恢复基线，再执行板载切换或保持；
  - 真实设备首次应用前会重新读取 HID 基线，避免使用最多 10 秒前的缓存快照；
  - 基线恢复失败时保留软件会话并在下一次自动/手动动作重试，不丢失恢复依据。
- 每设备失败隔离：测试向 BEAST X 注入一次写入失败，HUAN 与 YING 在同一次场景评估中正常切换；BEAST X 进入 `error` 并记录设备专属日志，约 3 秒后自动重试成功且不重复写其他设备。

### 1.4 桌面 IPC 与前端

- 新增 Tauri 命令：`cmd_select_device`、`cmd_upsert_scene`、`cmd_delete_scene`、`cmd_reorder_scenes`、`cmd_set_device_fallback`、`cmd_upsert_local_profile`、`cmd_delete_local_profile`。
- 既有 `cmd_switch_profile`、`cmd_apply_profile` 增加可选 `deviceId`（缺省为当前选中设备）；`cmd_import_config` 返回 v2 场景列表。
- 顶部多设备切换器：显示型号、连接点、当前板载/本地配置；切换当前设备会刷新对应配置中心、展示外观与活动视图。
- 自动切换页 v2：
  - 全局状态与前台应用流图、总开关、防抖选择；
  - 三设备/多设备运行卡：状态、目标、当前板载或本地配置、命中场景、手动保持/最近切换；
  - 演示控制台一次模拟前台应用，三台设备同时分别解析目标；
  - 应用场景列表：作用域、标题过滤、备注、每设备目标 chips、启用、优先级排序、编辑、删除；
  - 当前设备未命中 fallback 选择；
  - 设备本地软件配置面板：从当前活动板载配置保存为本地配置、查看摘要、删除（被场景引用时拒绝并提示）。
- 新增/编辑场景弹窗：
  - 进程名、窗口标题包含、备注、启用；
  - 全部设备 / 仅指定设备作用域；
  - 每设备目标矩阵：跟随规则默认、保持当前、板载 1..N、该设备专属本地配置；本地目标显示“按需写入并回读”标记；
  - 规则默认目标：保持当前或板载 1..3（默认/型号级目标禁止直接引用设备专属本地配置，由核心与存储双重拒绝）。
- 浏览器离线预览 `mockBridge` 重写为同一 v2 多设备语义，供 UI 自动化使用。
- 修复两个在走查中暴露的交互问题：
  1. 场景弹窗表单被 520 ms 状态轮询重置 → 副作用仅依赖对话框打开/场景身份，不再依赖每次重建的设备数组；
  2. 页面入场动画保留 transform 导致固定定位弹窗相对页面居中并溢出 → Modal 改用 React Portal 挂到 `document.body`，并补充最大高度与内部滚动；三档目标矩阵与底部按钮在 1428×932 视口完整可见。

## 2. 自动化验证

### 2.1 Rust：46 项全部通过

命令：`cargo test -p huan-core --lib`

```text
running 46 tests
..............................................
test result: ok. 46 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

新增/保留重点：

- `catalog`：12 型号数量/唯一 PID、官方差异字段、每型号默认值合法、BEAST X 拒绝超限、有线/接收器回报率通道差异、LOD 限制。
- `rules`：场景设备作用域、优先级、device > model > default 解析、显式 keep 不回落、v1 匹配规则。
- `store`：三设备与场景/本地配置持久化、引用完整性（未知设备、缺失本地配置、本地配置不能作型号/默认目标）、被引用本地配置禁止删除、v1 文件迁移与原始备份、v1 导入、v2 导出导入往返、UTF-8 BOM、软件会话持久化、按设备备份。
- `service`：
  - 三设备目录限制与选择切换；
  - 同一 Work 场景：HUAN→板载 2、YING→板载 3、BEAST X→本地“办公低延迟”；随后 Game 场景三台再次各自收敛；
  - 仅 HUAN 手动切到配置 3，保持期间 YING/BEAST X 仍完成各自规则；切到新应用后 HUAN 自动恢复；
  - 本地配置 A→B 复用工作槽、不重复备份；退出本地模式完整恢复原始板载快照并清除会话；
  - BEAST X 注入失败时其他设备成功，约 3 秒后自动重试恢复；
  - 仅指定设备作用域、型号 fallback、默认目标解析、非法目标拒绝；
  - 目录限制在配置保存与本地配置保存两侧生效（BEAST X 拒绝，YING 接受）；
  - 每设备备份恢复、演示导出/导入；
  - v1 `hub.json` 服务启动迁移且旧规则只绑定 `huan-8k`。

### 2.2 前端：Playwright 45 项全部通过，0 控制台错误

命令：`npm run typecheck`、`npm run build`、`node scripts/ui-check.mjs`（Vite dev 预览 + 三虚拟设备 mock）

```json
{ "ok": true, "checks": 45, "passed": 45, "failedChecks": [], "consoleErrors": [] }
```

覆盖：

- 顶部三设备切换、默认选中 HUAN、设备页三档槽；
- 自动切换页三设备运行卡、三条演示场景、防抖 350→200 ms；
- 模拟 Work：幻→板载 2、影→板载 3、花•兽 X→本地“办公低延迟”；
- 设备页手动把 HUAN 切到配置 3，自动页确认仅 HUAN 手动保持、其他设备状态不受影响；模拟 Game 后三台自动恢复/应用各自目标；
- 切到影 YING，只显示其本地配置；把当前配置保存为“测试影音”并删除；
- 新增场景弹窗：填写进程/标题/备注；选择幻板载 2、影本地“影音柔光”、花•兽 X 板载 1；截图后创建成功，场景行显示每设备目标 chips；
- 场景停用/启用、上移（索引 3→2）、删除；
- 配置中心：回报率、直线修正、呼吸灯、颜色修改、保存并生成备份；
- 名称与外观弹窗、活动页、设置页备份列表、深色主题设备/自动切换/配置中心三页再切回。

截图：`screenshots/02-auto-idle.png`、`10b-rule-dialog-targets.png`、`16-scene-matrix.png`、`06-local-profiles.png`、`14-auto-dark.png`、`ui-report.json` 等。

## 3. 真实设备验证（v0.2 回归）

### 3.1 接收器无线通道全字段写入/回读/恢复

`huan-live-check --full` 在 v0.2 回归时实际连接为：

```text
connected via 2.4GHz · 8K 接收器 fw=0.1.1.4 active=1 warnings=0
[full] verified all changed fields, readback warnings=0
[full] verified complete restoration of config 3
FULL LIVE CHECK PASSED
```

即：A863 8K 接收器无线通道独立完成配置 `1↔2` 往返、非活动配置 3 全部可编辑字段（DPI 阶段/独立 XY、回报率、LOD、消抖、休眠、角度、六项开关、滚轮灯效与亮度）写入、回读、完整恢复。完整日志见 `docs/evidence/live-check-full.log`。

> 注意：当前连接方式随鼠标插线/无线状态变化；此前 v1 已在 A864 有线通道完成同样测试。最终发布前再次查询设备为 `connection=receiver activeProfile=1 warnings=0`，活动配置已恢复 1。

### 3.2 真实桌面端：v1 数据迁移 → v2 场景自动切换真实鼠标 `1→2→1`

测试目录：`D:\huan-build\tauri-v2-e2e-data`（通过 `HUAN_HUB_DATA_DIR` 隔离）。

1. 放入 v1 `hub.json`：`version=1`，一条规则 `HuanAutoTarget.exe → 配置 2`，fallback 保持，防抖 300 ms。
2. 启动 v0.2.0 桌面程序，自动完成迁移：

   ```text
   after launch: version=2 devices=1 selected=huan-8k scenes=1 ruleTarget=2 migrated=True
   migrationBackup=hub.v1-backup-*.json
   ```

   原始 v1 文件保留在备份；场景 `e2e-v2-target` 的 `device:huan-8k → onboard 2`。
3. 模拟真实前台窗口 `HuanAutoTarget.exe`（Win32 `SetForegroundWindow`），前台保持稳定后：

   ```text
   [system] 已连接万灵幻 HUAN 8K: 2.4GHz · 8K 接收器 · 固件 0.1.1.4 · 当前配置 1
   [auto] 自动切换 · 万灵幻 HUAN 8K → 配置 2: HuanAutoTarget.exe 命中场景 e2e-v2-target（HUAN Auto Switch Test Target）
   REAL DEVICE: connection=receiver activeProfile=2 firmware=0.1.1.4 warnings=0
   ```

   真实桌面截图：`screenshots/21-v2-real-auto-switch.png`（设备页显示 2.4GHz·8K 接收器、配置 2 使用中）。前台测试窗口被最小化后，应用自身前台忽略逻辑保持配置 2。
4. 修改隔离数据的 v2 场景目标为 `onboard 1`，重启程序并再次把测试窗口置前：

   ```text
   [auto] 自动切换 · 万灵幻 HUAN 8K → 配置 1: HuanAutoTarget.exe 命中场景 e2e-v2-target（HUAN Auto Switch Test Target）
   FINAL REAL DEVICE: connection=receiver activeProfile=1 firmware=0.1.1.4 warnings=0
   ```

5. 测试结束关闭桌面程序与测试窗口。设备已恢复活动配置 1；测试活动记录副本见 `docs/evidence/tauri-v2-e2e-activity.json`。

### 3.3 Tauri 命令与构建

- `cargo check --workspace` 通过（huan-core 与 huan-hub-local）。
- 最终 release：`HUAN-HUB-Local.exe`、NSIS 安装包与发布包版本 `0.2.0`。

| 产物 | 大小 | SHA-256 |
|---|---:|---|
| `release/HUAN-HUB-Local.exe`（便携版 v0.2.0） | 8,005,632 字节（约 7.63 MiB） | `9e26b284cbd22ac9fd66bb7eef46b6c2b0342455e8c2e9bb564dad9516e77f54` |
| `release/HUAN-HUB-Local_0.2.0_x64-setup.exe`（NSIS 安装包） | 2,184,045 字节（约 2.08 MiB） | `b7a4acadf9959e46acf4284011f0584cc1a8dd02a64536b909f42a23458a9c4b` |

其余发布文件（便携 ZIP、源码 ZIP）的 SHA-256 记录在 `release/SHA256SUMS.txt`。最终构建产出后已再次用最终 EXE 完成真实接收器通道的 v1 迁移与场景自动切换 `1→2→1` 验收：`after auto2: connection=receiver active=2 warnings=0`，恢复后 `after restore: connection=receiver active=1 warnings=0`。

## 4. 当前边界与后续阶段

1. **真实 HID 通道仍只实现 HUAN 8K**：v0.2 的多设备运行、切换、备份、自动切换在真实硬件上仍只针对 HUAN（有线/接收器）。其他 11 型号已进入官方目录、校验与离线虚拟设备；真实扫描/读写适配与逐型号验证属于后续阶段。
2. **阶段 3 尚未实现**：按键重映射/组合、宏、完整鼠标 RGB 灯区、DPI 指示灯色、板载配置名称/重置、接收器灯光/屏幕/LCD、1K 接收器与官方配对流程、完整官方功能页面仍需按路线图补齐。
3. **真实设备本地软件配置路径未做实机写入测试**：算法与 Mock 集成测试已通过（应用、切换、回读、恢复基线、失败重试）；真实设备本次只实测了板载自动切换与全字段往返。首次在真机使用本地软件配置前建议先备份，并只在活动配置上观察验证。
4. **阶段 4 官方更新合并通道尚未实现**：上游包采集、AST 差异、安全合并、锁文件、官方升级器桥接为后续阶段；本版本没有实现固件刷写或官方更新器启动。
5. **全部型号真机验证需要对应硬件**：当前支持等级不会把仅有官方目录/仿真的型号标成“已实机验证”；后续阶段将按 L3/L2/L1 清单推进。

## 5. 下一步

1. 阶段 3 首先补“官方功能证据表”：按 12 型号的 UIFolder/HID 证据确认板载配置名/重置、灯区、按键、宏、接收器屏幕等，不再以 HUAN 字段硬编码到其他型号。
2. 在阶段 1 的多设备内核上接入真实多型号 `HidTransport/Session`，先把 HUAN 的完整官方功能补齐并回归，再逐型号推进。
3. 并行实现 `tools/upstream-sync` 与官方升级入口，让新增机型/枚举/文案可自动生成目录，协议变化可被阻断等待适配。
