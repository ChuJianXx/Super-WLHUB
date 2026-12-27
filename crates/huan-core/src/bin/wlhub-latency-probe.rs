//! Read-only latency probe for HID discovery, snapshot and macro slot reads.
//! Never writes to the device; useful for validating empty-slot fast paths.

use huan_core::device::HuanHid;
use std::time::Instant;

fn main() {
    let t0 = Instant::now();
    let mut link = match HuanHid::open_catalog() {
        Ok(link) => link,
        Err(err) => {
            println!("open_catalog failed in {:?}: {err}", t0.elapsed());
            std::process::exit(2);
        }
    };
    println!("open_catalog: {:?}", t0.elapsed());
    println!(
        "identity: pid={:04X} device_pid={:04X} model={} connection={}",
        link.transport_pid(),
        link.device_pid(),
        link.model_key(),
        link.connection()
    );

    let t1 = Instant::now();
    match link.read_snapshot() {
        Ok(snap) => println!(
            "read_snapshot: {:?} warnings={} active={}",
            t1.elapsed(),
            snap.warnings.len(),
            snap.active_profile
        ),
        Err(err) => println!("read_snapshot failed in {:?}: {err}", t1.elapsed()),
    }

    for slot in 1..=4u8 {
        let tn = Instant::now();
        let name = link.read_macro_name(slot);
        let name_ms = tn.elapsed();

        let ts = Instant::now();
        let size = link.read_macro_size(slot);
        let size_ms = ts.elapsed();

        let tr = Instant::now();
        let raw = link.read_macro_raw(slot);
        let raw_ms = tr.elapsed();

        let raw_desc = match &raw {
            Ok((name, payload)) => format!("({name:?}, {} bytes)", payload.len()),
            Err(err) => format!("ERR({err})"),
        };
        println!(
            "slot {slot}: name={name:?} ({name_ms:?}) | size={size:?} ({size_ms:?}) | raw={raw_desc} ({raw_ms:?})"
        );
    }
    println!("total: {:?}", t0.elapsed());
}
