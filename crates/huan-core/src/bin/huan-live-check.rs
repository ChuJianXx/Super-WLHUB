//! Non-destructive live verification for the current HUAN link.
//! - Switch to another onboard profile and immediately switch back.
//! - Change one inactive profile's debounce by 1 ms, verify readback, then restore.
//! Run only while the vendor HUB and other mouse tools are closed.

use huan_core::device::{wheel_from_raw, HuanHid};
use huan_core::models::ProfileSettings;
use std::thread::sleep;
use std::time::Duration;

fn diff_fields(old: &ProfileSettings, new: &ProfileSettings) -> Vec<&'static str> {
    let mut fields = Vec::new();
    if old.dpi_stage_count != new.dpi_stage_count
        || !old.active_dpi_stages_equal(new)
        || old.independent_xy != new.independent_xy
    {
        fields.push("DPI stages / independent XY");
    }
    if old.active_dpi_stage != new.active_dpi_stage {
        fields.push("active DPI stage");
    }
    if old.polling_rate != new.polling_rate {
        fields.push("polling rate");
    }
    if (old.lod_mm - new.lod_mm).abs() >= 0.005 {
        fields.push("LOD");
    }
    if old.debounce_ms != new.debounce_ms {
        fields.push("debounce");
    }
    if old.sleep_seconds != new.sleep_seconds {
        fields.push("sleep time");
    }
    if old.angle_tune_deg != new.angle_tune_deg {
        fields.push("angle tune");
    }
    if old.angle_snap != new.angle_snap {
        fields.push("angle snap");
    }
    if old.motion_sync != new.motion_sync {
        fields.push("motion sync");
    }
    if old.button_combine != new.button_combine {
        fields.push("button combine");
    }
    if old.hyper_mode != new.hyper_mode {
        fields.push("hyper mode");
    }
    if old.ripple_control != new.ripple_control {
        fields.push("ripple control");
    }
    if old.tracking_mode != new.tracking_mode {
        fields.push("tracking mode");
    }
    if old.dpi_stage_colors != new.dpi_stage_colors {
        fields.push("DPI stage LED colors");
    }
    if old.dpi_indicator != new.dpi_indicator {
        fields.push("DPI indicator");
    }
    if old.lighting.raw_effect != new.lighting.raw_effect {
        fields.push("wheel light effect");
    }
    if old.lighting.brightness != new.lighting.brightness {
        fields.push("wheel brightness");
    }
    fields
}

fn comprehensive(mut link: HuanHid, baseline: ProfileSettings) -> Result<(), Box<dyn std::error::Error>> {
    println!("[full] starting all-field write/readback check on inactive config {}", baseline.id);
    let mut changed = baseline.clone();
    changed.independent_xy = !baseline.independent_xy;
    changed.dpi_stage_count = if baseline.dpi_stage_count >= 2 {
        baseline.dpi_stage_count - 1
    } else {
        baseline.dpi_stage_count + 1
    };
    changed.active_dpi_stage = baseline.active_dpi_stage.min(changed.dpi_stage_count).max(1);
    changed.dpi_stages[0].x = 500;
    changed.dpi_stages[0].y = if changed.independent_xy { 900 } else { 500 };
    changed.dpi_stages[1].x = 1000;
    changed.dpi_stages[1].y = if changed.independent_xy { 1400 } else { 1000 };
    changed.polling_rate = if baseline.polling_rate == 2000 { 1000 } else { 2000 };
    changed.lod_mm = if (baseline.lod_mm - 2.0).abs() < 0.005 { 1.0 } else { 2.0 };
    changed.debounce_ms = if baseline.debounce_ms == 5 { 6 } else { 5 };
    changed.sleep_seconds = if baseline.sleep_seconds == 120 { 180 } else { 120 };
    changed.angle_tune_deg = if baseline.angle_tune_deg == 5 { -5 } else { 5 };
    changed.angle_snap = !baseline.angle_snap;
    changed.motion_sync = !baseline.motion_sync;
    changed.button_combine = !baseline.button_combine;
    changed.hyper_mode = !baseline.hyper_mode;
    changed.ripple_control = !baseline.ripple_control;
    changed.tracking_mode = !baseline.tracking_mode;
    changed.dpi_stage_colors = ["#112233", "#445566", "#778899", "#AABBCC", "#DDEEFF", "#123456"]
        .into_iter()
        .map(str::to_string)
        .collect();
    let mut effect = baseline.lighting.raw_effect.clone();
    if effect.len() == 24 {
        effect[0] = 4;
        effect[2] = 6;
        effect[3] = 0x33;
        effect[4] = 0xCC;
        effect[5] = 0x88;
    }
    changed.lighting = wheel_from_raw(effect, 180);
    changed.validate_and_normalize()?;
    println!(
        "[full] target: dpiCount={} activeStage={} xy={} polling={} lod={} debounce={} sleep={} angle={} snap={} sync={} combine={} hyper={} ripple={} tracking={} lightMode={} lightColor={} brightness={}",
        changed.dpi_stage_count,
        changed.active_dpi_stage,
        changed.independent_xy,
        changed.polling_rate,
        changed.lod_mm,
        changed.debounce_ms,
        changed.sleep_seconds,
        changed.angle_tune_deg,
        changed.angle_snap,
        changed.motion_sync,
        changed.button_combine,
        changed.hyper_mode,
        changed.ripple_control,
        changed.tracking_mode,
        changed.lighting.mode,
        changed.lighting.color,
        changed.lighting.brightness
    );
    link.write_profile_diff(&baseline, &changed)?;
    sleep(Duration::from_millis(650));
    let (actual, warnings) = link.read_profile_only(baseline.id)?;
    let mismatches = diff_fields(&changed, &actual);
    if !mismatches.is_empty() {
        println!("[full] mismatch after write: {:?}; attempting restore", mismatches);
        println!(
            "[full] actual: dpiCount={} activeStage={} xy={} stages={:?} activeDpi={}x{} polling={} lod={} debounce={} sleep={} angle={} light={}/{}/{}",
            actual.dpi_stage_count,
            actual.active_dpi_stage,
            actual.independent_xy,
            actual
                .dpi_stages
                .iter()
                .map(|stage| format!("{}x{}", stage.x, stage.y))
                .collect::<Vec<_>>(),
            actual.active_dpi_x,
            actual.active_dpi_y,
            actual.polling_rate,
            actual.lod_mm,
            actual.debounce_ms,
            actual.sleep_seconds,
            actual.angle_tune_deg,
            actual.lighting.mode,
            actual.lighting.color,
            actual.lighting.brightness
        );
        let _ = link.write_profile_diff(&actual, &baseline);
        return Err(format!("full-field readback mismatch: {mismatches:?}").into());
    }
    println!(
        "[full] verified all changed fields, readback warnings={}",
        warnings.len()
    );
    println!("[full] restoring original config {}", baseline.id);
    link.write_profile_diff(&actual, &baseline)?;
    sleep(Duration::from_millis(650));
    let (restored, _) = link.read_profile_only(baseline.id)?;
    let leftovers = diff_fields(&baseline, &restored);
    if !leftovers.is_empty() {
        return Err(format!("full-field restore mismatch: {leftovers:?}").into());
    }
    println!("[full] verified complete restoration of config {}", baseline.id);
    Ok(())
}

fn cmd(mut link: HuanHid, full: bool) -> Result<(), Box<dyn std::error::Error>> {
    println!("Opening HUAN link...");
    let before = link.read_snapshot()?;
    println!(
        "connected via {} fw={} active={} warnings={}",
        before.connection_label,
        before.firmware,
        before.active_profile,
        before.warnings.len()
    );
    let original_active = before.active_profile;
    let alternate = if original_active == 1 { 2 } else { 1 };

    println!("[1/4] switch {original_active} -> {alternate}");
    link.switch_profile(alternate)?;
    sleep(Duration::from_millis(220));
    let after_switch = link.read_snapshot()?;
    if after_switch.active_profile != alternate {
        return Err(format!(
            "active profile after switch was {} not {alternate}",
            after_switch.active_profile
        )
        .into());
    }
    println!("      verified active={}", after_switch.active_profile);

    println!("[2/4] switch back {alternate} -> {original_active}");
    link.switch_profile(original_active)?;
    sleep(Duration::from_millis(220));
    let restored = link.read_snapshot()?;
    if restored.active_profile != original_active {
        return Err(format!(
            "active profile after restore was {} not {original_active}",
            restored.active_profile
        )
        .into());
    }
    println!("      verified active={}", restored.active_profile);

    // Prefer a non-active slot so the temporary write does not affect the user's current feel.
    let slot = if original_active != 3 { 3u8 } else { 1u8 };
    let profile_before = restored
        .profiles
        .iter()
        .find(|profile| profile.id == slot)
        .ok_or("missing test slot")?
        .clone();
    let mut changed = profile_before.clone();
    changed.debounce_ms = if profile_before.debounce_ms == 15 {
        profile_before.debounce_ms - 1
    } else {
        profile_before.debounce_ms + 1
    };
    changed.validate_and_normalize()?;
    let expected_debounce = changed.debounce_ms;
    println!(
        "[3/4] temporary debounce write on config {slot}: {} -> {}",
        profile_before.debounce_ms, expected_debounce
    );
    link.write_profile_diff(&profile_before, &changed)?;
    sleep(Duration::from_millis(350));
    let (readback, warnings) = link.read_profile_only(slot)?;
    if readback.debounce_ms != expected_debounce {
        let _ = link.write_profile_diff(&readback, &profile_before);
        return Err(format!(
            "debounce readback mismatch: expected {expected_debounce}, got {}",
            readback.debounce_ms
        )
        .into());
    }
    println!(
        "      verified debounce={} ms (warnings={})",
        readback.debounce_ms,
        warnings.len()
    );
    println!("[4/4] restore config {slot} to original value");
    link.write_profile_diff(&readback, &profile_before)?;
    sleep(Duration::from_millis(350));
    let (after_restore, _) = link.read_profile_only(slot)?;
    if !after_restore.semantically_equal(&profile_before) {
        return Err("temporary debounce change did not restore cleanly".into());
    }
    let r = profile_before
        .lighting
        .raw_effect
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<String>();
    println!(
        "      restored config {slot}: debounce={} light={}",
        after_restore.debounce_ms, r
    );
    if full {
        comprehensive(link, after_restore)?;
        return Ok(());
    }
    println!("LIVE CHECK PASSED");
    Ok(())
}

fn main() {
    let full = std::env::args().any(|arg| arg == "--full");
    if let Err(err) = HuanHid::open_best().and_then(|link| cmd(link, full).map_err(|e| {
        huan_core::device::DeviceError::Unavailable(e.to_string())
    })) {
        eprintln!("LIVE CHECK FAILED: {err}");
        std::process::exit(1);
    }
    if !full {
        println!("LIVE CHECK PASSED");
    } else {
        println!("FULL LIVE CHECK PASSED");
    }
}
