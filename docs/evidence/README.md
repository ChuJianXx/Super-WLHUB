# 验证证据

- `live-check-full.log`：`huan-live-check --full` 的实机完整输出。活动配置 1↔2 往返后回到 1；在配置 3 写入 DPI/独立 XY、回报率、LOD、消抖、休眠、角度、六项开关、滚轮灯效与亮度的临时值，回读全部一致，随后恢复为原始配置并再次验证。
- `tauri-e2e-activity.json`：真实 Tauri release 桌面端在隔离数据目录 `D:\huan-build\tauri-e2e-data` 中的自动切换活动副本。按时间倒序：先自动切到配置 1（恢复），此前为自动切到配置 2（验收），更早为两次程序启动连接 A864。对应截图 `screenshots/20-tauri-real-auto-switched.png`。
- `tauri-v2-e2e-activity.json`：v0.2.0 真实桌面端在隔离目录 `D:\huan-build\tauri-v2-e2e-data` 中的活动副本。由 v1 数据自动迁移；连接 `2.4GHz · 8K 接收器`，场景规则把真实鼠标自动切到配置 2，随后同一场景改为配置 1 再次自动切换恢复。对应截图 `screenshots/21-v2-real-auto-switch.png`。
- `phase3a-real-check.log`：阶段 3A 真实 HUAN 接收器通道检查。非活动配置 3：读取配置名、DPI 色表、DPI 指示灯返回不可用；写入中文名称 `测试-Temp`、临时六色色表并回读；调用单档恢复默认；最后恢复原始 Profile 3 全部字段并确认零差异。对应报告 `docs/V3_PHASE3A_REPORT.md`。
- `phase3a-battery-snapshot.json`：v0.3.1 真实接收器通道快照，`batteryPercent=100, charging=false`。
- `phase3b-button-check.log`：阶段 3B 真实 HUAN 按键检查。读取三档五键映射（发现配置 2 已有两颗键盘映射并保留）；在非活动配置 3 的前进侧键依次写入禁用、键盘 Ctrl+C、多媒体音量+、DPI 循环上并回读；最后通过完整配置差异恢复鼠标前进，`PHASE3B BUTTON CHECK PASSED`。对应报告 `docs/V3_PHASE3B_REPORT.md`。
- `phase3c-macro-device-probe.log`：阶段 3C 真实 HUAN 宏协议探测。空槽 1–4 容量 0/名称为空；在槽 4 分配并写入名称“测试宏”与 10 字节事件（C 按下/松开、50 ms、A 按下/松开），读回容量 10 与逐字节一致；删除后名称/容量/ID 列表恢复为空，`MACRO PROBE PASSED`。
- `phase3c-macro-service-check.log`：阶段 3C 真实服务层宏端到端检查。隔离数据目录打开真实服务，槽 1 写入“测试宏回读”13 字节事件，服务层回读一致；生成写入前备份；删除后回读为空；生成删除前备份；从该备份恢复名称/步骤完全一致；最终删除清理，`MACRO SERVICE CHECK PASSED`。
- `phase3d-macro-scroll-check.log`：阶段 3D 含滚轮上滚/下滚的 17 字节宏真实服务写入、回读、删除、备份恢复、清理，`MACRO SERVICE CHECK PASSED`。
- `phase3d-button-macro-bind.log`：阶段 3D 真实按键探测追加宏 I（槽 2 循环 3 次，type 0x10）与宏 II（槽 3，type 0x11）绑定，设备接受回读，随后完整恢复鼠标前进，`PHASE3B BUTTON CHECK PASSED`。
- `phase3d-receiver-keys-probe.log`：接收器按键槽 48/49/50 在 report type 0/1/2 均不可用或不支持，HUAN `KeyBindingSeqReceiver` 为空。
- `phase3d-receiver-state-probe.log`：LCD/麦克风状态命令在 `MI_01&Col05` feature report 上返回 OS error 1，正确通道尚未确认，未开放写入。
- `phase3f-macro-mouse-check.log`：阶段 3F 23 字节宏含鼠标左键按下→20ms→松开，真实服务写入、整包回读、删除、备份恢复、最终清理，`MACRO SERVICE CHECK PASSED`。
- `phase3g-receiver-state-probe.log`：正确 usage-0 接收器接口（A863 MI_02）report type 0 原始 65 字节响应，LCD/Audio 均返回 A1…FF；report type 2 返回 A3。
- `phase3g-receiver-state-check.log`：HuanHid 解析两命令均返回 data="FF"。
- `phase3g-receiver-state-toggle.log`：真实 HUAN 接收器 LCD/麦克风状态原值 true，true→回读 true，false→回读 false，再恢复 true，最终均 true。
- `phase3h-receiver-image-probe.log`：真实接收器图片数量 raw=[02]；图片 #1 元数据 `00 01 00 03 F4 80 01 68 01 68 01`（索引1、大小259200、360×360、类型1）；#2 `00 02 00 01 2C 48 00 E0 00 E0 04`（索引2、大小76872、224×224、类型4）。
- `phase3j-receiver-image-export.log`：真实接收器两图只读原始导出，259200 字节/360×360/类型1（219.8s，SHA-256 0a969d91…2cd662）与 76872 字节/224×224/类型4（65.3s，SHA-256 ac1d1e14…ac03706），`IMAGE EXPORT PROBE PASSED`；原始备份位于 `D:\huan-build\v3j-images`。
- `phase3k-image-export-fast.log`：快速分块路径真实导出，259200 字节 11.1s、76872 字节 3.4s，两文件 SHA-256 与慢速基准完全一致，`IMAGE EXPORT PROBE PASSED`。
- `phase3l-image-png-export.log`：真实图片1导出并本地转PNG，image-1.png 205039 字节 SHA-256 26d71b2bd5d22c1e72e0f8ad977fd6412c89358d4b46de798681cb0d82a4c1e8；raw 259200 字节 11.6s 哈希不变；类型4 raw 76872 字节3.5s不生成PNG；`IMAGE EXPORT PROBE PASSED`。
- `phase3m-image-restore-probe.log`：真实 HUAN 接收器图片#1用自身备份原位重写，8101 包 19.1s；写入前后数量均为2、元数据保持；整包回读259200字节逐字节一致，`IMAGE RESTORE PROBE PASSED`；未删除或改动图片#2。
- `phase3n-rf-pairing-precheck.log`：真实环境仅无线接收器，双有线前置检查在写入前停止，提示缺少 HUAN 有线鼠标 36A7:A864；未发送 RF 写入或重启命令。
- `phase3o-main-image-service.log`：鼠标重连后服务级真机PNG主图替换：写入前2张、`readback_verified=true`、备份与原始raw逐字节一致、写入后仍2张，`MAIN IMAGE SERVICE CHECK PASSED`。
- `phase3p-two-image-restore.log`：真实两张图片同会话原位重写，10505包24.5s，前后均2张，259200与76872字节回读均与原始备份一致，`TWO IMAGE RESTORE PROBE PASSED`。
- `phase3p-clear-attempt.log`：发送官方清空命令后仍返回2张；恢复两图24.8s后回读一致，探测因清空期望未满足退出1；设备图片完整，清空能力未开放。
- `phase3q-delete-inspect.log`：清空后恢复前完整读取主图，LCD/MIC=true、delete payload=[02]、finish payload=[BE]，元数据仍2张、主图259200字节与备份逐字节一致，确认当前固件未擦除图片。
- `phase3r-macro-modifier.log`：真实服务向空槽1写入 Ctrl+C 修饰键序列 `09 01 02 06 03 06 0A 01`，回读名称/步骤/字节一致，删除后槽位为空，`MACRO MODIFIER CHECK PASSED`。
- `phase3s-all-image-service.log`：真实服务先导出2张（主图raw+PNG、第二张raw），再从最近导出恢复全部，逐张回读一致、恢复前两份原图备份存在、数量保持2，`ALL IMAGE SERVICE CHECK PASSED`。
- `phase3t-rf-pair-service.log`：双有线环境真实 RF 配对服务返回完成，`RF PAIR SERVICE CHECK PASSED`；`phase3t-rf-switch-probe.log`：switchDongleType 原始应答 A3 且回显 cmd0F。

实机测试专用前台窗口 `HuanAutoTarget.exe` 位于构建目录 `D:\huan-build`，不在发布包内；测试规则仅在隔离数据目录中生效，用户的正式数据目录未写入测试规则。测试结束后真实鼠标活动配置已确认恢复为 1。
