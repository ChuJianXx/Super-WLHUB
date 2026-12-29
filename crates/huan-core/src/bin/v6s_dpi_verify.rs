//! Reversible V6S DPI verification with frame-level HID evidence.
//!
//! Reads the current snapshot, writes a non-active storage stage to 50000 and
//! 49999 (verifying the 1-DPI step and the 50000 ceiling), then restores the
//! original value and confirms the full snapshot is unchanged. Diagnosis only;
//! not part of the distributed HUB UI.

use huan_core::scyrox::{apply_v6s_dpi_stage, encode_report, read_v6s_overview, V6S_RECEIVER_PID};
use std::time::Instant;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" ")
}

fn same(mut a: huan_core::scyrox::V6sSnapshot, mut b: huan_core::scyrox::V6sSnapshot) -> bool {
    a.report_types.clear();
    b.report_types.clear();
    a == b
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if !args.iter().any(|arg| arg == "--allow-write") {
        eprintln!("refusing to write: pass --allow-write (reversible DPI verification)");
        std::process::exit(2);
    }
    let before = match read_v6s_overview(Some(V6S_RECEIVER_PID)).ok().flatten() {
        Some(overview) => overview,
        None => {
            eprintln!("V6S receiver {:04X} not available", V6S_RECEIVER_PID);
            std::process::exit(1);
        }
    };
    let baseline = before.snapshot.clone();
    println!(
        "baseline: activeProfile={} activeDpiLevel={} count={} dpi={:?}",
        baseline.active_profile_index, baseline.active_dpi_level, baseline.dpi_stage_count, baseline.dpi
    );

    // Choose the first storage stage outside the enabled range so the active
    // pointer sensitivity never changes during the reversible write.
    let index = (baseline.dpi_stage_count as usize).min(baseline.dpi.len() - 1);
    let original = baseline.dpi[index];
    println!("test stage index={} (0-based) original={original}", index);

    let mut all_ok = true;
    for target in [50000u16, 49999u16, original] {
        let mut payload = vec![baseline.active_dpi_level, baseline.dpi_stage_count];
        for (stage, value) in baseline.dpi.iter().enumerate() {
            let value = if stage == index { target } else { *value };
            payload.extend_from_slice(&value.to_le_bytes());
        }
        let tx = encode_report(10, 0, &payload).expect("dpi frame encoding");
        println!("TX type10 target={target}: {}", hex(&tx));
        let started = Instant::now();
        let outcome = apply_v6s_dpi_stage(V6S_RECEIVER_PID, index, target);
        match outcome {
            Ok(result) => {
                let got = result
                    .overview
                    .as_ref()
                    .map(|overview| overview.snapshot.dpi[index]);
                println!(
                    "  -> success={} changed={} targetVerified={} readback={:?} elapsed={:?} message={}",
                    result.success,
                    result.changed,
                    result.target_verified,
                    got,
                    started.elapsed(),
                    result.message
                );
                if !(result.success && result.changed && result.target_verified) || got != Some(target) {
                    all_ok = false;
                }
            }
            Err(error) => {
                println!("  -> error after {:?}: {error}", started.elapsed());
                all_ok = false;
            }
        }
    }

    for invalid in [99u16, 50001u16] {
        match apply_v6s_dpi_stage(V6S_RECEIVER_PID, index, invalid) {
            Ok(_) => {
                println!("boundary {invalid}: UNEXPECTED accept");
                all_ok = false;
            }
            Err(error) => println!("boundary {invalid}: rejected ({error})"),
        }
    }

    let after = read_v6s_overview(Some(V6S_RECEIVER_PID)).ok().flatten();
    let restored = after.is_some_and(|overview| same(overview.snapshot, baseline));
    println!("final snapshot equals baseline: {restored}");
    if !(all_ok && restored) {
        std::process::exit(1);
    }
}
