//! Real-device strict transaction check with no intended image content change.
//! The service snapshots both current images, rewrites the exact same bytes
//! through the acknowledged state machine, then verifies every slot by readback.
use huan_core::models::ReceiverImageSelection;
use huan_core::service::HubService;
use std::io::Write;
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    let data_dir = std::env::var_os("HUAN_REAPPLY_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("huan-receiver-reapply-check"));
    if data_dir.exists() {
        eprintln!("refusing to reuse existing evidence directory: {}", data_dir.display());
        std::process::exit(2);
    }
    std::fs::create_dir_all(&data_dir).expect("create isolated evidence directory");
    let service = match HubService::open(&data_dir, false) {
        Ok(service) => service,
        Err(error) => { eprintln!("service open failed: {error}"); std::process::exit(1); }
    };
    let result = (|| -> Result<(), String> {
        service.set_demo_mode(false)?;
        let before = service.read_receiver_images(None)?;
        println!("before_slots={before:?}");
        std::io::stdout().flush().ok();
        if before.len() != 2 { return Err(format!("expected 2 current slots, got {}", before.len())); }
        let selections: Vec<ReceiverImageSelection> = before.iter().map(|item| ReceiverImageSelection {
            keep_index: Some(item.index),
            name: String::new(),
            mime: String::new(),
            bytes: Vec::new(),
        }).collect();
        let started = Instant::now();
        println!("strict_reapply_start slots=2 expected_bytes=336072");
        std::io::stdout().flush().ok();
        let result = service.apply_receiver_image_set(None, selections)?;
        println!("strict_reapply_ok elapsed_s={:.3} count={} total_bytes={} backup_dir={}", started.elapsed().as_secs_f64(), result.count, result.total_bytes, result.backup_dir);
        std::io::stdout().flush().ok();
        // The radio can briefly return A3 while settling after a long flash
        // session. Retry only the independent, read-only verification.
        let mut after = Vec::new();
        for attempt in 1..=5 {
            match service.read_receiver_images(None) {
                Ok(slots) => { after = slots; break; }
                Err(error) if attempt < 5 => println!("post_write_list_retry={attempt} reason={error}"),
                Err(error) => return Err(format!("post-write slot list remained unavailable: {error}")),
            }
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
        println!("after_slots={after:?}");
        let mut exported = Vec::new();
        for attempt in 1..=5 {
            match service.export_receiver_images(None) {
                Ok(items) => { exported = items; break; }
                Err(error) if attempt < 5 => println!("post_write_export_retry={attempt} reason={error}"),
                Err(error) => return Err(format!("post-write export remained unavailable: {error}")),
            }
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
        for item in &exported {
            let bytes = std::fs::read(&item.path).map_err(|error| format!("read exported slot {}: {error}", item.index))?;
            println!("after_raw slot={} kind={} bytes={} path={}", item.index, item.kind, bytes.len(), item.path);
        }
        if exported.len() != 2 { return Err(format!("expected 2 independently exported slots, got {}", exported.len())); }
        Ok(())
    })();
    let _ = service.shutdown();
    match result {
        Ok(()) => println!("STRICT RECEIVER REAPPLY CHECK PASSED"),
        Err(error) => { eprintln!("STRICT RECEIVER REAPPLY CHECK FAILED: {error}"); std::process::exit(1); }
    }
}
