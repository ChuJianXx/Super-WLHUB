# Super WLHUB v0.23.5：紧急安全回滚

## 重要

v0.23.4 的接收器图片写入已在 GitHub 撤下。用户真机测试出现写入报错，随后接收器约一分钟周期断连，只有恢复接收器出厂才稳定。该问题与此前 v0.20.0 RF 配对事故的接收器侧现象相同。

**请停止使用 v0.23.4 的“应用到屏幕 / 更换主图 / 添加随机图”。** 已安装 v0.23.5 后接收器恢复只读。

## v0.23.5 处置

- 接收器卡片明确显示“只读安全模式 · 图片写入已暂停”。
- 界面不渲染暂存图片、应用到屏幕、更换主图、添加随机图、设为主图或移除按钮。
- Rust `apply_receiver_image_set` 在任何 HID 操作前立即返回暂停错误。
- Tauri 接收器图片编程入口：`cmd_apply_receiver_image_set`、`cmd_replace_receiver_main_image`、`cmd_restore_receiver_images_from_latest_export`、`cmd_clear_receiver_image_expressions` 全部直接返回暂停错误，不触碰接收器。
- 保留只读当前图片、25 款官方预设预览、屏幕显示/麦克风开关与页面布局修复。
- 真正图片写入功能撤回，不能视为已完成。

如接收器已出现周期断连：使用官方 HUB 对接收器恢复出厂设置，再重新配对。若写入报错后设备仍在枚举，先停止本项目写入并恢复设备，不反复重试。

详细技术对照见 `docs/V12_RECEIVER_WRITE_INCIDENT.md`。
