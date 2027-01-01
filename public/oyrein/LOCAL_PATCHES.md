# SuperOyrein 本地补丁记录

本目录的原站前端除下列明确记录的补丁外保持上游发布资源不变。`UPSTREAM.sha256` 记录当前随包分发的文件哈希；上游原始哈希保存在每条补丁记录中。

## v0.9.12 — 配置切换乐观标签（仅 UI 呈现，不改变协议与写保护）

- 文件：`public/oyrein/assets/index-DP1afpFZ.js`
- 上游原始 SHA-256：`a774eb24ed4eaf9d1f4f84dffe69190760b606519bf94a6f4cecdb83532b1d08`（265016 字节，来自 `superoyrein-pin` 上游构建）
- 本地补丁后 SHA-256：`0395d1b51e419d9da415de98ceed6604d9221c6ab8b772b326ccafdf4a689faa`（257884 字节）
- 修改点：仅重写 `Ld.switchProfile` 回调中的 UI 呈现顺序。保持原有流程不变：`run("切换中", ...)` 仍然占用 `busy` 直到结束后才释放；进入切换后先乐观地把 `this.draft.id` 设为目标槽位并 `update()`，让页脚配置选择器立即显示目标；随后仍执行原有的 `native.setProfile(e)`（SET + ack + 0x85 回读）与完整 `this.load(t, false, this.device)`。加载成功时原流程用新读取的 `device.profile` 替换 `draft`；若 SET/加载失败、提前返回或未替换 `draft`，在 `finally` 中把 `draft.id` 恢复为当前 `device.profile.id` 并 `update()`，随后沿用原有错误处理（`run` 的恢复重载与 toast）。
- 未改动：HID 协议/报文、`setProfile` 的 SET+ack+回读、`load` 的读取范围与顺序、`transaction` 的 `profileChanged`/`needsProfileRead`/`profileRevision` 写保护、所有 SUPER 读写的确认与回读逻辑、编辑器 `busy`/`blocked` 门控。
- 原因：完整 `load()` 约需 28–30 次串行 Feature Report 交换（~1 秒）。本补丁只把“目标配置标签”提前显示，目标配置详情仍在后台完整读取；读取完成前 `busy="切换中"` 保持原样阻止编辑/SUPER 写入，因此不会用旧配置数据写入新激活配置。