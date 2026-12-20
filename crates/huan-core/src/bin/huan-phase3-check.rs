//! Non-destructive phase-3A real-device check: profile name, DPI stage colors,
//! DPI indicator availability and per-profile reset. Acts only on an inactive
//! profile and restores its exact original snapshot (including the name).
use huan_core::device::HuanHid;
use huan_core::models::ProfileSettings;
use std::thread::sleep;
use std::time::Duration;

fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

fn fields(a: &ProfileSettings, b: &ProfileSettings) -> Vec<&'static str> {
    let mut out = Vec::new();
    if a.device_name != b.device_name { out.push("name"); }
    if a.dpi_stage_colors != b.dpi_stage_colors { out.push("dpi colors"); }
    if a.dpi_indicator != b.dpi_indicator { out.push("dpi indicator"); }
    if a.dpi_stage_count != b.dpi_stage_count || !a.active_dpi_stages_equal(b) || a.independent_xy != b.independent_xy { out.push("dpi stages/xy"); }
    if a.active_dpi_stage != b.active_dpi_stage { out.push("active dpi stage"); }
    if a.polling_rate != b.polling_rate { out.push("polling"); }
    if (a.lod_mm - b.lod_mm).abs() >= 0.005 { out.push("lod"); }
    if a.debounce_ms != b.debounce_ms { out.push("debounce"); }
    if a.sleep_seconds != b.sleep_seconds { out.push("sleep"); }
    if a.angle_tune_deg != b.angle_tune_deg { out.push("angle"); }
    if a.angle_snap != b.angle_snap { out.push("angle snap"); }
    if a.motion_sync != b.motion_sync { out.push("motion sync"); }
    if a.button_combine != b.button_combine { out.push("button combine"); }
    if a.hyper_mode != b.hyper_mode { out.push("hyper"); }
    if a.ripple_control != b.ripple_control { out.push("ripple"); }
    if a.tracking_mode != b.tracking_mode { out.push("tracking"); }
    if a.lighting != b.lighting { out.push("lighting"); }
    out
}

fn main() {
    let mut link = match HuanHid::open_best() {
        Ok(link) => link,
        Err(err) => { eprintln!("open failed: {err}"); std::process::exit(1); }
    };
    let before = match link.read_snapshot() {
        Ok(snapshot) => snapshot,
        Err(err) => { eprintln!("snapshot failed: {err}"); std::process::exit(1); }
    };
    println!("connected={} active={} warnings={:?}", before.connection, before.active_profile, before.warnings);
    for p in &before.profiles {
        println!("profile {} name={:?} colors={:?} indicator={}", p.id, p.device_name, p.dpi_stage_colors, p.dpi_indicator);
    }
    let profile = if before.active_profile != 3 { 3 } else { 2 };
    let idx = (profile - 1) as usize;
    let original = before.profiles[idx].clone();
    println!("[phase3] using inactive profile {profile}; original name={:?}", original.device_name);
    let indicator = link.read_dpi_indicator(profile);
    println!("[phase3] dpi indicator read: {indicator:?}");

    let temp_name = "测试-Temp";
    let temp_colors = vec![
        "#112233".to_string(), "#445566".to_string(), "#778899".to_string(),
        "#AABBCC".to_string(), "#DDEEFF".to_string(), "#123456".to_string(),
    ];
    let attempts = (|| -> Result<(), String> {
        link.write_profile_name(profile, temp_name).map_err(|e| format!("write name: {e}"))?;
        sleep(Duration::from_millis(160));
        let raw_name = link.raw_read(0, 0x8E, &[profile], Some(58)).map_err(|e| format!("raw name: {e}"))?;
        let actual_name = link.read_profile_name(profile).map_err(|e| format!("read name: {e}"))?;
        println!("[phase3] renamed raw=[{}] decoded={:?}", hex(&raw_name), actual_name);
        if actual_name.trim() != temp_name {
            return Err(format!("name readback mismatch: expected {temp_name:?}, got {actual_name:?}"));
        }
        link.write_dpi_colors(profile, &temp_colors).map_err(|e| format!("write colors: {e}"))?;
        sleep(Duration::from_millis(160));
        let actual_colors = link.read_dpi_colors(profile).map_err(|e| format!("read colors: {e}"))?;
        println!("[phase3] colors readback={:?}", actual_colors);
        if actual_colors != temp_colors {
            return Err(format!("colors readback mismatch: {actual_colors:?}"));
        }
        let (full, warnings) = link.read_profile_only(profile).map_err(|e| format!("read profile: {e}"))?;
        println!("[phase3] temp profile readback name={:?} colors={:?} warnings={:?}", full.device_name, full.dpi_stage_colors, warnings);
        if full.device_name.trim() != temp_name || full.dpi_stage_colors != temp_colors {
            return Err(format!("profile readback mismatch: name={:?}", full.device_name));
        }
        link.reset_profile(profile).map_err(|e| format!("reset profile: {e}"))?;
        sleep(Duration::from_millis(260));
        let (reset_profile, reset_warnings) = link.read_profile_only(profile).map_err(|e| format!("read reset profile: {e}"))?;
        println!("[phase3] after reset: name={:?} colors={:?} dpiCount={} polling={} debounce={} warnings={:?}",
            reset_profile.device_name, reset_profile.dpi_stage_colors, reset_profile.dpi_stage_count,
            reset_profile.polling_rate, reset_profile.debounce_ms, reset_warnings);
        Ok(())
    })();
    if let Err(err) = &attempts {
        println!("[phase3] attempt error: {err}");
    }

    // Always restore the original inactive profile, including its device name.
    let current = link.read_profile_only(profile).map(|(p, _)| p);
    let restore = (|| -> Result<(), String> {
        let current = current.map_err(|e| format!("read current before restore: {e}"))?;
        if !current.semantically_equal(&original) {
            link.write_profile_diff(&current, &original).map_err(|e| format!("restore fields: {e}"))?;
        }
        if current.device_name != original.device_name {
            link.write_profile_name(profile, &original.device_name).map_err(|e| format!("restore name: {e}"))?;
        }
        sleep(Duration::from_millis(260));
        let (final_profile, final_warnings) = link.read_profile_only(profile).map_err(|e| format!("final read: {e}"))?;
        println!("[phase3] after restore name={:?} colors={:?} warnings={:?}", final_profile.device_name, final_profile.dpi_stage_colors, final_warnings);
        let diff = fields(&original, &final_profile);
        if !diff.is_empty() {
            return Err(format!("restore mismatch fields={diff:?}"));
        }
        Ok(())
    })();
    let _ = attempts;
    match restore {
        Ok(()) => println!("PHASE3 CHECK PASSED"),
        Err(err) => { eprintln!("PHASE3 CHECK FAILED: {err}"); std::process::exit(1); }
    }
}
