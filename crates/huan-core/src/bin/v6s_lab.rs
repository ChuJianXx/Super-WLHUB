//! Reversible Scyrox V6S lab for the wireless receiver and wired mouse.
//!
//! Default operation is read-only. The only write experiment accepted here is
//! a temporary polling-rate change with mandatory restore and independent
//! sync readback. The write experiment requires an explicit PID and is not
//! part of the distributed HUB binary.

use huan_core::scyrox::{V6sLink, V6sScalarSetting, V6sSnapshot, V6S_RECEIVER_PID, V6S_WIRED_PID};
use serde_json::{json, Value};
use std::time::Duration;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" ")
}

fn readable_snapshot(mut snapshot: V6sSnapshot) -> Value {
    // Volatile report ordering is evidence for the raw trace, not a settings
    // difference between before/after reads.
    snapshot.report_types.clear();
    serde_json::to_value(snapshot).expect("snapshot serialization")
}

fn read_all(link: &V6sLink) -> Result<(V6sSnapshot, Value), String> {
    let (snapshot, reports) = link.sync().map_err(|error| error.to_string())?;
    let card = link.read_mouse_card().map_err(|error| error.to_string())?;
    let (role, firmware) = if link.product_id == V6S_WIRED_PID {
        ("wiredMouse", card.mouse_version.map(|version| version.to_string()))
    } else if link.product_id == V6S_RECEIVER_PID {
        (
            "receiver",
            Some(link.read_receiver_version().map_err(|error| error.to_string())?.to_string()),
        )
    } else {
        return Err(format!("unsupported V6S product id {:04X}", link.product_id));
    };
    let report_hex: Vec<String> = reports.iter().map(|report| hex(report)).collect();
    Ok((
        snapshot,
        json!({
            "role": role,
            "firmwareVersion": firmware,
            "mouseCard": card,
            "reportCount": report_hex.len(),
            "reports": report_hex,
        }),
    ))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let pid = args
        .iter()
        .position(|arg| arg == "--pid")
        .and_then(|position| args.get(position + 1))
        .map(|text| u16::from_str_radix(text.trim_start_matches("0x"), 16))
        .transpose()
        .unwrap_or_else(|_| {
            eprintln!("invalid hexadecimal --pid");
            std::process::exit(2);
        });
    let link = match V6sLink::open(pid) {
        Ok(link) => link,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };
    let reversible_rate = args
        .iter()
        .position(|arg| arg == "--reversible-rate")
        .and_then(|position| args.get(position + 1))
        .map(|value| value.parse::<u8>());

    if reversible_rate.is_none() {
        match read_all(&link) {
            Ok((snapshot, identity)) => {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "mode": "read-only",
                        "productId": format!("{:04X}", link.product_id),
                        "interface": link.interface_number,
                        "identity": identity,
                        "snapshot": readable_snapshot(snapshot),
                    }))
                    .expect("evidence serialization")
                );
            }
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
        return;
    }
    let target = match reversible_rate {
        Some(Ok(value)) if value <= 6 => value,
        _ => {
            eprintln!("--reversible-rate requires an integer index from 0 through 6");
            std::process::exit(2);
        }
    };
    if ![V6S_RECEIVER_PID, V6S_WIRED_PID].contains(&link.product_id)
        || !args.iter().any(|arg| arg == "--allow-write")
    {
        eprintln!(
            "write experiment requires --allow-write and an explicit V6S PID {:04X} or {:04X}",
            V6S_RECEIVER_PID, V6S_WIRED_PID
        );
        std::process::exit(2);
    }

    let (before, before_identity) = match read_all(&link) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("baseline read failed, no write sent: {error}");
            std::process::exit(1);
        }
    };
    let original = before.polling_rate_index;
    if target == original {
        eprintln!("target index {target} equals baseline; choose a different temporarily-reversible value");
        std::process::exit(2);
    }
    println!("baseline polling rate index={original}; target={target}");
    std::thread::sleep(Duration::from_millis(150));

    // From this point onward, always attempt restoration even if the target
    // acknowledgement or verification fails.
    let apply = link.write_scalar(V6sScalarSetting::PollingRateIndex(target));
    let mut applied_reply = None;
    let mut applied_snapshot = None;
    let mut apply_error = None;
    match apply {
        Ok(reply) => {
            applied_reply = Some(hex(&reply));
            std::thread::sleep(Duration::from_millis(250));
            match read_all(&link) {
                Ok((snapshot, _)) => applied_snapshot = Some(snapshot),
                Err(error) => apply_error = Some(format!("post-write read failed: {error}")),
            }
        }
        Err(error) => apply_error = Some(format!("target write failed: {error}")),
    }

    std::thread::sleep(Duration::from_millis(150));
    let restore = link.write_scalar(V6sScalarSetting::PollingRateIndex(original));
    let mut restore_reply = None;
    let mut restored_snapshot = None;
    let mut restore_error = None;
    match restore {
        Ok(reply) => {
            restore_reply = Some(hex(&reply));
            std::thread::sleep(Duration::from_millis(250));
            match read_all(&link) {
                Ok((snapshot, _)) => restored_snapshot = Some(snapshot),
                Err(error) => restore_error = Some(format!("post-restore read failed: {error}")),
            }
        }
        Err(error) => restore_error = Some(format!("restore write failed: {error}")),
    }

    let target_verified = applied_snapshot
        .as_ref()
        .is_some_and(|snapshot| snapshot.polling_rate_index == target);
    let restore_verified = match (&restored_snapshot, &restore_error) {
        (Some(snapshot), None) => readable_snapshot(snapshot.clone()) == readable_snapshot(before.clone()),
        _ => false,
    };
    let report = json!({
        "mode": "reversible-polling-rate",
        "device": format!("395A:{:04X}", link.product_id),
        "originalRateIndex": original,
        "targetRateIndex": target,
        "before": readable_snapshot(before),
        "identityBefore": before_identity,
        "targetReply": applied_reply,
        "afterTarget": applied_snapshot.as_ref().map(|snapshot| readable_snapshot(snapshot.clone())),
        "targetError": apply_error,
        "targetVerified": target_verified,
        "restoreReply": restore_reply,
        "afterRestore": restored_snapshot.as_ref().map(|snapshot| readable_snapshot(snapshot.clone())),
        "restoreError": restore_error,
        "restoreVerified": restore_verified,
        "success": target_verified && restore_verified,
    });
    println!("{}", serde_json::to_string_pretty(&report).expect("evidence serialization"));
    if !(target_verified && restore_verified) {
        std::process::exit(1);
    }
}
