# Super WLHUB — 接手规则（GPT / 其他协作者先读）

## 当前任务：只做 UI 设计

本仓库现在交给 GPT 继续 **Super WLHUB 的界面与交互设计**。先读 `docs/UI_DESIGN_HANDOFF.md`；它包含 Mock 启动、页面地图、设计令牌、截图、可改范围、测试方法和第一批建议任务。

## 硬性边界：幻接收器模块已冻结

- **幻接收器（HUAN receiver）专属模块暂停开发、暂停改版。** 不要再设计、修复、重构、扩展或验证屏幕图片、随机图、图片写入、图片槽、配对、固件升级、接收器清除/恢复等模块。
- 这些功能由 **万灵官方 HUB** 提供。用户文案应明确写“请前往官方 HUB”。应用内接收器卡片的冻结说明和“前往官方 HUB”按钮是范围标记，要保留。
- 冻结文件：`src/components/ReceiverControls.tsx`、`src/styles/user-receiver.css`、`public/receiver-presets/**`、`docs/V10_*`、`docs/V11_*`、`docs/V12_*`、`docs/RELEASE_NOTES_v0.23.4.md`，以及 Rust 的 `receiver_image*`、`read_receiver_*`、`set_receiver_state`、`program_receiver_*`、`apply_receiver_image_set` 和相关 Tauri 命令。纯 UI 任务不需要进入这些文件。
- `RECEIVER_WRITE_ENABLED = false` 是安全回滚开关。任何情况下不要改为 `true`，不要通过环境变量、脚本、直接调用 API 或自建二进制绕过已封禁的图片写命令。
- v0.23.4 图片写入被用户真机确认会造成写入报错与约一分钟周期断连，恢复接收器出厂才稳定。事故未闭环，图片写入不是待办功能，也不是 UI 原型素材。不要启动真实 HID 写入测试。详见 `docs/V12_RECEIVER_WRITE_INCIDENT.md`。
- 接收器卡片之外，设备页周围布局可以改；改完必须保证冻结卡片仍能渲染、官方 HUB 提示仍清晰。若必须改冻结文件才能做视觉方案，停下并交回项目所有者决定，不要自行解冻。

## 允许的设计范围

- 全局壳层、品牌、导航、主题、响应式与通用组件。
- “我的设备”页中除接收器专属控件外的设备主卡、外观、三档板载配置、自动切换调整卡和空/睡眠状态。
- “自动切换”“配置”“活动”“设置”四页及其弹窗、编辑器、按钮映射、宏、快速开关。
- 可调整 React/CSS、Mock 展示数据和无害的前端交互；不要改真实 HID 协议、Rust 服务行为、发布脚本或安装器。

## Mock 工作流（不接触硬件）

```powershell
npm install
npm run dev
# 浏览器打开 http://127.0.0.1:1420
npm run typecheck
npm run build
npm run test:ui
```

- `src/lib/api.ts` 在普通浏览器自动使用 `src/lib/mockBridge.ts`；只有存在 Tauri runtime 才调用真实命令。不要用 `npm run tauri dev` 做纯 UI 设计。
- `npm run test:ui` 需要开发服务器已启动、Edge 可用。可用 `HUAN_UI_URL`、`HUAN_EDGE` 覆盖地址/浏览器路径。它只操作内存 Mock，不枚举或写入硬件。
- 不要点击自动化测试里的“前往官方 HUB”来验证启动，它会启动外部程序；测试只检查提示和按钮存在。
- 设计验证提交 `typecheck`、`build`、`test:ui` 结果和工作区差异。正式打包与 GitHub Release 由项目所有者决定。

## 协作约定

- 默认中文界面与中文交付说明。代码标识、命令、日志保持原样。
- 先看 `screenshots/final-*.png`，再读对应页面与样式。当前基线为 v0.27.2（在 v0.27.1 的自动切换断连引导与简洁文案之上，配置页六张传感器开关卡按官方 HUB 顺序重排，并在每项标题后增加可悬停/聚焦的小问号功能气泡，显隐使用淡入淡出、上移与轻微缩放过渡）；v0.24.1 已撤下，不要从其发布说明推断当前按键布局。不要从已撤回的 v0.23.4 发布说明推断现在能写图。
- 发版版本约定：除项目所有者另有明确要求外，每次普通发版只递增补丁位（最后一位），例如 `0.27.0 → 0.27.1 → 0.27.2`，不要自行提升次版本或主版本。
- 视觉改动优先落在 `src/pages`、`src/components`、`src/styles/user-*.css`。保留 `src/types.ts` 与 `src/lib/api.ts` 的数据契约；确需前端派生字段时只在页面层处理。
- 不创建 Git commit、不推送、不发布，除非项目所有者明确要求。不要覆盖他人同时修改的文件。
