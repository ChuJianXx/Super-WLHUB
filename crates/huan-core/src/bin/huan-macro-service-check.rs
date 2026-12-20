//! Real-device end-to-end check of macro service write/delete/backup/restore.
//! Uses an isolated data directory and only touches a currently empty slot.
use huan_core::models::{MacroMouseButton, MacroStep};
use huan_core::service::HubService;

fn main() {
    let data_dir = std::env::var_os("HUAN_PROBE_DATA_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("huan-macro-service-check-data"));
    if data_dir.exists() {
        let _ = std::fs::remove_dir_all(&data_dir);
    }
    std::fs::create_dir_all(&data_dir).unwrap();
    let service = match HubService::open(&data_dir, false) {
        Ok(service) => service,
        Err(err) => { eprintln!("open service failed: {err}"); std::process::exit(1); }
    };
    let result = (|| -> Result<(), String> {
        let before = service.read_macros(None)?;
        println!("[svc] before={:?}", before.iter().map(|m| (m.slot, m.name.clone(), m.size)).collect::<Vec<_>>());
        let Some(slot) = before.iter().find(|m| m.size == 0 && m.name.is_empty()).map(|m| m.slot) else {
            return Err("没有空宏槽用于安全测试".into());
        };
        let steps = vec![
            MacroStep::KeyDown { key: 0x06 },
            MacroStep::Delay { ms: 80 },
            MacroStep::KeyUp { key: 0x06 },
            MacroStep::Delay { ms: 300 },
            MacroStep::KeyDown { key: 0x04 },
            MacroStep::KeyUp { key: 0x04 },
            MacroStep::ScrollUp,
            MacroStep::ScrollDown,
            MacroStep::MouseDown { button: MacroMouseButton::Left },
            MacroStep::Delay { ms: 20 },
            MacroStep::MouseUp { button: MacroMouseButton::Left },
        ];
        let after = service.write_macro(None, slot, "测试宏回读".into(), steps.clone())?;
        let written = &after[(slot - 1) as usize];
        println!("[svc] after write slot={} name={:?} size={} steps={:?} raw={}", slot, written.name, written.size, written.steps, written.raw.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" "));
        if written.name != "测试宏回读" || written.steps != steps || !written.editable {
            return Err("写入后服务回读不一致".into());
        }
        let backups = service.list_backups();
        let write_backup = backups.iter().find(|b| b.reason == "写入宏前自动备份").ok_or("缺少写入前宏备份")?;
        println!("[svc] write backup={} size={}", write_backup.id, write_backup.size_bytes);
        let after_delete = service.delete_macro(None, slot)?;
        let deleted = &after_delete[(slot - 1) as usize];
        if !deleted.name.is_empty() || deleted.size != 0 {
            return Err("删除后槽位不为空".into());
        }
        let delete_backup = service.list_backups().into_iter().find(|b| b.reason == "删除宏前自动备份").ok_or("缺少删除前宏备份")?;
        println!("[svc] delete backup={} size={}", delete_backup.id, delete_backup.size_bytes);
        service.restore_backup(&delete_backup.id)?;
        let restored = service.read_macros(None)?;
        let restored_slot = &restored[(slot - 1) as usize];
        println!("[svc] restored slot={} name={:?} size={} steps={:?}", slot, restored_slot.name, restored_slot.size, restored_slot.steps);
        if restored_slot.name != "测试宏回读" || restored_slot.steps != steps {
            return Err("恢复宏备份后内容不一致".into());
        }
        service.delete_macro(None, slot)?;
        let final_slots = service.read_macros(None)?;
        let final_slot = &final_slots[(slot - 1) as usize];
        if !final_slot.name.is_empty() || final_slot.size != 0 {
            return Err("最终清理失败".into());
        }
        Ok(())
    })();
    let _ = service.shutdown();
    match result {
        Ok(()) => println!("MACRO SERVICE CHECK PASSED"),
        Err(err) => { eprintln!("MACRO SERVICE CHECK FAILED: {err}"); std::process::exit(1); }
    }
}
