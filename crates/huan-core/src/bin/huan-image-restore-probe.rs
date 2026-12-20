//! Controlled probe: re-program receiver image #1 with its own backup bytes,
//! then read it back and compare every byte. Never deletes images.
use huan_core::device::HuanHid;
use std::time::Instant;

fn main() {
    let mut link = match HuanHid::open_best() { Ok(link) => link, Err(err) => { eprintln!("open: {err}"); std::process::exit(1); } };
    let images = link.read_receiver_images().unwrap_or_else(|err| { eprintln!("list: {err}"); std::process::exit(1); });
    println!("before count={}", images.len());
    let backup_arg = std::env::args().nth(1).unwrap_or_else(|| { eprintln!("usage: huan-image-restore-probe <360x360-type1-main-image.raw>"); std::process::exit(2); });
    let original = std::fs::read(&backup_arg).unwrap_or_else(|err| { eprintln!("backup: {err}"); std::process::exit(1); });
    let started = Instant::now();
    match link.program_receiver_image_raw(360, 360, 1, &original) {
        Ok(packets) => println!("programmed packets={packets} elapsed={:.1}s", started.elapsed().as_secs_f64()),
        Err(err) => { eprintln!("program failed: {err}"); std::process::exit(1); }
    }
    std::thread::sleep(std::time::Duration::from_millis(500));
    let after = link.read_receiver_images().unwrap_or_else(|err| { eprintln!("list after: {err}"); std::process::exit(1); });
    println!("after count={} meta={:?}", after.len(), after);
    match link.read_receiver_image(1) {
        Ok((meta, payload)) => {
            let same = payload == original;
            println!("readback bytes={} same_as_backup={} meta={:?}", payload.len(), same, meta);
            if !same { eprintln!("READBACK MISMATCH"); std::process::exit(1); }
        }
        Err(err) => { eprintln!("readback failed: {err}"); std::process::exit(1); }
    }
    println!("IMAGE RESTORE PROBE PASSED");
}
