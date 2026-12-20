//! Real-device service-level PNG main-image replacement test.
use huan_core::service::HubService;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: huan-main-image-service-check <main.png> <original-main.raw>");
        std::process::exit(2);
    }
    let png = std::fs::read(&args[1]).unwrap_or_else(|err| { eprintln!("png: {err}"); std::process::exit(1); });
    let original_raw = std::fs::read(&args[2]).unwrap_or_else(|err| { eprintln!("raw: {err}"); std::process::exit(1); });
    let data_dir = std::env::var_os("HUAN_PROBE_DATA_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("huan-main-image-service-check-data"));
    if data_dir.exists() { let _ = std::fs::remove_dir_all(&data_dir); }
    std::fs::create_dir_all(&data_dir).unwrap();
    let service = match HubService::open(&data_dir, false) { Ok(service) => service, Err(err) => { eprintln!("open: {err}"); std::process::exit(1); } };
    println!("[svc] before images={:?}", service.read_receiver_images(None).map(|v| v.len()));
    let result = service.replace_receiver_main_image(None, png);
    match result {
        Ok(done) => {
            println!("[svc] replaced={done:?}");
            let backup = std::fs::read(&done.backup_path).unwrap_or_else(|err| { eprintln!("backup: {err}"); std::process::exit(1); });
            println!("[svc] backup_equals_original={} readback_verified={} images_after={:?}", backup == original_raw, done.readback_verified, service.read_receiver_images(None).map(|v| v.len()));
            if backup != original_raw || !done.readback_verified { eprintln!("SERVICE CHECK FAILED"); service.shutdown(); std::process::exit(1); }
            println!("MAIN IMAGE SERVICE CHECK PASSED");
            service.shutdown();
        }
        Err(err) => { eprintln!("replace failed: {err}"); service.shutdown(); std::process::exit(1); }
    }
}
