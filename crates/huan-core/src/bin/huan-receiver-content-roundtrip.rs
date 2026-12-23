//! Real, reversible content test: replace only the main image with a synthetic
//! pattern, verify acknowledged readback, then write back the original PNG and
//! verify the original raw bytes again. The second receiver image is untouched.
use huan_core::receiver_image::png_to_type1_rgb565;
use huan_core::service::HubService;
use std::io::Write;
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 4 {
        eprintln!("usage: huan-receiver-content-roundtrip <pattern.png> <original.png> <original.raw>");
        std::process::exit(2);
    }
    let pattern_png = std::fs::read(&args[1]).expect("read pattern PNG");
    let original_png = std::fs::read(&args[2]).expect("read original PNG");
    let original_raw = std::fs::read(&args[3]).expect("read original raw baseline");
    let expected_pattern_raw = png_to_type1_rgb565(&pattern_png, 360, 360).expect("convert synthetic pattern locally");
    if expected_pattern_raw.len() != original_raw.len() || expected_pattern_raw == original_raw {
        eprintln!("test pattern must differ from original while retaining 360x360 RGB565 size");
        std::process::exit(2);
    }
    let data_dir = std::env::var_os("HUAN_ROUNDTRIP_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("huan-receiver-content-roundtrip"));
    if data_dir.exists() {
        eprintln!("refusing to reuse existing evidence directory: {}", data_dir.display());
        std::process::exit(2);
    }
    std::fs::create_dir_all(&data_dir).expect("create isolated evidence directory");
    let service = HubService::open(&data_dir, false).expect("open isolated service");
    let result = (|| -> Result<(), String> {
        service.set_demo_mode(false)?;
        println!("pattern_raw_len={} differs_from_original=true", expected_pattern_raw.len());
        std::io::stdout().flush().ok();
        let started = Instant::now();
        println!("phase=write_pattern");
        std::io::stdout().flush().ok();
        let first = service.replace_receiver_main_image(None, pattern_png)?;
        let first_backup = std::fs::read(&first.backup_path).map_err(|e| format!("read first backup: {e}"))?;
        println!("pattern_write_ok elapsed_s={:.3} readback_verified={} backup_matches_original_raw={} backup={}", started.elapsed().as_secs_f64(), first.readback_verified, first_backup == original_raw, first.backup_path);
        if !first.readback_verified || first_backup != original_raw { return Err("pattern write verification or backup mismatch".into()); }
        std::io::stdout().flush().ok();
        let restore_started = Instant::now();
        println!("phase=restore_original");
        std::io::stdout().flush().ok();
        let second = service.replace_receiver_main_image(None, original_png)?;
        let second_backup = std::fs::read(&second.backup_path).map_err(|e| format!("read second backup: {e}"))?;
        println!("original_restore_ok elapsed_s={:.3} readback_verified={} second_backup_matches_pattern_raw={} backup={}", restore_started.elapsed().as_secs_f64(), second.readback_verified, second_backup == expected_pattern_raw, second.backup_path);
        if !second.readback_verified || second_backup != expected_pattern_raw { return Err("original restore verification or intermediate backup mismatch".into()); }
        Ok(())
    })();
    let _ = service.shutdown();
    match result {
        Ok(()) => println!("RECEIVER CONTENT ROUNDTRIP CHECK PASSED"),
        Err(error) => { eprintln!("RECEIVER CONTENT ROUNDTRIP CHECK FAILED: {error}"); std::process::exit(1); }
    }
}
