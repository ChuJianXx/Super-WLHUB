//! Read-only protocol probe for phase-3 official feature bring-up.
use huan_core::device::HuanHid;

fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

fn main() {
    let mut link = match HuanHid::open_best() {
        Ok(link) => link,
        Err(err) => {
            eprintln!("open failed: {err}");
            std::process::exit(1);
        }
    };
    let snap = link.read_snapshot().expect("snapshot");
    println!(
        "device={} connection={} firmware={} active={}",
        snap.model, snap.connection, snap.firmware, snap.active_profile
    );
    match link.raw_read(0, 0x86, &[], None) {
        Ok(data) => println!("profileCount raw=[{}]", hex(&data)),
        Err(err) => println!("profileCount error={err}"),
    }
    for profile in 1..=3u8 {
        println!("--- profile {profile} ---");
        match link.raw_read(0, 0x8E, &[profile], Some(58)) {
            Ok(data) => println!("name raw=[{}]", hex(&data)),
            Err(err) => println!("name error={err}"),
        }
        match link.raw_read(2, 0x81, &[profile], Some(19)) {
            Ok(data) => println!("dpiColors raw=[{}]", hex(&data)),
            Err(err) => println!("dpiColors error={err}"),
        }
        match link.raw_read(2, 0x84, &[profile], None) {
            Ok(data) => println!("dpiIndicator raw=[{}]", hex(&data)),
            Err(err) => println!("dpiIndicator error={err}"),
        }
        match link.raw_read(1, 0x8E, &[profile], None) {
            Ok(data) => println!("group1_8E raw=[{}]", hex(&data)),
            Err(err) => println!("group1_8E error={err}"),
        }
    }
    for (label, group, cmd, data, declared) in [
        ("battery group0 0x83", 0u8, 0x83u8, vec![], Some(2u8)),
        ("serial group0 0x82 len20", 0, 0x82, vec![], Some(20)),
        ("eid group0 0x82 len2", 0, 0x82, vec![], Some(2)),
        ("sensor group1 0x8F", 1, 0x8F, vec![], Some(1)),
    ] {
        match link.raw_read(group, cmd, &data, declared) {
            Ok(raw) => println!("{label}: raw=[{}]", hex(&raw)),
            Err(err) => println!("{label}: error={err}"),
        }
    }
    match link.raw_read(4, 0x85, &[0, 4], Some(8)) {
        Ok(raw) => {
            println!("macroIdList raw=[{}]", hex(&raw));
            let mut ids = Vec::new();
            for index in 0..4 {
                let offset = 4 + index * 2;
                if raw.len() >= offset + 2 {
                    ids.push(u16::from_be_bytes([raw[offset], raw[offset + 1]]));
                }
            }
            println!("macroIds decoded={ids:?}");
            for id in ids.into_iter().filter(|id| *id != 0) {
                match link.raw_read(4, 0x86, &[id as u8, 56], Some(58)) {
                    Ok(raw) => println!("macro {id} name raw=[{}]", hex(&raw)),
                    Err(err) => println!("macro {id} name error={err}"),
                }
                match link.raw_read(4, 0x81, &[(id >> 8) as u8, id as u8], Some(6)) {
                    Ok(raw) => println!("macro {id} size raw=[{}]", hex(&raw)),
                    Err(err) => println!("macro {id} size error={err}"),
                }
            }
        }
        Err(err) => println!("macroIdList error={err}"),
    }
    for code in 1u8..=12 {
        match link.raw_read(3, 0x80, &[1, code, 0, 255, 10], Some(15)) {
            Ok(raw) => println!("button P1 code={code} raw=[{}]", hex(&raw)),
            Err(err) => println!("button P1 code={code} error={err}"),
        }
    }
    for slot in 1u8..=4 {
        match link.raw_read(4, 0x81, &[0, slot], Some(6)) {
            Ok(raw) => println!("macroSlot {slot} size raw=[{}]", hex(&raw)),
            Err(err) => println!("macroSlot {slot} size error={err}"),
        }
        match link.raw_read(4, 0x86, &[slot, 56], Some(58)) {
            Ok(raw) => println!("macroSlot {slot} name raw=[{}]", hex(&raw)),
            Err(err) => println!("macroSlot {slot} name error={err}"),
        }
    }
}
