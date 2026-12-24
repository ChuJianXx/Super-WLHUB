//! One-click diagnostic for remote testers.
//! Default: two read-only snapshots, then reversible active-profile and
//! debounce(+/-1ms) round trips, restoring the original values and writing a
//! plain-text/JSON report. `--read-only` performs only snapshot reads.

use huan_core::beast_x_v2::LodMode;
use huan_core::device::{HuanHid, WireFrame};
use huan_core::models::{decode_macro_steps, encode_macro_steps, now_iso, ButtonAction, ButtonMapping, DeviceSnapshot, MacroMouseButton, MacroStep};
use serde::Serialize;
use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::thread::sleep;
use std::time::Duration;

const TOOL: &str = "Super WLHUB FullWire r38";
const SAFE_TEST_NAME: &str = "WLHUB-RT";

#[derive(Serialize)]
struct Check {
    name: String,
    status: String,
    detail: String,
}

#[derive(Serialize)]
struct Report {
    tool: String,
    started_at: String,
    finished_at: Option<String>,
    read_only: bool,
    os: String,
    arch: String,
    hid_interfaces: Vec<String>,
    covered_catalog_models: Vec<String>,
    model: Option<String>,
    connection: Option<String>,
    checks: Vec<Check>,
    original_restored: Option<bool>,
    fatal_error: Option<String>,
    baseline: Option<DeviceSnapshot>,
    final_snapshot: Option<DeviceSnapshot>,
    model_key: Option<String>,
    transport_pid: Option<u16>,
    device_pid: Option<u16>,
    catalog_model: Option<serde_json::Value>,
    macros: Vec<MacroObservation>,
    macro_error: Option<String>,
    receiver_lcd_state: Option<String>,
    receiver_mic_state: Option<String>,
    wire_frames: Vec<WireFrame>,
}

#[derive(Serialize)]
struct MacroObservation {
    slot: u8,
    name: Option<String>,
    raw_length: usize,
    raw_hex: String,
    steps: Option<Vec<MacroStep>>,
    decode_error: Option<String>,
    read_error: Option<String>,
}

fn check(report: &mut Report, name: &str, ok: bool, detail: impl Into<String>) {
    let detail = detail.into();
    let status = if ok { "PASS" } else { "FAIL" };
    println!("    [{status}] {name}：{detail}");
    report.checks.push(Check { name: name.into(), status: status.into(), detail });
}
fn skip(report: &mut Report, name: &str, detail: &str) {
    println!("    [SKIP] {name}：{detail}");
    report.checks.push(Check { name: name.into(), status: "SKIP".into(), detail: detail.into() });
}

fn progress(message: impl AsRef<str>) {
    println!("[进行中] {}", message.as_ref());
    let _ = io::stdout().flush();
}

fn file_part(text: &str) -> String {
    let mut result = String::new();
    let mut underscore = false;
    for character in text.chars() {
        if character.is_alphanumeric() || character == '-' {
            result.push(character);
            underscore = false;
        } else if !underscore && !result.is_empty() {
            result.push('_');
            underscore = true;
        }
    }
    let trimmed = result.trim_matches('_');
    if trimmed.is_empty() { "未识别".into() } else { trimmed.to_string() }
}

fn mode_part(connection: Option<&str>) -> &'static str {
    match connection {
        Some("wired") => "有线",
        Some("receiver") => "无线",
        Some("demo") => "演示",
        _ => "未知模式",
    }
}

/// BEAST MINI firmware 1.0.2.5 answers A3 to angle-tune reads. That optional
/// capability is absent, not evidence that the other profile getters failed.
/// Keep every other warning blocking and never apply this exception to another
/// model or to writes of the unsupported field.
fn warning_blocks_writes(model_key: &str, warning: &str) -> bool {
    !(huan_core::catalog::is_beast_v1_family(model_key) && warning.contains("配置 ") && warning.contains("的角度调整读取失败"))
}

fn test_boolean_setting(
    link: &mut HuanHid,
    report: &mut Report,
    before: &huan_core::models::ProfileSettings,
    id: u8,
    label: &str,
    get: fn(&huan_core::models::ProfileSettings) -> bool,
    set: fn(&mut huan_core::models::ProfileSettings, bool),
) -> bool {
    let old = get(before);
    let new = !old;
    let mut target = before.clone();
    set(&mut target, new);
    progress(format!("功能测试「{label}」：临时从 {old} 切换为 {new}，读回后恢复原值"));
    let write = link.write_profile_diff(before, &target).and_then(|_| { sleep(Duration::from_millis(220)); link.read_snapshot() });
    let ok = write.as_ref().is_ok_and(|snapshot| snapshot.profiles.iter().find(|profile| profile.id == id).is_some_and(|profile| get(profile) == new));
    check(report, &format!("「{label}」切换并读回"), ok, write.as_ref().map(|_| format!("{old} -> {new}，设备回读一致")).unwrap_or_else(|error| error.to_string()));
    progress(format!("恢复「{label}」为原值 {old} 并读回"));
    let restore = link.write_profile_diff(&target, before).and_then(|_| { sleep(Duration::from_millis(220)); link.read_snapshot() });
    let ok_back = restore.as_ref().is_ok_and(|snapshot| snapshot.active_profile == id && snapshot.profiles.iter().find(|profile| profile.id == id).is_some_and(|profile| get(profile) == old));
    check(report, &format!("「{label}」恢复并读回"), ok_back, restore.as_ref().map(|_| format!("已恢复 {old}")).unwrap_or_else(|error| error.to_string()));
    ok_back
}

/// Name writes can outlive the immediate ACK window on the slower wireless
/// path. A late A1 belongs to the previous command and echoes the old value,
/// so success is defined only by repeated freshly-read profile names.
fn write_profile_name_verified(link: &mut HuanHid, id: u8, name: &str) -> Result<String, String> {
    let mut last_error = String::new();
    for _ in 0..3 {
        if let Err(error) = link.write_profile_name(id, name) { last_error = error.to_string(); }
        for _ in 0..10 {
            sleep(Duration::from_millis(140));
            match link.read_profile_name(id) {
                Ok(actual) if actual == name => return Ok(actual),
                Ok(actual) => last_error = format!("回读仍为 {actual:?}"),
                Err(error) => last_error = error.to_string(),
            }
        }
    }
    Err(format!("经过等待、重试与实际回读，名称仍未达到 {name:?}：{last_error}"))
}

fn comparable(a: &DeviceSnapshot, b: &DeviceSnapshot) -> bool {
    a.model == b.model && a.connection == b.connection && a.firmware == b.firmware
        && a.receiver_firmware == b.receiver_firmware && a.battery_percent == b.battery_percent
        && a.charging == b.charging && a.active_profile == b.active_profile && a.profiles == b.profiles
}

fn profile_debounce(snapshot: &DeviceSnapshot, id: u8) -> Option<u8> {
    snapshot.profiles.iter().find(|profile| profile.id == id).map(|profile| profile.debounce_ms)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let read_only = args.iter().any(|arg| arg == "--read-only");
    let append = args.iter().position(|arg| arg == "--output-dir").and_then(|index| args.get(index + 1)).map(PathBuf::from);
    let output_dir = append.unwrap_or_else(|| {
        std::env::var_os("USERPROFILE").map(PathBuf::from).map(|home| home.join("Desktop")).filter(|desktop| desktop.is_dir())
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
    });
    let stamp: String = now_iso().chars().filter(|character| character.is_ascii_alphanumeric()).collect();
    let mut report = Report {
        tool: TOOL.into(), started_at: now_iso(), finished_at: None, read_only,
        os: std::env::consts::OS.into(), arch: std::env::consts::ARCH.into(), hid_interfaces: vec![],
        covered_catalog_models: huan_core::catalog::all_models().iter().map(|model| format!("{} ({})", model.display_name(), model.key)).collect(),
        model: None, connection: None, checks: vec![], original_restored: None, fatal_error: None, baseline: None,
        final_snapshot: None,
        model_key: None, transport_pid: None, device_pid: None, catalog_model: None,
        macros: vec![], macro_error: None, receiver_lcd_state: None, receiver_mic_state: None,
        wire_frames: vec![],
    };
    if let Ok(api) = hidapi::HidApi::new() {
        let mut rows: Vec<String> = api.device_list().filter(|info| info.vendor_id() == 0x36A7).map(|info| {
            format!("VID={:04X} PID={:04X} interface={} usagePage={:04X} usage={:04X} product={}",
                info.vendor_id(), info.product_id(), info.interface_number(), info.usage_page(), info.usage(), info.product_string().unwrap_or(""))
        }).collect();
        rows.sort(); rows.dedup(); report.hid_interfaces = rows;
    }
    println!("{}", report.tool);
    println!("正在采集全部配置、按键、宏、专属设置和接收器状态，请保持鼠标开机、接收器已插好，不要操作鼠标设置。");
    if !read_only {
        println!("只读正常时将自动逐项可逆测试：切换/消抖/回报率/全部活跃DPI阶段/角度/休眠/LOD/各传感器开关/独立XY/配置名称/DPI灯色/侧键；nRF54型号测全事件宏，影YING(nRF52840)宏只读暂缓；仅HUAN写滚轮灯效；V2另测精确LOD。全程抓包并在最后独立核对恢复。");
    }
    match run_checks(&mut report, read_only) {
        Ok(()) => {}
        Err(error) => {
            report.fatal_error = Some(error.clone());
            check(&mut report, "打开设备或读取快照", false, error);
        }
    }
    report.finished_at = Some(now_iso());
    let failed = report.fatal_error.is_some() || report.checks.iter().any(|item| item.status == "FAIL");
    let result = if failed { "发现问题：请把报告发给开发者" } else if read_only { "只读检查完成" } else { "全部自动检查完成，原设置已恢复" };
    let json = serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".into());
    let mut text = format!("{}\n测试结果：{}\n开始：{}\n结束：{}\n系统：{} / {}\n", report.tool, result, report.started_at, report.finished_at.as_deref().unwrap_or(""), report.os, report.arch);
    text.push_str("\n【本工具支持的目录型号】\n");
    for model in &report.covered_catalog_models { text.push_str(model); text.push('\n'); }
    if let Some(model) = &report.model { text.push_str(&format!("识别：{} / {}\n", model, report.connection.as_deref().unwrap_or("?"))); }
    if let Some(error) = &report.fatal_error { text.push_str(&format!("致命错误：{}\n", error)); }
    if let Some(restored) = report.original_restored { text.push_str(&format!("自动恢复原值：{}\n", if restored { "成功" } else { "失败——请停止使用并回传本报告" })); }
    text.push_str("\n【检查结果】\n");
    for item in &report.checks { text.push_str(&format!("[{}] {}：{}\n", item.status, item.name, item.detail)); }
    text.push_str("\n【USB 厂商接口】\n");
    if report.hid_interfaces.is_empty() { text.push_str("未枚举到 VID 36A7 接口\n"); } else { for row in &report.hid_interfaces { text.push_str(row); text.push('\n'); } }
    text.push_str(&format!("\n【握手身份与目录能力】\nmodelKey={:?} transportPid={:?} devicePid={:?}\n", report.model_key, report.transport_pid, report.device_pid));
    if let Some(model) = &report.catalog_model { text.push_str(&serde_json::to_string_pretty(model).unwrap_or_default()); text.push('\n'); }
    text.push_str("\n【原始只读快照（恢复依据）】\n");
    if let Some(snapshot) = &report.baseline { text.push_str(&serde_json::to_string_pretty(snapshot).unwrap_or_default()); }
    text.push_str("\n\n【结束后的独立完整快照（与初始逐字段复核）】\n");
    if let Some(snapshot) = &report.final_snapshot { text.push_str(&serde_json::to_string_pretty(snapshot).unwrap_or_default()); } else { text.push_str("未取得最终完整快照\n"); }
    text.push_str("\n\n【宏原始数据】\n");
    if let Some(error) = &report.macro_error { text.push_str(&format!("采集错误：{error}\n")); }
    for item in &report.macros {
        text.push_str(&format!("槽{} name={:?} bytes={} steps={:?} decode_error={:?} read_error={:?}\nraw={}\n", item.slot, item.name, item.raw_length, item.steps, item.decode_error, item.read_error, item.raw_hex));
    }
    text.push_str(&format!("接收器LCD读取：{:?}\n接收器麦克风读取：{:?}\n", report.receiver_lcd_state, report.receiver_mic_state));
    text.push_str(&format!("\n【原始HID抓包】共{}帧，含report ID的完整HEX在机器可读报告的wire_frames中。\n", report.wire_frames.len()));
    text.push_str("\n\n【机器可读报告】\n"); text.push_str(&json); text.push('\n');
    let model_part = file_part(report.model.as_deref().unwrap_or("未识别"));
    let mode = mode_part(report.connection.as_deref());
    let stem = format!("WLHUB-抓包报告-{stamp}-{model_part}-{mode}");
    progress("正在写入抓包报告（JSON原始数据 + TXT摘要）");
    let outcome = fs::create_dir_all(&output_dir).map_err(|error| error.to_string())
        .and_then(|_| fs::write(output_dir.join(format!("{stem}.txt")), text.as_bytes()).map_err(|error| error.to_string()))
        .and_then(|_| fs::write(output_dir.join(format!("{stem}.json")), json.as_bytes()).map_err(|error| error.to_string()));
    match outcome {
        Ok(()) => {
            println!("{}", result);
            println!("报告已保存到桌面（或程序目录）：{stem}.txt");
            println!("请把同名 .txt 和 .json 一起提交到 GitHub，供开发者还原真实协议并继续适配其它型号：");
            println!("https://github.com/ChuJianXx/Super-WLHUB/issues/new?template=protocol-report.yml");
            println!("标题请写：协议回传：型号 / 有线或无线 / 固件版本；在 GitHub 页面直接拖入或粘贴这次生成的 JSON 和 TXT 内容。");
            println!("报告中含设备PID、固件、配置快照与原始HID帧，不包含GitHub密码；请只上传本次测试报告，勿上传无关个人文件。");
        }
        Err(error) => {
            println!("{result}；报告写入失败：{error}");
            println!("{}", text);
            std::process::exit(3);
        }
    }
    if failed { std::process::exit(1); }
}

fn run_checks(report: &mut Report, read_only: bool) -> Result<(), String> {
    progress("正在连接鼠标并读取握手、固件、鼠标PID与传输通道");
    let mut link = HuanHid::open_catalog_traced().map_err(|error| error.to_string())?;
    progress("第1轮完整只读：正在读取三档配置、DPI、回报率、传感器开关、灯效和按键");
    let baseline = match link.read_snapshot() {
        Ok(snapshot) => snapshot,
        Err(error) => { report.wire_frames = link.take_wire_frames(); return Err(error.to_string()); }
    };
    println!("    已识别：{} / {} / 固件 {}（后续报告文件名将带此型号与模式）", baseline.model, baseline.connection, baseline.firmware);
    progress("第2轮完整只读：正在核对刚才的读数是否稳定一致");
    sleep(Duration::from_millis(220));
    let second = match link.read_snapshot() {
        Ok(snapshot) => snapshot,
        Err(error) => { report.wire_frames = link.take_wire_frames(); return Err(error.to_string()); }
    };
    report.model = Some(baseline.model.clone());
    report.connection = Some(baseline.connection.clone());
    check(report, "识别型号与通道", !baseline.demo, format!("{} / {} / 固件 {} / 接收器 {:?}", baseline.model, baseline.connection, baseline.firmware, baseline.receiver_firmware));
    check(report, "配置数量与电量", baseline.profiles.len() == 3, format!("{}档 / 电量 {:?} / 充电 {}", baseline.profiles.len(), baseline.battery_percent, baseline.charging));
    check(report, "连续两次只读快照一致", comparable(&baseline, &second), format!("首次 {}/{}，第二次 {}/{}；首次警告 {}，第二次警告 {}", baseline.model, baseline.firmware, second.model, second.firmware, baseline.warnings.join(" | "), second.warnings.join(" | ")));
    if !baseline.warnings.is_empty() {
        report.checks.push(Check { name: "只读警告".into(), status: "INFO".into(), detail: baseline.warnings.join(" | ") });
    }
    report.baseline = Some(baseline.clone());
    progress("正在采集目录能力、实际握手PID、接收器状态并读取4个宏槽");
    report.model_key = Some(link.model_key().to_string());
    report.transport_pid = Some(link.transport_pid());
    report.device_pid = Some(link.device_pid());
    report.catalog_model = huan_core::catalog::find_by_key(link.model_key()).and_then(|model| serde_json::to_value(model).ok());
    let has_lcd = matches!(link.model_key(), "huan" | "beast-x-v2");
    report.receiver_lcd_state = Some(if baseline.connection != "receiver" {
        "不适用：当前非无线接收器".into()
    } else if has_lcd {
        match link.read_dongle_lcd_state() { Ok(value) => format!("{value:?}"), Err(error) => format!("ERROR: {error}") }
    } else {
        "不适用：该型号无接收器LCD".into()
    });
    report.receiver_mic_state = Some(if link.model_key() == "huan" && baseline.connection == "receiver" {
        match link.read_audio_mic_state() { Ok(value) => format!("{value:?}"), Err(error) => format!("ERROR: {error}") }
    } else {
        "不适用：该型号无此接收器音频状态".into()
    });
    for slot in 1..=4u8 {
        progress(format!("正在读取宏槽 {slot}/4（名称、容量、原始内容和解码步骤）"));
        match link.read_macro_raw(slot) {
            Ok((name, raw)) => {
                let decoded = decode_macro_steps(&raw);
                report.macros.push(MacroObservation {
                    slot, name: Some(name), raw_length: raw.len(), raw_hex: raw.iter().map(|byte| format!("{byte:02X}")).collect(),
                    steps: decoded.as_ref().ok().cloned(), decode_error: decoded.err(), read_error: None,
                });
            }
            Err(error) => report.macros.push(MacroObservation { slot, name: None, raw_length: 0, raw_hex: String::new(), steps: None, decode_error: None, read_error: Some(error.to_string()) }),
        }
    }
    check(report, "完整数据采集（配置/宏/接收器状态）", report.macros.iter().all(|item| item.read_error.is_none()), format!("宏槽{}个，读取失败{}个；LCD={:?}，麦克风={:?}", report.macros.len(), report.macros.iter().filter(|item| item.read_error.is_some()).count(), report.receiver_lcd_state, report.receiver_mic_state));
    if read_only { report.wire_frames = link.take_wire_frames(); return Ok(()); }
    println!("    只读检查完毕，现在开始逐项自动测试；每项都会写入、读回并尽量恢复原值。");
    let blocking_warnings: Vec<&String> = baseline.warnings.iter().filter(|warning| warning_blocks_writes(link.model_key(), warning)).collect();
    if !comparable(&baseline, &second) || baseline.profiles.len() != 3 || !blocking_warnings.is_empty() {
        skip(report, "自动写入往返", "只读存在警告、档位数量异常或两次结果不一致；为保护设备已跳过所有写入，仅回传只读报告");
        report.original_restored = Some(true);
        report.wire_frames = link.take_wire_frames();
        return Ok(());
    }
    let original_active = baseline.active_profile;
    let target_active = if original_active == 1 { 2 } else { 1 };
    let mut restored = true;
    progress(format!("功能测试1：临时把当前配置从 {original_active} 切换到 {target_active}，然后读回确认"));
    let switch_write = link.switch_profile(target_active).and_then(|_| link.read_snapshot());
    let switch_ok = switch_write.as_ref().is_ok_and(|snapshot| snapshot.active_profile == target_active);
    check(report, "自动测试1：切到另一板载配置", switch_ok, switch_write.as_ref().map(|snapshot| format!("原配置{original_active} -> 临时配置{}", snapshot.active_profile)).unwrap_or_else(|error| error.to_string()));
    progress(format!("恢复1：把活动配置切回原来的 {original_active} 并读回确认"));
    let switch_back = link.switch_profile(original_active).and_then(|_| link.read_snapshot());
    let switch_back_ok = switch_back.as_ref().is_ok_and(|snapshot| snapshot.active_profile == original_active);
    check(report, "自动恢复1：切回原配置", switch_back_ok, switch_back.as_ref().map(|snapshot| format!("已回到配置{}", snapshot.active_profile)).unwrap_or_else(|error| error.to_string()));
    restored &= switch_back_ok;
    if !switch_back_ok {
        report.original_restored = Some(false);
        report.wire_frames = link.take_wire_frames();
        return Ok(());
    }
    let Some(before) = baseline.profiles.iter().find(|profile| profile.id == original_active).cloned() else {
        check(report, "准备消抖往返", false, "基线缺少当前配置");
        report.original_restored = Some(false);
        report.wire_frames = link.take_wire_frames();
        return Ok(());
    };
    let legacy_name_residue = before.device_name == "WLHUB-TES" || before.device_name == "WLHUB-TEST";
    let mut expected_profiles = baseline.profiles.clone();
    if legacy_name_residue {
        if let Some(profile) = expected_profiles.iter_mut().find(|profile| profile.id == original_active) {
            profile.device_name = "Profile 1".into();
        }
    }
    let old_ms = before.debounce_ms;
    let new_ms = if old_ms > 0 { old_ms - 1 } else { old_ms + 1 };
    let mut changed = before.clone();
    changed.debounce_ms = new_ms;
    progress(format!("功能测试2：临时把配置 {original_active} 的消抖从 {old_ms} ms 改为 {new_ms} ms，然后读回"));
    let write = link.write_profile_diff(&before, &changed).and_then(|_| { sleep(Duration::from_millis(220)); link.read_snapshot() });
    let write_ok = write.as_ref().is_ok_and(|snapshot| profile_debounce(snapshot, original_active) == Some(new_ms));
    check(report, "自动测试2：消抖 ±1ms 写入并读回", write_ok, write.as_ref().map(|snapshot| format!("{} ms -> {} ms；回读 {:?} ms", old_ms, new_ms, profile_debounce(snapshot, original_active))).unwrap_or_else(|error| error.to_string()));
    progress(format!("恢复2：把消抖改回原来的 {old_ms} ms，并读回确认"));
    let restore = link.write_profile_diff(&changed, &before).and_then(|_| { sleep(Duration::from_millis(220)); link.read_snapshot() });
    let restore_ok = restore.as_ref().is_ok_and(|snapshot| snapshot.active_profile == original_active && profile_debounce(snapshot, original_active) == Some(old_ms));
    check(report, "自动恢复2：消抖恢复原值并读回", restore_ok, restore.as_ref().map(|snapshot| format!("已恢复 {} ms；当前配置{}", old_ms, snapshot.active_profile)).unwrap_or_else(|error| error.to_string()));
    restored &= restore_ok;
    if restore_ok {
        if let Some(original_v2) = before.beast_x_v2.clone() {
            let new_tenths = if original_v2.lod_tenths >= 20 { 19 } else { original_v2.lod_tenths + 1 };
            let new_mode = if original_v2.lod_mode == LodMode::Precise { LodMode::Standard } else { LodMode::Precise };
            progress(format!("V2专属测试：精确LOD从 {:.1} mm {:?} 临时改为 {:.1} mm {:?}，读回后恢复", original_v2.lod_tenths as f32 / 10.0, original_v2.lod_mode, new_tenths as f32 / 10.0, new_mode));
            let v2_write = link.write_beast_x_v2_lod(original_active, new_tenths, new_mode).and_then(|_| { sleep(Duration::from_millis(180)); link.read_snapshot() });
            let v2_write_ok = v2_write.as_ref().is_ok_and(|snapshot| {
                snapshot.profiles.iter().find(|profile| profile.id == original_active).and_then(|profile| profile.beast_x_v2.as_ref())
                    .is_some_and(|settings| settings.lod_tenths == new_tenths && settings.lod_mode == new_mode)
            });
            check(report, "V2专属测试：精确LOD高度与模式写入并读回", v2_write_ok, v2_write.as_ref().map(|_| format!("{:.1} mm {:?} -> {:.1} mm {:?}", original_v2.lod_tenths as f32 / 10.0, original_v2.lod_mode, new_tenths as f32 / 10.0, new_mode)).unwrap_or_else(|error| error.to_string()));
            let v2_restore = link.write_beast_x_v2_lod(original_active, original_v2.lod_tenths, original_v2.lod_mode).and_then(|_| { sleep(Duration::from_millis(180)); link.read_snapshot() });
            let v2_restore_ok = v2_restore.as_ref().is_ok_and(|snapshot| {
                snapshot.profiles.iter().find(|profile| profile.id == original_active).and_then(|profile| profile.beast_x_v2.as_ref())
                    .is_some_and(|settings| *settings == original_v2)
            });
            check(report, "V2专属恢复：精确LOD恢复原值并读回", v2_restore_ok, v2_restore.as_ref().map(|_| format!("已恢复 {:.1} mm {:?}", original_v2.lod_tenths as f32 / 10.0, original_v2.lod_mode)).unwrap_or_else(|error| error.to_string()));
            restored &= v2_restore_ok;
        }
    }
    if restored {
        if let Some(model) = huan_core::catalog::find_by_key(link.model_key()) {
            let rates = model.polling_rates_for(&baseline.connection);
            if let Some(new_rate) = rates.iter().copied().filter(|rate| *rate != before.polling_rate).min() {
                let mut changed = before.clone();
                changed.polling_rate = new_rate;
                progress(format!("功能测试3：临时把回报率从 {} Hz 改为 {} Hz，读回后恢复", before.polling_rate, new_rate));
                let write = link.write_profile_diff(&before, &changed).and_then(|_| { sleep(Duration::from_millis(220)); link.read_snapshot() });
                let ok = write.as_ref().is_ok_and(|snapshot| snapshot.profiles.iter().find(|profile| profile.id == original_active).is_some_and(|profile| profile.polling_rate == new_rate));
                check(report, "通用测试3：回报率写入并读回", ok, write.as_ref().map(|_| format!("{} Hz -> {} Hz（{}）", before.polling_rate, new_rate, baseline.connection)).unwrap_or_else(|error| error.to_string()));
                let restore = link.write_profile_diff(&changed, &before).and_then(|_| { sleep(Duration::from_millis(220)); link.read_snapshot() });
                let ok_back = restore.as_ref().is_ok_and(|snapshot| snapshot.active_profile == original_active && snapshot.profiles.iter().find(|profile| profile.id == original_active).is_some_and(|profile| profile.polling_rate == before.polling_rate));
                check(report, "通用恢复3：回报率恢复原值并读回", ok_back, restore.as_ref().map(|_| format!("已恢复 {} Hz", before.polling_rate)).unwrap_or_else(|error| error.to_string()));
                restored &= ok_back;
            } else {
                skip(report, "通用测试3：回报率写入并读回", "该型号/通道没有第二个公开支持档位");
            }
        }
    }
    if restored {
        let stage_index = (before.active_dpi_stage as usize).saturating_sub(1).min(before.dpi_stages.len().saturating_sub(1));
        let model_max = huan_core::catalog::find_by_key(link.model_key()).map(|model| model.capabilities.dpi_max).unwrap_or(30000);
        if let Some(old_stage) = before.dpi_stages.get(stage_index).cloned() {
            let new_value = if old_stage.x > 50 { old_stage.x - 50 } else { old_stage.x + 50 };
            if (50..=model_max).contains(&new_value) && new_value != old_stage.x {
                let mut changed = before.clone();
                changed.dpi_stages[stage_index].x = new_value;
                if !before.independent_xy { changed.dpi_stages[stage_index].y = new_value; }
                progress(format!("功能测试4：临时调整DPI阶段{}的 X/Y（测试值 {}），读回后恢复原值", stage_index + 1, new_value));
                let write = link.write_profile_diff(&before, &changed).and_then(|_| { sleep(Duration::from_millis(240)); link.read_snapshot() });
                let ok = write.as_ref().is_ok_and(|snapshot| snapshot.profiles.iter().find(|profile| profile.id == original_active).is_some_and(|profile| profile.dpi_stages.get(stage_index).is_some_and(|stage| stage.x == new_value && (before.independent_xy || stage.y == new_value))));
                check(report, "通用测试4：当前DPI档值±50写入并读回", ok, write.as_ref().map(|_| format!("阶段{} X {} -> {}（Y {}；独立XY={}）", stage_index + 1, old_stage.x, new_value, if before.independent_xy { old_stage.y } else { new_value }, before.independent_xy)).unwrap_or_else(|error| error.to_string()));
                let restore = link.write_profile_diff(&changed, &before).and_then(|_| { sleep(Duration::from_millis(240)); link.read_snapshot() });
                let ok_back = restore.as_ref().is_ok_and(|snapshot| snapshot.active_profile == original_active && snapshot.profiles.iter().find(|profile| profile.id == original_active).is_some_and(|profile| profile.dpi_stages.get(stage_index) == Some(&old_stage)));
                check(report, "通用恢复4：当前DPI档值恢复原值并读回", ok_back, restore.as_ref().map(|_| format!("已恢复 X{} Y{}", old_stage.x, old_stage.y)).unwrap_or_else(|error| error.to_string()));
                restored &= ok_back;
            } else {
                skip(report, "通用测试4：当前DPI档值写回", "没有安全的相邻测试值");
            }
        }
    }
    if restored {
        let mut changed = before.clone();
        changed.angle_snap = !before.angle_snap;
        progress(format!("功能测试5：临时把角度修正从 {} 切换为 {}，读回后恢复", before.angle_snap, changed.angle_snap));
        let write = link.write_profile_diff(&before, &changed).and_then(|_| { sleep(Duration::from_millis(220)); link.read_snapshot() });
        let ok = write.as_ref().is_ok_and(|snapshot| snapshot.profiles.iter().find(|profile| profile.id == original_active).is_some_and(|profile| profile.angle_snap == changed.angle_snap));
        check(report, "通用测试5：角度修正开关切换并读回", ok, write.as_ref().map(|_| format!("{} -> {}", before.angle_snap, changed.angle_snap)).unwrap_or_else(|error| error.to_string()));
        let restore = link.write_profile_diff(&changed, &before).and_then(|_| { sleep(Duration::from_millis(220)); link.read_snapshot() });
        let ok_back = restore.as_ref().is_ok_and(|snapshot| snapshot.active_profile == original_active && snapshot.profiles.iter().find(|profile| profile.id == original_active).is_some_and(|profile| profile.angle_snap == before.angle_snap));
        check(report, "通用恢复5：角度修正恢复原值并读回", ok_back, restore.as_ref().map(|_| format!("已恢复 {}", before.angle_snap)).unwrap_or_else(|error| error.to_string()));
        restored &= ok_back;
    }
    if restored && !before.device_name.is_empty() {
        let original_name = if legacy_name_residue { "Profile 1".to_string() } else { before.device_name.clone() };
        if legacy_name_residue {
            progress("检测到旧版r31测试残留名称 WLHUB-TES：自动用经过等待与实际回读确认的方式恢复为 Profile 1");
            let repaired = write_profile_name_verified(&mut link, original_active, &original_name);
            check(report, "修复旧版测试残留：配置名称恢复为 Profile 1", repaired.is_ok(), repaired.err().unwrap_or_else(|| "实际回读完全一致".into()));
            restored &= report.checks.last().is_some_and(|item| item.status == "PASS");
        }
        if restored {
            progress(format!("功能测试6：临时把配置 {original_active} 的名称从 {:?} 改为 {:?}（8个ASCII字符安全长度），多次实际回读后恢复", original_name, SAFE_TEST_NAME));
            let write = write_profile_name_verified(&mut link, original_active, SAFE_TEST_NAME);
            let ok = write.as_ref().is_ok_and(|name| name == SAFE_TEST_NAME);
            check(report, "功能测试6：当前配置名称写入并稳定读回", ok, write.as_ref().map(|name| format!("{:?} -> {:?}", original_name, name)).unwrap_or_else(|error| error.to_string()));
            progress(format!("恢复6：等待名称操作完成并恢复为 {:?}，每轮均实际回读", original_name));
            let restore = write_profile_name_verified(&mut link, original_active, &original_name);
            let ok_back = restore.as_ref().is_ok_and(|name| name == &original_name);
            check(report, "功能恢复6：当前配置名称恢复原值并稳定读回", ok_back, restore.as_ref().map(|name| format!("已恢复 {:?}", name)).unwrap_or_else(|error| error.to_string()));
            restored &= ok_back;
        }
    }
    if restored && before.dpi_stage_colors.len() == 6 {
        let original_colors = before.dpi_stage_colors.clone();
        let mut test_colors = original_colors.clone();
        test_colors[0] = if original_colors[0].eq_ignore_ascii_case("#00FF00") { "#0000FF".into() } else { "#00FF00".into() };
        progress(format!("功能测试7：临时把DPI首阶段灯色从 {} 改为 {}，读回后恢复六色", original_colors[0], test_colors[0]));
        let write = link.write_dpi_colors(original_active, &test_colors).and_then(|_| link.read_dpi_colors(original_active));
        let ok = write.as_ref().is_ok_and(|colors| colors == &test_colors);
        check(report, "功能测试7：六阶段DPI灯色写入并读回", ok, write.as_ref().map(|colors| format!("首色 {} -> {}；回读首色 {}", original_colors[0], test_colors[0], colors.first().map(String::as_str).unwrap_or("?"))).unwrap_or_else(|error| error.to_string()));
        let restore = link.write_dpi_colors(original_active, &original_colors).and_then(|_| link.read_dpi_colors(original_active));
        let ok_back = restore.as_ref().is_ok_and(|colors| colors == &original_colors);
        check(report, "功能恢复7：六阶段DPI灯色恢复原值并读回", ok_back, restore.as_ref().map(|colors| format!("已恢复六色 {:?}", colors)).unwrap_or_else(|error| error.to_string()));
        restored &= ok_back;
    }
    if restored {
        let indicator_supported = huan_core::catalog::find_by_key(link.model_key()).is_some_and(|model| model.capabilities.dpi_indicator);
        if indicator_supported {
            let old_indicator = before.dpi_indicator;
            let new_indicator = !old_indicator;
            progress(format!("功能测试8：临时把DPI指示灯开关从 {old_indicator} 改为 {new_indicator}，读回后恢复"));
            let write = link.write_dpi_indicator(original_active, new_indicator).and_then(|_| link.read_dpi_indicator(original_active));
            let ok = write.as_ref().is_ok_and(|value| *value == Some(new_indicator));
            check(report, "功能测试8：DPI指示灯开关写入并读回", ok, write.as_ref().map(|value| format!("{old_indicator} -> {new_indicator}；回读 {value:?}")).unwrap_or_else(|error| error.to_string()));
            let restore = link.write_dpi_indicator(original_active, old_indicator).and_then(|_| link.read_dpi_indicator(original_active));
            let ok_back = restore.as_ref().is_ok_and(|value| *value == Some(old_indicator));
            check(report, "功能恢复8：DPI指示灯开关恢复原值并读回", ok_back, restore.as_ref().map(|value| format!("已恢复 {value:?}")).unwrap_or_else(|error| error.to_string()));
            restored &= ok_back;
        } else {
            skip(report, "功能测试8：DPI指示灯开关", "该型号目录能力未声明独立DPI指示灯");
        }
    }
    if restored && before.buttons.iter().any(|mapping| mapping.button_code == 4) {
        let original_mapping: ButtonMapping = before.buttons.iter().find(|mapping| mapping.button_code == 4).cloned().unwrap();
        let mut changed_mapping = original_mapping.clone();
        changed_mapping.action = if matches!(original_mapping.action, ButtonAction::Disabled) { ButtonAction::MouseButton { code: 4 } } else { ButtonAction::Disabled };
        progress(format!("功能测试9：临时把侧键4从 {:?} 改为 {:?}，读回后恢复原映射", original_mapping.action, changed_mapping.action));
        let write = link.write_button(original_active, &changed_mapping).and_then(|_| link.read_button(original_active, 4));
        let ok = write.as_ref().is_ok_and(|mapping| mapping.action == changed_mapping.action);
        check(report, "功能测试9：侧键映射临时改为禁用或恢复鼠标键并读回", ok, write.as_ref().map(|mapping| format!("原 {:?} -> 临时 {:?}；回读 {:?}", original_mapping.action, changed_mapping.action, mapping.action)).unwrap_or_else(|error| error.to_string()));
        let restore = link.write_button(original_active, &original_mapping).and_then(|_| link.read_button(original_active, 4));
        let ok_back = restore.as_ref().is_ok_and(|mapping| mapping.action == original_mapping.action);
        check(report, "功能恢复9：侧键原始映射恢复并读回", ok_back, restore.as_ref().map(|mapping| format!("已恢复 {:?}", mapping.action)).unwrap_or_else(|error| error.to_string()));
        restored &= ok_back;
    }
    if restored {
        let macro_bound = baseline.profiles.iter().flat_map(|profile| profile.buttons.iter()).any(|mapping| matches!(mapping.action, ButtonAction::Macro { .. }));
        let empty_slot = report.macros.iter().find(|item| item.read_error.is_none() && item.raw_length == 0 && item.name.as_deref().unwrap_or("").is_empty()).map(|item| item.slot);
        if link.model_key() == "ying" {
            skip(report, "功能测试10：宏写入往返", "影YING为nRF52840主控，宏协议行为可能与nRF54不同，按所有者指示单独暂缓；仅保留4槽名称/容量/原始HEX只读，不发送宏写入");
        } else if let Some(slot) = empty_slot.filter(|_| !macro_bound) {
            let steps = vec![
                MacroStep::KeyDown { key: 0x04 }, MacroStep::KeyUp { key: 0x04 },
                MacroStep::ModifierDown { modifier: 0x02 }, MacroStep::ModifierUp { modifier: 0x02 },
                MacroStep::Delay { ms: 123 }, MacroStep::ScrollUp, MacroStep::ScrollDown,
                MacroStep::MouseDown { button: MacroMouseButton::Left }, MacroStep::MouseUp { button: MacroMouseButton::Left },
                MacroStep::MouseDown { button: MacroMouseButton::Forward }, MacroStep::MouseUp { button: MacroMouseButton::Forward },
            ];
            if let Ok(payload) = encode_macro_steps(&steps) {
                progress(format!("功能测试10：在空宏槽 {slot} 写入安全短名称 WLHUB-RT 与全部事件类别，读回后删除测试宏"));
                let write = link.write_macro_raw(slot, SAFE_TEST_NAME, &payload).and_then(|_| link.read_macro_raw(slot));
                let ok = write.as_ref().is_ok_and(|(name, raw)| name == SAFE_TEST_NAME && raw == &payload);
                check(report, "功能测试10：空宏槽写入全部事件类别并读回原始字节", ok, write.as_ref().map(|(name, raw)| format!("槽{slot} 写入payload {}字节 {:02X?}，回读名称{:?}数据{}字节完全一致", payload.len(), payload, name, raw.len())).unwrap_or_else(|error| error.to_string()));
                let restore = link.delete_macro(slot).and_then(|_| link.read_macro_raw(slot));
                let ok_back = restore.as_ref().is_ok_and(|(name, raw)| name.is_empty() && raw.is_empty());
                check(report, "功能恢复10：删除测试宏并确认槽位重新为空", ok_back, restore.as_ref().map(|(name, raw)| format!("槽{slot} 名称{:?}数据{}字节", name, raw.len())).unwrap_or_else(|error| error.to_string()));
                restored &= ok_back;
            }
        } else { skip(report, "功能测试10：宏写入往返", "没有空宏槽或存在宏按键绑定；仅保留只读采集，不写入宏"); }
    }
    if restored {
        let old_sleep = before.sleep_seconds;
        let new_sleep = if old_sleep > 0 { old_sleep - 1 } else { old_sleep + 1 };
        let mut target = before.clone();
        target.sleep_seconds = new_sleep;
        progress(format!("功能测试11：休眠时间 {old_sleep} → {new_sleep} 秒，读回后恢复；测试期间不会实际等待休眠"));
        let write = link.write_profile_diff(&before, &target).and_then(|_| { sleep(Duration::from_millis(220)); link.read_snapshot() });
        let ok = write.as_ref().is_ok_and(|snapshot| snapshot.profiles.iter().find(|profile| profile.id == original_active).is_some_and(|profile| profile.sleep_seconds == new_sleep));
        check(report, "功能测试11：休眠时间写入并读回", ok, write.as_ref().map(|_| format!("{old_sleep} → {new_sleep} 秒")).unwrap_or_else(|error| error.to_string()));
        let restore = link.write_profile_diff(&target, &before).and_then(|_| { sleep(Duration::from_millis(220)); link.read_snapshot() });
        let ok_back = restore.as_ref().is_ok_and(|snapshot| snapshot.profiles.iter().find(|profile| profile.id == original_active).is_some_and(|profile| profile.sleep_seconds == old_sleep));
        check(report, "功能恢复11：休眠时间恢复并读回", ok_back, restore.as_ref().map(|_| format!("已恢复 {old_sleep} 秒")).unwrap_or_else(|error| error.to_string()));
        restored &= ok_back;
    }
    if restored && before.beast_x_v2.is_none() {
        if let Some(model) = huan_core::catalog::find_by_key(link.model_key()) {
            if let Some(new_lod) = model.capabilities.lod_values.iter().copied().find(|value| (value - before.lod_mm).abs() >= 0.005) {
                let mut target = before.clone();
                target.lod_mm = new_lod;
                progress(format!("功能测试12：静默高度 LOD {:.1} → {:.1} mm，读回后恢复", before.lod_mm, new_lod));
                let write = link.write_profile_diff(&before, &target).and_then(|_| { sleep(Duration::from_millis(220)); link.read_snapshot() });
                let ok = write.as_ref().is_ok_and(|snapshot| snapshot.profiles.iter().find(|profile| profile.id == original_active).is_some_and(|profile| (profile.lod_mm - new_lod).abs() < 0.005));
                check(report, "功能测试12：LOD写入并读回", ok, write.as_ref().map(|_| format!("{:.1} → {:.1} mm", before.lod_mm, new_lod)).unwrap_or_else(|error| error.to_string()));
                let restore = link.write_profile_diff(&target, &before).and_then(|_| { sleep(Duration::from_millis(220)); link.read_snapshot() });
                let ok_back = restore.as_ref().is_ok_and(|snapshot| snapshot.profiles.iter().find(|profile| profile.id == original_active).is_some_and(|profile| (profile.lod_mm - before.lod_mm).abs() < 0.005));
                check(report, "功能恢复12：LOD恢复并读回", ok_back, restore.as_ref().map(|_| format!("已恢复 {:.1} mm", before.lod_mm)).unwrap_or_else(|error| error.to_string()));
                restored &= ok_back;
            } else { skip(report, "功能测试12：LOD写入往返", "该型号没有第二个公开LOD档位"); }
        }
    }
    if restored && !huan_core::catalog::is_beast_v1_family(link.model_key()) {
        let old_angle = before.angle_tune_deg;
        let new_angle = if old_angle < 1 { old_angle + 1 } else { old_angle - 1 };
        let mut target = before.clone();
        target.angle_tune_deg = new_angle;
        progress(format!("功能测试13：角度微调 {old_angle} → {new_angle}°，读回后恢复"));
        let write = link.write_profile_diff(&before, &target).and_then(|_| { sleep(Duration::from_millis(220)); link.read_snapshot() });
        let ok = write.as_ref().is_ok_and(|snapshot| snapshot.profiles.iter().find(|profile| profile.id == original_active).is_some_and(|profile| profile.angle_tune_deg == new_angle));
        check(report, "功能测试13：角度微调写入并读回", ok, write.as_ref().map(|_| format!("{old_angle} → {new_angle}°")).unwrap_or_else(|error| error.to_string()));
        let restore = link.write_profile_diff(&target, &before).and_then(|_| { sleep(Duration::from_millis(220)); link.read_snapshot() });
        let ok_back = restore.as_ref().is_ok_and(|snapshot| snapshot.profiles.iter().find(|profile| profile.id == original_active).is_some_and(|profile| profile.angle_tune_deg == old_angle));
        check(report, "功能恢复13：角度微调恢复并读回", ok_back, restore.as_ref().map(|_| format!("已恢复 {old_angle}°")).unwrap_or_else(|error| error.to_string()));
        restored &= ok_back;
    } else if restored && huan_core::catalog::is_beast_v1_family(link.model_key()) && before.angle_tune_deg == 0 {
        skip(report, "功能测试13：角度微调写入往返", "花兽v1系列按共用协议处理：Mini已实测该固件g1 0x94返回A3且不保存角度；同族角度微调只读，不发送无效写入");
    }
    if restored && before.dpi_stage_count > 1 {
        let old_stage = before.active_dpi_stage;
        let new_stage = if old_stage < before.dpi_stage_count { old_stage + 1 } else { old_stage - 1 };
        let mut target = before.clone();
        target.active_dpi_stage = new_stage;
        progress(format!("功能测试14：切换当前DPI档位 {old_stage} → {new_stage}，读回后恢复"));
        let write = link.write_profile_diff(&before, &target).and_then(|_| { sleep(Duration::from_millis(220)); link.read_snapshot() });
        let ok = write.as_ref().is_ok_and(|snapshot| snapshot.profiles.iter().find(|profile| profile.id == original_active).is_some_and(|profile| profile.active_dpi_stage == new_stage));
        check(report, "功能测试14：活动DPI档位切换并读回", ok, write.as_ref().map(|_| format!("{old_stage} → {new_stage}")).unwrap_or_else(|error| error.to_string()));
        let restore = link.write_profile_diff(&target, &before).and_then(|_| { sleep(Duration::from_millis(220)); link.read_snapshot() });
        let ok_back = restore.as_ref().is_ok_and(|snapshot| snapshot.profiles.iter().find(|profile| profile.id == original_active).is_some_and(|profile| profile.active_dpi_stage == old_stage));
        check(report, "功能恢复14：活动DPI档位恢复并读回", ok_back, restore.as_ref().map(|_| format!("已恢复档位 {old_stage}")).unwrap_or_else(|error| error.to_string()));
        restored &= ok_back;
    }
    if restored {
        let old_independent = before.independent_xy;
        let mut target = before.clone();
        target.independent_xy = !old_independent;
        progress(format!("功能测试15：独立XY开关 {old_independent} → {}，读回后恢复", target.independent_xy));
        let write = link.write_profile_diff(&before, &target).and_then(|_| { sleep(Duration::from_millis(220)); link.read_snapshot() });
        let ok = write.as_ref().is_ok_and(|snapshot| snapshot.profiles.iter().find(|profile| profile.id == original_active).is_some_and(|profile| profile.independent_xy == target.independent_xy));
        check(report, "功能测试15：独立XY开关切换并读回", ok, write.as_ref().map(|_| format!("{old_independent} → {}", target.independent_xy)).unwrap_or_else(|error| error.to_string()));
        let restore = link.write_profile_diff(&target, &before).and_then(|_| { sleep(Duration::from_millis(220)); link.read_snapshot() });
        let ok_back = restore.as_ref().is_ok_and(|snapshot| snapshot.profiles.iter().find(|profile| profile.id == original_active).is_some_and(|profile| profile.independent_xy == old_independent));
        check(report, "功能恢复15：独立XY开关恢复并读回", ok_back, restore.as_ref().map(|_| format!("已恢复 {old_independent}")).unwrap_or_else(|error| error.to_string()));
        restored &= ok_back;
    }
    if restored {
        let model_max = huan_core::catalog::find_by_key(link.model_key()).map(|model| model.capabilities.dpi_max).unwrap_or(30000);
        let mut target = before.clone();
        let mut safe = true;
        for index in 0..before.dpi_stage_count as usize {
            let old_x = target.dpi_stages[index].x;
            let new_x = if old_x > 100 { old_x - 50 } else { old_x + 50 };
            if new_x < 50 || new_x > model_max { safe = false; break; }
            target.dpi_stages[index].x = new_x;
            if before.independent_xy {
                let old_y = target.dpi_stages[index].y;
                let new_y = if old_y > 100 { old_y - 100 } else { old_y + 100 };
                if new_y < 50 || new_y > model_max { safe = false; break; }
                target.dpi_stages[index].y = new_y;
            } else { target.dpi_stages[index].y = new_x; }
        }
        if safe {
            progress(format!("功能测试16：一次写入全部 {} 个活跃DPI阶段（X -50，{}）并逐项读回后恢复", before.dpi_stage_count, if before.independent_xy { "独立Y -100" } else { "Y跟随X" }));
            let write = link.write_profile_diff(&before, &target).and_then(|_| { sleep(Duration::from_millis(260)); link.read_snapshot() });
            let ok = write.as_ref().is_ok_and(|snapshot| snapshot.profiles.iter().find(|profile| profile.id == original_active).is_some_and(|profile| profile.dpi_stages[..before.dpi_stage_count as usize] == target.dpi_stages[..before.dpi_stage_count as usize]));
            check(report, "功能测试16：全部活跃DPI阶段X/Y写入并读回", ok, write.as_ref().map(|snapshot| format!("{:?}", snapshot.profiles.iter().find(|profile| profile.id == original_active).map(|profile| &profile.dpi_stages[..before.dpi_stage_count as usize]))).unwrap_or_else(|error| error.to_string()));
            let restore = link.write_profile_diff(&target, &before).and_then(|_| { sleep(Duration::from_millis(260)); link.read_snapshot() });
            let ok_back = restore.as_ref().is_ok_and(|snapshot| snapshot.profiles.iter().find(|profile| profile.id == original_active).is_some_and(|profile| profile.dpi_stages[..before.dpi_stage_count as usize] == before.dpi_stages[..before.dpi_stage_count as usize]));
            check(report, "功能恢复16：全部活跃DPI阶段恢复并读回", ok_back, restore.as_ref().map(|_| "全部活跃阶段逐值恢复".to_string()).unwrap_or_else(|error| error.to_string()));
            restored &= ok_back;
        } else { skip(report, "功能测试16：全部活跃DPI阶段写入往返", "没有同时满足边界的测试值"); }
    }
    if restored && link.model_key() == "huan" {
        let supported = huan_core::catalog::find_by_key(link.model_key()).map(|model| model.capabilities.light_effects.clone()).unwrap_or_default();
        if let Some(mode) = supported.iter().copied().find(|mode| *mode != before.lighting.mode).or_else(|| supported.first().copied()) {
            let mut lighting = before.lighting.clone();
            lighting.mode = mode;
            lighting.speed = if before.lighting.speed == 0 { 1 } else { before.lighting.speed.min(6) };
            lighting.color = if before.lighting.color.eq_ignore_ascii_case("#00FF00") { "#0000FF".into() } else { "#00FF00".into() };
            lighting.brightness = if before.lighting.brightness > 10 { before.lighting.brightness - 10 } else { before.lighting.brightness + 10 };
            if lighting.raw_effect.get(1) == Some(&0) && lighting.validate_and_normalize().is_ok() {
                let mut target = before.clone();
                target.lighting = lighting.clone();
                progress(format!("功能测试17（仅HUAN）：滚轮灯效模式/速度/颜色/亮度 {}/{}/{}/{} -> {}/{}/{}/{}", before.lighting.mode, before.lighting.speed, before.lighting.color, before.lighting.brightness, lighting.mode, lighting.speed, lighting.color, lighting.brightness));
                let write = link.write_profile_diff(&before, &target).and_then(|_| { sleep(Duration::from_millis(240)); link.read_snapshot() });
                let ok = write.as_ref().is_ok_and(|snapshot| snapshot.profiles.iter().find(|profile| profile.id == original_active).is_some_and(|profile| profile.lighting == lighting));
                check(report, "功能测试17：滚轮灯效原始载荷与亮度写入并完整读回", ok, write.as_ref().map(|_| "模式/速度/颜色/亮度/rawEffect全部一致".to_string()).unwrap_or_else(|error| error.to_string()));
                let restore = link.write_profile_diff(&target, &before).and_then(|_| { sleep(Duration::from_millis(240)); link.read_snapshot() });
                let ok_back = restore.as_ref().is_ok_and(|snapshot| snapshot.profiles.iter().find(|profile| profile.id == original_active).is_some_and(|profile| profile.lighting == before.lighting));
                check(report, "功能恢复17：滚轮灯效原始载荷与亮度恢复并读回", ok_back, restore.as_ref().map(|_| "原灯效与亮度完整恢复".to_string()).unwrap_or_else(|error| error.to_string()));
                restored &= ok_back;
            }
        }
    }
    if restored && link.model_key() != "huan" {
        skip(report, "功能测试17：滚轮灯效写入往返", "滚轮灯效仅HUAN支持写入；非HUAN型号只读取原始值，不发送写入");
    }
    if restored { restored &= test_boolean_setting(&mut link, report, &before, original_active, "移动同步", |p| p.motion_sync, |p, v| p.motion_sync = v); }
    if restored { restored &= test_boolean_setting(&mut link, report, &before, original_active, "按键组合", |p| p.button_combine, |p, v| p.button_combine = v); }
    if restored { restored &= test_boolean_setting(&mut link, report, &before, original_active, "高速模式", |p| p.hyper_mode, |p, v| p.hyper_mode = v); }
    if restored { restored &= test_boolean_setting(&mut link, report, &before, original_active, "波纹控制", |p| p.ripple_control, |p, v| p.ripple_control = v); }
    if restored { restored &= test_boolean_setting(&mut link, report, &before, original_active, "极速模式", |p| p.tracking_mode, |p, v| p.tracking_mode = v); }
    progress("正在执行结束后的独立完整只读快照，与最初的快照逐字段比较配置和宏");
    match link.read_snapshot() {
        Ok(final_snapshot) => {
            let profiles_equal = final_snapshot.profiles == expected_profiles && final_snapshot.active_profile == baseline.active_profile;
            let macros_equal = report.macros.iter().all(|item| item.read_error.is_none() && link.read_macro_raw(item.slot).is_ok_and(|(name, raw)| name == item.name.clone().unwrap_or_default() && raw.len() == item.raw_length));
            check(report, "最终独立验证：全部配置/活动档位/宏槽与开始前一致", profiles_equal && macros_equal, format!("三档完整配置相等={profiles_equal}；宏槽与基线相等={macros_equal}"));
            restored &= profiles_equal && macros_equal;
            report.final_snapshot = Some(final_snapshot);
        }
        Err(error) => { check(report, "最终独立验证：完整只读快照", false, error.to_string()); restored = false; }
    }
    report.original_restored = Some(restored);
    report.wire_frames = link.take_wire_frames();
    progress(format!("全部测试流程结束，共记录 {} 帧原始HID收发；正在生成报告", report.wire_frames.len()));
    Ok(())
}
