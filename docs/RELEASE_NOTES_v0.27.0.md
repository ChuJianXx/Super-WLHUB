# Super WLHUB v0.27.0

**设备主卡性能概览、整卡式自动切换开关，以及保存状态胶囊光学校正。**

发布日期：2026-12-21  
许可证：[MITNC-1.0](https://github.com/ChuJianXx/Super-WLHUB/blob/v0.27.0/LICENSE)（SPDX：`LicenseRef-MITNC-1.0`，未变）  
上一正式版：[v0.26.0](https://github.com/ChuJianXx/Super-WLHUB/releases/tag/v0.26.0)

本版在 v0.26.0 的界面稳态、原生托盘勾选、设备页保留与导航/轮询修复之上，完成设备主卡和配置页保存状态的两项界面调整。所有版本清单一并升至 **0.27.0**。接收器模块仍冻结，未新增或解冻任何写入功能。

## 1. 设备主卡恢复三张传感器性能概览卡

- 在当前 DPI、回报率、静默高度下方恢复 **消抖、休眠、角度调整** 三张概览卡，分别显示当前生效配置的 `ms`、`min`（或“关闭”）及带正负号的角度值。
- 三张卡为只读摘要，沿用顶部指标卡的三列网格、圆角、图标底座、标签与数值字重；修改数值仍统一在“配置”页完成。

![设备主卡浅色开启态](../screenshots/ui-device-performance-cards/light-on.png)

## 2. 自动切换改为同款整卡开关

- 去掉原大号状态卡、蓝线标注的说明小字和“管理规则”快捷链接；规则管理继续在顶部“自动切换”页进行。
- 自动切换位于“编辑当前配置”右侧，**整张胶囊卡片本身是 `role="switch"` 的按钮**。点击卡片任意位置（包括边缘留白）即可切换，内部不再嵌套独立开关或按钮。
- 左侧为 16px 雷达小图标，后接固定的“自动切换”文字，不显示“已开启/已暂停”等额外文案。
- 与左侧按钮同为 **134 × 38px**、全圆角、12.5px 字号、600 字重、17px 左右内边距与 7px 图标间距。
- 开启时整卡为品牌绿色渐变与绿边；关闭时为绿色描边、透明绿色微染底与柔和绿色光晕。亮暗主题均保留相应语义。
- 动效与左侧按钮一致：全部过渡为 0.16s，悬停上移 1px，阴影由 `0 8px 18px` 放大为 `0 11px 24px`；开启与关闭态均适用。标签、图标和宽度在切换时保持不动。
- 点击只切换原有 `autoSwitchEnabled` 设置，保存失败回退及托盘原生勾选项同步行为保持不变。

![设备主卡浅色关闭态](../screenshots/ui-device-performance-cards/light-off.png)

![设备主卡深色开启态](../screenshots/ui-device-performance-cards/dark-on.png)

## 3. “修改后自动保存并回读”胶囊光学校正

- 配置页顶部保存状态胶囊内，文字此前相对时钟图标仍略偏上；现将文字下移至 **2.25px** 作光学校正，图标保持水平、垂直居中，文字墨迹中线与图标和胶囊中线对齐。
- 胶囊宽度、图标、状态切换、自动保存与回读协议均未改变。

![原生保存状态胶囊校正后特写](evidence/v0270-save-status-closeup.png)

## 4. 验证

- 设备主卡专项 `scripts/ui-device-performance-cards-check.mjs`：**20 / 20**。包含三卡真实 Mock 值、只读角色、原状态卡移除、整卡 `role="switch"`、内部零嵌套控件、雷达图标位于文字左侧、与编辑按钮等宽等高、点击边缘留白可切换、亮暗开关计算样式、两种状态悬停 `translateY(-1px)` 和阴影放大、六档宽无横向溢出。
- Browser Mock 全套：**453 / 453**。主 UI 141、DPI 45、右键 37、交接 21、亮暗多宽 64、键码/宏 68、切档跨页 9、同步轨道图标 13、自动切换稳态 19、导航性能 7、轮询恢复 9、设备主卡 20。
- 保存状态胶囊的几何核对：文字盒中心下移 **2.25px**，时钟图标中心偏移 **0px**；截图复核图标与中文字形视觉居中。
- Rust 核心库 **76 / 76**；TypeScript `tsc --noEmit`、Vite production build、Tauri Windows x64 Release 与 NSIS currentUser 安装器均通过，见下方汇总。
- 自动化只使用内存 Mock；原生程序仅做只读状态、导航、外观及已有开关的运行核对，没有新增真实 HID 写入。

## 验证汇总

| 验证 | 结果 |
|---|---:|
| Browser Mock 全套 | **453 / 453** |
| Rust 核心库 | **76 / 76** |
| TypeScript `tsc --noEmit` | 通过 |
| Vite production build | 通过 |
| Tauri Windows x64 Release | 通过 |
| NSIS currentUser 安装器 | 通过 |

正式桌面程序已在真实 HUAN 8K 与接收器在线状态启动，文件版本与产品版本均为 **0.27.0**，设置页“关于 Super WLHUB”显示 `v0.27.0`；[原生设备页](evidence/v0270-device-hero.webp)、[原生配置页保存状态](evidence/v0270-config-save-status.webp)、[原生版本页](evidence/v0270-settings-version.webp)。原生核对只切换了查看页面，没有改动鼠标配置。

## 正式资产

版本统一为 **0.27.0**：npm、Cargo workspace、Tauri 配置、Mock 版本、原生文件/产品版本、安装器、便携包与文档。

| 资产 | 说明 |
|---|---|
| `Super-WLHUB.exe` | 正式桌面程序，产品版本与文件版本 `0.27.0` |
| `Super-WLHUB_0.27.0_x64-setup.exe` | Windows x64 NSIS currentUser 安装器 |
| `Super-WLHUB_0.27.0_windows_x64_portable.zip` | 便携包，含程序、MITNC 许可证、使用指南与第三方声明 |
| `SHA256SUMS.txt` | 三个二进制资产的 SHA-256 |
| `LICENSE` | MITNC-1.0 完整许可正文，未变 |

```text
8b042f67c46e8dd4ea3ab16cea429747ed54f62b28d89eca54966ce524cef7aa  Super-WLHUB.exe
265930011995ddaa9553e032ff0cfcc2623184c2585b00a36ac4485317a53048  Super-WLHUB_0.27.0_x64-setup.exe
0755d4ee3b8224d31d917a65c241db8fcd2028f1265f921b842634e2a19defe2  Super-WLHUB_0.27.0_windows_x64_portable.zip
```

正式发布页：<https://github.com/ChuJianXx/Super-WLHUB/releases/tag/v0.27.0>
