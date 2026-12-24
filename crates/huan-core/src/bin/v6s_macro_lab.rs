//! Reversible macro-slot experiment in the currently active empty slot.

use huan_core::scyrox::{V6sLink, V6sMacroEvent, V6sSnapshot};
use serde_json::json;
use std::time::Duration;

fn normalized(mut snapshot: V6sSnapshot) -> V6sSnapshot {
    snapshot.report_types.clear();
    snapshot
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.iter().any(|arg| arg == "--allow-write") {
        eprintln!("macro experiment requires --allow-write");
        std::process::exit(2);
    }
    let link = match V6sLink::open(Some(huan_core::scyrox::V6S_WIRED_PID)) {
        Ok(link) => link,
        Err(error) => {
            eprintln!("wired V6S open failed: {error}");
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
    let original_slot = baseline.active_profile_index;
    // Only the observed empty macro position 2 on active profile 1 is used.
    // Refuse any other starting state rather than risk user macro data.
    if original_slot != 1 || baseline.macros[2].created || !baseline.macros[2].events.is_empty() {
        eprintln!("refusing: expected active profile 1 with empty macro position 2; no write sent");
        std::process::exit(2);
    }
    let slot = 2usize;
    let name = "WLHUB测试";
    let events = vec![
        V6sMacroEvent { code: 30, state: 1, delay: 128 },
        V6sMacroEvent { code: 30, state: 0, delay: 0 },
    ];
    let write_result = link.write_macro_definition(slot, name, &events);
    let mut write_replies = Vec::new();
    let mut error: Option<String> = None;
    match write_result {
        Ok(replies) => {
            write_replies = replies.iter().map(|frame| frame.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")).collect();
            std::thread::sleep(Duration::from_millis(300));
        }
        Err(cause) => error = Some(format!("macro write failed: {cause}")),
    }
    let after_write = if error.is_none() { link.sync().ok() } else { None };
    let expected_macro = after_write.as_ref().is_some_and(|(snapshot, _)| {
        snapshot.macros[slot].name == name && snapshot.macros[slot].events == events
    });
    let only_macro_changed = after_write.as_ref().is_some_and(|(snapshot, _)| {
        let mut left = normalized(baseline.clone());
        let mut right = normalized(snapshot.clone());
        left.macros[slot] = right.macros[slot].clone();
        left == right
    });
    let target_verified = expected_macro && only_macro_changed;
    if error.is_none() && !target_verified {
        error = Some("macro readback did not verify the requested slot only".into());
    }

    std::thread::sleep(Duration::from_millis(150));
    let delete_reply = link.delete_macro_definition(slot);
    let mut delete_hex = None;
    if let Err(cause) = &delete_reply {
        error.get_or_insert_with(|| format!("macro cleanup command failed: {cause}"));
    } else if let Ok(reply) = &delete_reply {
        delete_hex = Some(reply.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" "));
    }
    std::thread::sleep(Duration::from_millis(300));
    let restored = link.sync();
    let restore_verified = restored.as_ref().is_ok_and(|(snapshot, _)| {
        normalized(snapshot.clone()) == normalized(baseline.clone())
    });
    let report = json!({
        "mode": "reversible-macro-slot",
        "device": "395A:000B",
        "activeProfile": original_slot,
        "macroSlot": slot,
        "requested": {"name":name,"events":events},
        "baselineMacros": baseline.macros,
        "baselineReportTypes": baseline.report_types,
        "writeReplies": write_replies,
        "afterWriteMacros": after_write.as_ref().map(|(snapshot, _)| snapshot.macros.clone()),
        "targetVerified": target_verified,
        "deleteReply": delete_hex,
        "afterRestore": restored.as_ref().ok().map(|(snapshot, _)| snapshot.clone()),
        "restoreVerified": restore_verified,
        "error": error,
        "success": target_verified && restore_verified,
    });
    println!("{}", serde_json::to_string_pretty(&report).expect("macro evidence serialization"));
    if !report["success"].as_bool().unwrap_or(false) { std::process::exit(1); }
}
