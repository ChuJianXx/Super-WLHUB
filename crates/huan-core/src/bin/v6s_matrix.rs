//! Per-field qualification matrix for the actual V6S product transaction.
//!
//! Each case uses `apply_v6s_scalar` twice: original -> nearby target and
//! target -> original. A case passes only if both independent full-sync
//! readbacks verify exactly the intended single-field change.

use huan_core::scyrox::{
    apply_v6s_scalar, read_v6s_overview, V6sScalarSetting, V6sSnapshot, V6S_WIRED_PID,
};
use serde_json::{json, Value};

fn same(mut a: V6sSnapshot, mut b: V6sSnapshot) -> bool {
    a.report_types.clear();
    b.report_types.clear();
    a == b
}

fn cases(snapshot: &V6sSnapshot) -> Vec<(&'static str, V6sScalarSetting, V6sScalarSetting)> {
    let rate_original = V6sScalarSetting::PollingRateIndex(snapshot.polling_rate_index);
    let rate_target = V6sScalarSetting::PollingRateIndex(if snapshot.polling_rate_index != 3 { 3 } else { 4 });
    let motion_original = V6sScalarSetting::MotionSync(snapshot.motion_sync);
    let motion_target = V6sScalarSetting::MotionSync(!snapshot.motion_sync);
    let lod_original = V6sScalarSetting::LodIndex(snapshot.lod_index);
    let lod_target = V6sScalarSetting::LodIndex(if snapshot.lod_index != 2 { 2 } else { 1 });
    let performance_original = V6sScalarSetting::PerformanceMode(snapshot.performance_mode);
    let performance_target = V6sScalarSetting::PerformanceMode(if snapshot.performance_mode != 0 { 0 } else { 1 });
    let debounce_original = V6sScalarSetting::Debounce(snapshot.debounce_raw);
    let debounce_target = V6sScalarSetting::Debounce(if snapshot.debounce_raw != 5 { 5 } else { 4 });
    let sleep_original = V6sScalarSetting::SleepMs(snapshot.sleep_ms);
    let sleep_target = V6sScalarSetting::SleepMs(if snapshot.sleep_ms != 30_000 { 30_000 } else { 60_000 });
    let angle_original = V6sScalarSetting::AngleDegrees(snapshot.angle_raw);
    let angle_target = V6sScalarSetting::AngleDegrees(if snapshot.angle_raw != 1 { 1 } else { -1 });
    let dynamic_original = V6sScalarSetting::DynamicDpi(snapshot.dynamic_dpi);
    let dynamic_target = V6sScalarSetting::DynamicDpi(!snapshot.dynamic_dpi);
    let sample_original = V6sScalarSetting::SamplingMode(snapshot.sampling_mode);
    let sample_target = V6sScalarSetting::SamplingMode(!snapshot.sampling_mode);
    let snap_original = V6sScalarSetting::AngleSnap(snapshot.angle_snap);
    let snap_target = V6sScalarSetting::AngleSnap(!snapshot.angle_snap);
    vec![
        ("pollingRateIndex", rate_original, rate_target),
        ("motionSync", motion_original, motion_target),
        ("lodIndex", lod_original, lod_target),
        ("performanceMode", performance_original, performance_target),
        ("debounceRaw", debounce_original, debounce_target),
        ("sleepMs", sleep_original, sleep_target),
        ("angleDegrees", angle_original, angle_target),
        ("dynamicDpi", dynamic_original, dynamic_target),
        ("samplingMode", sample_original, sample_target),
        ("angleSnap", snap_original, snap_target),
    ]
}

fn outcome_json(outcome: &huan_core::scyrox::V6sWriteOutcome) -> Value {
    json!({
        "success": outcome.success,
        "changed": outcome.changed,
        "targetVerified": outcome.target_verified,
        "restoredOnFailure": outcome.restored_on_failure,
        "message": outcome.message,
        "snapshot": outcome.overview.as_ref().map(|overview| serde_json::to_value(&overview.snapshot).unwrap()),
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let pid = args
        .iter()
        .position(|arg| arg == "--pid")
        .and_then(|position| args.get(position + 1))
        .map(|value| u16::from_str_radix(value.trim_start_matches("0x"), 16))
        .transpose()
        .unwrap_or_else(|_| {
            eprintln!("invalid hexadecimal --pid");
            std::process::exit(2);
        });
    if pid != Some(V6S_WIRED_PID) && pid != Some(huan_core::scyrox::V6S_RECEIVER_PID) {
        eprintln!("matrix requires explicit --pid 000b or --pid 000c");
        std::process::exit(2);
    }
    let pid = pid.expect("validated PID");
    if !args.iter().any(|arg| arg == "--allow-write") {
        eprintln!("matrix writes reversible test values; pass --allow-write explicitly");
        std::process::exit(2);
    }
    let only = args.iter().position(|arg| arg == "--only").and_then(|index| args.get(index + 1));
    let baseline = match read_v6s_overview(Some(pid)) {
        Ok(Some(overview)) => overview,
        Ok(None) => {
            eprintln!("no V6S interface for PID {pid:04X}");
            std::process::exit(1);
        }
        Err(error) => {
            eprintln!("baseline read failed, no writes sent: {error}");
            std::process::exit(1);
        }
    };
    let mut results = Vec::new();
    let mut all_passed = true;
    for (name, original, target) in cases(&baseline.snapshot) {
        if only.is_some_and(|filter| filter != name) {
            continue;
        }
        eprintln!("testing {name}...");
        let before_apply = match apply_v6s_scalar(pid, target) {
            Ok(outcome) => outcome,
            Err(error) => {
                results.push(json!({"field":name,"stage":"apply","success":false,"error":error.to_string()}));
                all_passed = false;
                break;
            }
        };
        if !before_apply.success {
            results.push(json!({"field":name,"stage":"apply","outcome":outcome_json(&before_apply)}));
            all_passed = false;
            break;
        }
        // `original` carries the baseline value; it is also what the reverse
        // request must restore.
        let restored = match apply_v6s_scalar(pid, original) {
            Ok(outcome) => outcome,
            Err(error) => {
                results.push(json!({"field":name,"stage":"restore","success":false,"apply":outcome_json(&before_apply),"error":error.to_string()}));
                all_passed = false;
                break;
            }
        };
        let restored_equal = restored.overview.as_ref().is_some_and(|overview| {
            same(overview.snapshot.clone(), baseline.snapshot.clone())
        });
        let passed = before_apply.changed && before_apply.success && restored.success && restored.changed && restored_equal;
        results.push(json!({
            "field": name,
            "target": target,
            "apply": outcome_json(&before_apply),
            "restore": outcome_json(&restored),
            "restoredEqualsBaseline": restored_equal,
            "passed": passed,
        }));
        if !passed {
            all_passed = false;
            break;
        }
    }
    let report = json!({
        "mode":"field-qualification-matrix",
        "device": baseline.product_id,
        "role": baseline.role,
        "firmwareVersion": baseline.firmware_version,
        "baselineSnapshot": baseline.snapshot,
        "results": results,
        "allPassed": all_passed,
    });
    println!("{}", serde_json::to_string_pretty(&report).expect("matrix serialization"));
    if !all_passed {
        std::process::exit(1);
    }
}
