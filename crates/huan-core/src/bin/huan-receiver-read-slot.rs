//! Read one receiver image slot into a new local evidence file. No device writes.
use huan_core::device::HuanHid;
use std::io::Write;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        eprintln!("usage: huan-receiver-read-slot <slot 1..255> <new-output.raw>");
        std::process::exit(2);
    }
    let slot: u8 = args[1].parse().expect("numeric slot");
    let output = std::path::PathBuf::from(&args[2]);
    if output.exists() {
        eprintln!("refusing to overwrite existing evidence file: {}", output.display());
        std::process::exit(2);
    }
    let mut link = match HuanHid::open_best() {
        Ok(link) => link,
        Err(error) => { eprintln!("open failed: {error}"); std::process::exit(1); }
    };
    let started = Instant::now();
    match link.read_receiver_image(slot) {
        Ok((meta, payload)) => {
            if payload.len() != meta.size as usize {
                eprintln!("length mismatch: {} vs {}", payload.len(), meta.size);
                std::process::exit(1);
            }
            std::fs::File::create(&output).and_then(|mut file| file.write_all(&payload)).expect("write new local evidence");
            println!("slot={} bytes={} width={} height={} kind={} elapsed_s={:.3} output={}",
                meta.index, payload.len(), meta.width, meta.height, meta.kind, started.elapsed().as_secs_f64(), output.display());
        }
        Err(error) => {
            eprintln!("slot {slot} read failed after {:.3}s: {error}", started.elapsed().as_secs_f64());
            std::process::exit(1);
        }
    }
}
