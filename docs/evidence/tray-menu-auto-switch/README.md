# 托盘“自动切换配置”勾选状态验证

构建：选型验证使用本地原生 Windows 可执行文件与独立 `HUAN_HUB_DATA_DIR` 测试数据目录，随 v0.26.0 正式交付。只核对托盘菜单、设置持久化与主窗口同步，没有修改鼠标配置或执行 HID 写入。

托盘项使用原生 `CheckMenuItem`，文案固定为“自动切换配置”。启用时由 Windows 在菜单项的左侧勾选槽绘制 `✓`；停用时同一位置留空，不切换文字，也不使用暂停/播放图标。

| 操作 | 持久化结果 | 原生菜单 |
|---|---|---|
| 启用状态启动 | `autoSwitchEnabled=true` | [左侧有勾](enabled.png) |
| 点击托盘项 | `autoSwitchEnabled=false`；主窗口显示“自动切换已暂停” | [左侧无勾](disabled.png) |
| 从主窗口重新开启 | `autoSwitchEnabled=true`；再次展开托盘，勾选自动恢复 | 与启用截图一致 |

实现：`src-tauri/src/lib.rs` 中 `setup_tray` 以保存的 settings 初始化勾选值；托盘回调切换设置后显式回写真实状态，保存失败时回退；`cmd_update_settings` 成功返回后同步勾选值，因此主窗口“我的设备”“自动切换”页的操作也会更新托盘。
