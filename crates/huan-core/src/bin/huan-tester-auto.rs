//! One-click diagnostic for remote testers.
//! Default: two read-only snapshots, then reversible active-profile and
//! debounce(+/-1ms) round trips, restoring the original values and writing a
//! plain-text/JSON report. `--read-only` performs only snapshot reads.

use huan_core::beast_x_v2::LodMode;
use huan_core::device::HuanHid;
use huan_core::models::{now_iso, DeviceSnapshot};
use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use std::thread::sleep;
use std::time::Duration;

const TOOL: &str = "Super WLHUB AutoTest r27-all-models";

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
}

fn check(report: &mut Report, name: &str, ok: bool, detail: impl Into<String>) {
    report.checks.push(Check { name: name.into(), status: if ok { "PASS" } else { "FAIL" }.into(), detail: detail.into() });
}
fn skip(report: &mut Report, name: &str, detail: &str) {
    report.checks.push(Check { name: name.into(), status: "SKIP".into(), detail: detail.into() });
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
    };
    if let Ok(api) = hidapi::HidApi::new() {
        let mut rows: Vec<String> = api.device_list().filter(|info| info.vendor_id() == 0x36A7).map(|info| {
            format!("VID={:04X} PID={:04X} interface={} usagePage={:04X} usage={:04X} product={}",
                info.vendor_id(), info.product_id(), info.interface_number(), info.usage_page(), info.usage(), info.product_string().unwrap_or(""))
        }).collect();
        rows.sort(); rows.dedup(); report.hid_interfaces = rows;
    }
    println!("{}", report.tool);
    println!("正在读取设备，请保持鼠标开机、接收器已插好，不要操作鼠标设置。");
    if !read_only {
        println!("只读正常时将自动做两项可逆测试：临时切一次配置、消抖 ±1ms；每次都自动恢复。");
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
    text.push_str("\n【原始只读快照（恢复依据）】\n");
    if let Some(snapshot) = &report.baseline { text.push_str(&serde_json::to_string_pretty(snapshot).unwrap_or_default()); }
    text.push_str("\n\n【机器可读报告】\n"); text.push_str(&json); text.push('\n');
    let stem = format!("WLHUB-测试报告-{}", stamp);
    let outcome = fs::create_dir_all(&output_dir).map_err(|error| error.to_string())
        .and_then(|_| fs::write(output_dir.join(format!("{stem}.txt")), text.as_bytes()).map_err(|error| error.to_string()))
        .and_then(|_| fs::write(output_dir.join(format!("{stem}.json")), json.as_bytes()).map_err(|error| error.to_string()));
    match outcome {
        Ok(()) => {
            println!("{}", result);
            println!("报告已保存到桌面（或程序目录）：{stem}.txt");
            println!("请把 .txt 报告发给开发者；同目录 .json 可一并发送。");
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
    let mut link = HuanHid::open_catalog().map_err(|error| error.to_string())?;
    let baseline = link.read_snapshot().map_err(|error| error.to_string())?;
    sleep(Duration::from_millis(220));
    let second = link.read_snapshot().map_err(|error| error.to_string())?;
    report.model = Some(baseline.model.clone());
    report.connection = Some(baseline.connection.clone());
    check(report, "识别型号与通道", !baseline.demo, format!("{} / {} / 固件 {} / 接收器 {:?}", baseline.model, baseline.connection, baseline.firmware, baseline.receiver_firmware));
    check(report, "配置数量与电量", baseline.profiles.len() == 3, format!("{}档 / 电量 {:?} / 充电 {}", baseline.profiles.len(), baseline.battery_percent, baseline.charging));
    check(report, "连续两次只读快照一致", comparable(&baseline, &second), format!("首次 {}/{}，第二次 {}/{}；首次警告 {}，第二次警告 {}", baseline.model, baseline.firmware, second.model, second.firmware, baseline.warnings.join(" | "), second.warnings.join(" | ")));
    if !baseline.warnings.is_empty() {
        report.checks.push(Check { name: "只读警告".into(), status: "INFO".into(), detail: baseline.warnings.join(" | ") });
    }
    report.baseline = Some(baseline.clone());
    if read_only { return Ok(()); }
    if !comparable(&baseline, &second) || baseline.profiles.len() != 3 || !baseline.warnings.is_empty() {
        skip(report, "自动写入往返", "只读存在警告、档位数量异常或两次结果不一致；为保护设备已跳过所有写入，仅回传只读报告");
        report.original_restored = Some(true);
        return Ok(());
    }
    let original_active = baseline.active_profile;
    let target_active = if original_active == 1 { 2 } else { 1 };
    let mut restored = true;
    let switch_write = link.switch_profile(target_active).and_then(|_| link.read_snapshot());
    let switch_ok = switch_write.as_ref().is_ok_and(|snapshot| snapshot.active_profile == target_active);
    check(report, "自动测试1：切到另一板载配置", switch_ok, switch_write.as_ref().map(|snapshot| format!("原配置{original_active} -> 临时配置{}", snapshot.active_profile)).unwrap_or_else(|error| error.to_string()));
    let switch_back = link.switch_profile(original_active).and_then(|_| link.read_snapshot());
    let switch_back_ok = switch_back.as_ref().is_ok_and(|snapshot| snapshot.active_profile == original_active);
    check(report, "自动恢复1：切回原配置", switch_back_ok, switch_back.as_ref().map(|snapshot| format!("已回到配置{}", snapshot.active_profile)).unwrap_or_else(|error| error.to_string()));
    restored &= switch_back_ok;
    if !switch_back_ok {
        report.original_restored = Some(false);
        return Ok(());
    }
    let Some(before) = baseline.profiles.iter().find(|profile| profile.id == original_active).cloned() else {
        check(report, "准备消抖往返", false, "基线缺少当前配置");
        report.original_restored = Some(false);
        return Ok(());
    };
    let old_ms = before.debounce_ms;
    let new_ms = if old_ms > 0 { old_ms - 1 } else { old_ms + 1 };
    let mut changed = before.clone();
    changed.debounce_ms = new_ms;
    let write = link.write_profile_diff(&before, &changed).and_then(|_| { sleep(Duration::from_millis(220)); link.read_snapshot() });
    let write_ok = write.as_ref().is_ok_and(|snapshot| profile_debounce(snapshot, original_active) == Some(new_ms));
    check(report, "自动测试2：消抖 ±1ms 写入并读回", write_ok, write.as_ref().map(|snapshot| format!("{} ms -> {} ms；回读 {:?} ms", old_ms, new_ms, profile_debounce(snapshot, original_active))).unwrap_or_else(|error| error.to_string()));
    let restore = link.write_profile_diff(&changed, &before).and_then(|_| { sleep(Duration::from_millis(220)); link.read_snapshot() });
    let restore_ok = restore.as_ref().is_ok_and(|snapshot| snapshot.active_profile == original_active && profile_debounce(snapshot, original_active) == Some(old_ms));
    check(report, "自动恢复2：消抖恢复原值并读回", restore_ok, restore.as_ref().map(|snapshot| format!("已恢复 {} ms；当前配置{}", old_ms, snapshot.active_profile)).unwrap_or_else(|error| error.to_string()));
    restored &= restore_ok;
    if restore_ok {
        if let Some(original_v2) = before.beast_x_v2.clone() {
            let new_tenths = if original_v2.lod_tenths >= 20 { 19 } else { original_v2.lod_tenths + 1 };
            let new_mode = if original_v2.lod_mode == LodMode::Precise { LodMode::Standard } else { LodMode::Precise };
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
    report.original_restored = Some(restored);
    Ok(())
}
