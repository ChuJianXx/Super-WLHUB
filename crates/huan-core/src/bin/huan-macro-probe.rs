//! Real-device macro slot probe. Only acts on an empty slot (normally slot 4)
//! and always attempts to delete its temporary macro before exiting.
use huan_core::device::HuanHid;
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
    let snapshot = match link.read_snapshot() {
        Ok(value) => value,
        Err(err) => { eprintln!("snapshot failed: {err}"); std::process::exit(1); }
    };
    println!("connected={} active={} warnings={:?}", snapshot.connection, snapshot.active_profile, snapshot.warnings);
    let mut target = None;
    for slot in 1u8..=4 {
        let name = link.read_macro_name(slot);
        let size = link.read_macro_size(slot);
        println!("[before] slot {slot} name={name:?} size={size:?}");
        if matches!(size, Ok(0)) && matches!(&name, Ok(value) if value.is_empty()) {
            target = Some(slot);
        }
    }
    let Some(slot) = target else {
        println!("no empty macro slot available; no writes performed");
        return;
    };
    println!("[macro] using empty slot {slot}");
    let before_list = link.raw_read(4, 0x85, &[0, 4], Some(8));
    println!("[before] id list raw={:?}", before_list.as_ref().map(|raw| hex(raw)));

    // C down, C up, 50 ms delay, A down, A up.
    let payload = vec![2, 0x06, 3, 0x06, 32, 50, 2, 0x04, 3, 0x04];
    let write = link.write_macro_raw(slot, "测试宏", &payload);
    println!("[macro] write result={write:?}");
    sleep(Duration::from_millis(250));
    let size_raw = link.raw_read(4, 0x81, &[0, slot], Some(6));
    println!("[after write] size raw={:?}", size_raw.as_ref().map(|raw| hex(raw)));
    let size = link.read_macro_size(slot);
    let readback = link.read_macro_raw(slot);
    println!("[after write] size={size:?} readback={:?}", readback.as_ref().map(|(name, data)| (name.clone(), hex(data))));
    let list_raw = link.raw_read(4, 0x85, &[0, 4], Some(8));
    println!("[after write] id list raw={:?}", list_raw.as_ref().map(|raw| hex(raw)));

    let delete = link.delete_macro(slot);
    println!("[cleanup] delete result={delete:?}");
    sleep(Duration::from_millis(300));
    println!("[after delete] name={:?} size={:?}", link.read_macro_name(slot), link.read_macro_size(slot));
    let final_list = link.raw_read(4, 0x85, &[0, 4], Some(8));
    println!("[after delete] id list raw={:?}", final_list.as_ref().map(|raw| hex(raw)));
    if write.is_err() || readback.is_err() || delete.is_err() {
        std::process::exit(1);
    }
    let (name, data) = readback.unwrap();
    if name == "测试宏" && data == payload && final_list.ok() == before_list.ok() {
        println!("MACRO PROBE PASSED");
    } else {
        eprintln!("MACRO PROBE FAILED: readback or cleanup mismatch");
        std::process::exit(1);
    }
}
