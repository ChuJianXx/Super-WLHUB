use huan_core::models::{
    AppRule, AppSettings, BootstrapState, ExportResult, ForegroundApp, LiveState, LocalProfile,
    MacroSlot, MacroStep, ProfileMeta, ProfileSettings, ReceiverImageApplyResult, ReceiverImageExport, ReceiverImageInfo, ReceiverImagePreview, ReceiverImageSelection, ReceiverImageWriteResult, ReceiverState, SceneRule, TargetSpec,
};
use huan_core::service::{default_data_dir, HubService};
use huan_core::providers::{provider_for_device_id, ProviderKind};
use std::sync::Arc;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewWindow, WindowEvent};

type HubState<'a> = State<'a, Arc<HubService>>;

#[tauri::command]
fn cmd_bootstrap(state: HubState<'_>) -> BootstrapState {
    state.bootstrap()
}

#[tauri::command]
fn cmd_live_state(state: HubState<'_>) -> LiveState {
    state.live_state()
}

#[tauri::command]
async fn cmd_refresh_device(state: HubState<'_>) -> Result<LiveState, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.refresh_device())
        .await
        .map_err(|error| format!("后台刷新设备任务异常：{error}"))?
}

#[tauri::command]
async fn cmd_set_demo_mode(state: HubState<'_>, enabled: bool) -> Result<LiveState, String> {
    if !cfg!(debug_assertions) && enabled {
        return Err("正式版未启用演示模式".into());
    }
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.set_demo_mode(enabled))
        .await
        .map_err(|error| format!("后台切换运行模式任务异常：{error}"))?
}

#[tauri::command]
async fn cmd_switch_profile(
    state: HubState<'_>,
    profile: u8,
    device_id: Option<String>,
) -> Result<LiveState, String> {
    let provider_kind = match device_id.as_deref() {
        Some(id) => Some(
            provider_for_device_id(id)
                .ok_or_else(|| format!("不支持的设备标识：{id}"))?
                .kind(),
        ),
        None => None,
    };
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || match provider_kind {
        Some(ProviderKind::Scyrox) => {
            let id = device_id.as_deref().ok_or_else(|| "缺少设备标识".to_string())?;
            service.switch_scyrox_profile_manual_checked(profile, id)
        }
        Some(ProviderKind::Oyrein) => {
            let id = device_id.as_deref().ok_or_else(|| "缺少设备标识".to_string())?;
            service.switch_oyrein_profile_manual_checked(profile, id)
        }
        Some(ProviderKind::Huan) | None => {
            service.switch_profile_manual(profile, device_id.as_deref())
        }
    })
    .await
    .map_err(|error| format!("后台切换配置任务异常：{error}"))?
}

#[tauri::command]
async fn cmd_apply_profile(
    state: HubState<'_>,
    profile: ProfileSettings,
    device_id: Option<String>,
) -> Result<LiveState, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.apply_profile(profile, device_id.as_deref()))
        .await
        .map_err(|error| format!("后台写入配置任务异常：{error}"))?
}

#[tauri::command]
async fn cmd_rename_profile(
    state: HubState<'_>,
    device_id: Option<String>,
    profile: u8,
    name: String,
) -> Result<LiveState, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.rename_profile(device_id.as_deref(), profile, name))
        .await
        .map_err(|error| format!("后台重命名配置任务异常：{error}"))?
}

#[tauri::command]
async fn cmd_reset_profile(
    state: HubState<'_>,
    device_id: Option<String>,
    profile: u8,
) -> Result<LiveState, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.reset_profile(device_id.as_deref(), profile))
        .await
        .map_err(|error| format!("后台重置配置任务异常：{error}"))?
}

#[tauri::command]
async fn cmd_read_macros(state: HubState<'_>, device_id: Option<String>) -> Result<Vec<MacroSlot>, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.read_macros(device_id.as_deref()))
        .await
        .map_err(|error| format!("后台读取宏任务异常：{error}"))?
}

#[tauri::command]
async fn cmd_write_macro(
    state: HubState<'_>,
    device_id: Option<String>,
    slot: u8,
    name: String,
    steps: Vec<MacroStep>,
) -> Result<Vec<MacroSlot>, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.write_macro(device_id.as_deref(), slot, name, steps))
        .await
        .map_err(|error| format!("后台写入宏任务异常：{error}"))?
}

#[tauri::command]
async fn cmd_delete_macro(
    state: HubState<'_>,
    device_id: Option<String>,
    slot: u8,
) -> Result<Vec<MacroSlot>, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.delete_macro(device_id.as_deref(), slot))
        .await
        .map_err(|error| format!("后台删除宏任务异常：{error}"))?
}

#[tauri::command]
fn cmd_detect_official_hub(state: HubState<'_>) -> Option<String> {
    state.detect_official_hub()
}

#[tauri::command]
fn cmd_launch_official_hub(
    state: HubState<'_>,
    path: Option<String>,
) -> Result<String, String> {
    state.launch_official_hub(path)
}

#[tauri::command]
fn cmd_open_scyrox_official_config() -> Result<(), String> {
    const URL: &str = "https://gaming.scyrox.net/";
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", URL])
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("打开赛洛斯官网配置失败：{error}"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = URL;
        Err("当前系统未配置官网打开方式".into())
    }
}

#[tauri::command]
fn cmd_cached_scyrox_v6s(
    state: HubState<'_>,
    device_id: Option<String>,
) -> Option<huan_core::scyrox::V6sReadOnlyOverview> {
    state.cached_scyrox_overview(device_id.as_deref())
}

#[tauri::command]
async fn cmd_read_scyrox_v6s(
    state: HubState<'_>,
) -> Result<Option<huan_core::scyrox::V6sReadOnlyOverview>, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.refresh_scyrox_overview())
        .await
        .map_err(|error| format!("赛洛斯只读读取任务异常：{error}"))?
}

#[tauri::command]
async fn cmd_write_scyrox_v6s(
    state: HubState<'_>,
    pid: u16,
    setting: huan_core::scyrox::V6sScalarSetting,
) -> Result<huan_core::scyrox::V6sWriteOutcome, String> {
    if !setting.verified_on(pid) {
        return Err(format!("{} 尚未通过实机可逆验证，当前仅只读", setting.field_name()));
    }
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.run_scyrox_write(move || huan_core::scyrox::apply_v6s_scalar(pid, setting)))
        .await
        .map_err(|error| format!("赛洛斯写入验证任务异常：{error}"))?
}

#[tauri::command]
async fn cmd_write_scyrox_v6s_mouse_mapping(
    state: HubState<'_>,
    pid: u16,
    key: u8,
    action: u8,
) -> Result<huan_core::scyrox::V6sWriteOutcome, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.run_scyrox_write(move || huan_core::scyrox::apply_v6s_mouse_mapping(pid, key, action)))
        .await
        .map_err(|error| format!("赛洛斯改键任务异常：{error}"))?
}

#[tauri::command]
async fn cmd_create_scyrox_v6s_macro(
    state: HubState<'_>,
    pid: u16,
    slot: usize,
    name: String,
    events: Vec<huan_core::scyrox::V6sMacroEvent>,
) -> Result<huan_core::scyrox::V6sWriteOutcome, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.run_scyrox_write(move || huan_core::scyrox::create_v6s_macro(pid, slot, &name, &events)))
        .await
        .map_err(|error| format!("赛洛斯宏事务异常：{error}"))?
}

#[tauri::command]
async fn cmd_delete_scyrox_v6s_macro(
    state: HubState<'_>,
    pid: u16,
    slot: usize,
) -> Result<huan_core::scyrox::V6sWriteOutcome, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.run_scyrox_write(move || huan_core::scyrox::delete_v6s_macro(pid, slot)))
        .await
        .map_err(|error| format!("赛洛斯宏删除事务异常：{error}"))?
}

#[tauri::command]
async fn cmd_replace_scyrox_v6s_macro(
    state: HubState<'_>,
    pid: u16,
    slot: usize,
    name: String,
    events: Vec<huan_core::scyrox::V6sMacroEvent>,
) -> Result<huan_core::scyrox::V6sWriteOutcome, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.run_scyrox_write(move || huan_core::scyrox::replace_v6s_macro(pid, slot, &name, &events)))
        .await
        .map_err(|error| format!("赛洛斯宏覆盖事务异常：{error}"))?
}

#[tauri::command]
async fn cmd_write_scyrox_v6s_dpi(
    state: HubState<'_>,
    pid: u16,
    index: usize,
    value: u16,
) -> Result<huan_core::scyrox::V6sWriteOutcome, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.run_scyrox_write(move || huan_core::scyrox::apply_v6s_dpi_stage(pid, index, value)))
        .await
        .map_err(|error| format!("赛洛斯DPI事务异常：{error}"))?
}

#[tauri::command]
async fn cmd_select_scyrox_v6s_dpi_stage(
    state: HubState<'_>,
    pid: u16,
    level: u8,
) -> Result<huan_core::scyrox::V6sWriteOutcome, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.run_scyrox_write(move || huan_core::scyrox::select_v6s_dpi_stage(pid, level)))
        .await
        .map_err(|error| format!("赛洛斯DPI档位切换异常：{error}"))?
}

#[tauri::command]
async fn cmd_set_scyrox_v6s_dpi_count(
    state: HubState<'_>,
    pid: u16,
    count: u8,
) -> Result<huan_core::scyrox::V6sWriteOutcome, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.run_scyrox_write(move || huan_core::scyrox::set_v6s_dpi_stage_count(pid, count)))
        .await
        .map_err(|error| format!("赛洛斯DPI档数设置异常：{error}"))?
}

#[tauri::command]
async fn cmd_write_scyrox_v6s_button_action(
    state: HubState<'_>,
    pid: u16,
    key: u8,
    action: huan_core::scyrox::V6sButtonAction,
) -> Result<huan_core::scyrox::V6sWriteOutcome, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.run_scyrox_write(move || huan_core::scyrox::apply_v6s_button_action(pid, key, action)))
        .await
        .map_err(|error| format!("赛洛斯通用改键任务异常：{error}"))?
}

#[tauri::command]
async fn cmd_write_scyrox_v6s_macro_binding(
    state: HubState<'_>,
    pid: u16,
    key: u8,
    slot: u8,
    mode: u8,
    count: u8,
) -> Result<huan_core::scyrox::V6sWriteOutcome, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.run_scyrox_write(move || huan_core::scyrox::apply_v6s_macro_binding(pid, key, slot, mode, count)))
        .await
        .map_err(|error| format!("赛洛斯宏绑定任务异常：{error}"))?
}

#[tauri::command]
async fn cmd_read_receiver_state(
    state: HubState<'_>,
    device_id: Option<String>,
) -> Result<ReceiverState, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.read_receiver_state(device_id.as_deref()))
        .await.map_err(|error| format!("后台读取接收器状态失败：{error}"))?
}

#[tauri::command]
async fn cmd_set_receiver_state(
    state: HubState<'_>,
    device_id: Option<String>,
    kind: String,
    enabled: bool,
) -> Result<ReceiverState, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.set_receiver_state(device_id.as_deref(), &kind, enabled))
        .await.map_err(|error| format!("后台切换接收器状态失败：{error}"))?
}

#[tauri::command]
async fn cmd_read_receiver_images(
    state: HubState<'_>,
    device_id: Option<String>,
) -> Result<Vec<ReceiverImageInfo>, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.read_receiver_images(device_id.as_deref()))
        .await.map_err(|error| format!("后台读取接收器图片清单失败：{error}"))?
}

#[tauri::command]
async fn cmd_read_receiver_image_previews(
    state: HubState<'_>,
    device_id: Option<String>,
) -> Result<Vec<ReceiverImagePreview>, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.read_receiver_image_previews(device_id.as_deref()))
        .await.map_err(|error| format!("后台读取接收器图片预览失败：{error}"))?
}

#[tauri::command]
async fn cmd_apply_receiver_image_set(
    state: HubState<'_>,
    device_id: Option<String>,
    images: Vec<ReceiverImageSelection>,
) -> Result<ReceiverImageApplyResult, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.apply_receiver_image_set(device_id.as_deref(), images))
        .await.map_err(|error| format!("后台应用接收器图片失败：{error}"))?
}

#[tauri::command]
async fn cmd_export_receiver_images(
    state: HubState<'_>,
    device_id: Option<String>,
) -> Result<Vec<ReceiverImageExport>, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.export_receiver_images(device_id.as_deref()))
        .await.map_err(|error| format!("后台导出接收器图片失败：{error}"))?
}

#[tauri::command]
async fn cmd_replace_receiver_main_image(
    state: HubState<'_>,
    device_id: Option<String>,
    png: Vec<u8>,
) -> Result<ReceiverImageWriteResult, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.replace_receiver_main_image(device_id.as_deref(), png))
        .await.map_err(|error| format!("后台替换接收器主图失败：{error}"))?
}

#[tauri::command]
async fn cmd_pair_huan_receiver(state: HubState<'_>, device_id: Option<String>) -> Result<String, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.pair_huan_receiver(device_id.as_deref()))
        .await.map_err(|error| format!("后台接收器配对失败：{error}"))?
}

#[tauri::command]
async fn cmd_restore_receiver_images_from_latest_export(state: HubState<'_>, device_id: Option<String>) -> Result<String, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.restore_receiver_images_from_latest_export(device_id.as_deref()))
        .await.map_err(|error| format!("后台恢复接收器图片失败：{error}"))?
}

#[tauri::command]
async fn cmd_clear_receiver_image_expressions(state: HubState<'_>, device_id: Option<String>) -> Result<String, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.clear_receiver_image_expressions(device_id.as_deref()))
        .await.map_err(|error| format!("后台清除接收器图片失败：{error}"))?
}

#[tauri::command]
async fn cmd_oyrein_interfaces(
    state: HubState<'_>,
) -> Result<Vec<huan_core::oyrein::OyreinInterface>, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.oyrein_interfaces())
        .await
        .map_err(|error| format!("由刃接口枚举任务异常：{error}"))?
}

#[tauri::command]
fn cmd_oyrein_page_active(state: HubState<'_>, active: bool) {
    state.oyrein_set_page_active(active);
}

#[tauri::command]
fn cmd_oyrein_window_visible(state: HubState<'_>, visible: bool) {
    state.oyrein_set_window_visible(visible);
}

#[tauri::command]
fn cmd_oyrein_window_visible_state(state: HubState<'_>) -> bool {
    state.oyrein_window_visible()
}

#[tauri::command]
fn cmd_oyrein_page_reset(state: HubState<'_>) {
    state.oyrein_reset_page_session();
}

#[tauri::command]
fn cmd_oyrein_open_external(url: String) -> Result<(), String> {
    let lower = url.to_ascii_lowercase();
    let allowed_prefix = lower.starts_with("https://github.com/")
        || lower.starts_with("https://api.github.com/")
        || lower.starts_with("https://wwbwg.lanzouv.com/");
    if !allowed_prefix || url.chars().any(|c| c.is_control() || c == ' ' || c == '"') {
        return Err("不支持的由刃外部链接".into());
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", &url])
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("打开由刃外部链接失败：{error}"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = &url;
        Err("当前系统未配置外部链接打开方式".into())
    }
}

#[tauri::command]
async fn cmd_oyrein_open(state: HubState<'_>, id: String) -> Result<u64, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.oyrein_bridge_open(&id))
        .await
        .map_err(|error| format!("由刃通道打开任务异常：{error}"))?
}

#[tauri::command]
fn cmd_oyrein_close(state: HubState<'_>, token: u64) {
    state.oyrein_bridge_close(token);
}

#[tauri::command]
async fn cmd_oyrein_send(
    state: HubState<'_>,
    token: u64,
    report: Vec<u8>,
) -> Result<(), String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.oyrein_bridge_send(token, &report))
        .await
        .map_err(|error| format!("由刃报告发送任务异常：{error}"))?
}

#[tauri::command]
async fn cmd_oyrein_receive(state: HubState<'_>, token: u64) -> Result<Vec<u8>, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.oyrein_bridge_receive(token).map(|reply| reply.to_vec()))
        .await
        .map_err(|error| format!("由刃报告接收任务异常：{error}"))?
}

#[tauri::command]
fn cmd_select_device(state: HubState<'_>, id: String) -> Result<LiveState, String> {
    state.select_device(&id)
}

#[tauri::command]
fn cmd_upsert_scene(state: HubState<'_>, scene: SceneRule) -> Result<Vec<SceneRule>, String> {
    state.upsert_scene(scene)
}

#[tauri::command]
fn cmd_delete_scene(state: HubState<'_>, id: String) -> Result<Vec<SceneRule>, String> {
    state.delete_scene(&id)
}

#[tauri::command]
fn cmd_reorder_scenes(state: HubState<'_>, ids: Vec<String>) -> Result<Vec<SceneRule>, String> {
    state.reorder_scenes(ids)
}

#[tauri::command]
fn cmd_set_device_fallback(
    state: HubState<'_>,
    device_id: String,
    target: TargetSpec,
) -> Result<LiveState, String> {
    state.set_device_fallback(&device_id, target)
}

#[tauri::command]
fn cmd_set_device_default(
    state: HubState<'_>,
    device_id: String,
    target: TargetSpec,
) -> Result<LiveState, String> {
    state.set_device_default(&device_id, target)
}

#[tauri::command]
fn cmd_upsert_local_profile(
    state: HubState<'_>,
    profile: LocalProfile,
) -> Result<LocalProfile, String> {
    state.upsert_local_profile(profile)
}

#[tauri::command]
fn cmd_delete_local_profile(
    state: HubState<'_>,
    device_id: String,
    id: String,
) -> Result<(), String> {
    state.delete_local_profile(&device_id, &id)
}

#[tauri::command]
fn cmd_update_settings(
    app: AppHandle,
    state: HubState<'_>,
    settings: AppSettings,
) -> Result<LiveState, String> {
    let live = state.update_settings(settings)?;
    sync_tray_auto_switch(&app, live.settings.auto_switch_enabled);
    Ok(live)
}

#[tauri::command]
fn cmd_upsert_rule(state: HubState<'_>, rule: AppRule) -> Result<Vec<AppRule>, String> {
    state.upsert_rule(rule)
}

#[tauri::command]
fn cmd_delete_rule(state: HubState<'_>, id: String) -> Result<Vec<AppRule>, String> {
    state.delete_rule(&id)
}

#[tauri::command]
fn cmd_reorder_rules(state: HubState<'_>, ids: Vec<String>) -> Result<Vec<AppRule>, String> {
    state.reorder_rules(ids)
}

#[tauri::command]
fn cmd_update_profile_meta(
    state: HubState<'_>,
    profile_meta: Vec<ProfileMeta>,
) -> Result<Vec<ProfileMeta>, String> {
    state.update_profile_meta(profile_meta)
}

#[tauri::command]
fn cmd_running_apps(state: HubState<'_>) -> Vec<ForegroundApp> {
    state.running_apps()
}

#[tauri::command]
fn cmd_set_demo_foreground(
    state: HubState<'_>,
    process_name: Option<String>,
    window_title: Option<String>,
) -> Result<LiveState, String> {
    if !cfg!(debug_assertions) {
        return Err("正式版未启用演示模式".into());
    }
    state.set_demo_foreground(process_name, window_title)
}

#[tauri::command]
fn cmd_list_backups(state: HubState<'_>) -> Vec<huan_core::models::BackupInfo> {
    state.list_backups()
}

#[tauri::command]
async fn cmd_restore_backup(state: HubState<'_>, id: String) -> Result<LiveState, String> {
    let service = Arc::clone(state.inner());
    tauri::async_runtime::spawn_blocking(move || service.restore_backup(&id))
        .await
        .map_err(|error| format!("后台恢复备份任务异常：{error}"))?
}

#[tauri::command]
fn cmd_export_config(state: HubState<'_>) -> Result<ExportResult, String> {
    state.export_config()
}

#[tauri::command]
fn cmd_import_config(
    app: AppHandle,
    state: HubState<'_>,
    json: String,
) -> Result<Vec<SceneRule>, String> {
    let scenes = state.import_config_json(&json)?;
    sync_tray_auto_switch(&app, state.live_state().settings.auto_switch_enabled);
    Ok(scenes)
}

#[tauri::command]
fn cmd_clear_activity(state: HubState<'_>) -> Result<(), String> {
    state.clear_activity()
}

#[tauri::command]
fn cmd_open_data_dir(state: HubState<'_>) -> Result<(), String> {
    let dir = state.data_dir();
    if !std::path::Path::new(&dir).is_dir() {
        return Err(format!("数据目录不存在：{dir}"));
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer.exe")
            .arg(dir)
            .spawn()
            .map(|_| ())
            .map_err(|err| format!("无法打开数据目录：{err}"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("当前系统未配置数据目录打开方式".into())
    }
}

#[tauri::command]
fn cmd_window_minimize(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    let result = window.minimize().map_err(|err| err.to_string());
    note_main_window_visibility(&app, false);
    result
}

#[tauri::command]
fn cmd_window_toggle_maximize(window: WebviewWindow) -> Result<(), String> {
    if window.is_maximized().map_err(|err| err.to_string())? {
        window.unmaximize().map_err(|err| err.to_string())
    } else {
        window.maximize().map_err(|err| err.to_string())
    }
}

fn quit_app(app: &AppHandle) {
    if let Some(service) = app.try_state::<Arc<HubService>>() {
        service.shutdown();
    }
    app.exit(0);
}

#[tauri::command]
fn cmd_window_close(
    app: AppHandle,
    window: WebviewWindow,
    state: HubState<'_>,
) -> Result<(), String> {
    if state.live_state().settings.minimize_to_tray {
        let result = window.hide().map_err(|err| err.to_string());
        note_main_window_visibility(&app, false);
        result
    } else {
        quit_app(&app);
        Ok(())
    }
}

#[tauri::command]
fn cmd_quit_app(app: AppHandle) {
    quit_app(&app);
}

fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
    note_main_window_visibility(app, true);
}

/// Notify the frontend and the Oyrein manager about native window visibility.
/// The WebView may keep its document visible while the native window is
/// minimized/hidden to tray, so React cannot infer this from DOM events alone.
fn note_main_window_visibility(app: &AppHandle, visible: bool) {
    if let Some(service) = app.try_state::<Arc<HubService>>() {
        service.oyrein_set_window_visible(visible);
    }
    let event = if visible { "oyrein-window-visible" } else { "oyrein-window-hidden" };
    let _ = app.emit(event, ());
}

/// Native tray handle for the auto-switch setting. Windows draws the check
/// mark in the leading gutter of a CheckMenuItem when this value is true.
struct TrayMenuState {
    auto_switch: CheckMenuItem<tauri::Wry>,
}

fn sync_tray_auto_switch(app: &AppHandle, enabled: bool) {
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(tray) = app_handle.try_state::<TrayMenuState>() {
            let _ = tray.auto_switch.set_checked(enabled);
        }
    });
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let auto_switch_enabled = app
        .state::<Arc<HubService>>()
        .live_state()
        .settings
        .auto_switch_enabled;
    let show_item = MenuItem::with_id(app, "show", "显示主窗口", true, None::<&str>)?;
    let auto_item = CheckMenuItem::with_id(
        app,
        "toggle_auto",
        "自动切换配置",
        true,
        auto_switch_enabled,
        None::<&str>,
    )?;
    let quit_item = MenuItem::with_id(app, "quit", "退出 Super WLHUB", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&show_item, &auto_item, &separator, &quit_item])?;
    let mut builder = TrayIconBuilder::with_id("huan-hub-tray")
        .tooltip("Super WLHUB")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => show_main_window(app),
            "toggle_auto" => {
                let app_handle = app.clone();
                let service = Arc::clone(app.state::<Arc<HubService>>().inner());
                tauri::async_runtime::spawn_blocking(move || {
                    let mut settings = service.live_state().settings;
                    settings.auto_switch_enabled = !settings.auto_switch_enabled;
                    match service.update_settings(settings) {
                        Ok(live) => sync_tray_auto_switch(&app_handle, live.settings.auto_switch_enabled),
                        Err(err) => {
                            eprintln!("Super WLHUB tray toggle_auto failed: {err}");
                            sync_tray_auto_switch(&app_handle, service.live_state().settings.auto_switch_enabled);
                        }
                    }
                });
            }
            "quit" => {
                quit_app(app);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
    });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    app.manage(TrayMenuState { auto_switch: auto_item });
    builder.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let service = match HubService::open(default_data_dir(), false) {
        Ok(service) => service,
        Err(err) => {
            eprintln!("Super WLHUB failed to initialize: {err}");
            std::process::exit(1);
        }
    };
    // Public builds expose only real-device mode. Older development snapshots
    // may have persisted the retired demo flag; clear it on startup without
    // exposing any toggle in the release UI.
    if service.live_state().settings.demo_mode {
        if let Err(err) = service.set_demo_mode(false) {
            eprintln!("Super WLHUB failed to clear legacy demo_mode on startup: {err}");
        }
    }
    let service_for_setup = service.clone();
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            let start_minimized = args.iter().any(|arg| arg == "--minimized");
            let force_show = args.iter().any(|arg| arg == "--show");
            if !start_minimized || force_show {
                show_main_window(app);
            }
        }))
        .manage(service)
        .invoke_handler(tauri::generate_handler![
            cmd_bootstrap,
            cmd_live_state,
            cmd_refresh_device,
            cmd_set_demo_mode,
            cmd_switch_profile,
            cmd_apply_profile,
            cmd_rename_profile,
            cmd_reset_profile,
            cmd_read_macros,
            cmd_write_macro,
            cmd_delete_macro,
            cmd_detect_official_hub,
            cmd_launch_official_hub,
            cmd_open_scyrox_official_config,
            cmd_cached_scyrox_v6s,
            cmd_read_scyrox_v6s,
            cmd_write_scyrox_v6s,
            cmd_write_scyrox_v6s_mouse_mapping,
            cmd_create_scyrox_v6s_macro,
            cmd_delete_scyrox_v6s_macro,
            cmd_replace_scyrox_v6s_macro,
            cmd_write_scyrox_v6s_dpi,
            cmd_select_scyrox_v6s_dpi_stage,
            cmd_set_scyrox_v6s_dpi_count,
            cmd_write_scyrox_v6s_button_action,
            cmd_write_scyrox_v6s_macro_binding,
            cmd_read_receiver_state,
            cmd_set_receiver_state,
            cmd_read_receiver_images,
            cmd_read_receiver_image_previews,
            cmd_apply_receiver_image_set,
            cmd_export_receiver_images,
            cmd_replace_receiver_main_image,
            cmd_pair_huan_receiver,
            cmd_restore_receiver_images_from_latest_export,
            cmd_clear_receiver_image_expressions,
            cmd_select_device,
            cmd_oyrein_interfaces,
            cmd_oyrein_page_active,
            cmd_oyrein_window_visible,
            cmd_oyrein_window_visible_state,
            cmd_oyrein_page_reset,
            cmd_oyrein_open_external,
            cmd_oyrein_open,
            cmd_oyrein_close,
            cmd_oyrein_send,
            cmd_oyrein_receive,
            cmd_upsert_scene,
            cmd_delete_scene,
            cmd_reorder_scenes,
            cmd_set_device_fallback,
            cmd_set_device_default,
            cmd_upsert_local_profile,
            cmd_delete_local_profile,
            cmd_update_settings,
            cmd_upsert_rule,
            cmd_delete_rule,
            cmd_reorder_rules,
            cmd_update_profile_meta,
            cmd_running_apps,
            cmd_set_demo_foreground,
            cmd_list_backups,
            cmd_restore_backup,
            cmd_export_config,
            cmd_import_config,
            cmd_clear_activity,
            cmd_open_data_dir,
            cmd_window_minimize,
            cmd_window_toggle_maximize,
            cmd_window_close,
            cmd_quit_app,
        ])
        .setup(move |app| {
            let args: Vec<String> = std::env::args().collect();
            let start_minimized = args.iter().any(|arg| arg == "--minimized")
                || service_for_setup.live_state().settings.start_minimized;
            let force_show = args.iter().any(|arg| arg == "--show");
            // The main window is created in code (tauri.conf: create=false) so
            // navigation can be checked in WebView2. A link inside the embedded
            // Oyrein page must never replace that page with a remote site; the
            // original cloud-drive handler uses location.assign() after copying
            // its code, which bypasses an anchor click preventDefault. Allow
            // app-local/protocol navigations; for the documented upstream
            // https destinations, hand off to the system browser instead.
            let window_config = app
                .config()
                .app
                .windows
                .iter()
                .find(|w| w.label == "main")
                .cloned()
                .ok_or_else(|| "主窗口配置不存在".to_string())?;
            let main_window = tauri::WebviewWindowBuilder::from_config(app.handle(), &window_config)
                .map_err(|error| format!("创建主窗口失败：{error}"))?
                .on_navigation(|url| {
                    if url.scheme() == "https" {
                        let host = url.host_str().unwrap_or("");
                        if matches!(host, "github.com" | "api.github.com" | "wwbwg.lanzouv.com") {
                            let target = url.as_str().to_string();
                            if let Err(error) = cmd_oyrein_open_external(target) {
                                eprintln!("无法打开由刃外部链接：{error}");
                            }
                            return false;
                        }
                        return false;
                    }
                    true
                })
                .build()
                .map_err(|error| format!("创建主窗口失败：{error}"))?;
            let window = main_window;
            // The webview may be created hidden for startup-to-tray. Do not
            // let the embedded page assume it owns the HID lane until the
            // native window is actually shown.
            service_for_setup.oyrein_set_window_visible(!start_minimized || force_show);
            if !start_minimized || force_show {
                let _ = window.show();
                let _ = window.set_focus();
            }

            let app_handle = app.handle().clone();
            let close_window = window.clone();
            let visibility_app = app_handle.clone();
            window.on_window_event(move |event| {
                match event {
                    WindowEvent::CloseRequested { api, .. } => {
                        let service = app_handle.state::<Arc<HubService>>();
                        if service.live_state().settings.minimize_to_tray {
                            api.prevent_close();
                            let _ = close_window.hide();
                            note_main_window_visibility(&app_handle, false);
                        } else {
                            api.prevent_close();
                            quit_app(&app_handle);
                        }
                    }
                    WindowEvent::Resized(_) | WindowEvent::Focused(_) => {
                        if let Some(window) = visibility_app.get_webview_window("main") {
                            let visible = window.is_visible().unwrap_or(false)
                                && !window.is_minimized().unwrap_or(false);
                            note_main_window_visibility(&visibility_app, visible);
                        }
                    }
                    WindowEvent::Destroyed => {
                        note_main_window_visibility(&app_handle, false);
                    }
    _ => {}
                }
            });
            setup_tray(app)?;
            service_for_setup.start_background();
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to build Super WLHUB application");

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            app_handle.state::<Arc<HubService>>().shutdown();
        }
    });
}
