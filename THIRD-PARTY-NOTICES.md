# 第三方材料说明

本项目的 Rust 后端、自动切换引擎、前端代码与原创文档按根目录 `LICENSE` 的 **MITNC-1.0（MIT + NO CLAUDE License，SPDX：`LicenseRef-MITNC-1.0`）** 发布。许可证正文来自 [the-shop/mitnc](https://github.com/the-shop/mitnc)（`main` 提交 `c60939f0d38bcd3368c16680de33d2cf96adb87a`），版权行按上游应用说明替换为 `Super WLHUB contributors`；第三方依赖、厂商图片及素材继续适用各自原有许可，不因本项目更换许可证而改变。

## 协议研究与基础项目

- 协议入口、固件证据与滚轮灯效修复参考：[ChuJianXx/huan-wheel-light-fix](https://github.com/ChuJianXx/huan-wheel-light-fix)。该仓库本身未附许可证，本项目只依据其中公开的技术事实进行独立重新实现，未复制其代码文件。
- HID 方法、模型能力表与设备通信细节来自用户授权参考的本机 HUAN-HUB / WL MOUSE 公开前端资源（`index-vmVmqQk-.js`、`env-models.json` 等）。本项目没有打包厂商 JavaScript、WASM、升级器或固件。

## SuperOyrein 原站前端（由刃 PONG ZERO 适配）

- `public/oyrein/` 的原站 HTML、JavaScript、CSS、字体和图片派生自 [Nuitfanee/superoyrein](https://github.com/Nuitfanee/superoyrein)，pin `0b192df3db7f2c8548a6e502ab42ba90ac0dad0d`。上游采用 MIT 许可，`Copyright (c) 2026 Nuitfanee`；许可副本随正式发行物以 `LICENSE-SuperOyrein-MIT.txt` 提供，来源声明见 `NOTICE-SuperOyrein.md`。
- 上游发布与下载入口：[Nuitfanee/superoyrein Releases](https://github.com/Nuitfanee/superoyrein/releases)、[上游云端下载](https://wwbwg.lanzouv.com/b0szcm9he)（提取码 `1234`）。这些是上游固件/发行物的外链；本项目自身不打包、不下载、不刷写固件。
- 为了同源嵌入本地桌面壳，上游构建文件只做了有限的集成改动：将 `/assets/` 路径改为 `/oyrein/assets/`，在 `index.html` 中加载 `bridge.js`，并在嵌入模式下把 HID 管理器指向本地桥。原站业务逻辑、页面结构和主题未重写；逐文件来源与修改后完整性以 `public/oyrein/UPSTREAM.sha256` 为准。
- 原站随包分发的字体、图片等素材仍受各自原权利人许可约束；本项目只按上游构建产物原样分发，不将其声称为本项目原创或纳为 MITNC 许可。由刃固件、厂商升级器与刷写程序没有打包进本仓库或正式发行 exe。

## 品牌与图片素材

以下图片从本机已有的 HUAN-HUB 成品目录复制，用于本地界面的品牌识别与设备展示，其著作权归原权利人所有，不包含在本项目的 MITNC 许可范围内：

- `public/brand/wlmouse-light.png`、`public/brand/wlmouse-dark.png`：WLMOUSE 标识。
- `public/brand/huan-hero.png`、`public/brand/huan-black.png`：万灵幻 HUAN 星粉与曜黑官方渲染图（分别与官方 `WLX_HUAN/Colors/5.png`、`Colors/3.png` 一致）。
- `public/brand/receiver.png`：8K 接收器展示图。
- `public/models/**`：官方 HUB 1.0.43 各鼠标型号的颜色/样式渲染图；来源目录、公开路径与逐文件 SHA-256 见 `public/models/SOURCES.json`。这些图片原样复制，未修改像素，不属于本项目 MITNC 许可范围。
- `public/receiver-presets/**`：官方 HUB 1.0.43 `WLX_HUAN/Screen/WL` 随附的 25 款接收器屏幕 GIF/PNG 预设，按官方清单顺序用于浏览预览；来源与逐文件 SHA-256 见该目录 `SOURCES.json`，原图不属于本项目 MITNC 许可范围。

应用图标 `src-tauri/icons/*` 与 `public/brand/app-icon.png` 为本项目用脚本绘制的原创图标。

本项目是独立的本地工具，不是万灵 / WLMOUSE 官方发行版。
