# 第三方材料说明

本项目的 Rust 后端、自动切换引擎、前端代码与文档为本项目原创实现，按根目录 `LICENSE` 的 MIT 许可证发布。

## 协议研究与基础项目

- 协议入口、固件证据与滚轮灯效修复参考：[ChuJianXx/huan-wheel-light-fix](https://github.com/ChuJianXx/huan-wheel-light-fix)。该仓库本身未附许可证，本项目只依据其中公开的技术事实进行独立重新实现，未复制其代码文件。
- HID 方法、模型能力表与设备通信细节来自用户授权参考的本机 HUAN-HUB / WL MOUSE 公开前端资源（`index-vmVmqQk-.js`、`env-models.json` 等）。本项目没有打包厂商 JavaScript、WASM、升级器或固件。

## 品牌与图片素材

以下图片从本机已有的 HUAN-HUB 成品目录复制，用于本地界面的品牌识别与设备展示，其著作权归原权利人所有，不包含在本项目的 MIT 许可范围内：

- `public/brand/wlmouse-light.png`、`public/brand/wlmouse-dark.png`：WLMOUSE 标识。
- `public/brand/huan-hero.png`：万灵幻 HUAN 产品展示图。
- `public/brand/receiver.png`：8K 接收器展示图。
- `public/brand/huan-black.png`：幻系列黑色款展示图（备用）。

应用图标 `src-tauri/icons/*` 与 `public/brand/app-icon.png` 为本项目用脚本绘制的原创图标。

本项目是独立的本地工具，不是万灵 / WLMOUSE 官方发行版。
