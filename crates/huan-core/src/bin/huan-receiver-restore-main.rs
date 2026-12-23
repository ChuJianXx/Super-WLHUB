//! Restore the original main-image PNG after a changed-content validation.
use huan_core::receiver_image::png_to_type1_rgb565;
use huan_core::service::HubService;
use std::io::Write;
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 4 {
        eprintln!("usage: huan-receiver-restore-main <original.png> <original.raw> <expected-current-pattern.png>");
        std::process::exit(2);
    }
    let original_png = std::fs::read(&args[1]).expect("read original PNG");
    let original_raw = std::fs::read(&args[2]).expect("read original raw baseline");
    let expected_original_raw = png_to_type1_rgb565(&original_png, 360, 360).expect("convert original PNG locally");
    if expected_original_raw != original_raw {
        eprintln!("original PNG does not encode to the recorded raw baseline");
        std::process::exit(2);
    }
    let pattern_raw = png_to_type1_rgb565(&std::fs::read(&args[3]).expect("read pattern PNG"), 360, 360).expect("convert pattern locally");
    let data_dir = std::env::var_os("HUAN_RESTORE_DATA_DIR").map(PathBuf::from).expect("new isolated HUAN_RESTORE_DATA_DIR required");
    if data_dir.exists() {
        eprintln!("refusing to reuse existing evidence directory: {}", data_dir.display());
        std::process::exit(2);
    }
    std::fs::create_dir_all(&data_dir).expect("create isolated restore evidence directory");
    let service = HubService::open(&data_dir, false).expect("open isolated service");
    let result = (|| -> Result<(), String> {
        service.set_demo_mode(false)?;
        let started = Instant::now();
        println!("restore_original_start");
        std::io::stdout().flush().ok();
        let done = service.replace_receiver_main_image(None, original_png)?;
        let backup = std::fs::read(&done.backup_path).map_err(|e| format!("read intermediate backup: {e}"))?;
        println!("restore_original_returned elapsed_s={:.3} readback_verified={} backup_is_pattern_raw={} backup={}",
            started.elapsed().as_secs_f64(), done.readback_verified, backup == pattern_raw, done.backup_path);
        if !done.readback_verified || backup != pattern_raw {
            return Err("restore return was not verified against expected pattern backup".into());
        }
        println!("original_png_encodes_to_baseline=true original_raw_len={}", expected_original_raw.len());
        Ok(())
    })();
    let _ = service.shutdown();
    match result {
        Ok(()) => println!("RECEIVER ORIGINAL MAIN RESTORE CHECK PASSED"),
        Err(error) => { eprintln!("RECEIVER ORIGINAL MAIN RESTORE CHECK FAILED: {error}"); std::process::exit(1); }
    }
}
