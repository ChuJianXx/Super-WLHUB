# 验证报告

> v0.2.0 更新：本文件下方为 v1.0（0.1.0）首次交付的历史验证。v0.2 已完成官方 12 型号目录、多设备内核、每设备目标场景和本地软件配置；A863 接收器无线通道已独立完成全字段写入/回读/恢复与真实场景自动切换。v2 的 46 项 Rust 测试、45 项 Playwright 检查与真机结果见 [V2_PHASE1_2_REPORT.md](V2_PHASE1_2_REPORT.md)。下方“A863 未脱离有线复测”的限制已由 v0.2 回归关闭。

验证日期：2026-12-20（Asia/Shanghai）  
环境：Windows NT 10.0.26300 x64 · 显示缩放 125% · 2560×1440 桌面  
测试设备：万灵幻 HUAN 8K，固件 `0.1.1.4`，USB 有线 `36A7:A864`；8K 接收器 `36A7:A863`（固件通道 `0.1.1.4`）

## 1. 结论

- **真实设备读取**：三档全部目标字段读取成功，零警告，与用户原厂 HUB 显示的关键状态（配置、DPI、回报率）一致。
- **真实设备写入**：在非活动配置 3 上完成了覆盖全部可编辑字段的真实写入、回读校验和完整还原；活动配置 1 未改动，配置 3 被完整恢复。
- **真实桌面端自动切换**：Tauri release 桌面程序连接真实 A864，监听真实 Windows 前台窗口；规则命中 `HuanAutoTarget.exe` 后自动把真实鼠标从配置 1 切到配置 2。随后通过同一条自动路径恢复回配置 1，并验证最终活动配置为 1。
- **自动化测试**：Rust 核心 28 项测试全部通过；Playwright 无头 Edge 界面走查 25 项检查全部通过、0 控制台错误。
- **桌面构建**：Tauri 2 release 可执行文件与 NSIS 安装包均成功生成。

## 2. 实机读取结果

工具：`cargo run -p huan-core --bin huan-snapshot`（只读）。

```text
model=HUAN 8K
connection=wired  connectionLabel=USB 有线直连
firmware=0.1.1.4  receiverFirmware=0.1.1.4  receiverAvailable=true
activeProfile=1  warnings=0
```

| 配置 | DPI 阶段（启用数） | 当前阶段/DPI | 回报率 | LOD | 消抖 | 休眠 | 角度 | 开关 / 特殊 |
|---|---|---|---|---|---|---|---|---|
| 1 | 500×500, 1100×1100（2） | 阶段 2 / 1100 | 2000 Hz | 1.0 mm | 4 ms | 300 s | 0° | 直线修正关；移动同步、按键组合、高速、极速开；波纹关；独立 XY 关 |
| 2 | 500×500, 1100×1100（2） | 阶段 2 / 1100 | 2000 Hz | 1.0 mm | 4 ms | 300 s | 0° | 同配置 1 |
| 3 | 400, 800, 1600, 3200, 6400, 30000（6） | 阶段 3 / 1600 | 1000 Hz | 1.0 mm | 0 ms | 60 s | 0° | 直线修正/移动同步/高速/波纹/极速关；按键组合开；独立 XY 关 |

滚轮灯效（区域 0）：

| 配置 | 模式 | 主色 | 亮度 | 速度 |
|---|---|---|---:|---:|
| 1 | 常亮 | `#00FFB7` | 255 | 6 |
| 2 | 常亮 | `#2F00FF` | 255 | 6 |
| 3 | 关闭 | 保留原色 `#FF0000` | 255 | 6 |

无线电池：当前 A864 有线通道下设备按协议返回 `A3`（不可用），程序正确显示“有线供电”；原厂 HUB 在无线时显示的 100% 电量不冲突。

## 3. 真实设备写入/回读/恢复验证

工具：`cargo run -p huan-core --bin huan-live-check -- --full`，完整日志见 [docs/evidence/live-check-full.log](evidence/live-check-full.log)。

### 3.1 配置切换往返

```text
[1/4] switch 1 -> 2      verified active=2
[2/4] switch back 2 -> 1 verified active=1
```

### 3.2 非活动配置 3 全字段临时变更

从配置 3 的原始快照出发，通过 `write_profile_diff` 一次写入以下全部变化，并在设备持久化后回读：

| 字段 | 原始值 | 临时目标值 | 回读结果 |
|---|---|---|---|
| DPI 启用阶段数 | 6 | 5 | 通过 |
| 独立 XY | 关 | 开 | 通过 |
| DPI 阶段 | 400×400、800×800 … | 500×900、1000×1400 … | 通过 |
| 当前 DPI 阶段 | 3 | 3 | 保持 |
| 回报率 | 1000 Hz | 2000 Hz | 通过 |
| LOD | 1.0 mm | 2.0 mm | 通过 |
| 按键消抖 | 0 ms | 5 ms | 通过 |
| 休眠时间 | 60 s | 120 s | 通过 |
| 角度调整 | 0° | +5° | 通过 |
| 直线修正 | 关 | 开 | 通过 |
| 移动同步 | 关 | 开 | 通过 |
| 按键组合 | 开 | 关 | 通过 |
| 高速模式 | 关 | 开 | 通过 |
| 波纹控制 | 关 | 开 | 通过 |
| 极速模式 | 关 | 开 | 通过 |
| 滚轮灯效 | 关闭 / `#FF0000` | 常亮 / `#33CC88` | 通过 |
| 滚轮亮度 | 255 | 180 | 通过 |

关键日志：

```text
[full] verified all changed fields, readback warnings=0
[full] restoring original config 3
[full] verified complete restoration of config 3
FULL LIVE CHECK PASSED
```

随后重新只读确认：活动配置仍为 1；配置 3 恢复为六阶段 `400/800/1600/3200/6400/30000`、当前阶段 3、1000 Hz、LOD 1.0、消抖 0、休眠 60 s、角度 0°、开关与灯效/亮度全部与初始快照一致。

> 测试过程中发现并修复了一个回读比较问题：设备只返回已启用数量的 DPI 阶段，停用槽位由读取器补默认值；现在比较 DPI 时只比较 `dpi_stage_count` 范围内的活动槽位，不再把未启用槽位误判为写入失败。增加对应单元测试。

### 3.3 关闭模式色表的保护

配置 3 原始灯效为关闭（模式 0），其载荷中仍保留 21 字节原厂色表。全字段测试将其设为常亮 `#33CC88` 后恢复，最终读回模式 0、主色 `#FF0000`、亮度 255，原始 24 字节载荷完全一致，未重写或清零其余色表字节。

## 4. 真实桌面端自动切换验收

测试数据目录隔离：`D:\huan-build\tauri-e2e-data`（通过 `HUAN_HUB_DATA_DIR` 指定，不污染正式用户配置）。

1. 启动 release 桌面程序 `HUAN-HUB-Local.exe --show`，连接真实 A864。落盘记录：

   ```text
   [system] 已连接万灵幻 HUAN 8K: USB 有线直连 · 固件 0.1.1.4 · 当前配置 1
   ```

2. 初始规则：`HuanAutoTarget.exe → 配置 2`，防抖 350 ms，未命中保持当前。
3. 启动真实 WinForms 前台测试窗口 `HuanAutoTarget.exe` 并切换为系统前台。
4. 自动引擎命中并切换；隔离数据中的真实活动记录：

   ```text
   [auto] 自动切换到配置 2: HuanAutoTarget.exe 命中规则 e2e-target（HUAN Auto Switch Test Target）
   ```

5. 同时用只读 CLI 查询真实鼠标：`connection=wired activeProfile=2 firmware=0.1.1.4 warnings=0`。
6. 桌面端界面同步显示“配置 2 · 使用中”、自动切换卡片“HuanAutoTarget.exe 匹配配置 2，当前已生效”。真实桌面截图：[screenshots/20-tauri-real-auto-switched.png](../screenshots/20-tauri-real-auto-switched.png)。
7. 关闭程序与测试窗口；将隔离规则目标改为配置 1，重新启动桌面程序并再次把测试窗口切为前台。自动引擎通过同一条真实设备路径切回：

   ```text
   [auto] 自动切换到配置 1: HuanAutoTarget.exe 命中规则 e2e-target（HUAN Auto Switch Test Target）
   REAL DEVICE AFTER RESTORE: activeProfile=1 connection=wired warnings=0
   ```

8. 测试结束后关闭桌面程序与测试窗口，鼠标保持原始活动配置 1。

## 5. 自动化测试

### 5.1 Rust 核心（28 项全部通过）

命令：`cargo test -p huan-core --lib`

```text
running 28 tests
............................
test result: ok. 28 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

覆盖内容：

- 64 字节请求/响应封包、报告 ID 前缀、状态 A1/A3/A4 区分、接收器报告类型 0 兼容。
- DPI 阶段解析（实测载荷）、停用槽位回读比较、回报率映射、LOD 编码、角度补码、滚轮灯效色表保留与规范化。
- 规则进程匹配不区分大小写、窗口标题 Unicode 关键词、顺序优先与停用跳过。
- 本地持久化、重开恢复、校验失败拒绝、导入导出往返、备份读写与路径穿越拒绝、UTF-8 BOM 兼容。
- 虚拟设备切换/应用/非法值保护。
- 演示模式集成：真实后台线程、防抖、规则触发、手动覆盖保持、切换前台恢复自动、备份恢复、服务级导入导出。
- 前台窗口接口在当前桌面会话可正常调用且不崩溃。

### 5.2 前端与界面走查（25 项全部通过，0 控制台错误）

命令：`npm run typecheck`、`npm run build`、`node scripts/ui-check.mjs`

```json
{
  "ok": true,
  "checks": 25,
  "failedChecks": [],
  "consoleErrors": []
}
```

Playwright 使用本机 Edge 无头模式在 1428×932 视口运行，步骤：

1. 设备页真实布局与设备信息加载（演示设备）。
2. 自动切换页加载三条演示规则；通过界面把防抖从 600 ms 调到 350 ms，校验界面与设置同步。
3. 点击演示控制台 `HuanDemo-Work`，观察候选态并触发自动切换到配置 2，规则命中高亮、目标配置为配置 2。
4. 返回设备页确认“配置 2 · 使用中”同步更新。
5. 配置中心选择配置 2，修改回报率 4K、直线修正、滚轮呼吸、颜色 `#FF5CB8`，保存；验证未保存标记消失、成功提示出现、设备回读更新。
6. 打开并关闭“名称与外观”弹窗（三档标签）。
7. 打开规则弹窗，验证运行应用枚举与搜索列表展示。
8. 活动页统计、时间线与自动切换记录展示。
9. 设置页导入导出按钮与自动备份列表展示（保存后备份非空）。
10. 切换深色主题，检查设备、自动切换、配置中心三页截图，再切回浅色。
11. 新增带窗口标题与备注的规则（目标配置 2），验证列表数量 4；上移优先级；删除规则，数量回到 3。

截图与机器可读报告位于 `screenshots/` 与 [screenshots/ui-report.json](../screenshots/ui-report.json)。

### 5.3 真实桌面窗口检查

- Tauri release 进程响应正常，主窗口标题 `HUAN HUB Local`。
- 在 125% 显示缩放下窗口实际物理尺寸约 1803×1175，完整适配 2560×1440 桌面，无裁切；DPI-aware 屏幕截图见 [screenshots/19-tauri-real-device.png](../screenshots/19-tauri-real-device.png)（测试阶段截图）。
- 真实设备连接后界面显示 USB 有线直连、固件 0.1.1.4、当前配置 1、当前 DPI 1100、回报率 2K、LOD 1 mm、接收器固件 0.1.1.4、当前前台 `HUAN-HUB-Local.exe`、保持当前配置（自身前台忽略逻辑生效）。

## 6. 构建产物

构建命令：`$env:NSIS_PATH = 'C:\Program Files (x86)\NSIS'; npm run tauri build -- --bundles nsis`

构建结果：Tauri CLI 2.13.1 / `tauri-bundler`，Release 编译 52.42 秒，NSIS 3.13 成功生成 1 个安装包。

| 产物 | 大小 | SHA-256 |
|---|---:|---|
| `release/HUAN-HUB-Local.exe`（便携版） | 7,610,368 字节（约 7.26 MiB） | `14d8ccbae8bc42709e011e7e543afb611c1886ed97df321ddad47ccd4be4dd4a` |
| `release/HUAN-HUB-Local_0.1.0_x64-setup.exe`（NSIS 安装包） | 2,083,195 字节（约 1.99 MiB） | `f8e484ec302d2f7326c94479f8cca9ec632f21f19c5ffb7dc3582f372de0eb4a` |

其余打包产物与哈希：

- `release/HUAN-HUB-Local_0.1.0_windows_x64_portable.zip`：可直接解压运行，内含可执行文件、README、使用/协议/架构/验证文档与截图。
- `release/HUAN-HUB-Local_0.1.0_source.zip`：完整源码（不含依赖目录、构建缓存与发布目录）。
- `release/SHA256SUMS.txt`：所有发布文件的 SHA-256 清单。
- `release/HUAN-HUB-Local-portable/`：打包前的便携目录。

说明：安装包按配置跳过 WebView2 Runtime 打包（安装体积约 2 MiB），目标系统需已有 Microsoft Edge WebView2 Runtime（Windows 11 默认具备，Windows 10 可由系统更新或微软官网安装）。本次没有执行安装器静默安装/卸载测试；真实桌面验收直接使用 release 可执行文件。最终二进制在隔离数据目录下带 UTF-8 BOM 的配置启动验证通过：BOM 配置未损坏、规则保留、成功连接真实 A864 且活动配置为 1（见 `screenshots/19-tauri-real-device.png`）。

便携 ZIP 另行解压到 `D:\huan-build\portable-smoke` 进行了实际启动检查：进程响应正常、主窗口标题 `HUAN HUB Local`，使用独立数据目录首次运行即连接真实 A864，日志记录“已连接万灵幻 HUAN 8K · USB 有线直连 · 固件 0.1.1.4 · 当前配置 1”。源码 ZIP 已检查不含 `node_modules`、`release` 与构建缓存目录。

## 7. 已知边界

1. **A863 无线独立状态**：本机测试时鼠标有线 A864 同时在线，A863 的报告类型 2 返回 `A4` 忙，报告类型 0 能读取接收器自身固件 v0.1.1.4。程序对忙状态有重试，并在无 A864 时尝试使用无线鼠标通道；该路径在本机未脱离有线状态下完成整机读写复测。接收器固件探测与 A864 同通道读写均已实测。
2. **物理灯光**：自动化只能验证设备读回的数据。写入配置 3 滚轮灯效时配置 3 非活动，因此物理灯光变化未由自动测试肉眼确认；配置 1/2 的实际灯色由原厂 HUB 显示与读回数据相互印证。建议用户在活动配置上用自动备份做一次目视确认。
3. **按键重映射、宏、整鼠 RGB、DPI 指示灯、接收器 LCD、配置名写入、固件刷写**：不在本版本实现范围。
4. **A863 共用型号**：幻 M（A859）共用 A863 接收器，本程序依据握手返回的设备 PID 只接受 A864，不会把不适合的配置写入幻 M。
5. **Windows 特有功能**：前台进程监听、托盘、当前用户开机自启与窗口捕获均为 Windows 实现；本版本面向 Windows 10/11 x64。
6. **未逐一物理验证的 UI 组合**：所有 23 个 Tauri 命令已通过编译与绑定；主要流程在浏览器预览中走查，真实桌面端实测了设备读取、规则自动切换、界面同步、真实窗口截图与进程关闭。导入文件选择、托盘菜单/退出、安装器与系统重启后的开机自启属于依赖系统交互的路径，已按代码检查但未做重启级自动化测试。

## 8. 复现命令

```powershell
. .\scripts\env.ps1
npm run typecheck
npm run build
cargo test -p huan-core --lib
npm run dev                         # 另开终端；用于浏览器演示模式 UI
node scripts/ui-check.mjs           # 需要 npm run dev 正在监听 127.0.0.1:1420

cargo run -p huan-core --bin huan-snapshot
cargo run -p huan-core --bin huan-live-check -- --full

$env:NSIS_PATH = 'C:\Program Files (x86)\NSIS'
npm run tauri build -- --bundles nsis
.\scripts\package-release.ps1
```

> 实机校验前请退出原厂 HUB、本程序与其他鼠标工具。`huan-live-check --full` 会先把活动配置切到另一档再切回，并在一个非活动配置上临时修改全部可编辑字段后完整恢复。
