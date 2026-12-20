//! Real-service test of official opcode 9/10 modifier events in an empty slot, then cleanup.
use huan_core::models::MacroStep;
use huan_core::service::HubService;

fn main() {
    let data_dir = std::env::var_os("HUAN_PROBE_DATA_DIR").map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("huan-macro-modifier-check-data"));
    if data_dir.exists() { let _ = std::fs::remove_dir_all(&data_dir); }
    std::fs::create_dir_all(&data_dir).unwrap();
    let service = match HubService::open(&data_dir, false) { Ok(service) => service, Err(err) => { eprintln!("open: {err}"); std::process::exit(1); } };
    let result = (|| -> Result<(), String> {
        let before = service.read_macros(None)?;
        let slot = before.iter().find(|m| m.size == 0 && m.name.is_empty()).map(|m| m.slot).ok_or("没有空宏槽用于安全测试")?;
        let steps = vec![
            MacroStep::ModifierDown { modifier: 1 },
            MacroStep::KeyDown { key: 0x06 },
            MacroStep::KeyUp { key: 0x06 },
            MacroStep::ModifierUp { modifier: 1 },
        ];
        let expected = vec![0x09u8, 0x01, 0x02, 0x06, 0x03, 0x06, 0x0A, 0x01];
        let after = service.write_macro(None, slot, "修饰键测试".into(), steps.clone())?;
        let written = &after[(slot - 1) as usize];
        println!("[svc] slot={slot} name={:?} size={} raw={}", written.name, written.size, written.raw.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" "));
        if written.name != "修饰键测试" || written.steps != steps || written.raw != expected || !written.editable { return Err("修饰键宏写入回读不一致".into()); }
        let cleaned = service.delete_macro(None, slot)?;
        let end = &cleaned[(slot - 1) as usize];
        if !end.name.is_empty() || end.size != 0 || !end.raw.is_empty() { return Err("最终清理失败".into()); }
        println!("[svc] slot cleaned name={:?} size={}", end.name, end.size);
        Ok(())
    })();
    let _ = service.shutdown();
    match result { Ok(()) => println!("MACRO MODIFIER CHECK PASSED"), Err(err) => { eprintln!("MACRO MODIFIER CHECK FAILED: {err}"); std::process::exit(1); } }
}
