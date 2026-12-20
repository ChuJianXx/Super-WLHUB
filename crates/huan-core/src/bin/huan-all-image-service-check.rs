//! Real service test: export both images, restore both from latest export with pre-restore backup and readback.
use huan_core::service::HubService;

fn main() {
    let data_dir = std::env::var_os("HUAN_PROBE_DATA_DIR").map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("huan-all-image-service-check-data"));
    if data_dir.exists() { let _ = std::fs::remove_dir_all(&data_dir); }
    std::fs::create_dir_all(&data_dir).unwrap();
    let service = match HubService::open(&data_dir, false) { Ok(service) => service, Err(err) => { eprintln!("open: {err}"); std::process::exit(1); } };
    let result = (|| -> Result<(), String> {
        let exported = service.export_receiver_images(None)?;
        println!("[svc] exported count={} items={:?}", exported.len(), exported.iter().map(|e| (&e.path, e.png_path.is_some(), e.size)).collect::<Vec<_>>());
        if exported.len() != 2 { return Err("导出图片数量不是2".into()); }
        let message = service.restore_receiver_images_from_latest_export(None)?;
        println!("[svc] restore message={message}");
        let after = service.read_receiver_images(None)?;
        println!("[svc] after count={} meta={after:?}", after.len());
        if after.len() != 2 { return Err("恢复后图片数量不是2".into()); }
        let pre_restore = std::fs::read_dir(data_dir.join("receiver-images")).map_err(|e| e.to_string())?
            .filter_map(|e| e.ok().map(|v| v.path()))
            .find(|p| p.is_dir() && p.file_name().and_then(|n| n.to_str()).map(|n| n.starts_with("pre-restore-")).unwrap_or(false))
            .ok_or("缺少恢复前备份目录")?;
        let backup1 = pre_restore.join("image-1-1-before.raw");
        let backup2 = pre_restore.join("image-2-4-before.raw");
        println!("[svc] pre_restore_files=[{} {}] backup1_exists={} backup2_exists={}", backup1.display(), backup2.display(), backup1.is_file(), backup2.is_file());
        if !backup1.is_file() || !backup2.is_file() { return Err("恢复前备份文件不完整".into()); }
        Ok(())
    })();
    let _ = service.shutdown();
    match result { Ok(()) => println!("ALL IMAGE SERVICE CHECK PASSED"), Err(err) => { eprintln!("ALL IMAGE SERVICE CHECK FAILED: {err}"); std::process::exit(1); } }
}
