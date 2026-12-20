//! Reversible real-device fixture for manual physical macro playback proof.
//! Modes: prepare | restore. Only the selected original profile and one empty
//! macro slot are touched; both are verified and restored by the watcher.
use huan_core::models::{ButtonAction, DeviceSnapshot, MacroStep};
use huan_core::service::HubService;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FixtureBackup {
    slot: u8,
    button_code: u8,
    target_profile: u8,
    snapshot: DeviceSnapshot,
}

fn paths() -> (PathBuf, PathBuf) {
    let data = std::env::var_os("HUAN_PROBE_DATA_DIR").map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("huan-macro-playback-fixture-data"));
    let backup = std::env::var_os("HUAN_MACRO_BACKUP_JSON").map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("huan-macro-playback-original.json"));
    (data, backup)
}

fn restore(service: &HubService, backup: &FixtureBackup) -> Result<String, String> {
    let original = backup.snapshot.profiles.iter().find(|p| p.id == backup.target_profile)
        .ok_or_else(|| "备份中找不到原活动配置".to_string())?.clone();
    service.apply_profile(original.clone(), None).map_err(|e| format!("恢复原配置失败：{e}"))?;
    let macros = service.read_macros(None)?;
    let slot = macros.iter().find(|m| m.slot == backup.slot).ok_or_else(|| "恢复时找不到测试宏槽".to_string())?;
    // The prepare step refuses to use a non-empty slot, so deletion restores it to empty.
    if !slot.raw.is_empty() || !slot.name.is_empty() {
        service.delete_macro(None, backup.slot).map_err(|e| format!("删除测试宏失败：{e}"))?;
    }
    let live = service.refresh_device()?;
    let actual = live.device.as_ref().and_then(|d| d.profiles.iter().find(|p| p.id == backup.target_profile))
        .ok_or_else(|| "恢复后无法读取原配置".to_string())?;
    if actual.buttons != original.buttons {
        return Err("恢复后按键绑定与原配置不一致".to_string());
    }
    let macros = service.read_macros(None)?;
    let slot = macros.iter().find(|m| m.slot == backup.slot).ok_or_else(|| "恢复后找不到测试宏槽".to_string())?;
    if !slot.raw.is_empty() || !slot.name.is_empty() {
        return Err("恢复后测试宏槽仍非空".to_string());
    }
    Ok(format!("RESTORED profile {} buttons={} slot {} empty", backup.target_profile, actual.buttons.len(), backup.slot))
}

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_else(|| "prepare".into());
    let (data, backup_path) = paths();
    std::fs::create_dir_all(&data).unwrap();
    let service = match HubService::open(&data, false) { Ok(s) => s, Err(e) => { eprintln!("open service: {e}"); std::process::exit(1); } };
    let result = match mode.as_str() {
        "restore" => {
            let text = std::fs::read_to_string(&backup_path).map_err(|e| format!("读取夹具备份失败：{e}"));
            match text.and_then(|t| serde_json::from_str::<FixtureBackup>(&t).map_err(|e| e.to_string())) {
                Ok(backup) => match restore(&service, &backup) {
                    Ok(message) => { let _ = std::fs::remove_file(&backup_path); Ok(message) }
                    Err(e) => Err(e),
                },
                Err(e) => Err(e),
            }
        }
        "prepare" => (|| -> Result<String, String> {
            if backup_path.exists() { return Err("已有未恢复的夹具备份；先执行 restore".into()); }
            let live = service.refresh_device()?;
            let snapshot = live.device.clone().ok_or_else(|| "未读取到真实设备快照".to_string())?;
            let target_profile = snapshot.active_profile;
            let original = snapshot.profiles.iter().find(|p| p.id == target_profile).cloned().ok_or_else(|| "找不到活动配置".to_string())?;
            let macros = service.read_macros(None)?;
            let empty = macros.iter().find(|m| m.raw.is_empty() && m.name.is_empty()).ok_or_else(|| "没有空宏槽，拒绝覆盖用户宏".to_string())?;
            let slot = empty.slot;
            let button_code = 4u8;
            if !original.buttons.iter().any(|b| b.button_code == button_code) {
                return Err("原配置没有 4 号侧键，拒绝继续".into());
            }
            let backup = FixtureBackup { slot, button_code, target_profile, snapshot };
            std::fs::write(&backup_path, serde_json::to_vec_pretty(&backup).map_err(|e| e.to_string())?).map_err(|e| format!("保存夹具备份失败：{e}"))?;
            let outcome = (|| -> Result<String, String> {
                let steps = vec![MacroStep::KeyDown { key: 0x73 }, MacroStep::KeyUp { key: 0x73 }]; // HID F24
                service.write_macro(None, slot, "PLAYBACK_F24".into(), steps.clone())?;
                let mut draft = original.clone();
                let target = draft.buttons.iter_mut().find(|b| b.button_code == button_code).ok_or_else(|| "找不到 4 号侧键".to_string())?;
                target.action = ButtonAction::Macro { mode: 1, slot: slot as u16, repeats: 1 };
                service.apply_profile(draft, None)?;
                let after = service.refresh_device()?;
                let actual = after.device.as_ref().and_then(|d| d.profiles.iter().find(|p| p.id == target_profile)).ok_or_else(|| "写入后找不到活动配置".to_string())?;
                let button = actual.buttons.iter().find(|b| b.button_code == button_code).ok_or_else(|| "写入后找不到 4 号侧键".to_string())?;
                if button.action != (ButtonAction::Macro { mode: 1, slot: slot as u16, repeats: 1 }) { return Err(format!("按键回读不一致：{:?}", button.action)); }
                let macros = service.read_macros(None)?;
                let slot_now = macros.iter().find(|m| m.slot == slot).ok_or_else(|| "写入后找不到宏槽".to_string())?;
                if slot_now.name != "PLAYBACK_F24" || slot_now.steps != steps { return Err("宏回读不一致".to_string()); }
                Ok(format!("READY profile={target_profile} button={button_code} slot={slot} macro=F24 down/up repeats=1 raw={:02X?}", slot_now.raw))
            })();
            if outcome.is_err() {
                eprintln!("prepare failed; attempting automatic rollback");
                match std::fs::read(&backup_path).ok().and_then(|bytes| serde_json::from_slice::<FixtureBackup>(&bytes).ok()) {
                    Some(saved) => if let Err(re) = restore(&service, &saved) { eprintln!("rollback error: {re}"); }
                    None => eprintln!("rollback error: cannot reload fixture backup"),
                }
            }
            outcome
        })(),
        _ => Err("用法：huan-macro-playback-fixture [prepare|restore]".into()),
    };
    let _ = service.shutdown();
    match result { Ok(message) => println!("{message}"), Err(err) => { eprintln!("MACRO PLAYBACK FIXTURE ERROR: {err}"); std::process::exit(1); } }
}
