# GPT UI 设计交接包

把 `Super-WLHUB-UI-Handoff-v0.23.5.zip` 发给接手 UI 的 GPT；若对方能访问本仓库，直接让它先读根目录 `AGENTS.md` 与 `docs/UI_DESIGN_HANDOFF.md`。

压缩包内容（20 项）：

- `AGENTS.md`：接手硬规则，幻接收器模块冻结与允许的 UI 范围。
- `docs/UI_DESIGN_HANDOFF.md`：从 60 秒 Mock 启动到页面地图、设计令牌、组件状态、测试与第一轮任务的完整手册。
- `docs/USAGE.md`、`docs/V12_RECEIVER_WRITE_INCIDENT.md`、`docs/RELEASE_NOTES_v0.23.5.md`、`README.md`：使用、冻结背景与当前基线。
- `screenshots/`：六个页面最终亮色基线、三个深色页面、规则/按键映射/宏编辑器关键截图，共14张。

实际改代码仍需源代码仓库；压缩包只负责让 GPT 快速理解范围、视觉现状和工作流。校验值在 `handoff/SHA256SUMS.txt`。
