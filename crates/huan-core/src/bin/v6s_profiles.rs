//! Read all four V6S general configuration slots and restore the selected one.
//!
//! Selecting a slot is an active-profile change, not a settings write. No
//! scalar, macro, profile data or firmware is modified by this tool.

use huan_core::scyrox::{V6sLink, V6sSnapshot, V6S_RECEIVER_PID, V6S_WIRED_PID};
use serde_json::{json, Value};
use std::time::Duration;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" ")
}

fn normalized(mut snapshot: V6sSnapshot) -> V6sSnapshot {
    snapshot.report_types.clear();
    snapshot
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let pid = args
        .iter()
        .position(|arg| arg == "--pid")
        .and_then(|index| args.get(index + 1))
        .and_then(|value| u16::from_str_radix(value.trim_start_matches("0x"), 16).ok())
        .filter(|pid| matches!(*pid, V6S_WIRED_PID | V6S_RECEIVER_PID));
    if pid.is_none() || !args.iter().any(|arg| arg == "--survey") {
        eprintln!("usage: v6s_profiles --pid 000b|000c --survey");
        std::process::exit(2);
    }
    let link = match V6sLink::open(pid) {
        Ok(link) => link,
        Err(error) => {
            eprintln!("open failed: {error}");
            std::process::exit(1);
        }
    };
    let (baseline, baseline_reports) = match link.sync() {
        Ok(value) => value,
        Err(error) => {
            eprintln!("baseline sync failed: {error}");
            std::process::exit(1);
        }
    };
    let original = baseline.active_profile_index;
    eprintln!("original profile slot {original}; backing up and reading four slots");

    let mut slots: [Option<Value>; 4] = std::array::from_fn(|_| None);
    let mut error: Option<String> = None;
    for slot in 0u8..4 {
        if slot == original {
            slots[usize::from(slot)] = Some(json!({
                "slot": slot,
                "selection": "already active",
                "reports": baseline_reports.iter().map(|frame| hex(frame)).collect::<Vec<_>>(),
                "snapshot": baseline.clone(),
            }));
            continue;
        }
        let switch = match link.select_profile(slot) {
            Ok(reply) => reply,
            Err(cause) => {
                error = Some(format!("select slot {slot} failed: {cause}"));
                break;
            }
        };
        std::thread::sleep(Duration::from_millis(180));
        match link.sync() {
            Ok((snapshot, reports)) => {
                if snapshot.active_profile_index != slot {
                    error = Some(format!(
                        "requested slot {slot}, device readback reports {}",
                        snapshot.active_profile_index
                    ));
                    break;
                }
                slots[usize::from(slot)] = Some(json!({
                    "slot": slot,
                    "selection": hex(&switch),
                    "reports": reports.iter().map(|frame| hex(frame)).collect::<Vec<_>>(),
                    "snapshot": snapshot,
                }));
            }
            Err(cause) => {
                error = Some(format!("read slot {slot} failed: {cause}"));
                break;
            }
        }
    }

    // Always try to return to the original active slot, even after a failed
    // intermediate read.
    std::thread::sleep(Duration::from_millis(120));
    let restore_selection = link.select_profile(original);
    std::thread::sleep(Duration::from_millis(180));
    let restored = link.sync();
    let selection_ok = restore_selection.is_ok();
    let restored_equal = restored
        .as_ref()
        .is_ok_and(|(snapshot, _)| normalized(snapshot.clone()) == normalized(baseline.clone()));
    if let Err(cause) = &restore_selection {
        error.get_or_insert_with(|| format!("restore original selection failed: {cause}"));
    }
    if let Err(cause) = &restored {
        error.get_or_insert_with(|| format!("read after restore failed: {cause}"));
    }
    let report = json!({
        "mode": "four-profile-read-survey",
        "device": format!("395A:{:04X}", link.product_id),
        "originalProfileSlot": original,
        "originalSnapshot": baseline,
        "slots": slots,
        "restoreAcknowledgement": restore_selection.as_ref().ok().map(|reply| hex(reply)),
        "restoreSelectionOk": selection_ok,
        "restoredBaselineEqual": restored_equal,
        "restoredSnapshot": restored.as_ref().ok().map(|(snapshot, _)| snapshot),
        "error": error,
        "allFourRead": slots.iter().all(Option::is_some),
        "success": slots.iter().all(Option::is_some) && selection_ok && restored_equal,
    });
    println!("{}", serde_json::to_string_pretty(&report).expect("survey serialization"));
    if !report["success"].as_bool().unwrap_or(false) {
        std::process::exit(1);
    }
}
