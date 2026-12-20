# v3 阶段 3Q 报告：清空图片命令响应取证——当前固件确认未擦除

版本：`0.17.1`（仅新增诊断程序与证据，无生产协议改动）

## 1. 目标

阶段 3P 中发送 `setDeleteUsrImage` 后 `getImageInfo` 仍返回 2 张。为排除“设备已擦除图像但元数据缓存未刷新”，本阶段在清空后、任何恢复写入前读取主图完整 259,200 字节与备份比较，并记录 LCD/麦克风状态、命令响应、完成状态响应。

## 2. 真实设备观察

环境：HUAN 8K、固件 0.1.1.4、接收器通道，活动配置 1；探测前已确认鼠标在线。

```text
lcd_state=Ok(Some(true)) mic_state=Ok(Some(true))
before=[index1 259200 360x360 kind1, index2 76872 224x224 kind4]
delete ok response len=1 data=[02]
after count=2 meta=[index1 259200 360x360 kind1, index2 76872 224x224 kind4]
after clear image1 readback bytes=259200 same_as_backup=true
head=[BD, 19, BD, 19, BD, 19, C5, 18, CD, 18, C5, 18, BD, 19, BD, 19]
finish-state ok response len=1 data=[BE]
after finish-state count=2 meta=[index1 259200 360x360 kind1, index2 76872 224x224 kind4]
```

结论：

- 命令被设备应答成功状态，payload 为 `[02]`；
- 完成状态命令返回 payload `[BE]`；
- 之后图片元数据仍为 2 张；
- 主图实际 259,200 字节与原始备份逐字节一致，**没有擦除，也没有元数据/内容不一致**；
- LCD 图像模式与麦克风状态均为 true，排除这两个开关为 false 的直接解释；
- 之前 v0.17.1 的三种发送方式、以及本次追加完成状态命令，均未改变结果。

推断：当前固件/当前状态对 `group5 cmd0x09 data[2]` 返回 payload `[02]`，但不执行用户图片删除；它可能不是纯粹“清空所有图片”或需要官方 UI 在更早阶段设置的资源状态/动态 GIF 相关前置。未继续盲试未知写入。

## 3. 代码与安全影响

- 新增只读比较型诊断程序 `huan-image-delete-inspect`：只有发现图片数量为 0 或主图字节发生变化时才自动用已验证的双图备份恢复；
- 本次运行确认内容未改变，因此没有触发恢复写入；
- `HuanHid::clear_receiver_images` 仍为未接入服务/UI 的实验封装；
- 不会向用户提供“清空全部图片”按钮，避免给出无效或误导功能；
- 两图恢复（v0.17.1）仍为真实通过：同一官方会话、10,505 包、两张回读逐字节一致。

证据：`docs/evidence/phase3q-delete-inspect.log`。

## 4. 后续

- 如需继续实现清空，应抓取官方 HUB 点击清空时从打开设备到命令完成的完整 HID trace，确认是否调用额外命令、是否仅在进入特定 LCD 资源编辑状态后有效，或该命令实际语义；
- 当前正式功能仍只包括主图 PNG 替换、只读导出和底层双图恢复方法；
- 真实双有线 RF 配对写入、故障注入回滚与宏特殊映射键待继续。
