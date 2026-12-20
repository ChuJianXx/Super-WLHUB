//! Controlled real-device test: clear all user images, then restore both from
//! verified raw backups in one official multi-image session and compare bytes.
use huan_core::device::HuanHid;
use std::time::Instant;

fn main() {
    let raw1 = std::fs::read(r"D:\huan-build\v3j-images\image-1.raw").unwrap();
    let raw2 = std::fs::read(r"D:\huan-build\v3j-images\image-2.raw").unwrap();
    let mut link = match HuanHid::open_best() { Ok(link) => link, Err(err) => { eprintln!("open: {err}"); std::process::exit(1); } };
    println!("before meta={:?}", link.read_receiver_images().unwrap_or_else(|err| { eprintln!("list before: {err}"); std::process::exit(1); }));
    let started = Instant::now();
    if let Err(err) = link.clear_receiver_images() { eprintln!("clear failed: {err}"); std::process::exit(1); }
    std::thread::sleep(std::time::Duration::from_millis(800));
    let cleared = link.read_receiver_images().unwrap_or_else(|err| { eprintln!("list cleared: {err}"); std::process::exit(1); });
    println!("after clear count={} meta={:?} elapsed={:.1}s", cleared.len(), cleared, started.elapsed().as_secs_f64());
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
    if cleared.len() != 0 || after.len() != 2 || got1 != raw1 || got2 != raw2 { eprintln!("CLEAR/RESTORE CHECK FAILED"); std::process::exit(1); }
    println!("CLEAR AND RESTORE PROBE PASSED");
}
