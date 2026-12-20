//! Real HUAN 8K RF pairing through HubService with both wired devices present.
use huan_core::service::HubService;

fn main() {
    let data_dir = std::env::var_os("HUAN_PROBE_DATA_DIR").map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("huan-rf-pair-service-check-data"));
    if data_dir.exists() { let _ = std::fs::remove_dir_all(&data_dir); }
    std::fs::create_dir_all(&data_dir).unwrap();
    let service = match HubService::open(&data_dir, false) { Ok(service) => service, Err(err) => { eprintln!("open: {err}"); std::process::exit(1); } };
    let result = service.pair_huan_receiver(None);
    let _ = service.shutdown();
    match result { Ok(message) => println!("[svc] {message}\nRF PAIR SERVICE CHECK PASSED"), Err(err) => { eprintln!("RF PAIR SERVICE CHECK FAILED: {err}"); std::process::exit(1); } }
}
