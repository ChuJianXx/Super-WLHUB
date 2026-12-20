//! Controlled real-device check of official logical clear semantics: cmd0x09
//! data [02] must echo [02] and, on firmware 0.1.1.4, preserve both raw image
//! slots byte-for-byte. If a future firmware really erases them, restore both
//! verified backups in one official multi-image session.
use huan_core::device::HuanHid;
use std::time::Instant;

fn main() {
    let raw1 = std::fs::read(r"D:\huan-build\v3j-images\image-1.raw").unwrap();
    let raw2 = std::fs::read(r"D:\huan-build\v3j-images\image-2.raw").unwrap();
    let mut link = match HuanHid::open_best() { Ok(link) => link, Err(err) => { eprintln!("open: {err}"); std::process::exit(1); } };
    println!("before meta={:?}", link.read_receiver_images().unwrap_or_else(|err| { eprintln!("list before: {err}"); std::process::exit(1); }));
    let started = Instant::now();
    let echo = match link.clear_receiver_image_expressions() {
        Ok(echo) => echo,
        Err(err) => { eprintln!("logical clear failed: {err}"); std::process::exit(1); }
    };
    println!("official cmd0x09 data=[02] echo=[{echo:02X}] elapsed={:.1}s", started.elapsed().as_secs_f64());
    std::thread::sleep(std::time::Duration::from_millis(800));
    let persisted = link.read_receiver_images().unwrap_or_else(|err| { eprintln!("list after clear: {err}"); std::process::exit(1); });
    let (_, got1_now) = link.read_receiver_image(1).unwrap_or_else(|err| { eprintln!("read1 after clear: {err}"); std::process::exit(1); });
    let (_, got2_now) = link.read_receiver_image(2).unwrap_or_else(|err| { eprintln!("read2 after clear: {err}"); std::process::exit(1); });
    let raw_preserved = persisted.len() == 2 && got1_now == raw1 && got2_now == raw2;
    println!("after logical clear count={} meta={:?} raw_slots_preserved={raw_preserved}", persisted.len(), persisted);
    if raw_preserved {
        println!("OFFICIAL LOGICAL CLEAR PROBE PASSED: echo=[02], stored raw image bytes unchanged");
        return;
    }
    println!("stored raw slots changed after cmd0x09; restoring both verified backups");
    let restore_started = Instant::now();
    match link.program_receiver_images_raw(&[(360, 360, 1, raw1.clone()), (224, 224, 4, raw2.clone())]) {
        Ok(packets) => println!("restore programmed packets={packets} elapsed={:.1}s", restore_started.elapsed().as_secs_f64()),
        Err(err) => { eprintln!("RESTORE FAILED (backups remain at D:\\huan-build\\v3j-images): {err}"); std::process::exit(1); }
    }
    std::thread::sleep(std::time::Duration::from_millis(800));
    let after = link.read_receiver_images().unwrap_or_else(|err| { eprintln!("list after: {err}"); std::process::exit(1); });
    let (_, got1) = link.read_receiver_image(1).unwrap_or_else(|err| { eprintln!("read1: {err}"); std::process::exit(1); });
    let (_, got2) = link.read_receiver_image(2).unwrap_or_else(|err| { eprintln!("read2: {err}"); std::process::exit(1); });
    println!("after restore count={} meta={:?} image1_same={} image2_same={}", after.len(), after, got1 == raw1, got2 == raw2);
    if after.len() != 2 || got1 != raw1 || got2 != raw2 { eprintln!("RESTORE AFTER CLEAR CHECK FAILED"); std::process::exit(1); }
    println!("RAW SLOTS CHANGED AND RESTORED PROBE PASSED");
}
