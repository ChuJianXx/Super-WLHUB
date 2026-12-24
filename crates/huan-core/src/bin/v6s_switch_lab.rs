//! Reversible test of the product-level V6S onboard profile switch.
use huan_core::scyrox::{read_v6s_overview, switch_v6s_profile, V6S_WIRED_PID};
use serde_json::json;

fn main() {
    if std::env::args().any(|arg| arg == "--bank") {
        match huan_core::scyrox::read_v6s_profile_bank(V6S_WIRED_PID) {
            Ok(bank) => {
                println!("{}", serde_json::to_string_pretty(&json!({
                    "mode":"product-profile-bank","active":bank.active_profile_index,
                    "slots":bank.slots.iter().enumerate().map(|(i,s)| json!({"slot":i,"active":s.active_profile_index,"dpiCount":s.dpi_stage_count,"macros":s.macros.iter().map(|m|m.events.len()).collect::<Vec<_>>()})).collect::<Vec<_>>(),
                    "success":bank.slots.iter().enumerate().all(|(i,s)|usize::from(s.active_profile_index)==i)
                })).unwrap());
                return;
            }
            Err(error) => { eprintln!("profile bank failed: {error}"); std::process::exit(1); }
        }
    }
    if !std::env::args().any(|arg| arg == "--allow-switch") {
        eprintln!("pass --allow-switch to exercise real onboard profile selection");
        std::process::exit(2);
    }
    let baseline = match read_v6s_overview(Some(V6S_WIRED_PID)) {
        Ok(Some(overview)) => overview,
        Ok(None) => { eprintln!("wired V6S absent"); std::process::exit(1); }
        Err(error) => { eprintln!("baseline failed: {error}"); std::process::exit(1); }
    };
    let original = baseline.snapshot.active_profile_index;
    let target = if original == 0 { 1 } else { 0 };
    let switched = switch_v6s_profile(V6S_WIRED_PID, target);
    let restore = switch_v6s_profile(V6S_WIRED_PID, original);
    let restored_equal = restore.as_ref().ok().and_then(|outcome| outcome.overview.as_ref()).is_some_and(|overview| {
        let mut a = baseline.snapshot.clone();
        let mut b = overview.snapshot.clone();
        a.report_types.clear(); b.report_types.clear(); a == b
    });
    let success = switched.as_ref().is_ok_and(|outcome| outcome.success && outcome.changed && outcome.target_verified)
        && restore.as_ref().is_ok_and(|outcome| outcome.success && outcome.changed && outcome.target_verified)
        && restored_equal;
    let switch_error: Option<String> = switched.as_ref().err().map(|error| error.to_string());
    let restore_error: Option<String> = restore.as_ref().err().map(|error| error.to_string());
    let switch_value: Option<serde_json::Value> = switched.as_ref().ok().map(|o| json!({
        "success":o.success,"changed":o.changed,"targetVerified":o.target_verified,"message":o.message,
        "activeProfile":o.overview.as_ref().map(|v|v.snapshot.active_profile_index)
    }));
    let restore_value: Option<serde_json::Value> = restore.as_ref().ok().map(|o| json!({
        "success":o.success,"changed":o.changed,"targetVerified":o.target_verified,"message":o.message,
        "activeProfile":o.overview.as_ref().map(|v|v.snapshot.active_profile_index)
    }));
    println!("{}", serde_json::to_string_pretty(&json!({
        "mode":"product-profile-switch-roundtrip",
        "originalSlot":original,"targetSlot":target,
        "switch":switch_value,
        "restore":restore_value,
        "restoredEqualsBaseline":restored_equal,"success":success,
        "switchError":switch_error,
        "restoreError":restore_error
    })).expect("switch result"));
    if !success { std::process::exit(1); }
}
