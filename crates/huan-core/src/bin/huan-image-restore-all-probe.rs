//! Controlled probe: re-program both receiver images in one official session
//! with their own raw backups, then read both back byte-for-byte. No delete.
use huan_core::device::HuanHid;
use std::time::Instant;

fn main() {
    let mut link = match HuanHid::open_best() { Ok(link) => link, Err(err) => { eprintln!("open: {err}"); std::process::exit(1); } };
    let before = link.read_receiver_images().unwrap_or_else(|err| { eprintln!("list before: {err}"); std::process::exit(1); });
    println!("before meta={before:?}");
    let raw1 = std::fs::read(r"D:\huan-build\v3j-images\image-1.raw").unwrap();
    let raw2 = std::fs::read(r"D:\huan-build\v3j-images\image-2.raw").unwrap();
    let started = Instant::now();
    match link.program_receiver_images_raw(&[(360, 360, 1, raw1.clone()), (224, 224, 4, raw2.clone())]) {
        Ok(packets) => println!("programmed two-image session packets={packets} elapsed={:.1}s", started.elapsed().as_secs_f64()),
        Err(err) => { eprintln!("program failed: {err}"); std::process::exit(1); }
    }
    std::thread::sleep(std::time::Duration::from_millis(800));
    let after = link.read_receiver_images().unwrap_or_else(|err| { eprintln!("list after: {err}"); std::process::exit(1); });
    println!("after meta={after:?}");
    let (_, got1) = link.read_receiver_image(1).unwrap_or_else(|err| { eprintln!("read1: {err}"); std::process::exit(1); });
    let (_, got2) = link.read_receiver_image(2).unwrap_or_else(|err| { eprintln!("read2: {err}"); std::process::exit(1); });
    let same1 = got1 == raw1;
    let same2 = got2 == raw2;
    println!("image1 bytes={} same={} image2 bytes={} same={}", got1.len(), same1, got2.len(), same2);
    if after.len() != 2 || !same1 || !same2 { eprintln!("TWO IMAGE RESTORE MISMATCH"); std::process::exit(1); }
    println!("TWO IMAGE RESTORE PROBE PASSED");
}
