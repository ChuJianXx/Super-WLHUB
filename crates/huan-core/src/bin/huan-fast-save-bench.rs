use huan_core::device::{wheel_from_raw, HuanHid};
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let opened = Instant::now();
    let mut link = HuanHid::open_best()?;
    let opened_ms = opened.elapsed().as_secs_f64() * 1000.0;
    let before = link.read_snapshot()?;
    let id = before.active_profile;
    let old = before
        .profiles
        .iter()
        .find(|profile| profile.id == id)
        .ok_or("active profile missing")?
        .clone();
    if old.lighting.mode == 0 {
        return Err("active profile light is off; benchmark leaves it unchanged".into());
    }
    let mut orange = old.clone();
    let mut raw = orange.lighting.raw_effect.clone();
    raw[3..6].copy_from_slice(&[0xFF, 0x80, 0x00]);
    orange.lighting = wheel_from_raw(raw, orange.lighting.brightness);
    let ack_started = Instant::now();
    link.write_profile_diff_fast_ack(&old, &orange)?;
    let ack_ms = ack_started.elapsed().as_secs_f64() * 1000.0;

    let full_started = Instant::now();
    let actual = link.write_profile_diff_fast_verified(&orange, &old)?;
    let verified_ms = full_started.elapsed().as_secs_f64() * 1000.0;
    let restored = actual.lighting.raw_effect.get(3..6) == Some(&old.lighting.raw_effect[3..6]);
    println!(
        "open={opened_ms:.1}ms ack_only_write={ack_ms:.1}ms write_plus_changed_readback={verified_ms:.1}ms restored={restored} color={}",
        actual.lighting.color
    );
    if !restored {
        return Err("original color not restored".into());
    }
    Ok(())
}
