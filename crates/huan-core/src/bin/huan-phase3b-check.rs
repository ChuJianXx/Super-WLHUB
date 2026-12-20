//! Non-destructive phase-3B real-device check: official GetButton/SetButton
//! round trips on an inactive profile, then full restoration via profile diff.
use huan_core::device::HuanHid;
use huan_core::models::{ButtonAction, ButtonMapping};
use std::thread::sleep;
use std::time::Duration;

fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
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
    for profile in &before.profiles {
        println!("profile {} buttons={:?}", profile.id, profile.buttons);
    }
    if before.active_profile == 3 {
        eprintln!("profile 3 is active; refusing non-destructive test");
        std::process::exit(1);
    }
    let profile = 3u8;
    let original = before.profiles[2].clone();
    let original_mapping = original.buttons[4].clone();
    println!("[phase3b] original button 5 = {:?}", original_mapping);

    let cases = vec![
        ("disabled", ButtonAction::Disabled),
        ("keyboard Ctrl+C", ButtonAction::Keyboard { modifiers: 1, key: 0x06 }),
        ("consumer VolumeUp", ButtonAction::Consumer { usage: 233 }),
        ("DPI cycle up", ButtonAction::Dpi { function: 6, stage: None }),
        ("macro I slot 2 repeat 3", ButtonAction::Macro { mode: 1, slot: 2, repeats: 3 }),
        ("macro II slot 3", ButtonAction::Macro { mode: 2, slot: 3, repeats: 1 }),
    ];
    for (label, action) in cases {
        let mapping = ButtonMapping { button_code: 5, action };
        if let Err(err) = link.write_button(profile, &mapping) {
            eprintln!("[phase3b] write {label} failed: {err}");
            std::process::exit(1);
        }
        sleep(Duration::from_millis(150));
        match link.read_button(profile, 5) {
            Ok(actual) if actual == mapping => println!("[phase3b] {label}: accepted and read back {:?}", actual),
            Ok(actual) => { eprintln!("[phase3b] {label}: mismatch readback {:?}", actual); std::process::exit(1); }
            Err(err) => { eprintln!("[phase3b] {label}: readback error {err}"); std::process::exit(1); }
        }
        if let Ok(raw) = link.raw_read(3, 0x80, &[profile, 5, 0, 0xFF, 10], Some(15)) {
            println!("[phase3b]   raw=[{}]", hex(&raw));
        }
    }

    let current = match link.read_profile_only(profile) {
        Ok((value, warnings)) => {
            println!("[phase3b] profile readback button5={:?} warnings={:?}", value.buttons[4], warnings);
            value
        }
        Err(err) => { eprintln!("[phase3b] read profile failed: {err}"); std::process::exit(1); }
    };
    if let Err(err) = link.write_profile_diff(&current, &original) {
        eprintln!("[phase3b] restore diff failed: {err}");
        std::process::exit(1);
    }
    sleep(Duration::from_millis(250));
    match link.read_profile_only(profile) {
        Ok((final_profile, warnings)) => {
            println!("[phase3b] restored button5={:?} warnings={:?}", final_profile.buttons[4], warnings);
            if final_profile.semantically_equal(&original) {
                println!("PHASE3B BUTTON CHECK PASSED");
            } else {
                eprintln!("PHASE3B BUTTON CHECK FAILED: profile differs after restore");
                std::process::exit(1);
            }
        }
        Err(err) => { eprintln!("[phase3b] final read failed: {err}"); std::process::exit(1); }
    }
}
