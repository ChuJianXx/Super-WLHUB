# Super WLHUB v0.27.1

**无设备时自动切换页保持连接引导，运行详情与重试小字从界面移除。**

发布日期：2026-12-21  
许可证：[MITNC-1.0](https://github.com/ChuJianXx/Super-WLHUB/blob/v0.27.1/LICENSE)（SPDX：`LicenseRef-MITNC-1.0`，未变）  
上一正式版：[v0.27.0](https://github.com/ChuJianXx/Super-WLHUB/releases/tag/v0.27.0)

本版是 v0.27.0 的界面缺陷修复，版本只递增最后一位。保留全部既有功能、数据结构、设置持久化与接收器冻结边界，没有新增 HID 写入或 Rust 服务逻辑改动。

## 1. 没有在线设备时不再显示自动切换正在运行或等待重试

- 没有连接鼠标时，自动切换页直接渲染与配置页同款的连接引导面板，而不是旧设备运行卡、红色重试标题或“已开启”徽章。
- 空状态由页头“自动切换”、雷达图标底座、“连接设备后即可使用自动切换”以及“前往我的设备”主按钮组成；不渲染总开关、快速开关、新增场景、运行卡、场景列表、本地配置区或演示控制台。
- 两个空状态共用 `profiles-empty` 规格：同宽高、位置、26px 圆角、内边距、背景、66px 图标底座、21px 标题和主按钮尺寸；浅色、深色以及 1428 / 1120 / 980 / 760 宽均无横向溢出。
- 采用展示层即时门控，不等待后台启停，也不清除用户持久化的 `autoSwitchEnabled`。重新连接后立即恢复原自动切换页、三张设备卡与原来的启用状态，无需重开开关。

![真实无鼠标连接时的原生自动切换页](evidence/v0271-auto-disconnected-fix.webp)

## 2. 运行详情与恢复重试小字不再进入任何界面

- 删除自动切换页顶栏状态区和设备运行卡中的两套详情段落，不再输出设备名、恢复失败原因、尝试次数或随倒计时变化的 `2192 ms 后重试` 等小字。
- 删除渲染节点及其提示属性，不靠透明、零高度或隐藏文字规避显示；底层状态诊断即使仍存在，页面文本、DOM 段落与 `title` 均不包含这些内容。
- 设备在线且确有异常时，只保留简洁短标题“切换需要处理”，三张运行卡同步使用该短标题；故障解除后恢复“自动切换正在守护”等常规短标题。
- 原有持久化设置、自动切换行为、错误回退、托盘原生勾选项与保存/回读协议未改。

![设备在线且发生恢复错误时仅显示短标题](../screenshots/ui-auto-disconnected/auto-connected-error-concise.png)

## 3. 验证

| 验证 | 结果 |
|---|---:|
| Browser Mock 全套 | **472 / 472** |
| 新增断连／异常文案专项 | **19 / 19** |
| Rust 核心库 | **76 / 76** |
| TypeScript `tsc --noEmit` | 通过 |
| Vite production build | 通过 |
| Tauri Windows x64 Release | 通过 |
| NSIS currentUser 安装器 | 通过 |

断连专项在内存 Mock 中模拟零在线设备、空设备快照、仍启用的持久化开关和底层恢复重试文本，确认整页只剩连接引导、与配置页空状态的计算样式和几何一致、重连即恢复，并验证设备在线异常时界面只显示“切换需要处理”。最终原生程序以“等待万灵设备连接”的真实断连状态启动核对，文件/产品版本与设置页均显示 `0.27.1`：[原生断连截图](evidence/v0271-auto-disconnected-fix.webp)、[原生版本页](evidence/v0271-settings-version.webp)。原生核对只查看页面，没有执行设备写入。

## 正式资产

版本统一为 **0.27.1**：npm、Cargo workspace、Tauri 配置、Mock 版本、原生文件/产品版本、安装器、便携包与文档。

| 资产 | 说明 |
|---|---|
| `Super-WLHUB.exe` | 正式桌面程序，产品版本与文件版本 `0.27.1` |
| `Super-WLHUB_0.27.1_x64-setup.exe` | Windows x64 NSIS currentUser 安装器 |
| `Super-WLHUB_0.27.1_windows_x64_portable.zip` | 便携包，含程序、MITNC 许可证、使用指南与第三方声明 |
| `SHA256SUMS.txt` | 三个二进制资产的 SHA-256 |
| `LICENSE` | MITNC-1.0 完整许可正文，未变 |

```text
f87fdaf730f201b8fa213cd569d904f47b75c1510106df3434dc80ede9c93131  Super-WLHUB.exe
11b28a85db08ac7ce4b784f78761e5c687d711bdd43c0a9269140363f5f56e10  Super-WLHUB_0.27.1_x64-setup.exe
dab5e487db48112327f9a4f338d8642e5b28fa2756ce25a1e4f913fef2be1fa0  Super-WLHUB_0.27.1_windows_x64_portable.zip
```

正式发布页：<https://github.com/ChuJianXx/Super-WLHUB/releases/tag/v0.27.1>
