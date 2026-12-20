# v3 阶段 3E 实施与验证报告：官方 HUB / 固件升级入口桥接

版本：`0.7.0`  
前置：`0.6.0`（滚轮宏、按键宏绑定）。本阶段按“保留官方驱动升级 / Bug 修复通道”的路线要求，只做官方工具的可配置启动入口，**不自行刷写固件、不修改官方升级包**。

## 1. 官方升级通道证据

官方 HUB 的中文/英文界面文案（官方前端资源）：

- `FWUpdateTips`：“最新版本固件请使用网页驱动升级” / “For the latest firmware version, please use the...”（官方 HUB 将固件升级交给官方升级器/网页驱动执行）。
- 官方界面中的配对提示要求：一根 Type-C 连接鼠标接入电脑，另一根 Type-C 连接接收器接入电脑，再点击配对。该流程需要同时连接两端并执行真实 RF 配对动作，本阶段没有在实体设备上验证配对，不开放自动配对。

因此本地 HUB 的定位是：设备配置与自动切换由本地程序完成；固件/官方驱动更新通过可配置、可审计的启动按钮进入原厂 HUB，由原厂程序负责实际升级。

## 2. 已实现能力

### 2.1 设置持久化

- `AppSettings.official_hub_path: Option<String>`，serde 缺省为 `None`，兼容旧版 `hub.json` 与旧导出文件。
- `AppSettings::validate`：
  - 去除首尾空白；空字符串归一为 `None`（清除配置）；
  - 最多 512 字符；
  - 必须为绝对路径且扩展名为 `.exe`（大小写不敏感），否则拒绝保存并返回明确错误。
- 路径随应用设置保存、导出与导入；不写入设备，不修改配置备份。

### 2.2 服务层启动桥接

`HubService` 新增：

- `detect_official_hub()`：
  1. 若已保存路径指向存在的文件，直接返回；
  2. 依次检查 `%ProgramFiles%`、`%ProgramFiles(x86)%`、`%LOCALAPPDATA%` 下的常见位置：
     `HUAN-HUB\HUAN-HUB.exe`、`HUAN HUB\HUAN-HUB.exe`、`WLMouse\HUAN-HUB\HUAN-HUB.exe`、`Programs\HUAN-HUB\HUAN-HUB.exe`；
  3. 找不到返回 `None`；不会递归扫描磁盘或读取无关程序。
- `launch_official_hub(path)`：
  - 使用传入路径，否则回退到已保存设置；两者都没有时返回“尚未配置官方 HUB 路径”；
  - 再次校验绝对路径、`.exe` 扩展名与实际文件存在性；
  - 以该可执行文件所在目录为工作目录，通过 `std::process::Command::spawn` 启动官方程序，不等待其退出、不传任何刷写参数、不在后台自动调用；
  - 记录活动日志：“已启动官方 HUB / 固件升级入口”，详情包含官方程序路径与“本程序未执行任何固件刷写；升级完成后请返回并刷新设备快照”；
  - 返回启动成功提示；路径错误、文件不存在、进程创建失败均明确返回错误。

### 2.3 Tauri 命令

- `cmd_detect_official_hub(state) -> Option<String>`
- `cmd_launch_official_hub(state, path: Option<String>) -> Result<String, String>`

### 2.4 设置页界面

“设置与备份”右侧新增“官方 HUB 与固件升级”卡片：

- 路径输入框 `aria-label="官方 HUB 可执行文件路径"`，占位示例 `C:\Program Files\HUAN-HUB\HUAN-HUB.exe`；
- 按钮：
  - **自动检测**：调用检测命令，找到则填入输入框并提示核对；
  - **保存路径**：将输入路径（空则清除）保存到设置，成功后回显已保存路径；
  - **启动官方 HUB**：校验并启动配置的可执行文件，提示启动结果并刷新活动/备份；
- 说明文字明确：固件更新只在官方 HUB 中操作，升级期间不要断开线缆或接收器；升级完成后回到本程序刷新快照；本程序不会后台自动运行官方升级器或自行刷写；
- 不把官方 HUB 嵌入为 WebView、不绕过其签名/更新校验，也不自行下载或刷入固件。

## 3. 验证

### 3.1 Rust 测试：58 项全部通过

```text
running 58 tests
..........................................................
test result: ok. 58 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

新增 `official_hub_launcher_validates_path_and_only_spawns_configured_executable`：

- 相对路径 `HUAN-HUB.exe` 被拒绝（必须绝对路径）；
- 绝对路径但扩展名 `.txt` 被拒绝；
- 仅空白的路径归一为 `None`；
- 合法绝对 `.exe` 路径保存并规范化；
- 未配置路径启动返回错误；不存在的 `.exe` 返回“找不到官方 HUB 可执行文件”；
- 将系统 `where.exe` 复制为临时隔离夹具 `official-hub-fixture.exe`，通过 `launch_official_hub(Some(path))` 成功创建进程，返回“已启动官方 HUB”，并产生活动记录“已启动官方 HUB / 固件升级入口”；
- 测试只启动隔离夹具，不启动原厂 GUI、不接触真实设备或固件。

### 3.2 Playwright：72 项全部通过，0 控制台错误

```json
{ "ok": true, "checks": 72, "passed": 72, "failedChecks": [], "consoleErrors": [] }
```

新增覆盖：

- 设置页存在官方 HUB / 固件升级卡片与“启动官方 HUB”按钮；
- 点击“自动检测”填入 `C:\Program Files\HUAN-HUB\HUAN-HUB.exe`；
- 点击“保存路径”后设置说明回显该路径并出现“官方 HUB 路径已保存”提示；
- 点击“启动官方 HUB”出现成功提示（浏览器走查使用 mockBridge，不启动真实进程）；
- 原有 68 项全部保持通过。

截图：`screenshots/12-settings.png`（包含新卡片）。

### 3.3 构建与真实设备

- v0.7.0 最终 EXE 启动烟测：进程响应正常，隔离数据目录连接真实 `2.4GHz · 8K 接收器`，活动配置 1，v2 数据正常写入。
- 本阶段没有修改设备配置/按键/宏；真实鼠标仍保持活动配置 1、电量 100%、零警告，宏槽为空。
- 未在本次自动化中真正启动原厂 HUB 进行固件升级（避免在无升级需求时运行官方升级器）；服务层的进程创建、参数校验、错误路径与活动记录通过隔离夹具验证。

## 4. 边界与后续

- 本入口是**桥接启动器**，不是固件升级实现：不解析官方升级包签名、不直接操作 BL 模式、不写 flash、不提供降级/跨版本刷写，也不替代官方更新器。
- 未实现自动检测所有安装位置（只查常见目录）；未安装到常见目录时由用户手动填写官方 HUB 可执行文件绝对路径。
- 官方 HUB 由用户自行安装/更新；本程序不自动下载官方安装包，也不绕过其校验。
- 阶段 4 的官方资源采集、AST 差异、安全目录合并、锁文件/回退将在后续单独推进；本阶段仅提前建立固件升级的人工入口。
- 接收器 LCD/麦克风正确传输通道、RF 配对、1K 接收器、完整多灯区灯效与其余型号真机适配仍未完成，阶段 3 目标保持进行中。

| 产物 | 大小 | SHA-256 |
|---|---:|---|
| `release/HUAN-HUB-Local.exe`（便携版 v0.7.0） | 8,423,936 字节（约 8.03 MiB） | `a9cccbf6d60817a62f35f5e0854f5fb633e51c252bfd9bc0f8a44520adc907c2` |
| `release/HUAN-HUB-Local_0.7.0_x64-setup.exe`（NSIS 安装包） | 2,363,735 字节（约 2.25 MiB） | `49704a952c942b3391d32c196d1f1cc06a81d2bf794d218ef08494ebba59ed21` |

其余发布文件（便携 ZIP、源码 ZIP）的 SHA-256 记录在 `release/SHA256SUMS.txt`。最终 v0.7.0 EXE 已完成启动烟测：进程响应正常，隔离数据目录首启连接真实 `2.4GHz · 8K 接收器`，当前配置 1，v2 数据正常写入。
