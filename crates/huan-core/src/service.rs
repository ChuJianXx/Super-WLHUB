use crate::autostart;
use crate::catalog;
use crate::device::{encode_profile_name_gbk, DeviceError, HuanHid};
use crate::foreground;
use crate::mock::MockDevice;
use crate::models::{
    decode_macro_steps, encode_macro_steps, now_iso, ActivityEvent, AppRule, AppSettings,
    AutoRuntime, BackupFile, BackupInfo,
    BootstrapState, DeviceInfo, DeviceRecord, DeviceRuntimeView, DeviceSnapshot, ExportResult,
    ForegroundApp, LastSwitch, LiveState, LocalProfile, MacroSlot, MacroStep, ProfileMeta,
    ProfileSettings, ReceiverImageApplyResult, ReceiverImageExport, ReceiverImageInfo, ReceiverImagePreview, ReceiverImageSelection, ReceiverImageWriteResult, ReceiverState, SceneRule, SoftwareSession, TargetSpec, AUTO_RUNTIME_IDLE_MESSAGE,
    MACRO_SLOT_COUNT, MAX_MACRO_PAYLOAD,
};
use crate::rules;
use crate::scyrox;
use crate::external_auto::{self, EngineContext, EngineIo, ExternalLoopState, ExternalShared, ReadProfile};
use crate::oyrein::{self, OYREIN_DEVICE_ID, OYREIN_MODEL_KEY};
use crate::oyrein_session::{
    oyrein_device_info, OyreinAvailability, OyreinManager, OyreinSnapshot,
};
use crate::receiver_image::{base64_encode, encode_type1_png, png_to_type1_rgb565};
use crate::store::{Store, DEFAULT_REAL_DEVICE_ID};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::thread::{self, sleep};
use std::time::{Duration, Instant};

const REAL_CONNECTED_SCAN_INTERVAL: Duration = Duration::from_secs(10);
const REAL_DISCONNECTED_SCAN_INTERVAL: Duration = Duration::from_secs(2);
const AUTO_LOOP_INTERVAL: Duration = Duration::from_millis(100);
const AUTO_FAILURE_RETRY: Duration = Duration::from_secs(3);
const RECEIVER_IMAGE_WIRELESS_ONLY: &str =
    "接收器图片仅支持无线模式：请断开鼠标数据线，并通过已配对的 2.4GHz 接收器连接后再操作";
const RECEIVER_IMAGE_WRITES_ENABLED: bool = false;
const RECEIVER_IMAGE_WRITES_ENV: &str = "WLHUB_ENABLE_RECEIVER_IMAGE_WRITE";

fn receiver_image_writes_enabled_with(override_value: Option<&str>) -> bool {
    if RECEIVER_IMAGE_WRITES_ENABLED {
        return true;
    }
    matches!(
        override_value.map(str::trim),
        Some("1") | Some("true") | Some("TRUE") | Some("yes") | Some("YES") | Some("on") | Some("ON")
    )
}

fn ensure_receiver_image_writes_enabled_with(override_value: Option<&str>) -> Result<(), String> {
    if receiver_image_writes_enabled_with(override_value) {
        Ok(())
    } else {
        Err(format!(
            "接收器图片写入已暂停：实机仍出现写入后异常，当前仅开放只读预览。本次操作未访问或修改接收器（真机验证可设置环境变量 {RECEIVER_IMAGE_WRITES_ENV}=1 显式解锁）。"
        ))
    }
}

fn ensure_receiver_image_writes_enabled() -> Result<(), String> {
    let override_value = std::env::var(RECEIVER_IMAGE_WRITES_ENV).ok();
    ensure_receiver_image_writes_enabled_with(override_value.as_deref())
}

/// Receiver images belong to the dongle and are available only when the HID
/// transport actually resolved to the wireless receiver. `open_best` prefers
/// wired USB when both links are present, so this also requires unplugging the
/// data cable rather than merely having a receiver attached.
fn open_wireless_receiver_link() -> Result<HuanHid, String> {
    let link = HuanHid::open_best().map_err(|err| err.to_string())?;
    require_wireless_receiver_channel(link.connection())?;
    Ok(link)
}

fn require_wireless_receiver_channel(connection: &str) -> Result<(), String> {
    if connection == "receiver" { Ok(()) } else { Err(RECEIVER_IMAGE_WIRELESS_ONLY.into()) }
}

/// Demo devices use the in-memory Mock. Real official-catalog models use the
/// shared new-protocol implementation, backed by the official configuration
/// and public WLMouse clients. Unknown models stay closed; each operation keeps
/// its capability checks plus backup/readback/recovery.
fn ensure_real_device_writable(record: &DeviceRecord) -> Result<(), String> {
    if record.model_key == OYREIN_MODEL_KEY {
        return Err("由刃 PONG ZERO 由独立驱动管理，不能由万灵 HID 命令写入".into());
    }
    if record.demo || crate::adapter_policy::real_writes_allowed(&record.model_key) {
        Ok(())
    } else {
        Err(format!(
            "{} 的协议策略尚未登记，已阻止写入；已知官方目录型号与 HUAN 接收器图片不受影响",
            record.display_name
        ))
    }
}

#[cfg(test)]
mod receiver_wireless_guard_tests {
    use super::*;

    #[test]
    fn only_receiver_transport_can_operate_receiver_images() {
        assert!(require_wireless_receiver_channel("receiver").is_ok());
        for mode in ["wired", "demo", "", "unknown"] {
            assert_eq!(require_wireless_receiver_channel(mode), Err(RECEIVER_IMAGE_WIRELESS_ONLY.into()));
        }
        assert!(RECEIVER_IMAGE_WIRELESS_ONLY.contains("仅支持无线模式"));
    }

    fn record(model_key: &str, demo: bool) -> DeviceRecord {
        DeviceRecord {
            id: "real-1".into(),
            model_key: model_key.into(),
            display_name: "test".into(),
            demo,
            fallback: TargetSpec::Keep,
            preferred_channel: None,
            created_at: String::new(),
        }
    }

    #[test]
    fn protocol_support_allows_official_catalog_and_rejects_unknown_models() {
        assert!(ensure_real_device_writable(&record("huan", false)).is_ok());
        assert!(ensure_real_device_writable(&record("beast-x", true)).is_ok());
        for key in [
            "huan-m", "beast-miao", "strider", "ying", "sword-x", "beast-mini",
            "beast-mini-pro", "beast-max", "beast-x", "beast-x-pro", "beast-g", "beast-x-v2",
        ] {
            assert!(ensure_real_device_writable(&record(key, false)).is_ok(), "{key}");
        }
        for key in ["beast-x-v2-pro", "unknown", ""] {
            let error = ensure_real_device_writable(&record(key, false)).unwrap_err();
            assert!(error.contains("协议策略尚未登记"), "{key}: {error}");
        }
    }
}

#[cfg(test)]
mod v6s_auto_hardware_tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    #[ignore = "requires physical wired V6S; switches to slot 3 briefly and restores"]
    fn v6s_shared_scene_target_debounces_switches_and_restores_on_real_hardware() {
        let dir = tempfile::tempdir().unwrap();
        let service = HubService::open(dir.path(), false).unwrap();
        let mut settings = service.store.settings();
        settings.auto_switch_enabled = true;
        settings.demo_mode = false;
        settings.debounce_ms = 40;
        let baseline = scyrox::read_v6s_overview(Some(scyrox::V6S_WIRED_PID)).unwrap().expect("wired V6S");
        let original = baseline.snapshot.active_profile_index;
        let target_index = if original == 2 { 3 } else { 2 };
        let mut targets = BTreeMap::new();
        targets.insert(format!("model:{}", scyrox::V6S_MODEL_KEY), TargetSpec::Onboard { slot: target_index + 1 });
        let mut scene = SceneRule {
            id: "v6s-auto-test".into(), process_name: "v6s-auto-isolated-test.exe".into(),
            window_title_contains: String::new(), enabled: true, scope: "all".into(),
            device_ids: Vec::new(), targets, note: "isolated test".into(), created_at: now_iso(),
        };
        scene.validate().unwrap();
        let scenes = vec![scene];
        let app = ForegroundApp {
            process_name: "V6S-AUTO-ISOLATED-TEST.EXE".into(), executable_path: String::new(),
            window_title: "isolated scene test".into(), pid: 999999,
        };
        let mut state = DeviceLoopState::default();
        let mut origin = None;
        let no_default = TargetSpec::Keep;
        // First observation only arms the shared debounce candidate.
        drive_v6s_auto_switch(&service, &settings, &scenes, Some(&app), false, &no_default, &no_default, &mut state, &mut origin);
        assert_eq!(scyrox::read_v6s_overview(Some(scyrox::V6S_WIRED_PID)).unwrap().unwrap().snapshot.active_profile_index, original);
        std::thread::sleep(Duration::from_millis(70));
        // Second observation after the configured delay performs the real switch.
        drive_v6s_auto_switch(&service, &settings, &scenes, Some(&app), false, &no_default, &no_default, &mut state, &mut origin);
        let after_target = scyrox::read_v6s_overview(Some(scyrox::V6S_WIRED_PID)).unwrap().unwrap();
        let switched = after_target.snapshot.active_profile_index == target_index && origin == Some(original);
        // No matching app restores the original manual slot.
        drive_v6s_auto_switch(&service, &settings, &scenes, None, false, &no_default, &no_default, &mut state, &mut origin);
        let final_snapshot = scyrox::read_v6s_overview(Some(scyrox::V6S_WIRED_PID)).unwrap().unwrap();
        // Defensive cleanup before assertions so a failed assertion cannot leave test slot active.
        if final_snapshot.snapshot.active_profile_index != original {
            let _ = scyrox::switch_v6s_profile(scyrox::V6S_WIRED_PID, original);
        }
        assert!(switched, "scene target/debounce did not switch and retain original slot");
        assert_eq!(origin, None);
        assert_eq!(final_snapshot.snapshot.active_profile_index, original);
        assert_eq!(final_snapshot.snapshot.dpi, baseline.snapshot.dpi);
        assert_eq!(final_snapshot.snapshot.macros, baseline.snapshot.macros);
    }

    #[test]
    #[ignore = "requires physical wired V6S; switches briefly and restores"]
    fn v6s_service_manual_switch_updates_shared_runtime_activity_and_restores() {
        let dir = tempfile::tempdir().unwrap();
        let service = HubService::open(dir.path(), false).unwrap();
        let selected = service.select_device("scyrox-v6s-wired").unwrap();
        assert_eq!(selected.selected_device_id.as_deref(), Some("scyrox-v6s-wired"));
        assert!(selected.devices.iter().any(|device| device.id == "scyrox-v6s-wired" && device.connected && device.profile_count == 4));
        let original = scyrox::read_v6s_overview(Some(scyrox::V6S_WIRED_PID)).unwrap().unwrap().snapshot.active_profile_index + 1;
        let target = if original == 3 { 4 } else { 3 };
        let switched = service.switch_scyrox_profile_manual_checked(target, "scyrox-v6s-wired").unwrap_or_else(|error| {
            let _ = service.switch_device_profile_manual(original);
            panic!("manual switch failed: {error}");
        });
        let restored = service.switch_scyrox_profile_manual_checked(original, "scyrox-v6s-wired").unwrap_or_else(|error| {
            let _ = scyrox::switch_v6s_profile(scyrox::V6S_WIRED_PID, original - 1);
            panic!("manual restore failed: {error}");
        });
        assert!(switched.runtime.devices.iter().any(|v| v.device_id == "scyrox-v6s-wired" && v.active_profile == target && v.last_switch.as_ref().is_some_and(|s| s.source == "manual")));
        assert!(restored.runtime.devices.iter().any(|v| v.device_id == "scyrox-v6s-wired" && v.active_profile == original));
        let activity = service.store.activity();
        assert!(activity.iter().any(|event| event.kind == "manual" && event.profile == Some(target) && event.title.contains("赛洛斯 V6S")));
        let actual = scyrox::read_v6s_overview(Some(scyrox::V6S_WIRED_PID)).unwrap().unwrap();
        assert_eq!(actual.snapshot.active_profile_index + 1, original);
    }

    #[test]
    #[ignore = "opens and closes notepad briefly; requires foreground desktop and wired V6S"]
    fn v6s_real_foreground_notepad_scene_switches_and_restores() {
        let dir = tempfile::tempdir().unwrap();
        let service = HubService::open(dir.path(), true).unwrap();
        let mut settings = service.store.settings();
        settings.auto_switch_enabled = true;
        settings.demo_mode = false;
        settings.debounce_ms = 80;
        service.store.update_settings(settings).unwrap();
        let baseline = scyrox::read_v6s_overview(Some(scyrox::V6S_WIRED_PID)).unwrap().expect("wired V6S");
        let original = baseline.snapshot.active_profile_index;
        let target = if original == 2 { 3 } else { 2 };
        let mut targets = BTreeMap::new();
        targets.insert(format!("model:{}", scyrox::V6S_MODEL_KEY), TargetSpec::Onboard { slot: target + 1 });
        let mut scene = SceneRule {
            id: "v6s-notepad-foreground-test".into(), process_name: "notepad.exe".into(),
            window_title_contains: String::new(), enabled: true, scope: "all".into(),
            device_ids: Vec::new(), targets, note: "isolated temporary test".into(), created_at: now_iso(),
        };
        scene.validate().unwrap();
        service.store.upsert_scene(scene).unwrap();
        let _ = std::process::Command::new("taskkill").args(["/IM", "Notepad.exe", "/F"]).status();
        let note_path = dir.path().join("v6s-foreground-notepad-test.txt");
        std::fs::write(&note_path, "temporary foreground test document\r\n").unwrap();
        let mut child = std::process::Command::new("notepad.exe").arg(&note_path).spawn().expect("launch notepad");
        let mut switched = false;
        let mut seen_foreground = std::collections::BTreeSet::new();
        // Let the shared background loop own the HID during activation/debounce;
        // sample foreground without touching the mouse, then read the slot once.
        for _ in 0..100 {
            std::thread::sleep(Duration::from_millis(100));
            if let Some(sample) = foreground::get_foreground_app() {
                let entry = format!("{}|{}", sample.process_name, sample.window_title);
                let saw_notepad = entry.starts_with("Notepad.exe|") || entry.starts_with("notepad.exe|");
                seen_foreground.insert(entry);
                if saw_notepad { break; }
            }
        }
        // Allow foreground activation, shared debounce and the HID transaction
        // to complete before the single independent hardware readback.
        std::thread::sleep(Duration::from_millis(2500));
        if let Ok(Some(overview)) = scyrox::read_v6s_overview(Some(scyrox::V6S_WIRED_PID)) {
            switched = overview.snapshot.active_profile_index == target;
        }
        let _ = child.kill();
        let _ = child.wait();
        // Windows 11's Notepad is an app execution alias: the spawned process
        // exits after activating the real application, so close that foreground
        // application by its image name as well.
        let _ = std::process::Command::new("taskkill").args(["/IM", "Notepad.exe", "/F"]).status();
        eprintln!("foreground samples: {seen_foreground:?}");
        let mut restored = false;
        std::thread::sleep(Duration::from_millis(1500));
        if let Ok(Some(overview)) = scyrox::read_v6s_overview(Some(scyrox::V6S_WIRED_PID)) {
            restored = overview.snapshot.active_profile_index == original;
        }
        service.shutdown();
        if !restored {
            let _ = scyrox::switch_v6s_profile(scyrox::V6S_WIRED_PID, original);
        }
        let activity = service.store.activity();
        let switch_logged = activity.iter().any(|event| {
            event.kind == "auto" && event.source == "auto"
                && event.title.contains("赛洛斯 V6S")
                && event.title.contains(&format!("配置 {}", target + 1))
                && event.process.as_deref().is_some_and(|name| name.eq_ignore_ascii_case("notepad.exe"))
        });
        let restore_logged = activity.iter().any(|event| {
            event.kind == "auto" && event.source == "auto"
                && event.title == "已恢复 赛洛斯 V6S 配置"
                && event.profile == Some(original + 1)
        });
        let runtime_ok = service.live_state().runtime.devices.iter().any(|view| {
            view.device_id == "scyrox-v6s-wired" && view.connected
                && view.model_key == scyrox::V6S_MODEL_KEY
                && view.active_profile == original + 1 && view.state == "restored"
        });
        eprintln!("shared activity entries: {}", activity.len());
        eprintln!("shared runtime contains restored V6S: {runtime_ok}");
        if !switch_logged || !restore_logged || !switched || !restored {
            eprintln!("shared activity detail: {activity:?}");
        }
        assert!(switched, "real foreground notepad did not trigger target slot; samples={seen_foreground:?}");
        assert!(restored, "leaving notepad did not restore original slot");
        assert!(switch_logged, "target slot switch missing from shared activity: {activity:?}");
        assert!(restore_logged, "original slot restore missing from shared activity: {activity:?}");
        assert!(runtime_ok, "shared runtime did not expose restored V6S device");
    }
}

pub fn default_data_dir() -> PathBuf {
    if let Ok(path) = std::env::var("HUAN_HUB_DATA_DIR") {
        if !path.trim().is_empty() {
            return PathBuf::from(path);
        }
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        return PathBuf::from(appdata).join("HUAN-HUB-Local");
    }
    PathBuf::from(".huan-hub-local")
}

struct BackendDevice {
    record: DeviceRecord,
    mock: Option<MockDevice>,
    /// Connected snapshot for a real channel. Mock devices keep their state in `mock`.
    real_snapshot: Option<DeviceSnapshot>,
    error: Option<String>,
    sleeping: bool,
    manual_suppressed_process: Option<String>,
    software_session: Option<SoftwareSession>,
    /// Original onboard selection captured before the first automatic override.
    auto_origin_profile: Option<u8>,
    /// Demo-mode macro storage; real devices always read macros over HID.
    macros: Vec<MacroSlot>,
    /// Demo-mode receiver state; real devices always read receiver state over report type 0.
    receiver_lcd: bool,
    receiver_parameter: bool,
    receiver_mic: bool,
}

impl BackendDevice {
    fn snapshot(&self) -> Option<DeviceSnapshot> {
        if let Some(mock) = &self.mock {
            Some(mock.snapshot())
        } else {
            self.real_snapshot.clone()
        }
    }
}

struct BackendState {
    devices: Vec<BackendDevice>,
    last_scan: Option<Instant>,
    demo_foreground_override: Option<ForegroundApp>,
}

impl BackendState {
    fn new(store: &Store, demo_mode: bool) -> Self {
        let mut devices = Vec::new();
        for record in store.active_devices(demo_mode) {
            let model = catalog::find_by_key(&record.model_key)
                .expect("device records are validated against the catalog");
            let mock = if record.demo {
                Some(MockDevice::from_model(model))
            } else {
                None
            };
            let software_session = if record.demo {
                None
            } else {
                store.software_session(&record.id)
            };
            let mut auto_origin_profile = if record.demo {
                None
            } else {
                store.auto_origin(&record.id)
            };
            if !record.demo
                && auto_origin_profile.is_none()
                && software_session.is_none()
            {
                if let Some(inferred) = store.infer_legacy_auto_origin(&record.id) {
                    auto_origin_profile = Some(inferred);
                    let _ = store.set_auto_origin(&record.id, Some(inferred));
                }
            }
            devices.push(BackendDevice {
                record,
                mock,
                real_snapshot: None,
                error: None,
                sleeping: false,
                manual_suppressed_process: None,
                software_session,
                auto_origin_profile,
                macros: empty_macro_slots(),
            receiver_lcd: true,
            receiver_parameter: true,
            receiver_mic: true,
            });
        }
        Self {
            devices,
            last_scan: None,
            demo_foreground_override: None,
        }
    }

    fn find(&self, id: &str) -> Option<&BackendDevice> {
        self.devices.iter().find(|device| device.record.id == id)
    }

    fn find_mut(&mut self, id: &str) -> Option<&mut BackendDevice> {
        self.devices.iter_mut().find(|device| device.record.id == id)
    }
}

fn empty_macro_slots() -> Vec<MacroSlot> {
    (1..=MACRO_SLOT_COUNT)
        .map(|slot| MacroSlot {
            slot: slot as u8,
            name: String::new(),
            size: 0,
            steps: Vec::new(),
            raw: Vec::new(),
            editable: true,
        })
        .collect()
}

fn macro_slot_from_raw(slot: u8, name: String, raw: Vec<u8>) -> MacroSlot {
    let size = raw.len() as u32;
    if raw.is_empty() {
        return MacroSlot {
            slot,
            name,
            size: 0,
            steps: Vec::new(),
            raw,
            editable: true,
        };
    }
    match decode_macro_steps(&raw) {
        Ok(steps) => MacroSlot { slot, name, size, steps, raw, editable: true },
        Err(_) => MacroSlot { slot, name, size, steps: Vec::new(), raw, editable: false },
    }
}

fn rollback_macro_slot(
    link: &mut HuanHid,
    slot: u8,
    old_name: &str,
    old_payload: &[u8],
) -> Result<(), String> {
    let result = if old_payload.is_empty() {
        link.delete_macro(slot).map_err(|err| err.to_string())
    } else {
        link.write_macro_raw(slot, old_name, old_payload).map_err(|err| err.to_string())
    };
    result
}

type DeviceLoopState = external_auto::ExternalLoopState;

struct DeviceInput {
    record: DeviceRecord,
    snapshot: Option<DeviceSnapshot>,
    error: Option<String>,
    sleeping: bool,
    suppressed: Option<String>,
    software_profile: Option<(String, u8)>,
    auto_origin_profile: Option<u8>,
    default_target: TargetSpec,
}

#[derive(Clone)]
enum DeviceAction {
    Onboard(u8),
    Local { profile_id: String },
}

struct InteractiveHidGuard<'a> {
    count: &'a Mutex<usize>,
    flag: &'a AtomicBool,
}

impl<'a> InteractiveHidGuard<'a> {
    fn new(count: &'a Mutex<usize>, flag: &'a AtomicBool) -> Self {
        let mut depth = count.lock().unwrap_or_else(|err| err.into_inner());
        *depth = depth.saturating_add(1);
        flag.store(true, Ordering::Release);
        Self { count, flag }
    }
}

impl Drop for InteractiveHidGuard<'_> {
    fn drop(&mut self) {
        let mut depth = self.count.lock().unwrap_or_else(|err| err.into_inner());
        *depth = depth.saturating_sub(1);
        if *depth == 0 {
            self.flag.store(false, Ordering::Release);
        }
    }
}

fn scyrox_device_id_for_role(role: scyrox::V6sConnectionRole) -> &'static str {
    match role {
        scyrox::V6sConnectionRole::WiredMouse => "scyrox-v6s-wired",
        scyrox::V6sConnectionRole::Receiver => "scyrox-v6s-receiver",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScyroxAvailability {
    /// No supported V6S configuration interface is currently enumerated.
    Absent,
    /// The interface was seen before but the latest read failed or timed out.
    /// Keep the device visible as offline instead of alternating it in and out.
    Unreachable,
    /// A complete, trusted overview is available.
    Online,
}

impl Default for ScyroxAvailability {
    fn default() -> Self {
        Self::Absent
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ScyroxPresence {
    availability: ScyroxAvailability,
    device_id: Option<String>,
    /// Incremented only when availability or the connected role changes.
    /// The auto-switch worker uses this to stop resurrecting stale views and
    /// to force a fresh evaluation when a new mouse connects.
    revision: u64,
    error: Option<String>,
}

impl Default for ScyroxPresence {
    fn default() -> Self {
        Self {
            availability: ScyroxAvailability::Absent,
            device_id: None,
            revision: 0,
            error: None,
        }
    }
}

#[derive(Debug, Default)]
struct ScyroxOverviewCache {
    overview: Option<scyrox::V6sReadOnlyOverview>,
    generation: u64,
    updated_at: Option<String>,
    presence: ScyroxPresence,
}

impl ScyroxOverviewCache {
    fn begin_read(&self) -> u64 {
        self.generation
    }

    #[cfg(test)]
    fn updated_at(&self) -> Option<&str> {
        self.updated_at.as_deref()
    }

    fn get_matching(&self, expected_device_id: Option<&str>) -> Option<scyrox::V6sReadOnlyOverview> {
        let overview = self.overview.as_ref()?;
        if let Some(expected) = expected_device_id {
            if scyrox_device_id_for_role(overview.role) != expected {
                return None;
            }
        }
        Some(overview.clone())
    }

    fn commit_read(
        &mut self,
        started_gen: u64,
        overview: Option<scyrox::V6sReadOnlyOverview>,
        now: String,
    ) -> bool {
        if self.generation != started_gen {
            return false;
        }
        self.overview = overview;
        self.generation = self.generation.saturating_add(1);
        self.updated_at = Some(now);
        if let Some(overview) = self.overview.as_ref() {
            self.mark_online(overview.role);
        } else {
            self.mark_absent();
        }
        true
    }

    /// A failed read never clears the last trusted overview, but it does mark
    /// a previously online device as offline. Repeated failures stay in the
    /// same presence revision so the auto-switch worker does not spin on HID.
    fn record_read_error(&mut self, started_gen: u64, error: &str) -> bool {
        if self.generation != started_gen {
            return false;
        }
        self.presence.error = Some(error.to_string());
        if self.presence.availability == ScyroxAvailability::Online {
            self.presence.availability = ScyroxAvailability::Unreachable;
            self.presence.revision = self.presence.revision.saturating_add(1);
        }
        true
    }

    fn mark_online(&mut self, role: scyrox::V6sConnectionRole) {
        let id = scyrox_device_id_for_role(role).to_string();
        if self.presence.availability != ScyroxAvailability::Online
            || self.presence.device_id.as_deref() != Some(id.as_str())
        {
            self.presence.availability = ScyroxAvailability::Online;
            self.presence.device_id = Some(id);
            self.presence.revision = self.presence.revision.saturating_add(1);
        }
        self.presence.error = None;
    }

    fn mark_absent(&mut self) {
        if self.presence.availability != ScyroxAvailability::Absent
            || self.presence.device_id.is_some()
        {
            self.presence.availability = ScyroxAvailability::Absent;
            self.presence.device_id = None;
            self.presence.revision = self.presence.revision.saturating_add(1);
        }
        self.presence.error = None;
    }

    fn commit_authoritative(&mut self, overview: scyrox::V6sReadOnlyOverview, now: String) -> u64 {
        let role = overview.role;
        self.overview = Some(overview);
        self.generation = self.generation.saturating_add(1);
        self.updated_at = Some(now);
        self.mark_online(role);
        self.generation
    }

    fn invalidate(&mut self) -> u64 {
        self.overview = None;
        self.generation = self.generation.saturating_add(1);
        self.updated_at = None;
        self.generation
    }

    fn record_write_outcome(&mut self, outcome: &scyrox::V6sWriteOutcome, now: String) -> bool {
        if let Some(overview) = outcome.overview.as_ref() {
            self.commit_authoritative(overview.clone(), now);
            return true;
        }
        // A failed write with no overview only invalidates the cached
        // settings; connectivity is still unknown, not proof of absence.
        self.invalidate();
        true
    }
}

type ScyroxReadResult = Result<Option<scyrox::V6sReadOnlyOverview>, String>;

struct ScyroxSingleFlightSlot {
    result: Mutex<Option<ScyroxReadResult>>,
    ready: Condvar,
}

impl ScyroxSingleFlightSlot {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            result: Mutex::new(None),
            ready: Condvar::new(),
        })
    }

    fn complete(&self, value: ScyroxReadResult) {
        let mut guard = self.result.lock().unwrap_or_else(|err| err.into_inner());
        *guard = Some(value);
        self.ready.notify_all();
    }

    fn wait(&self) -> ScyroxReadResult {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut guard = self.result.lock().unwrap_or_else(|err| err.into_inner());
        while guard.is_none() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err("赛洛斯 V6S 单飞读取超时，请重试".into());
            }
            let (next_guard, timeout) = self
                .ready
                .wait_timeout(guard, remaining)
                .unwrap_or_else(|err| err.into_inner());
            guard = next_guard;
            if timeout.timed_out() && guard.is_none() {
                return Err("赛洛斯 V6S 单飞读取超时，请重试".into());
            }
        }
        guard
            .clone()
            .unwrap_or_else(|| Err("赛洛斯 V6S 单飞读取异常中止".into()))
    }
}

struct ScyroxInflightGuard<'a> {
    inflight: &'a Mutex<Option<Arc<ScyroxSingleFlightSlot>>>,
    slot: Arc<ScyroxSingleFlightSlot>,
    completed: bool,
}

impl<'a> ScyroxInflightGuard<'a> {
    fn finish(mut self, value: ScyroxReadResult) -> ScyroxReadResult {
        self.completed = true;
        {
            let mut slot_guard = self.inflight.lock().unwrap_or_else(|err| err.into_inner());
            if slot_guard
                .as_ref()
                .is_some_and(|current| Arc::ptr_eq(current, &self.slot))
            {
                *slot_guard = None;
            }
        }
        self.slot.complete(value.clone());
        value
    }
}

impl Drop for ScyroxInflightGuard<'_> {
    fn drop(&mut self) {
        if self.completed {
            return;
        }
        if let Ok(mut slot_guard) = self.inflight.lock() {
            if slot_guard
                .as_ref()
                .is_some_and(|current| Arc::ptr_eq(current, &self.slot))
            {
                *slot_guard = None;
            }
        }
        self.slot
            .complete(Err("赛洛斯 V6S 读取任务意外中断".into()));
    }
}

type V6sAutoShared = ExternalShared;

pub struct HubService {
    store: Arc<Store>,
    backend: Mutex<BackendState>,
    runtime: Mutex<AutoRuntime>,
    /// Latest trusted external-provider overview used to enrich the lightweight
    /// runtime list and hydrate the V6S page without duplicate HID round-trips.
    scyrox_overview: Mutex<ScyroxOverviewCache>,
    /// Single-flight deduplication slot for concurrent V6S HID overview reads.
    scyrox_read_inflight: Mutex<Option<Arc<ScyroxSingleFlightSlot>>>,
    /// Shared coordination between manual V6S profile switches and the auto-switch loop.
    v6s_auto: Mutex<V6sAutoShared>,
    /// The sole owner of the Oyrein configuration HID handle. The frontend
    /// bridge, background monitor and typed auto/manual switches all use it.
    oyrein: Arc<OyreinManager>,
    /// Auto restore origin and a manual-only immediate view for Oyrein. The
    /// manager's manual epoch remains authoritative for original-page writes.
    oyrein_auto: Mutex<ExternalShared>,
    /// Serializes Scyrox V6S HID reads/writes across IPC commands and background loops.
    scyrox_io_lock: Mutex<()>,
    hid_lock: Mutex<()>,
    /// Long-lived interactive HID handle avoids ~220 ms enumeration/handshake
    /// on every autosave. Access is serialized by `hid_lock`.
    hid_session: Mutex<Option<HuanHid>>,
    /// Active interactive HID nesting depth protecting `hid_interactive`.
    hid_interactive_count: Mutex<usize>,
    /// Interactive writes raise this flag so background snapshot scans yield.
    hid_interactive: Arc<AtomicBool>,
    quit: AtomicBool,
    background_started: AtomicBool,
}

impl HubService {
    pub fn open(data_dir: impl Into<PathBuf>, start_background: bool) -> Result<Arc<Self>, String> {
        Self::open_with_oyrein(data_dir, start_background, Arc::new(OyreinManager::production()))
    }

    fn open_with_oyrein(
        data_dir: impl Into<PathBuf>,
        start_background: bool,
        oyrein: Arc<OyreinManager>,
    ) -> Result<Arc<Self>, String> {
        let store = Arc::new(Store::open(data_dir).map_err(|err| err.to_string())?);
        #[allow(unused_mut)]
        let mut settings = store.settings();
        #[cfg(all(not(debug_assertions), not(test)))]
        if settings.demo_mode {
            settings.demo_mode = false;
            let _ = store.update_settings(settings.clone());
        }
        store.ensure_mode_seed(settings.demo_mode)?;
        let backend = BackendState::new(&store, settings.demo_mode);
        let mut initial_runtime = AutoRuntime::default();
        initial_runtime.state = "idle".into();
        initial_runtime.message = AUTO_RUNTIME_IDLE_MESSAGE.into();
        initial_runtime.demo_mode = settings.demo_mode;
        let service = Arc::new(Self {
            store,
            backend: Mutex::new(backend),
            runtime: Mutex::new(initial_runtime),
            scyrox_overview: Mutex::new(ScyroxOverviewCache::default()),
            scyrox_read_inflight: Mutex::new(None),
            v6s_auto: Mutex::new(V6sAutoShared::default()),
            oyrein,
            oyrein_auto: Mutex::new(ExternalShared::default()),
            scyrox_io_lock: Mutex::new(()),
            hid_lock: Mutex::new(()),
            hid_session: Mutex::new(None),
            hid_interactive_count: Mutex::new(0),
            hid_interactive: Arc::new(AtomicBool::new(false)),
            quit: AtomicBool::new(false),
            background_started: AtomicBool::new(false),
        });
        if start_background {
            service.clone().start_background();
        }
        Ok(service)
    }

    pub fn start_background(self: &Arc<Self>) {
        if self
            .background_started
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        let weak = Arc::downgrade(self);
        thread::Builder::new()
            .name("huan-device-monitor".into())
            .spawn(move || huan_monitor_loop(weak))
            .ok();
        let weak = Arc::downgrade(self);
        thread::Builder::new()
            .name("scyrox-v6s-monitor".into())
            .spawn(move || scyrox_monitor_loop(weak))
            .ok();
        let weak = Arc::downgrade(self);
        thread::Builder::new()
            .name("oyrein-monitor".into())
            .spawn(move || oyrein_monitor_loop(weak))
            .ok();
        let weak = Arc::downgrade(self);
        thread::Builder::new()
            .name("huan-auto-switch".into())
            .spawn(move || auto_switch_loop(weak))
            .ok();
    }

    pub fn shutdown(&self) {
        self.quit.store(true, Ordering::SeqCst);
    }

    fn interactive_hid_guard(&self) -> InteractiveHidGuard<'_> {
        InteractiveHidGuard::new(&self.hid_interactive_count, &self.hid_interactive)
    }

    pub fn run_scyrox_write<F, E>(&self, action: F) -> Result<scyrox::V6sWriteOutcome, String>
    where
        F: FnOnce() -> Result<scyrox::V6sWriteOutcome, E>,
        E: std::fmt::Display,
    {
        let _interactive = self.interactive_hid_guard();
        let _io_guard = self
            .scyrox_io_lock
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        let outcome = action().map_err(|error| error.to_string())?;
        self.record_scyrox_write_outcome(&outcome);
        Ok(outcome)
    }

    pub fn cached_scyrox_overview(
        &self,
        expected_device_id: Option<&str>,
    ) -> Option<scyrox::V6sReadOnlyOverview> {
        self.scyrox_overview
            .lock()
            .unwrap()
            .get_matching(expected_device_id)
    }

    fn scyrox_presence(&self) -> ScyroxPresence {
        self.scyrox_overview.lock().unwrap().presence.clone()
    }

    pub fn begin_scyrox_read(&self) -> u64 {
        self.scyrox_overview.lock().unwrap().begin_read()
    }

    pub fn commit_scyrox_read(
        &self,
        started_gen: u64,
        overview: Option<scyrox::V6sReadOnlyOverview>,
    ) -> bool {
        self.scyrox_overview
            .lock()
            .unwrap()
            .commit_read(started_gen, overview, now_iso())
    }

    pub fn remember_scyrox_overview(&self, overview: Option<&scyrox::V6sReadOnlyOverview>) {
        let mut cache = self.scyrox_overview.lock().unwrap();
        match overview {
            Some(value) => {
                cache.commit_authoritative(value.clone(), now_iso());
            }
            None => {
                cache.invalidate();
                cache.mark_absent();
            }
        }
    }

    pub fn record_scyrox_write_outcome(&self, outcome: &scyrox::V6sWriteOutcome) {
        {
            let mut cache = self.scyrox_overview.lock().unwrap();
            cache.record_write_outcome(outcome, now_iso());
        }
        if let Some(overview) = outcome.overview.as_ref() {
            let device_id = scyrox_device_id_for_role(overview.role);
            let active_profile = overview.snapshot.active_profile_index + 1;
            let mut runtime = self.runtime.lock().unwrap();
            if let Some(view) = runtime.devices.iter_mut().find(|view| view.device_id == device_id) {
                view.connected = true;
                view.active_profile = active_profile;
                view.error = None;
                if view.state == "offline" {
                    view.state = "observing".into();
                    view.message = "等待目标应用".into();
                }
            } else {
                runtime.devices.push(DeviceRuntimeView {
                    device_id: device_id.into(),
                    display_name: "赛洛斯 V6S".into(),
                    model_key: scyrox::V6S_MODEL_KEY.into(),
                    connected: true,
                    active_profile,
                    state: "observing".into(),
                    message: "V6S 在线，等待共用自动切换引擎评估".into(),
                    ..DeviceRuntimeView::default()
                });
            }
        }
    }

    pub fn refresh_scyrox_overview(&self) -> ScyroxReadResult {
        self.refresh_scyrox_overview_with(|| {
            let _io_guard = self
                .scyrox_io_lock
                .lock()
                .unwrap_or_else(|err| err.into_inner());
            scyrox::read_v6s_overview(None).map_err(|error| error.to_string())
        })
    }

    fn refresh_scyrox_overview_with<F>(&self, reader: F) -> ScyroxReadResult
    where
        F: FnOnce() -> ScyroxReadResult,
    {
        let existing = {
            let mut inflight = self.scyrox_read_inflight.lock().unwrap();
            if let Some(slot) = inflight.as_ref() {
                Err(Arc::clone(slot))
            } else {
                let slot = ScyroxSingleFlightSlot::new();
                *inflight = Some(Arc::clone(&slot));
                Ok(ScyroxInflightGuard {
                    inflight: &self.scyrox_read_inflight,
                    slot,
                    completed: false,
                })
            }
        };
        let guard = match existing {
            Ok(guard) => guard,
            Err(slot) => return slot.wait(),
        };
        let started_gen = self.begin_scyrox_read();
        let result = reader();
        match &result {
            Ok(overview) => {
                self.commit_scyrox_read(started_gen, overview.clone());
            }
            Err(error) => {
                let mut cache = self.scyrox_overview.lock().unwrap();
                cache.record_read_error(started_gen, error);
            }
        }
        guard.finish(result)
    }

    pub fn data_dir(&self) -> String {
        self.store.root().to_string_lossy().into_owned()
    }

    fn device_info(
        record: &DeviceRecord,
        snapshot: Option<&DeviceSnapshot>,
        error: &Option<String>,
        sleeping: bool,
        software_profile: Option<&(String, u8)>,
    ) -> Option<DeviceInfo> {
        let model = catalog::find_by_key(&record.model_key)?;
        Some(DeviceInfo {
            id: record.id.clone(),
            model_key: record.model_key.clone(),
            model_name: model.name_zh.clone(),
            model_name_en: model.name_en.clone(),
            display_name: record.display_name.clone(),
            demo: record.demo,
            support_level: if !record.demo && !crate::adapter_policy::real_writes_allowed(&record.model_key) {
                "read-only".into()
            } else {
                model.support_level.clone()
            },
            ui_folder: model.ui_folder.clone(),
            capabilities: model.capabilities.clone(),
            connected: snapshot.map(|s| s.connected).unwrap_or(false),
            sleeping,
            connection_label: snapshot
                .map(|s| s.connection_label.clone())
                .unwrap_or_else(|| "未连接".into()),
            firmware: snapshot
                .map(|s| s.firmware.clone())
                .unwrap_or_else(|| "—".into()),
            battery_percent: snapshot.and_then(|s| s.battery_percent),
            charging: snapshot.map(|s| s.charging).unwrap_or(false),
            active_profile: snapshot.map(|s| s.active_profile).unwrap_or(1),
            profile_count: snapshot
                .map(|s| s.profile_count)
                .unwrap_or(model.capabilities.profile_count),
            fallback: record.fallback.clone(),
            default_target: TargetSpec::Keep,
            error: error.clone(),
            active_local_profile_id: software_profile.map(|(id, _)| id.clone()),
        })
    }

    pub fn live_state(&self) -> LiveState {
        let settings = self.store.settings();
        let selected_pref = self.store.selected_device_id();
        let scyrox_presence = self.scyrox_presence();
        let oyrein_snapshot = self.oyrein.snapshot();
        let (mut devices, selected_pref_id, device, device_error) = {
            let backend = self.backend.lock().unwrap();
            let mut devices = Vec::new();
            let mut snapshots: HashMap<String, Option<DeviceSnapshot>> = HashMap::new();
            for item in &backend.devices {
                let snapshot = item.snapshot();
                let software = item
                    .software_session
                    .as_ref()
                    .map(|session| (session.profile_id.clone(), session.workspace_slot));
                if let Some(info) = Self::device_info(
                    &item.record,
                    snapshot.as_ref(),
                    &item.error,
                    item.sleeping,
                    software.as_ref(),
                ) {
                    devices.push(info);
                }
                snapshots.insert(item.record.id.clone(), snapshot);
            }
            let selected_id = selected_pref
                .clone()
                .filter(|id| {
                    backend.find(id).is_some()
                        || (crate::providers::is_registered_external_device_id(id)
                            && scyrox_presence.availability == ScyroxAvailability::Online
                            && scyrox_presence.device_id.as_deref() == Some(id.as_str()))
                })
                .or_else(|| backend.devices.first().map(|d| d.record.id.clone()));
            let selected_snapshot = selected_id
                .as_ref()
                .and_then(|id| snapshots.get(id).cloned().flatten());
            let selected_error = selected_id
                .as_ref()
                .and_then(|id| backend.find(id).and_then(|d| d.error.clone()))
                .or_else(|| {
                    backend
                        .devices
                        .iter()
                        .find(|d| d.record.demo == settings.demo_mode)
                        .and_then(|d| d.error.clone())
                });
            (devices, selected_id, selected_snapshot, selected_error)
        };
        let mut runtime = self.runtime.lock().unwrap().clone();
        if scyrox_presence.availability != ScyroxAvailability::Absent {
            if let Some(expected_id) = scyrox_presence.device_id.as_deref() {
                if !devices.iter().any(|info| info.id == expected_id) {
                    if let Some(view) = runtime.devices.iter().find(|view| view.device_id == expected_id) {
                        let scyrox_overview = self.cached_scyrox_overview(Some(expected_id));
                        devices.push(scyrox::v6s_device_info_from_runtime(view, scyrox_overview.as_ref()));
                    }
                }
            }
        }
        if !settings.demo_mode && oyrein_snapshot.availability != OyreinAvailability::Absent {
            let info = oyrein_device_info(&oyrein_snapshot);
            devices.retain(|device| device.id != info.id);
            devices.push(info);
        }
        let default_targets = self.store.device_default_targets();
        for info in &mut devices {
            info.default_target = default_targets
                .get(&info.id)
                .cloned()
                .unwrap_or(TargetSpec::Keep);
        }
        let oyrein_selection = selected_pref
            .clone()
            .filter(|id| id == OYREIN_DEVICE_ID)
            .filter(|id| devices.iter().any(|device| &device.id == id));
        let selected_id = oyrein_selection.or_else(|| selected_pref_id
            .filter(|id| {
                if id == OYREIN_DEVICE_ID {
                    // Keep the user's choice while the same Oyrein identity is
                    // temporarily unreachable; only physical absence removes
                    // its card and releases the selection.
                    devices.iter().any(|device| &device.id == id)
                } else if crate::providers::is_registered_external_device_id(id) {
                    devices.iter().any(|device| &device.id == id && device.connected)
                } else {
                    devices.iter().any(|device| &device.id == id)
                }
            })
            .or_else(|| {
                devices
                    .iter()
                    .find(|device| !crate::providers::is_registered_external_device_id(&device.id))
                    .map(|device| device.id.clone())
            })
            .or_else(|| devices.first().map(|device| device.id.clone())));
        let connected = devices.iter().any(|d| d.connected);
        runtime.demo_mode = settings.demo_mode;
        runtime.devices.retain(|view| devices.iter().any(|d| d.id == view.device_id));
        for info in &devices {
            if !runtime.devices.iter().any(|view| view.device_id == info.id) {
                runtime.devices.push(default_runtime_view(info));
            }
        }
        if settings.demo_mode {
            runtime.devices.retain(|view| view.device_id != OYREIN_DEVICE_ID);
        } else {
            apply_oyrein_presence_to_runtime(&mut runtime, &oyrein_snapshot);
        }
        mirror_selected(&mut runtime, selected_id.as_deref());
        let mut activity = self.store.activity();
        activity.truncate(40);
        LiveState {
            device,
            runtime,
            activity,
            settings,
            connected,
            device_error,
            devices,
            selected_device_id: selected_id,
            scenes: self.store.scenes(),
            local_profiles: self.store.local_profiles(),
        }
    }

    pub fn bootstrap(&self) -> BootstrapState {
        let live = self.live_state();
        BootstrapState {
            app_version: env!("CARGO_PKG_VERSION").into(),
            data_dir: self.data_dir(),
            device: live.device,
            runtime: live.runtime,
            activity: self.store.activity(),
            rules: self.store.rules(),
            profile_meta: self.store.profile_meta(),
            settings: live.settings,
            backups: self.store.list_backups(),
            connected: live.connected,
            device_error: live.device_error,
            platform: format!("Windows · {}", std::env::consts::ARCH),
            huan_supported: true,
            devices: live.devices,
            selected_device_id: live.selected_device_id,
            scenes: live.scenes,
            local_profiles: live.local_profiles,
            migrated_from_v1: self.store.migrated_from_v1(),
            catalog_version: catalog::OFFICIAL_CATALOG_VERSION.into(),
        }
    }

    pub fn refresh_device(&self) -> Result<LiveState, String> {
        let settings = self.store.settings();
        if !settings.demo_mode {
            // Manual refresh covers every registered provider. Scyrox has its
            // own transport and is not part of the Huan catalog scan.
            self.refresh_scyrox_presence();
            self.refresh_oyrein_presence_with(true);
            let huan_result = self.scan_real(true);
            huan_result?;
        }
        Ok(self.live_state())
    }

    fn refresh_oyrein_presence_with(&self, with_firmware: bool) {
        if self.store.settings().demo_mode {
            return;
        }
        // Never hold the runtime lock while waiting for a HID report.
        let snapshot = self.oyrein.probe(with_firmware);
        let mut runtime = self.runtime.lock().unwrap();
        apply_oyrein_presence_to_runtime(&mut runtime, &snapshot);
    }

    pub fn refresh_oyrein_presence(&self) {
        self.refresh_oyrein_presence_with(false);
    }

    pub fn switch_oyrein_profile_manual_checked(
        &self,
        slot: u8,
        device_id: &str,
    ) -> Result<LiveState, String> {
        if device_id != OYREIN_DEVICE_ID {
            return Err("请求的设备不是由刃 PONG ZERO".into());
        }
        if !(1..=oyrein::OYREIN_PROFILE_COUNT).contains(&slot) {
            return Err("由刃仅支持板载配置 1..3".into());
        }
        if self.store.settings().demo_mode {
            return Err("演示模式下不能操作由刃真实 HID 通道".into());
        }
        match self.oyrein.switch_active(slot, true) {
            Ok(snapshot) => {
                {
                    let mut runtime = self.runtime.lock().unwrap();
                    let existing = runtime
                        .devices
                        .iter()
                        .find(|view| view.device_id == OYREIN_DEVICE_ID)
                        .cloned();
                    let view = oyrein_online_runtime_view(
                        &snapshot,
                        &DeviceRuntimeView::default(),
                        existing.as_ref(),
                    );
                    let mut view = view;
                    view.state = "switched".into();
                    view.message = format!("已手动切换到配置 {slot}");
                    view.target = Some(TargetSpec::Onboard { slot });
                    view.target_label = format!("配置 {slot}");
                    view.matched_rule_id = None;
                    view.candidate_since = None;
                    view.error = None;
                    view.last_switch = Some(LastSwitch {
                        timestamp: now_iso(),
                        process_name: String::new(),
                        profile: slot,
                        rule_id: None,
                        source: "manual".into(),
                        success: true,
                        message: "已通过 Super WLHUB 手动切换由刃板载配置".into(),
                    });
                    let snapshot_view = view.clone();
                    runtime
                        .devices
                        .retain(|view| view.device_id != OYREIN_DEVICE_ID);
                    runtime.devices.push(view);
                    mirror_selected(&mut runtime, self.store.selected_device_id().as_deref());
                    // Preserve the exact manual view for the controller. The
                    // auto loop adopts it without writing and holds it for
                    // the current foreground application.
                    self.oyrein_auto.lock().unwrap().manual_view = Some(snapshot_view);
                }
                {
                    let mut shared = self.oyrein_auto.lock().unwrap();
                    shared.manual_epoch = snapshot.manual_epoch;
                    shared.origin = None;
                }
                log_event(
                    &self.store,
                    "manual",
                    format!("已手动将由刃 PONG ZERO 切换到配置 {slot}"),
                    "写入一次特征报告，收到设备确认；后台继续校验配置",
                    Some(slot),
                    None,
                    "manual",
                );
                Ok(self.live_state())
            }
            Err(error) => {
                let uncertain_view = {
                    let mut runtime = self.runtime.lock().unwrap();
                    let existing = runtime.devices.iter().find(|v| v.device_id == OYREIN_DEVICE_ID).cloned();
                    let mut view = oyrein_online_runtime_view(
                        &self.oyrein.snapshot(),
                        &DeviceRuntimeView::default(),
                        existing.as_ref(),
                    );
                    view.state = "error".into();
                    view.message = format!("手动切换未确认：{error}；未自动重试");
                    view.error = Some(error.to_string());
                    view.candidate_since = None;
                    runtime.devices.retain(|v| v.device_id != OYREIN_DEVICE_ID);
                    runtime.devices.push(view.clone());
                    mirror_selected(&mut runtime, self.store.selected_device_id().as_deref());
                    view
                };
                if matches!(error, oyrein::OyreinError::Unconfirmed(_)) {
                    let epoch = self.oyrein.snapshot().manual_epoch;
                    let mut shared = self.oyrein_auto.lock().unwrap();
                    shared.manual_epoch = shared.manual_epoch.max(epoch);
                    shared.origin = None;
                    // An unconfirmed write may already have changed the mouse.
                    // Adopt the uncertain view as a hold; the slot is last
                    // known, and the next fresh read establishes what happened.
                    shared.manual_view = Some(uncertain_view);
                }
                log_event(
                    &self.store,
                    "error",
                    "切换由刃配置失败",
                    error.to_string(),
                    Some(slot),
                    None,
                    "manual",
                );
                Err(error.to_string())
            }
        }
    }

    pub fn oyrein_snapshot(&self) -> OyreinSnapshot {
        self.oyrein.snapshot()
    }

    pub fn oyrein_interfaces(&self) -> Result<Vec<oyrein::OyreinInterface>, String> {
        self.oyrein.interfaces().map_err(|error| error.to_string())
    }

    /// The embedded original page is the sole interactive owner of the HID
    /// exchange lane while visible. Notify the manager so background
    /// presence probes yield instead of consuming the page's pending reply.
    /// This only toggles lane ownership: the still-mounted iframe keeps its
    /// bridge session/token, so switching to another Hub view and back does
    /// not break the original page's opened device.
    pub fn oyrein_set_page_active(&self, active: bool) {
        if self.store.settings().demo_mode {
            return;
        }
        self.oyrein.set_page_active(active);
        if !active {
            // Immediately refresh once the page yields the lane. If the page
            // was just active this returns the cached snapshot (quiet guard)
            // and the background monitor takes the lane moments later.
            self.refresh_oyrein_presence_with(false);
        }
    }

    /// Native-window visibility reported by the Tauri host. The embedded page
    /// is considered the HID owner only while the window is visible and the
    /// page is on a device/config view. A minimized startup or tray hide must
    /// never leave background presence polling permanently gated.
    pub fn oyrein_set_window_visible(&self, visible: bool) {
        if self.store.settings().demo_mode {
            return;
        }
        // Never probe synchronously here: this is called from native window
        // event handlers on the UI thread. Hiding only withdraws page lane
        // ownership; the bridge token is preserved so the iframe can resume
        // after restore. The background monitor takes the quiet lane on its
        // next tick.
        self.oyrein.set_window_visible(visible);
        if !visible {
            // The JS listener also reports hidden, but the native path must
            // work even if the WebView is throttled and never delivers it.
            self.oyrein.set_page_active(false);
        }
    }

    pub fn oyrein_window_visible(&self) -> bool {
        self.oyrein.is_window_visible()
    }

    /// The embedded SuperOyrein iframe instance is gone (React unmount or
    /// Tauri page reload). Its bridge token must not survive to block a new
    /// page instance's bridge_open. View switches and window hide/show are
    /// deliberately NOT routed here: they keep the same iframe alive and its
    /// token valid.
    pub fn oyrein_reset_page_session(&self) {
        if self.store.settings().demo_mode {
            return;
        }
        self.oyrein.disconnect_bridge();
    }

    #[cfg(test)]
    fn oyrein_page_active_for_test(&self) -> bool {
        self.oyrein.is_page_active()
    }

    pub fn oyrein_bridge_open(&self, id: &str) -> Result<u64, String> {
        if self.store.settings().demo_mode {
            return Err("演示模式下不能打开由刃真实 HID 通道".into());
        }
        self.oyrein.bridge_open(id).map_err(|error| error.to_string())
    }

    pub fn oyrein_bridge_close(&self, token: u64) {
        self.oyrein.bridge_close(token);
    }

    pub fn oyrein_bridge_send(&self, token: u64, report: &[u8]) -> Result<(), String> {
        if self.store.settings().demo_mode {
            return Err("演示模式下不能写由刃真实 HID 通道".into());
        }
        self.oyrein.bridge_send(token, report).map_err(|error| error.to_string())
    }

    pub fn oyrein_bridge_receive(&self, token: u64) -> Result<[u8; 64], String> {
        if self.store.settings().demo_mode {
            return Err("演示模式下不能读取由刃真实 HID 通道".into());
        }
        self.oyrein.bridge_receive(token).map_err(|error| error.to_string())
    }

    fn refresh_scyrox_presence(&self) {
        if self.store.settings().demo_mode {
            return;
        }
        let observed = self.refresh_scyrox_overview();
        let presence = self.scyrox_presence();
        let mut runtime = self.runtime.lock().unwrap();
        apply_scyrox_presence_to_runtime(&mut runtime, &observed, &presence);
    }

    /// Manual V6S profile selection through the same service/runtime/activity
    /// boundary as WLMouse profile switching. `slot` is the user-facing 1..=4.
    pub fn switch_scyrox_profile_manual_checked(&self, slot: u8, device_id: &str) -> Result<LiveState, String> {
        if !(1..=4).contains(&slot) {
            return Err("V6S 配置槽位必须是 1–4".into());
        }
        let overview = match self.cached_scyrox_overview(Some(device_id)) {
            Some(cached) => cached,
            None => self
                .refresh_scyrox_overview()?
                .ok_or_else(|| "未检测到赛洛斯 V6S".to_string())?,
        };
        let expected = scyrox_device_id_for_role(overview.role);
        if device_id != expected {
            return Err(format!("请求的 V6S 设备通道 {device_id} 当前未连接；当前为 {expected}"));
        }
        let pid = match overview.role {
            scyrox::V6sConnectionRole::WiredMouse => scyrox::V6S_WIRED_PID,
            scyrox::V6sConnectionRole::Receiver => scyrox::V6S_RECEIVER_PID,
        };
        self.switch_scyrox_profile_on_pid(slot, pid, expected)
    }

    pub fn switch_device_profile_manual(&self, slot: u8) -> Result<LiveState, String> {
        if !(1..=4).contains(&slot) {
            return Err("V6S 配置槽位必须是 1–4".into());
        }
        let overview = match self.cached_scyrox_overview(None) {
            Some(cached) => cached,
            None => self
                .refresh_scyrox_overview()?
                .ok_or_else(|| "未检测到赛洛斯 V6S".to_string())?,
        };
        let (pid, device_id) = match overview.role {
            scyrox::V6sConnectionRole::WiredMouse => (scyrox::V6S_WIRED_PID, "scyrox-v6s-wired"),
            scyrox::V6sConnectionRole::Receiver => (scyrox::V6S_RECEIVER_PID, "scyrox-v6s-receiver"),
        };
        self.switch_scyrox_profile_on_pid(slot, pid, device_id)
    }

    fn switch_scyrox_profile_on_pid(&self, slot: u8, pid: u16, device_id: &str) -> Result<LiveState, String> {
        let outcome = self.run_scyrox_write(|| scyrox::switch_v6s_profile(pid, slot - 1))?;
        if !outcome.success {
            log_event(&self.store, "error", "切换 V6S 配置失败", outcome.message.clone(), Some(slot), None, "manual");
            return Err(outcome.message);
        }
        {
            let mut runtime = self.runtime.lock().unwrap();
            let view = runtime.devices.iter_mut().find(|view| view.device_id == device_id);
            let view = match view {
                Some(view) => view,
                None => {
                    runtime.devices.push(DeviceRuntimeView {
                        device_id: device_id.into(),
                        display_name: "赛洛斯 V6S".into(),
                        model_key: scyrox::V6S_MODEL_KEY.into(),
                        ..DeviceRuntimeView::default()
                    });
                    runtime.devices.last_mut().unwrap()
                }
            };
            view.connected = true;
            view.active_profile = slot;
            view.state = "switched".into();
            view.message = format!("已手动切换到配置 {slot}");
            view.target = Some(TargetSpec::Onboard { slot });
            view.error = None;
            view.candidate_since = None;
            view.last_switch = Some(LastSwitch {
                timestamp: now_iso(), process_name: String::new(), profile: slot,
                rule_id: None, source: "manual".into(), success: true,
                message: outcome.message.clone(),
            });
            let snapshot_view = view.clone();
            drop(runtime);
            let mut v6s_auto = self.v6s_auto.lock().unwrap();
            v6s_auto.origin = None;
            v6s_auto.manual_epoch = v6s_auto.manual_epoch.wrapping_add(1);
            v6s_auto.manual_view = Some(snapshot_view);
        }
        if outcome.changed {
            log_event(&self.store, "manual", format!("已手动将赛洛斯 V6S 切换到配置 {slot}"), outcome.message, Some(slot), None, "manual");
        }
        Ok(self.live_state())
    }

    pub fn set_demo_mode(&self, enabled: bool) -> Result<LiveState, String> {
        #[cfg(all(not(debug_assertions), not(test)))]
        if enabled {
            return Err("发布版本已禁用演示模式".into());
        }
        let current = self.store.settings();
        if current.demo_mode != enabled {
            let mut next = current.clone();
            next.demo_mode = enabled;
            next.validate()?;
            self.store.update_settings(next)?;
        }
        self.store.ensure_mode_seed(enabled)?;
        if enabled {
            self.oyrein.reset_for_demo();
        }
        *self.backend.lock().unwrap() = BackendState::new(&self.store, enabled);
        let mut runtime = AutoRuntime::default();
        runtime.demo_mode = enabled;
        if enabled {
            runtime.state = "observing".into();
            runtime.message = "演示模式已开启：三台虚拟设备各自按场景目标切换".into();
            *self.runtime.lock().unwrap() = runtime;
            log_event(
                &self.store,
                "device",
                "已开启多设备演示模式",
                "幻 HUAN 8K、影 YING、花•兽 X 已上线；所有写入仅作用于本地虚拟设备",
                None,
                None,
                "manual",
            );
        } else {
            runtime.state = "observing".into();
            runtime.message = "已接入真实设备扫描".into();
            *self.runtime.lock().unwrap() = runtime;
            self.scan_real(true)?;
            self.refresh_oyrein_presence_with(false);
            log_event(
                &self.store,
                "device",
                "已切回真实设备模式",
                "已释放虚拟演示设备并扫描真实 HID 通道",
                None,
                None,
                "manual",
            );
        }
        Ok(self.live_state())
    }

    fn scan_real(&self, force: bool) -> Result<(), String> {
        if self.store.settings().demo_mode {
            return Ok(());
        }
        if !force {
            let backend = self.backend.lock().unwrap();
            if let Some(last) = backend.last_scan {
                let connected = backend
                    .find(DEFAULT_REAL_DEVICE_ID)
                    .is_some_and(|d| d.real_snapshot.is_some() && !d.sleeping);
                let interval = if connected {
                    REAL_CONNECTED_SCAN_INTERVAL
                } else {
                    REAL_DISCONNECTED_SCAN_INTERVAL
                };
                if last.elapsed() < interval {
                    return Ok(());
                }
            }
        }
        let _hid_guard = self.hid_lock.lock().unwrap();
        if self.store.settings().demo_mode {
            return Ok(());
        }
        if !force {
            let backend = self.backend.lock().unwrap();
            if let Some(last) = backend.last_scan {
                let connected = backend
                    .find(DEFAULT_REAL_DEVICE_ID)
                    .is_some_and(|d| d.real_snapshot.is_some() && !d.sleeping);
                let interval = if connected {
                    REAL_CONNECTED_SCAN_INTERVAL
                } else {
                    REAL_DISCONNECTED_SCAN_INTERVAL
                };
                if last.elapsed() < interval {
                    return Ok(());
                }
            }
        }
        let result = {
            let mut session = self.hid_session.lock().unwrap();
            if session.is_none() {
                match HuanHid::open_catalog() {
                    Ok(link) => {
                        *session = Some(link);
                        Ok(())
                    }
                    Err(err) => {
                        *session = None;
                        Err(err)
                    }
                }
            } else {
                Ok(())
            }
            .and_then(|_| {
                session
                    .as_mut()
                    .expect("HID session was opened above")
                    .read_snapshot_interruptible(self.hid_interactive.clone())
            })
            .map_err(|err| {
                if !matches!(err, DeviceError::Interrupted) {
                    *session = None;
                }
                err
            })
        };
        // A retained HID handle may report a generic protocol timeout once the
        // wireless mouse sleeps. Re-enumerate to distinguish "receiver is still
        // present but mouse is asleep" from an actually removed device.
        let result = match result {
            Err(DeviceError::Interrupted) => Err(DeviceError::Interrupted),
            // Discovery may read every official catalog model, but never stores
            // a non-HUAN handle in the cached write session. Mutation paths keep
            // using the HUAN-only `open_best` until each model is verified.
            Err(_) => HuanHid::open_catalog_readonly().and_then(|mut link| {
                link.read_snapshot_interruptible(self.hid_interactive.clone())
            }),
            ok => ok,
        };
        let now = Instant::now();
        let mut backend = self.backend.lock().unwrap();
        backend.last_scan = Some(now);
        let Some(index) = backend
            .devices
            .iter()
            .position(|device| device.record.id == DEFAULT_REAL_DEVICE_ID)
        else {
            return Ok(());
        };
        let previous_snapshot = backend.devices[index].real_snapshot.clone();
        let previous_error = backend.devices[index].error.clone();
        let was_sleeping = backend.devices[index].sleeping;
        let device_name = backend.devices[index].record.display_name.clone();
        match result {
            Err(DeviceError::Interrupted) => return Ok(()),
            Ok(snapshot) => {
                if let Some(model) = catalog::find_by_wired_pid(snapshot.device_pid) {
                    if backend.devices[index].record.model_key != model.key {
                        backend.devices[index].record.model_key = model.key.clone();
                        backend.devices[index].record.display_name = model.display_name();
                    }
                }
                backend.devices[index].real_snapshot = Some(snapshot.clone());
                backend.devices[index].error = None;
                backend.devices[index].sleeping = false;
                drop(backend);
                if previous_snapshot.is_none() || previous_error.is_some() {
                    let _ = self.store.save_connection_backup(DEFAULT_REAL_DEVICE_ID, &snapshot);
                }
                let mode_changed = previous_snapshot
                    .as_ref()
                    .map(|old| {
                        old.connection != snapshot.connection
                            || old.firmware != snapshot.firmware
                            || old.active_profile != snapshot.active_profile
                    })
                    .unwrap_or(true);
                if mode_changed && previous_snapshot.is_none() {
                    log_event(
                        &self.store,
                        "device",
                        format!("已连接{device_name}"),
                        format!(
                            "{} · 固件 {} · 当前配置 {}",
                            snapshot.connection_label, snapshot.firmware, snapshot.active_profile
                        ),
                        Some(snapshot.active_profile),
                        None,
                        "system",
                    );
                } else if previous_error.is_some() {
                    log_event(
                        &self.store,
                        "device",
                        format!("{device_name} 已重新连接"),
                        format!(
                            "{} · 固件 {} · 当前配置 {}",
                            snapshot.connection_label, snapshot.firmware, snapshot.active_profile
                        ),
                        Some(snapshot.active_profile),
                        None,
                        "system",
                    );
                }
            }
            Err(err) => {
                let message = err.to_string();
                let went_to_sleep =
                    previous_snapshot.is_some() && is_sleep_error(&message);
                if went_to_sleep {
                    backend.devices[index].sleeping = true;
                    backend.devices[index].error = Some("设备睡眠中，移动鼠标即可唤醒".into());
                } else {
                    backend.devices[index].real_snapshot = None;
                    backend.devices[index].sleeping = false;
                    backend.devices[index].error = Some(message.clone());
                }
                drop(backend);
                if went_to_sleep {
                    if !was_sleeping {
                        log_event(
                            &self.store,
                            "device",
                            format!("{device_name} 进入睡眠"),
                            "已保留最后读取状态，移动鼠标唤醒后自动刷新",
                            previous_snapshot.as_ref().map(|s| s.active_profile),
                            None,
                            "system",
                        );
                    }
                } else if previous_snapshot.is_some()
                    || previous_error.as_deref() != Some(message.as_str())
                {
                    log_event(
                        &self.store,
                        if previous_snapshot.is_some() {
                            "error"
                        } else {
                            "device"
                        },
                        if previous_snapshot.is_some() {
                            format!("{device_name} 连接已断开")
                        } else {
                            "等待万灵设备".into()
                        },
                        message,
                        None,
                        None,
                        "system",
                    );
                }
            }
        }
        Ok(())
    }

    fn current_effective_app(&self) -> Option<ForegroundApp> {
        let settings = self.store.settings();
        if settings.demo_mode {
            if let Some(app) = self
                .backend
                .lock()
                .unwrap()
                .demo_foreground_override
                .clone()
            {
                return Some(app);
            }
        }
        foreground::get_foreground_app()
    }

    fn reject_oyrein_target(&self, requested: Option<&str>) -> Result<(), String> {
        let id = requested.map(str::to_string).or_else(|| self.store.selected_device_id());
        if id.as_deref() == Some(OYREIN_DEVICE_ID) {
            return Err("由刃 PONG ZERO 不由万灵 HID 命令写入；请使用由刃原站面板或板载档位规则".into());
        }
        Ok(())
    }

    fn resolve_device_id(&self, requested: Option<&str>) -> Result<String, String> {
        let backend = self.backend.lock().unwrap();
        if let Some(id) = requested {
            if id == OYREIN_DEVICE_ID {
                return Err("由刃 PONG ZERO 不由万灵 HID 命令管理".into());
            }
            return backend
                .find(id)
                .map(|device| device.record.id.clone())
                .ok_or_else(|| "找不到指定的当前模式设备".to_string());
        }
        let selected = self.store.selected_device_id();
        if let Some(id) = selected.as_deref() {
            if id.starts_with("scyrox-") || id == OYREIN_DEVICE_ID {
                return Err("当前选中设备由独立驱动管理，请切换到万灵设备后再操作".to_string());
            }
        }
        if let Some(id) = selected.filter(|id| backend.find(id).is_some()) {
            return Ok(id);
        }
        backend
            .devices
            .first()
            .map(|device| device.record.id.clone())
            .ok_or_else(|| "当前没有可用设备".to_string())
    }

    fn record_for(&self, device_id: &str) -> Result<DeviceRecord, String> {
        if device_id == OYREIN_DEVICE_ID {
            return Err("由刃 PONG ZERO 由独立驱动管理；配置读写通过原站界面完成".into());
        }
        self.backend
            .lock()
            .unwrap()
            .find(device_id)
            .map(|device| device.record.clone())
            .ok_or_else(|| "找不到指定设备".to_string())
    }

    fn model_and_channel(&self, device_id: &str) -> Result<(String, String, bool, String), String> {
        let backend = self.backend.lock().unwrap();
        let device = backend
            .find(device_id)
            .ok_or_else(|| "找不到指定设备".to_string())?;
        let channel = if device.record.demo {
            "demo".to_string()
        } else {
            device
                .real_snapshot
                .as_ref()
                .map(|snapshot| {
                    if snapshot.connection == "receiver" {
                        "receiver".to_string()
                    } else {
                        "wired".to_string()
                    }
                })
                .unwrap_or_else(|| {
                    device
                        .record
                        .preferred_channel
                        .clone()
                        .unwrap_or_else(|| "wired".into())
                })
        };
        Ok((
            device.record.model_key.clone(),
            channel,
            device.record.demo,
            device.record.display_name.clone(),
        ))
    }

    /// Restore the full snapshot captured before the first local software
    /// profile was applied. Also used before manual/online edits and when the
    /// foreground application leaves local-profile mode.
    fn restore_software_baseline_if_needed(&self, device_id: &str) -> Result<bool, String> {
        let session = {
            let backend = self.backend.lock().unwrap();
            backend
                .find(device_id)
                .and_then(|device| device.software_session.clone())
        };
        let Some(session) = session else {
            return Ok(false);
        };
        let record = self.record_for(device_id)?;
        let model = catalog::find_by_key(&record.model_key)
            .ok_or_else(|| "设备型号不在官方目录中".to_string())?;
        let channel = self
            .model_and_channel(device_id)
            .map(|(_, channel, _, _)| channel)
            .unwrap_or_else(|_| "wired".into());
        if record.demo {
            let mut backend = self.backend.lock().unwrap();
            let device = backend
                .find_mut(device_id)
                .ok_or_else(|| "找不到指定设备".to_string())?;
            device
                .mock
                .as_mut()
                .ok_or_else(|| "虚拟设备不可用".to_string())?
                .replace_snapshot(session.baseline.clone())?;
            device.software_session = None;
            device.auto_origin_profile = None;
            drop(backend);
            let _ = self.store.clear_software_session(device_id);
            log_event(
                &self.store,
                "auto-switch",
                format!("已恢复 {} 的原始板载配置", record.display_name),
                format!(
                    "退出本地软件配置，恢复首次应用前的完整快照（活动配置 {}）",
                    session.baseline.active_profile
                ),
                Some(session.baseline.active_profile),
                None,
                "auto",
            );
            return Ok(true);
        }

        let result = (|| -> Result<DeviceSnapshot, String> {
            let _interactive = self.interactive_hid_guard();
            let _hid_guard = self.hid_lock.lock().unwrap();
            let mut link = HuanHid::open_catalog().map_err(|err| err.to_string())?;
            let current = link.read_snapshot().map_err(|err| err.to_string())?;
            for mut target in session.baseline.profiles.clone() {
                catalog::validate_profile_for_model(model, &mut target, &channel)?;
                let old = current
                    .profiles
                    .iter()
                    .find(|profile| profile.id == target.id)
                    .cloned()
                    .ok_or_else(|| "当前设备配置不完整".to_string())?;
                if old.semantically_equal(&target) {
                    continue;
                }
                link.write_profile_diff(&old, &target)
                    .map_err(|err| format!("恢复原始配置 {} 失败：{err}", target.id))?;
                sleep(Duration::from_millis(180));
                let (actual, _) = link
                    .read_profile_only(target.id)
                    .map_err(|err| format!("恢复原始配置 {} 后回读失败：{err}", target.id))?;
                let mismatches = changed_fields(&target, &actual);
                if !mismatches.is_empty() {
                    return Err(format!(
                        "恢复原始配置 {} 后回读不一致：{}",
                        target.id,
                        mismatches.join("、")
                    ));
                }
            }
            link.switch_profile(session.baseline.active_profile)
                .map_err(|err| format!("恢复原始活动配置失败：{err}"))?;
            sleep(Duration::from_millis(200));
            link.read_snapshot().map_err(|err| err.to_string())
        })();
        match result {
            Ok(restored) => {
                {
                    let mut backend = self.backend.lock().unwrap();
                    if let Some(device) = backend.find_mut(device_id) {
                        device.real_snapshot = Some(restored.clone());
                        device.error = None;
                        device.software_session = None;
                        device.auto_origin_profile = None;
                    }
                    backend.last_scan = Some(Instant::now());
                }
                self.store.clear_software_session(device_id)?;
                self.store.set_auto_origin(device_id, None)?;
                log_event(
                    &self.store,
                    "auto-switch",
                    format!("已恢复 {} 的原始板载配置", record.display_name),
                    format!(
                        "退出本地软件配置，恢复首次应用前的完整快照（活动配置 {}）",
                        session.baseline.active_profile
                    ),
                    Some(session.baseline.active_profile),
                    None,
                    "auto",
                );
                Ok(true)
            }
            Err(err) => {
                let message = format!("恢复 {} 原始板载配置未完成：{err}", record.display_name);
                log_event(
                    &self.store,
                    "error",
                    "恢复原始板载配置失败",
                    message.clone(),
                    None,
                    None,
                    "auto",
                );
                Err(message)
            }
        }
    }

    /// Leave a temporary automatic override. This never applies a fallback
    /// profile: it restores the selection captured before automation acted.
    fn restore_auto_override(
        &self,
        device_id: &str,
        app: Option<&ForegroundApp>,
        reason: &str,
    ) -> Result<Option<LastSwitch>, String> {
        let record = self.record_for(device_id)?;
        let (software_session, origin) = {
            let backend = self.backend.lock().unwrap();
            let device = backend
                .find(device_id)
                .ok_or_else(|| "找不到指定设备".to_string())?;
            (device.software_session.is_some(), device.auto_origin_profile)
        };
        if !software_session && origin.is_none() {
            return Ok(None);
        }
        if software_session {
            self.restore_software_baseline_if_needed(device_id)?;
        } else if let Some(slot) = origin {
            let active = {
                let backend = self.backend.lock().unwrap();
                backend
                    .find(device_id)
                    .and_then(|device| device.snapshot())
                    .map(|snapshot| snapshot.active_profile)
            };
            if active == Some(slot) {
                {
                    let mut backend = self.backend.lock().unwrap();
                    if let Some(device) = backend.find_mut(device_id) {
                        device.auto_origin_profile = None;
                    }
                }
                if !record.demo {
                    self.store.set_auto_origin(device_id, None)?;
                }
                return Ok(None);
            }
            self.perform_switch(
                slot,
                device_id,
                None,
                app.cloned(),
                "restore",
            )?;
        }
        let profile = {
            let backend = self.backend.lock().unwrap();
            backend
                .find(device_id)
                .and_then(|device| device.snapshot())
                .map(|snapshot| snapshot.active_profile)
                .unwrap_or(origin.unwrap_or(1))
        };
        let process_name = app
            .map(|item| item.process_name.clone())
            .unwrap_or_else(|| "当前前台".into());
        let message = format!(
            "{} {}，{} 已恢复原选择配置 {profile}",
            process_name, reason, record.display_name
        );
        Ok(Some(LastSwitch {
            timestamp: now_iso(),
            process_name,
            profile,
            rule_id: None,
            source: "auto".into(),
            success: true,
            message,
        }))
    }

    fn perform_switch(
        &self,
        profile: u8,
        device_id: &str,
        rule_id: Option<String>,
        app: Option<ForegroundApp>,
        source: &str,
    ) -> Result<(), String> {
        // A manual or automatic profile switch must preempt a long-running,
        // read-only receiver preview. Otherwise the preview keeps `hid_lock`
        // while the UI already shows the switch request as pending.
        let _interactive = self.interactive_hid_guard();
        let record = self.record_for(device_id)?;
        ensure_real_device_writable(&record)?;
        let model = catalog::find_by_key(&record.model_key)
            .ok_or_else(|| "设备型号不在官方目录中".to_string())?;
        if !(1..=model.capabilities.profile_count).contains(&profile) {
            return Err(format!(
                "{} 仅支持 1..={} 号板载配置",
                record.display_name, model.capabilities.profile_count
            ));
        }
        // Leaving local-profile mode always restores the untouched board state first.
        self.restore_software_baseline_if_needed(device_id)?;
        let before_profile = {
            let backend = self.backend.lock().unwrap();
            backend
                .find(device_id)
                .and_then(|device| device.snapshot())
                .map(|snapshot| snapshot.active_profile)
                .unwrap_or(profile)
        };
        let demo = self.store.settings().demo_mode;
        if demo {
            let mut backend = self.backend.lock().unwrap();
            let device = backend
                .find_mut(device_id)
                .ok_or_else(|| "找不到指定设备".to_string())?;
            device
                .mock
                .as_mut()
                .ok_or_else(|| "虚拟设备不可用".to_string())?
                .switch(profile)?;
        } else {
            let _hid_guard = self.hid_lock.lock().unwrap();
            let mut session = self.hid_session.lock().unwrap();
            if session.is_none() {
                *session = Some(HuanHid::open_catalog().map_err(|err| err.to_string())?);
            }
            if let Err(err) = session.as_mut().expect("HID session opened above").switch_profile(profile) {
                *session = None;
                return Err(err.to_string());
            }
            drop(session);
            let mut backend = self.backend.lock().unwrap();
            if let Some(device) = backend.find_mut(device_id) {
                if let Some(snapshot) = device.real_snapshot.as_mut() {
                    snapshot.active_profile = profile;
                    snapshot.read_at = now_iso();
                    snapshot.connected = true;
                }
                device.error = None;
            }
            backend.last_scan = Some(Instant::now());
        }
        let has_device_default = !self
            .store
            .device_default_target(device_id)
            .is_keep();
        let persisted_origin = {
            let mut backend = self.backend.lock().unwrap();
            let device = backend
                .find_mut(device_id)
                .ok_or_else(|| "找不到指定设备".to_string())?;
            if source == "auto" && !has_device_default {
                let origin = device.auto_origin_profile.or(Some(before_profile));
                // Returning to the original onboard slot needs no future restore.
                device.auto_origin_profile = if device.software_session.is_none()
                    && origin == Some(profile)
                {
                    None
                } else {
                    origin
                };
            } else {
                // A user default replaces the temporary-origin flow. A manual
                // selection also becomes the new baseline, and an explicit
                // restore has just consumed the previous temporary origin.
                device.auto_origin_profile = None;
            }
            device.auto_origin_profile
        };
        if !demo {
            self.store.set_auto_origin(device_id, persisted_origin)?;
        }
        let process_name = app.as_ref().map(|item| item.process_name.clone());
        let detail = match (&app, &rule_id, source) {
            (Some(app), Some(rule), "auto") => {
                format!("{} 命中场景 {rule}（{}）", app.process_name, app.window_title)
            }
            (Some(app), None, "auto") => {
                format!("{} 未命中场景，使用设备默认配置", app.process_name)
            }
            (Some(app), _, "manual") => {
                if has_device_default {
                    format!(
                        "当前前台：{}（手动选择，本次前台期间保持；切换应用后按默认配置恢复）",
                        app.process_name
                    )
                } else {
                    format!(
                        "当前前台：{}（手动选择，成为本设备新的原选择配置，离开应用后仍保持）",
                        app.process_name
                    )
                }
            }
            (Some(app), _, "restore") => {
                format!("{} 已不是自动切换目标，立即恢复原选择配置 {profile}", app.process_name)
            }
            (_, _, "restore") => format!("已离开目标应用，立即恢复原选择配置 {profile}"),
            _ => "手动切换配置".into(),
        };
        log_event(
            &self.store,
            "auto-switch",
            if source == "restore" {
                format!("退出目标应用 · {} → 恢复原配置 {profile}", record.display_name)
            } else if source == "auto" {
                if rule_id.is_none() && has_device_default {
                    format!("自动切换 · {} → 默认配置 {profile}", record.display_name)
                } else {
                    format!("自动切换 · {} → 配置 {profile}", record.display_name)
                }
            } else {
                format!("手动切换 · {} → 配置 {profile}", record.display_name)
            },
            detail,
            Some(profile),
            process_name,
            if source == "restore" { "auto" } else { source },
        );
        Ok(())
    }

    pub fn switch_profile_manual(
        &self,
        profile: u8,
        device_id: Option<&str>,
    ) -> Result<LiveState, String> {
        let id = self.resolve_device_id(device_id)?;
        let app = self.current_effective_app();
        self.perform_switch(profile, &id, None, app.clone(), "manual")?;
        let process_key = app
            .as_ref()
            .map(|item| item.process_name.to_lowercase())
            .filter(|name| !name.is_empty());
        {
            let mut backend = self.backend.lock().unwrap();
            if let Some(device) = backend.find_mut(&id) {
                device.manual_suppressed_process = process_key.clone();
            }
        }
        let record = self.record_for(&id)?;
        let info_snapshot = self
            .backend
            .lock()
            .unwrap()
            .find(&id)
            .and_then(|device| device.snapshot());
        let stamp = now_iso();
        let message = format!(
            "已手动将 {} 切换到配置 {profile}；仅该设备保持，切换前台应用后恢复自动",
            record.display_name
        );
        let last = LastSwitch {
            timestamp: stamp,
            process_name: app
                .as_ref()
                .map(|item| item.process_name.clone())
                .unwrap_or_default(),
            profile,
            rule_id: None,
            source: "manual".into(),
            success: true,
            message: message.clone(),
        };
        {
            let mut runtime = self.runtime.lock().unwrap();
            runtime.current_app = app;
            let view = ensure_view(&mut runtime, &record, info_snapshot.as_ref());
            view.state = "manual_hold".into();
            view.message = message;
            view.target = Some(TargetSpec::Onboard { slot: profile });
            view.target_label = format!("配置 {profile}");
            view.candidate_since = None;
            view.suppressed_process = process_key;
            view.last_switch = Some(last);
            view.active_profile = profile;
            mirror_selected(&mut runtime, Some(&id));
        }
        Ok(self.live_state())
    }

    pub fn apply_profile(
        &self,
        mut draft: ProfileSettings,
        device_id: Option<&str>,
    ) -> Result<LiveState, String> {
        self.reject_oyrein_target(device_id)?;
        let id = self.resolve_device_id(device_id)?;
        let record = self.record_for(&id)?;
        ensure_real_device_writable(&record)?;
        let (model_key, channel, demo, _) = self.model_and_channel(&id)?;
        let model = catalog::find_by_key(&model_key)
            .ok_or_else(|| "设备型号不在官方目录中".to_string())?;
        catalog::validate_profile_for_model(model, &mut draft, &channel)?;
        validate_mode_prerequisite(&draft)?;
        self.restore_software_baseline_if_needed(&id)?;
        if demo {
            self.apply_demo_profile(&id, draft)
        } else {
            self.apply_real_profile(&id, draft)
        }
    }

    /// Rename one onboard profile slot. This is deliberately separate from
    /// `apply_profile` so old v1 backups (which never captured the board name)
    /// cannot rename a profile when restored.
    pub fn rename_profile(
        &self,
        device_id: Option<&str>,
        profile: u8,
        name: String,
    ) -> Result<LiveState, String> {
        let id = self.resolve_device_id(device_id)?;
        let name = name.trim().to_string();
        encode_profile_name_gbk(&name)?;
        let record = self.record_for(&id)?;
        ensure_real_device_writable(&record)?;
        let model = catalog::find_by_key(&record.model_key)
            .ok_or_else(|| "设备型号不在官方目录中".to_string())?;
        if !(1..=model.capabilities.profile_count).contains(&profile) {
            return Err(format!("{} 不存在配置槽位 {profile}", record.display_name));
        }
        if record.demo {
            let (before, display_name) = {
                let backend = self.backend.lock().unwrap();
                let device = backend
                    .find(&id)
                    .ok_or_else(|| "找不到指定设备".to_string())?;
                (
                    device
                        .snapshot()
                        .ok_or_else(|| "演示设备不可用".to_string())?,
                    device.record.display_name.clone(),
                )
            };
            let backup = self.store.create_backup_for(
                Some(&id),
                &before,
                "重命名板载配置前自动备份",
            )?;
            let mut backend = self.backend.lock().unwrap();
            let device = backend
                .find_mut(&id)
                .ok_or_else(|| "找不到指定设备".to_string())?;
            device
                .mock
                .as_mut()
                .ok_or_else(|| "虚拟设备不可用".to_string())?
                .rename_profile(profile, &name)?;
            drop(backend);
            log_event(
                &self.store,
                "settings",
                format!("已重命名板载配置 {profile}（{display_name}）"),
                format!("新名称：“{name}” · 修改前备份 {}", backup.id),
                Some(profile),
                None,
                "manual",
            );
            return Ok(self.live_state());
        }
        let display_name = record.display_name.clone();
        let result = (|| -> Result<(), String> {
            let _hid_guard = self.hid_lock.lock().unwrap();
            let mut link = HuanHid::open_catalog().map_err(|err| err.to_string())?;
            let before = link.read_snapshot().map_err(|err| err.to_string())?;
            let backup = self.store.create_backup_for(
                Some(&id),
                &before,
                "重命名板载配置前自动备份",
            )?;
            link.write_profile_name(profile, &name)
                .map_err(|err| format!("写入板载配置名失败：{err}"))?;
            sleep(Duration::from_millis(180));
            let actual = link
                .read_profile_name(profile)
                .map_err(|err| format!("重命名后回读名称失败：{err}"))?;
            if actual.trim() != name {
                return Err(format!(
                    "重命名后回读不一致：期望“{name}”，设备返回“{actual}”；修改前备份 {}",
                    backup.id
                ));
            }
            let mut updated = before;
            if let Some(slot) = updated.profiles.iter_mut().find(|item| item.id == profile) {
                slot.device_name = actual;
            }
            updated.read_at = now_iso();
            {
                let mut backend = self.backend.lock().unwrap();
                if let Some(device) = backend.find_mut(&id) {
                    device.real_snapshot = Some(updated);
                    device.error = None;
                }
                backend.last_scan = Some(Instant::now());
            }
            log_event(
                &self.store,
                "settings",
                format!("已重命名板载配置 {profile}（{display_name}）"),
                format!("新名称：“{name}”并回读校验通过 · 修改前备份 {}", backup.id),
                Some(profile),
                None,
                "manual",
            );
            Ok(())
        })();
        result.map_err(|err| {
            log_event(
                &self.store,
                "error",
                format!("重命名板载配置 {profile} 未完成（{display_name}）"),
                err.clone(),
                Some(profile),
                None,
                "manual",
            );
            err
        })?;
        Ok(self.live_state())
    }

    /// Reset one onboard profile to firmware defaults. Full pre-change backup
    /// is mandatory and the resulting profile is read back from hardware.
    pub fn reset_profile(
        &self,
        device_id: Option<&str>,
        profile: u8,
    ) -> Result<LiveState, String> {
        let id = self.resolve_device_id(device_id)?;
        let record = self.record_for(&id)?;
        ensure_real_device_writable(&record)?;
        let model = catalog::find_by_key(&record.model_key)
            .ok_or_else(|| "设备型号不在官方目录中".to_string())?;
        if !(1..=model.capabilities.profile_count).contains(&profile) {
            return Err(format!("{} 不存在配置槽位 {profile}", record.display_name));
        }
        // Resetting a slot while a local software profile owns the workspace
        // would make its saved baseline ambiguous; restore the baseline first.
        if self
            .backend
            .lock()
            .unwrap()
            .find(&id)
            .and_then(|device| device.software_session.as_ref())
            .is_some()
        {
            self.restore_software_baseline_if_needed(&id)?;
        }
        if record.demo {
            let before = self
                .backend
                .lock()
                .unwrap()
                .find(&id)
                .and_then(|device| device.snapshot())
                .ok_or_else(|| "演示设备不可用".to_string())?;
            let backup = self.store.create_backup_for(
                Some(&id),
                &before,
                "恢复板载配置默认值前自动备份",
            )?;
            let mut backend = self.backend.lock().unwrap();
            let device = backend
                .find_mut(&id)
                .ok_or_else(|| "找不到指定设备".to_string())?;
            device
                .mock
                .as_mut()
                .ok_or_else(|| "虚拟设备不可用".to_string())?
                .reset_profile(profile)?;
            drop(backend);
            log_event(
                &self.store,
                "settings",
                format!("已恢复板载配置 {profile} 默认值（{} · 演示设备）", record.display_name),
                format!("恢复前备份 {}", backup.id),
                Some(profile),
                None,
                "manual",
            );
            return Ok(self.live_state());
        }
        let display_name = record.display_name.clone();
        let result = (|| -> Result<(), String> {
            let _hid_guard = self.hid_lock.lock().unwrap();
            let mut link = HuanHid::open_catalog().map_err(|err| err.to_string())?;
            let before = link.read_snapshot().map_err(|err| err.to_string())?;
            let backup = self.store.create_backup_for(
                Some(&id),
                &before,
                "恢复板载配置默认值前自动备份",
            )?;
            link.reset_profile(profile)
                .map_err(|err| format!("设备拒绝恢复配置 {profile} 默认值：{err}"))?;
            sleep(Duration::from_millis(250));
            let (actual, warnings) = link
                .read_profile_only(profile)
                .map_err(|err| format!("恢复默认值后回读配置 {profile} 失败：{err}"))?;
            let mut updated = before;
            updated.profiles[(profile - 1) as usize] = actual;
            updated.read_at = now_iso();
            updated.warnings = warnings;
            {
                let mut backend = self.backend.lock().unwrap();
                if let Some(device) = backend.find_mut(&id) {
                    device.real_snapshot = Some(updated);
                    device.error = None;
                }
                backend.last_scan = Some(Instant::now());
            }
            log_event(
                &self.store,
                "settings",
                format!("已恢复板载配置 {profile} 默认值（{display_name}）"),
                format!("设备默认值已回读确认 · 恢复前备份 {}", backup.id),
                Some(profile),
                None,
                "manual",
            );
            Ok(())
        })();
        result.map_err(|err| {
            log_event(
                &self.store,
                "error",
                format!("恢复板载配置 {profile} 默认值未完成（{display_name}）"),
                err.clone(),
                Some(profile),
                None,
                "manual",
            );
            err
        })?;
        Ok(self.live_state())
    }

    fn apply_demo_profile(&self, device_id: &str, draft: ProfileSettings) -> Result<LiveState, String> {
        let id = draft.id;
        let (before, old, display_name) = {
            let backend = self.backend.lock().unwrap();
            let device = backend
                .find(device_id)
                .ok_or_else(|| "找不到指定演示设备".to_string())?;
            let mock = device
                .mock
                .as_ref()
                .ok_or_else(|| "虚拟设备不可用".to_string())?;
            let before = mock.snapshot();
            let old = before
                .profiles
                .iter()
                .find(|profile| profile.id == id)
                .cloned()
                .ok_or_else(|| "找不到目标配置".to_string())?;
            (before, old, device.record.display_name.clone())
        };
        if old.semantically_equal(&draft) {
            return Ok(self.live_state());
        }
        let backup = self.store.create_backup_for(
            Some(device_id),
            &before,
            "演示设备应用配置前自动备份",
        )?;
        let changed = changed_fields(&old, &draft);
        {
            let mut backend = self.backend.lock().unwrap();
            let device = backend
                .find_mut(device_id)
                .ok_or_else(|| "找不到指定演示设备".to_string())?;
            device
                .mock
                .as_mut()
                .ok_or_else(|| "虚拟设备不可用".to_string())?
                .apply(draft)?;
        }
        log_event(
            &self.store,
            "settings",
            format!("已应用配置 {id}（{display_name} · 演示设备）"),
            format!(
                "修改项：{} · 写入前备份 {}",
                changed.join("、"),
                backup.id
            ),
            Some(id),
            None,
            "manual",
        );
        Ok(self.live_state())
    }

    fn apply_real_profile(&self, device_id: &str, draft: ProfileSettings) -> Result<LiveState, String> {
        let record = self.record_for(device_id)?;
        ensure_real_device_writable(&record)?;
        let id = draft.id;
        let cached = {
            let backend = self.backend.lock().unwrap();
            backend
                .find(device_id)
                .and_then(|device| device.real_snapshot.clone())
        };
        if let Some(before) = cached {
            if let Some(old) = before.profiles.iter().find(|profile| profile.id == id).cloned() {
                if old.semantically_equal(&draft) {
                    return Ok(self.live_state());
                }
                // Interactive single-field changes use an immediate write and
                // changed-field-only readback. Multi-command button mapping
                // edits retain the full verification transaction below.
                if old.buttons == draft.buttons && old.beast_x_v2 == draft.beast_x_v2 {
                    return self.apply_real_profile_fast(device_id, before, old, draft);
                }
            }
        }
        let result = (|| -> Result<DeviceSnapshot, String> {
            let _hid_guard = self.hid_lock.lock().unwrap();
            let mut link = HuanHid::open_catalog().map_err(|err| err.to_string())?;
            let before = link.read_snapshot().map_err(|err| err.to_string())?;
            if before.demo {
                return Err("当前连接的不是真实设备".into());
            }
            let model = catalog::find_by_key(&record.model_key)
                .ok_or_else(|| "设备型号不在官方目录中".to_string())?;
            let old = before
                .profiles
                .iter()
                .find(|profile| profile.id == id)
                .cloned()
                .ok_or_else(|| "找不到目标配置".to_string())?;
            if old.semantically_equal(&draft) {
                let mut backend = self.backend.lock().unwrap();
                if let Some(device) = backend.find_mut(device_id) {
                    device.real_snapshot = Some(before.clone());
                    device.error = None;
                }
                return Ok(before);
            }
            let backup = self
                .store
                .create_backup_for(Some(device_id), &before, "应用配置前自动备份")?;
            let changed = changed_fields(&old, &draft);
            if let Err(err) = link.write_profile_diff(&old, &draft) {
                sleep(Duration::from_millis(220));
                if let Ok(fresh) = link.read_snapshot() {
                    let mut backend = self.backend.lock().unwrap();
                    if let Some(device) = backend.find_mut(device_id) {
                        device.real_snapshot = Some(fresh);
                    }
                }
                log_event(
                    &self.store,
                    "error",
                    format!("写入配置 {id} 未完成（{}）", record.display_name),
                    format!("{err}；写入前备份：{}", backup.id),
                    Some(id),
                    None,
                    "manual",
                );
                return Err(format!(
                    "写入配置 {id} 未完成：{err}。已保留写入前备份 {}，请刷新设备状态后核对",
                    backup.id
                ));
            }
            sleep(Duration::from_millis(220));
            let (actual, warnings) = link
                .read_profile_only(id)
                .map_err(|err| format!("写入后回读失败：{err}"))?;
            let mismatches = changed_fields(&draft, &actual);
            if !mismatches.is_empty() {
                let message = format!(
                    "写入配置 {id} 后回读不一致：{}。可用备份 {} 恢复",
                    mismatches.join("、"),
                    backup.id
                );
                log_event(
                    &self.store,
                    "error",
                    format!("配置 {id} 回读校验失败（{}）", record.display_name),
                    message.clone(),
                    Some(id),
                    None,
                    "manual",
                );
                return Err(message);
            }
            let mut updated = before;
            updated.profiles[(id - 1) as usize] = actual;
            updated.read_at = now_iso();
            updated.warnings = warnings;
            {
                let mut backend = self.backend.lock().unwrap();
                if let Some(device) = backend.find_mut(device_id) {
                    device.real_snapshot = Some(updated.clone());
                    device.error = None;
                }
                backend.last_scan = Some(Instant::now());
            }
            log_event(
                &self.store,
                "settings",
                format!("已保存并校验配置 {id}（{}）", record.display_name),
                format!(
                    "修改项：{} · 写入前备份 {}",
                    changed.join("、"),
                    backup.id
                ),
                Some(id),
                None,
                "manual",
            );
            let _ = model;
            Ok(updated)
        })();
        result.map(|_| self.live_state())
    }

    fn apply_real_profile_fast(
        &self,
        device_id: &str,
        before: DeviceSnapshot,
        old: ProfileSettings,
        draft: ProfileSettings,
    ) -> Result<LiveState, String> {
        let record = self.record_for(device_id)?;
        ensure_real_device_writable(&record)?;
        let id = draft.id;
        let started = Instant::now();
        if before.demo {
            return Err("当前连接的不是真实设备".into());
        }
        let backup = self
            .store
            .create_backup_for(Some(device_id), &before, "应用配置前自动备份")?;
        let changed = changed_fields(&old, &draft);
        let detail_suffix = format!("写入前备份 {}", backup.id);
        let write_result = {
            let _interactive = self.interactive_hid_guard();
            let _hid_guard = self.hid_lock.lock().unwrap();
            let mut session = self.hid_session.lock().unwrap();
            if session.is_none() {
                *session = Some(HuanHid::open_catalog().map_err(|err| err.to_string())?);
            }
            let result = session
                .as_mut()
                .expect("HID session was opened above")
                .write_profile_diff_fast_verified(&old, &draft);
            if result.is_err() {
                // A stale/disconnected handle is discarded; the next attempt
                // or background refresh will re-enumerate a fresh device.
                *session = None;
            }
            result
        };
        let actual = match write_result {
            Ok(actual) => actual,
            Err(err) => {
                let message = format!("写入配置 {id} 未完成：{err}。已保留写入前备份 {}", backup.id);
                log_event(
                    &self.store,
                    "error",
                    format!("写入配置 {id} 未完成（{}）", record.display_name),
                    format!("{err}；{detail_suffix}"),
                    Some(id),
                    None,
                    "manual",
                );
                return Err(message);
            }
        };
        let mismatches = changed_fields(&draft, &actual);
        if !mismatches.is_empty() {
            let message = format!(
                "写入配置 {id} 后快速回读不一致：{}。可用备份 {} 恢复",
                mismatches.join("、"),
                backup.id
            );
            log_event(
                &self.store,
                "error",
                format!("配置 {id} 回读校验失败（{}）", record.display_name),
                message.clone(),
                Some(id),
                None,
                "manual",
            );
            return Err(message);
        }
        let mut updated = before;
        updated.profiles[(id - 1) as usize] = actual;
        updated.read_at = now_iso();
        let elapsed = started.elapsed().as_millis();
        {
            let mut backend = self.backend.lock().unwrap();
            if let Some(device) = backend.find_mut(device_id) {
                device.real_snapshot = Some(updated);
                device.error = None;
            }
            backend.last_scan = Some(Instant::now());
        }
        log_event(
            &self.store,
            "settings",
            format!("已保存并校验配置 {id}（{}）", record.display_name),
            format!(
                "修改项：{} · {detail_suffix} · 快速回读 {elapsed} ms",
                changed.join("、")
            ),
            Some(id),
            None,
            "manual",
        );
        Ok(self.live_state())
    }

    /// Apply a local software profile to the device's workspace slot. If no
    /// software session exists, the complete board snapshot is backed up and
    /// remembered so a later transition can restore it.
    fn apply_local_profile(
        &self,
        device_id: &str,
        profile_id: &str,
        app: Option<ForegroundApp>,
        rule_id: Option<String>,
        source: &str,
    ) -> Result<(u8, String), String> {
        let record = self.record_for(device_id)?;
        let (model_key, channel, demo, display_name) = self.model_and_channel(device_id)?;
        let model = catalog::find_by_key(&model_key)
            .ok_or_else(|| "设备型号不在官方目录中".to_string())?;
        let local = self
            .store
            .get_local_profile(device_id, profile_id)
            .ok_or_else(|| format!("找不到本地配置 {profile_id}"))?;
        let mut current = {
            let backend = self.backend.lock().unwrap();
            backend
                .find(device_id)
                .and_then(|device| device.snapshot())
                .ok_or_else(|| "设备离线，无法应用本地配置".to_string())?
        };
        let (existing_session, existing_auto_origin) = {
            let backend = self.backend.lock().unwrap();
            let device = backend.find(device_id);
            (
                device.and_then(|device| device.software_session.clone()),
                device.and_then(|device| device.auto_origin_profile),
            )
        };
        // For a real device, capture the baseline from a fresh HID read rather
        // than a snapshot that may be up to one monitor interval old.
        if !demo && existing_session.is_none() {
            let fresh = {
                let _hid_guard = self.hid_lock.lock().unwrap();
                let mut link = HuanHid::open_catalog().map_err(|err| err.to_string())?;
                link.read_snapshot().map_err(|err| err.to_string())?
            };
            current = fresh;
            if let Some(device) = self.backend.lock().unwrap().find_mut(device_id) {
                device.real_snapshot = Some(current.clone());
                device.error = None;
            }
        }
        let workspace_slot = existing_session
            .as_ref()
            .map(|session| session.workspace_slot)
            .unwrap_or(current.active_profile);
        let mut target = local.settings.clone();
        target.id = workspace_slot;
        catalog::validate_profile_for_model(model, &mut target, &channel)
            .map_err(|err| format!("本地配置“{}”不适用于该设备：{err}", local.name))?;
        let mut backup_id: Option<String> = None;
        if existing_session.is_none() {
            // A local profile may replace an onboard automatic target
            // directly (target app A -> target app B). The board is currently
            // on A's override, but the software baseline must still remember
            // the user's original selection for the eventual exit restore.
            let mut baseline = current.clone();
            if let Some(origin) = existing_auto_origin {
                baseline.active_profile = origin;
            }
            let backup = self.store.create_backup_for(
                Some(device_id),
                &baseline,
                "应用本地配置前自动备份",
            )?;
            backup_id = Some(backup.id);
            let session = SoftwareSession {
                device_id: device_id.to_string(),
                profile_id: profile_id.to_string(),
                workspace_slot,
                baseline,
                started_at: now_iso(),
            };
            if !demo {
                self.store.set_software_session(session.clone())?;
            }
            let mut backend = self.backend.lock().unwrap();
            if let Some(device) = backend.find_mut(device_id) {
                if device.auto_origin_profile.is_none() {
                    device.auto_origin_profile = Some(session.baseline.active_profile);
                }
                device.software_session = Some(session);
            }
        } else {
            let mut backend = self.backend.lock().unwrap();
            if let Some(device) = backend.find_mut(device_id) {
                if let Some(session) = device.software_session.as_mut() {
                    session.profile_id = profile_id.to_string();
                }
            }
        }

        let apply_result: Result<(), String> = if demo {
            let mut backend = self.backend.lock().unwrap();
            let device = backend
                .find_mut(device_id)
                .ok_or_else(|| "找不到指定演示设备".to_string())?;
            device
                .mock
                .as_mut()
                .ok_or_else(|| "虚拟设备不可用".to_string())?
                .apply(target.clone())
                .map_err(|err| err.to_string())
        } else {
            (|| -> Result<(), String> {
                let _hid_guard = self.hid_lock.lock().unwrap();
                let mut link = HuanHid::open_catalog().map_err(|err| err.to_string())?;
                let fresh = link.read_snapshot().map_err(|err| err.to_string())?;
                let old = fresh
                    .profiles
                    .iter()
                    .find(|profile| profile.id == workspace_slot)
                    .cloned()
                    .ok_or_else(|| "当前设备配置不完整".to_string())?;
                if old.semantically_equal(&target) {
                    return Ok(());
                }
                link.write_profile_diff(&old, &target)
                    .map_err(|err| err.to_string())?;
                sleep(Duration::from_millis(180));
                let (actual, warnings) = link
                    .read_profile_only(workspace_slot)
                    .map_err(|err| format!("写入后回读失败：{err}"))?;
                let mismatches = changed_fields(&target, &actual);
                if !mismatches.is_empty() {
                    return Err(format!("回读不一致：{}", mismatches.join("、")));
                }
                let mut updated = fresh;
                updated.profiles[(workspace_slot - 1) as usize] = actual;
                updated.read_at = now_iso();
                updated.warnings = warnings;
                {
                    let mut backend = self.backend.lock().unwrap();
                    if let Some(device) = backend.find_mut(device_id) {
                        device.real_snapshot = Some(updated);
                        device.error = None;
                    }
                    backend.last_scan = Some(Instant::now());
                }
                Ok(())
            })()
        };
        if let Err(err) = apply_result {
            log_event(
                &self.store,
                "error",
                format!("应用本地配置“{}”失败（{}）", local.name, display_name),
                format!("{err}；{}", backup_id.as_ref().map(|id| format!("已保留应用前备份 {id}")).unwrap_or_else(|| "仍保留原始快照用于恢复".into())),
                Some(workspace_slot),
                app.as_ref().map(|item| item.process_name.clone()),
                source,
            );
            return Err(format!("{} 应用本地配置“{}”失败：{err}", display_name, local.name));
        }
        if !demo {
            let (session, origin) = {
                let backend = self.backend.lock().unwrap();
                let device = backend.find(device_id);
                (
                    device.and_then(|device| device.software_session.clone()),
                    device.and_then(|device| device.auto_origin_profile),
                )
            };
            if let Some(session) = session {
                self.store.set_software_session(session)?;
            }
            self.store.set_auto_origin(device_id, origin)?;
        }
        let process_name = app.as_ref().map(|item| item.process_name.clone());
        let detail = match (&app, &rule_id) {
            (Some(app), Some(rule)) => format!(
                "{} 命中场景 {rule}（{}）· 写入配置 {workspace_slot} 并回读校验{}",
                app.process_name,
                app.window_title,
                backup_id
                    .as_ref()
                    .map(|id| format!(" · 应用前备份 {id}"))
                    .unwrap_or_default()
            ),
            (Some(app), None) => format!(
                "{} 使用设备默认目标 · 写入配置 {workspace_slot} 并回读校验{}",
                app.process_name,
                backup_id
                    .as_ref()
                    .map(|id| format!(" · 应用前备份 {id}"))
                    .unwrap_or_default()
            ),
            _ => format!("写入配置 {workspace_slot} 并回读校验"),
        };
        log_event(
            &self.store,
            "auto-switch",
            format!("自动应用本地配置 · {} → “{}”", record.display_name, local.name),
            detail,
            Some(workspace_slot),
            process_name,
            source,
        );
        Ok((workspace_slot, local.name))
    }

    pub fn set_demo_foreground(
        &self,
        process_name: Option<String>,
        window_title: Option<String>,
    ) -> Result<LiveState, String> {
        if !self.store.settings().demo_mode {
            return Err("模拟前台应用仅在演示模式下可用".into());
        }
        let mut backend = self.backend.lock().unwrap();
        match process_name {
            Some(name) if !name.trim().is_empty() => {
                backend.demo_foreground_override = Some(ForegroundApp {
                    process_name: name.trim().to_string(),
                    executable_path: String::new(),
                    window_title: window_title.unwrap_or_else(|| "演示窗口".into()),
                    pid: 0,
                });
            }
            _ => backend.demo_foreground_override = None,
        }
        drop(backend);
        Ok(self.live_state())
    }

    pub fn update_settings(&self, mut next: AppSettings) -> Result<LiveState, String> {
        next.validate()?;
        let current = self.store.settings();
        let requested_demo = next.demo_mode;
        #[cfg(all(not(debug_assertions), not(test)))]
        if requested_demo {
            return Err("发布版本已禁用演示模式".into());
        }
        next.demo_mode = current.demo_mode;
        let saved = self.store.update_settings(next)?;
        let startup_result = sync_autostart(&saved);
        if requested_demo != current.demo_mode {
            let state = self.set_demo_mode(requested_demo)?;
            if let Err(err) = startup_result {
                return Err(err);
            }
            return Ok(state);
        }
        log_event(
            &self.store,
            "settings",
            "设置已更新",
            format!(
                "防抖 {} ms · 自动切换{} · 每设备默认目标在场景页配置",
                saved.debounce_ms,
                if saved.auto_switch_enabled { "开启" } else { "暂停" },
            ),
            None,
            None,
            "manual",
        );
        startup_result?;
        Ok(self.live_state())
    }

    pub fn select_device(&self, id: &str) -> Result<LiveState, String> {
        let provider = crate::providers::provider_for_device_id(id)
            .ok_or_else(|| format!("不支持的设备标识：{id}"))?;
        if provider.kind() == crate::providers::ProviderKind::Scyrox {
            let overview = self.refresh_scyrox_overview()?
                .ok_or_else(|| "未检测到赛洛斯 V6S".to_string())?;
            let wired = matches!(overview.role, scyrox::V6sConnectionRole::WiredMouse);
            let actual = if wired { "scyrox-v6s-wired" } else { "scyrox-v6s-receiver" };
            if id != actual {
                return Err(format!("请求的 V6S 通道 {id} 当前未连接；当前为 {actual}"));
            }
            self.store.select_external_device(id)?;
            let mut runtime = self.runtime.lock().unwrap();
            if let Some(view) = runtime.devices.iter_mut().find(|view| view.device_id == id) {
                view.connected = true;
                view.active_profile = overview.snapshot.active_profile_index + 1;
            } else {
                runtime.devices.push(DeviceRuntimeView {
                    device_id: id.into(), display_name: "赛洛斯 V6S".into(), model_key: scyrox::V6S_MODEL_KEY.into(),
                    connected: true, active_profile: overview.snapshot.active_profile_index + 1,
                    state: "observing".into(), message: "已选择赛洛斯 V6S".into(), ..DeviceRuntimeView::default()
                });
            }
            drop(runtime);
            return Ok(self.live_state());
        }
        if provider.kind() == crate::providers::ProviderKind::Oyrein {
            if id != OYREIN_DEVICE_ID {
                return Err(format!("不支持的由刃设备标识：{id}"));
            }
            let snapshot = self.oyrein.probe(false);
            if snapshot.availability != OyreinAvailability::Online {
                return Err(snapshot
                    .error
                    .clone()
                    .unwrap_or_else(|| "未检测到由刃 PONG ZERO 配置接口".into()));
            }
            self.store.select_external_device(id)?;
            {
                let mut runtime = self.runtime.lock().unwrap();
                apply_oyrein_presence_to_runtime(&mut runtime, &snapshot);
                if let Some(view) = runtime
                    .devices
                    .iter_mut()
                    .find(|view| view.device_id == OYREIN_DEVICE_ID)
                {
                    view.state = "observing".into();
                    view.message = "已选择由刃 PONG ZERO".into();
                    view.error = None;
                }
            }
            return Ok(self.live_state());
        }
        self.store.select_device(id)?;
        Ok(self.live_state())
    }

    pub fn upsert_scene(&self, mut scene: SceneRule) -> Result<Vec<SceneRule>, String> {
        scene.validate()?;
        let process = scene.process_name.clone();
        let summary = scene_summary(&scene);
        let scenes = self.store.upsert_scene(scene)?;
        log_event(
            &self.store,
            "rule",
            "已保存应用场景",
            format!("{process} · {summary}"),
            None,
            Some(process),
            "manual",
        );
        Ok(scenes)
    }

    pub fn delete_scene(&self, id: &str) -> Result<Vec<SceneRule>, String> {
        let scenes = self.store.delete_scene(id)?;
        log_event(
            &self.store,
            "rule",
            "已删除应用场景",
            format!("场景 {id} 已移除"),
            None,
            None,
            "manual",
        );
        Ok(scenes)
    }

    pub fn reorder_scenes(&self, ids: Vec<String>) -> Result<Vec<SceneRule>, String> {
        let scenes = self.store.reorder_scenes(&ids)?;
        log_event(
            &self.store,
            "rule",
            "已调整场景优先级",
            format!("新的匹配顺序已保存（{} 条）", scenes.len()),
            None,
            None,
            "manual",
        );
        Ok(scenes)
    }

    pub fn set_device_fallback(
        &self,
        device_id: &str,
        target: TargetSpec,
    ) -> Result<LiveState, String> {
        if device_id == OYREIN_DEVICE_ID {
            return Err("由刃请通过场景规则按板载配置 1..3 设置目标，不支持本地配置回退".into());
        }
        let record = self.store.update_device_fallback(device_id, target.clone())?;
        if let Some(device) = self.backend.lock().unwrap().find_mut(device_id) {
            device.record.fallback = target.clone();
        }
        log_event(
            &self.store,
            "rule",
            format!("已更新 {} 的默认目标", record.display_name),
            format!("未命中场景时：{}", target_label_plain(&target)),
            None,
            None,
            "manual",
        );
        Ok(self.live_state())
    }

    /// Set or clear the user-facing per-device default configuration used
    /// outside matched scene rules. This is separate from the legacy
    /// `fallback` record field and from the runtime auto-origin baseline.
    pub fn set_device_default(
        &self,
        device_id: &str,
        target: TargetSpec,
    ) -> Result<LiveState, String> {
        let saved = self.store.set_device_default_target(device_id, target)?;
        // A user-selected default replaces the temporary-origin flow. Clear
        // any stale origin so disabling/re-enabling auto cannot snap back to
        // an older pre-default configuration.
        if device_id == OYREIN_DEVICE_ID {
            self.oyrein_auto.lock().unwrap().origin = None;
        } else if device_id.starts_with("scyrox-v6s-") {
            self.v6s_auto.lock().unwrap().origin = None;
        } else if let Some(device) = self.backend.lock().unwrap().find_mut(device_id) {
            device.auto_origin_profile = None;
        }
        let _ = self.store.set_auto_origin(device_id, None);
        let display_name = if device_id == OYREIN_DEVICE_ID {
            "由刃 PONG ZERO".to_string()
        } else if device_id.starts_with("scyrox-v6s-") {
            "赛洛斯 V6S".to_string()
        } else {
            self.backend
                .lock()
                .unwrap()
                .find(device_id)
                .map(|device| device.record.display_name.clone())
                .unwrap_or_else(|| device_id.to_string())
        };
        let detail = match &saved {
            TargetSpec::Keep => "保持当前".to_string(),
            TargetSpec::Onboard { slot } => format!("未命中应用时切换到板载配置 {slot}"),
            TargetSpec::Local { .. } => target_label_plain(&saved),
        };
        log_event(
            &self.store,
            "rule",
            format!("已更新 {display_name} 默认配置"),
            detail,
            match &saved {
                TargetSpec::Onboard { slot } => Some(*slot),
                _ => None,
            },
            None,
            "manual",
        );
        Ok(self.live_state())
    }

    pub fn upsert_local_profile(&self, profile: LocalProfile) -> Result<LocalProfile, String> {
        if profile.device_id == OYREIN_DEVICE_ID {
            return Err("由刃不支持本地软件配置".into());
        }
        let saved = self.store.upsert_local_profile(profile)?;
        log_event(
            &self.store,
            "settings",
            format!("已保存本地配置“{}”", saved.name),
            format!("设备 {} · 仅在自动切换应用本地配置时写入板载工作槽", saved.device_id),
            None,
            None,
            "manual",
        );
        Ok(saved)
    }

    pub fn delete_local_profile(&self, device_id: &str, id: &str) -> Result<(), String> {
        if device_id == OYREIN_DEVICE_ID {
            return Err("由刃不支持本地软件配置".into());
        }
        self.store.delete_local_profile(device_id, id)?;
        log_event(
            &self.store,
            "settings",
            "已删除本地配置",
            format!("设备 {device_id} · 配置 {id}"),
            None,
            None,
            "manual",
        );
        Ok(())
    }

    // ---- v1 command compatibility (selected device only) ----
    pub fn upsert_rule(&self, rule: AppRule) -> Result<Vec<AppRule>, String> {
        let process = rule.process_name.clone();
        let profile = rule.profile;
        let rules = self.store.upsert_rule(rule)?;
        log_event(
            &self.store,
            "rule",
            "已保存应用规则（旧版单设备格式）",
            format!("{process} → 所选设备配置 {profile}"),
            Some(profile),
            Some(process),
            "manual",
        );
        Ok(rules)
    }

    pub fn delete_rule(&self, id: &str) -> Result<Vec<AppRule>, String> {
        let rules = self.store.delete_rule(id)?;
        log_event(
            &self.store,
            "rule",
            "已删除应用规则",
            format!("规则 {id} 已移除"),
            None,
            None,
            "manual",
        );
        Ok(rules)
    }

    pub fn reorder_rules(&self, ids: Vec<String>) -> Result<Vec<AppRule>, String> {
        let rules = self.store.reorder_rules(&ids)?;
        log_event(
            &self.store,
            "rule",
            "已调整规则优先级",
            format!("新的匹配顺序已保存（{} 条）", rules.len()),
            None,
            None,
            "manual",
        );
        Ok(rules)
    }

    pub fn update_profile_meta(&self, metas: Vec<ProfileMeta>) -> Result<Vec<ProfileMeta>, String> {
        let saved = self.store.update_profile_meta(metas)?;
        log_event(
            &self.store,
            "settings",
            "已更新配置展示信息",
            "本地别名、主题色与图标已保存（不会改写设备配置）",
            None,
            None,
            "manual",
        );
        Ok(saved)
    }

    pub fn clear_activity(&self) -> Result<(), String> {
        self.store.clear_activity()
    }

    pub fn running_apps(&self) -> Vec<ForegroundApp> {
        foreground::list_visible_apps()
    }

    pub fn list_backups(&self) -> Vec<BackupInfo> {
        self.store.list_backups()
    }

    pub fn export_config(&self) -> Result<ExportResult, String> {
        let export = self.store.export_config(env!("CARGO_PKG_VERSION"))?;
        log_event(
            &self.store,
            "settings",
            "已导出配置",
            export.path.clone(),
            None,
            None,
            "manual",
        );
        Ok(export)
    }

    pub fn import_config_json(&self, json: &str) -> Result<Vec<SceneRule>, String> {
        let config = self.store.import_config_json(json)?;
        let target_demo = if cfg!(debug_assertions) {
            config.settings.demo_mode
        } else {
            false
        };
        self.set_demo_mode(target_demo)?;
        if let Err(err) = sync_autostart(&config.settings) {
            log_event(
                &self.store,
                "error",
                "导入配置后同步开机自启失败",
                err,
                None,
                None,
                "manual",
            );
        }
        log_event(
            &self.store,
            "settings",
            "已导入配置",
            format!(
                "导入 {} 台设备、{} 条场景、{} 个本地配置；设置与外观已替换",
                config.devices.len(),
                config.scenes.len(),
                config.local_profiles.len()
            ),
            None,
            None,
            "manual",
        );
        Ok(self.store.scenes())
    }

    /// Read all four macro slots. Real devices are read over group 4; demo
    /// devices use their in-memory slot table.
    pub fn read_macros(&self, device_id: Option<&str>) -> Result<Vec<MacroSlot>, String> {
        let id = self.resolve_device_id(device_id)?;
        let record = self.record_for(&id)?;
        if record.demo {
            let backend = self.backend.lock().unwrap();
            let device = backend.find(&id).ok_or_else(|| "演示设备不存在".to_string())?;
            return Ok(device.macros.clone());
        }
        let _interactive = self.interactive_hid_guard();
        let _hid_guard = self.hid_lock.lock().unwrap();
        *self.hid_session.lock().unwrap_or_else(|err| err.into_inner()) = None;
        let mut link = HuanHid::open_catalog().map_err(|err| err.to_string())?;
        let mut slots = Vec::with_capacity(MACRO_SLOT_COUNT as usize);
        for slot in 1..=MACRO_SLOT_COUNT {
            let (name, raw) = link
                .read_macro_raw(slot)
                .map_err(|err| format!("读取宏槽 {slot} 失败：{err}"))?;
            slots.push(macro_slot_from_raw(slot, name, raw));
        }
        Ok(slots)
    }

    /// Write one macro slot (allocate, chunked write, name, readback verify).
    /// A full profile snapshot plus the old raw macro slot is saved first.
    pub fn write_macro(
        &self,
        device_id: Option<&str>,
        slot: u8,
        name: String,
        steps: Vec<MacroStep>,
    ) -> Result<Vec<MacroSlot>, String> {
        let id = self.resolve_device_id(device_id)?;
        if !(1..=MACRO_SLOT_COUNT).contains(&slot) {
            return Err(format!("宏槽位必须在 1..=4 之间，收到 {slot}"));
        }
        let name = name.trim().to_string();
        encode_profile_name_gbk(&name)?;
        let payload = encode_macro_steps(&steps)?;
        if payload.len() > MAX_MACRO_PAYLOAD {
            return Err(format!("宏数据超过 {MAX_MACRO_PAYLOAD} 字节上限"));
        }
        let record = self.record_for(&id)?;
        ensure_real_device_writable(&record)?;
        if record.demo {
            let (before, old) = {
                let backend = self.backend.lock().unwrap();
                let device = backend.find(&id).ok_or_else(|| "演示设备不存在".to_string())?;
                let snapshot = device.snapshot().ok_or_else(|| "演示设备不可用".to_string())?;
                (snapshot, device.macros[(slot - 1) as usize].clone())
            };
            let backup = self.store.create_macro_backup(
                &id,
                &before,
                "写入宏前自动备份",
                slot,
                &old.name,
                &old.raw,
            )?;
            {
                let mut backend = self.backend.lock().unwrap();
                let device = backend.find_mut(&id).ok_or_else(|| "演示设备不存在".to_string())?;
                device.macros[(slot - 1) as usize] = MacroSlot {
                    slot,
                    name: name.clone(),
                    size: payload.len() as u32,
                    steps,
                    raw: payload,
                    editable: true,
                };
            }
            log_event(
                &self.store,
                "settings",
                format!("已写入宏 {slot}（{} · 演示设备）", record.display_name),
                format!("名称：“{name}” · 写入前备份 {}", backup.id),
                None,
                None,
                "manual",
            );
            return self.read_macros(Some(&id));
        }
        let display_name = record.display_name.clone();
        let result = (|| -> Result<String, String> {
            let _interactive = self.interactive_hid_guard();
            let _hid_guard = self.hid_lock.lock().unwrap();
            *self.hid_session.lock().unwrap_or_else(|err| err.into_inner()) = None;
            let mut link = HuanHid::open_catalog().map_err(|err| err.to_string())?;
            let before = link.read_snapshot().map_err(|err| err.to_string())?;
            let (old_name, old_payload) = link
                .read_macro_raw(slot)
                .map_err(|err| format!("读取宏槽 {slot} 原内容失败：{err}"))?;
            let backup = self.store.create_macro_backup(
                &id,
                &before,
                "写入宏前自动备份",
                slot,
                &old_name,
                &old_payload,
            )?;
            if let Err(err) = link.write_macro_raw(slot, &name, &payload) {
                let _ = rollback_macro_slot(&mut link, slot, &old_name, &old_payload);
                return Err(format!("写入宏 {slot} 失败：{err}；已尝试回滚，备份 {}", backup.id));
            }
            sleep(Duration::from_millis(220));
            let (actual_name, actual_payload) = link
                .read_macro_raw(slot)
                .map_err(|err| format!("写入宏后回读失败：{err}；写入前备份 {}", backup.id))?;
            if actual_name != name || actual_payload != payload {
                let _ = rollback_macro_slot(&mut link, slot, &old_name, &old_payload);
                return Err(format!(
                    "写入宏 {slot} 后回读不一致（名称“{actual_name}”，数据 {} 字节）；已尝试回滚，写入前备份 {}",
                    actual_payload.len(),
                    backup.id
                ));
            }
            Ok(backup.id)
        })();
        match result {
            Ok(backup_id) => {
                log_event(
                    &self.store,
                    "settings",
                    format!("已写入宏 {slot}（{display_name}）"),
                    format!("名称：“{name}” · {} 字节 · 回读校验通过 · 写入前备份 {backup_id}", payload.len()),
                    None,
                    None,
                    "manual",
                );
                self.read_macros(Some(&id))
            }
            Err(err) => {
                log_event(
                    &self.store,
                    "error",
                    format!("写入宏 {slot} 未完成（{display_name}）"),
                    err.clone(),
                    None,
                    None,
                    "manual",
                );
                Err(err)
            }
        }
    }

    /// Delete one macro slot with pre-change backup, verification and rollback.
    pub fn delete_macro(&self, device_id: Option<&str>, slot: u8) -> Result<Vec<MacroSlot>, String> {
        self.reject_oyrein_target(device_id)?;
        let id = self.resolve_device_id(device_id)?;
        if !(1..=MACRO_SLOT_COUNT).contains(&slot) {
            return Err(format!("宏槽位必须在 1..=4 之间，收到 {slot}"));
        }
        let record = self.record_for(&id)?;
        ensure_real_device_writable(&record)?;
        if record.demo {
            let (before, old) = {
                let backend = self.backend.lock().unwrap();
                let device = backend.find(&id).ok_or_else(|| "演示设备不存在".to_string())?;
                let snapshot = device.snapshot().ok_or_else(|| "演示设备不可用".to_string())?;
                (snapshot, device.macros[(slot - 1) as usize].clone())
            };
            let backup = self.store.create_macro_backup(
                &id,
                &before,
                "删除宏前自动备份",
                slot,
                &old.name,
                &old.raw,
            )?;
            {
                let mut backend = self.backend.lock().unwrap();
                let device = backend.find_mut(&id).ok_or_else(|| "演示设备不存在".to_string())?;
                device.macros[(slot - 1) as usize] = empty_macro_slots()[(slot - 1) as usize].clone();
            }
            log_event(
                &self.store,
                "settings",
                format!("已删除宏 {slot}（{} · 演示设备）", record.display_name),
                format!("删除前备份 {}", backup.id),
                None,
                None,
                "manual",
            );
            return self.read_macros(Some(&id));
        }
        let display_name = record.display_name.clone();
        let result = (|| -> Result<String, String> {
            let _interactive = self.interactive_hid_guard();
            let _hid_guard = self.hid_lock.lock().unwrap();
            *self.hid_session.lock().unwrap_or_else(|err| err.into_inner()) = None;
            let mut link = HuanHid::open_catalog().map_err(|err| err.to_string())?;
            let before = link.read_snapshot().map_err(|err| err.to_string())?;
            let (old_name, old_payload) = link
                .read_macro_raw(slot)
                .map_err(|err| format!("读取宏槽 {slot} 原内容失败：{err}"))?;
            let backup = self.store.create_macro_backup(
                &id,
                &before,
                "删除宏前自动备份",
                slot,
                &old_name,
                &old_payload,
            )?;
            if old_payload.is_empty() {
                return Ok(backup.id);
            }
            if let Err(err) = link.delete_macro(slot) {
                return Err(format!("删除宏 {slot} 失败：{err}；删除前备份 {}", backup.id));
            }
            sleep(Duration::from_millis(260));
            let (name, payload) = link
                .read_macro_raw(slot)
                .map_err(|err| format!("删除宏后回读失败：{err}；删除前备份 {}", backup.id))?;
            if !name.is_empty() || !payload.is_empty() {
                let _ = rollback_macro_slot(&mut link, slot, &old_name, &old_payload);
                return Err(format!("固件未确认删除宏 {slot}；已尝试回滚，删除前备份 {}", backup.id));
            }
            Ok(backup.id)
        })();
        match result {
            Ok(backup_id) => {
                log_event(
                    &self.store,
                    "settings",
                    format!("已删除宏 {slot}（{display_name}）"),
                    format!("回读确认槽位为空 · 删除前备份 {backup_id}"),
                    None,
                    None,
                    "manual",
                );
                self.read_macros(Some(&id))
            }
            Err(err) => {
                log_event(
                    &self.store,
                    "error",
                    format!("删除宏 {slot} 未完成（{display_name}）"),
                    err.clone(),
                    None,
                    None,
                    "manual",
                );
                Err(err)
            }
        }
    }

    /// Look for the official HUB in common per-user/per-machine install paths.
    pub fn detect_official_hub(&self) -> Option<String> {
        if let Some(saved) = self.store.settings().official_hub_path {
            if std::path::Path::new(&saved).is_file() {
                return Some(saved);
            }
        }
        let mut roots = Vec::new();
        for key in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Ok(value) = std::env::var(key) {
                roots.push(PathBuf::from(value));
            }
        }
    let suffixes = [
        r"HUAN-HUB\HUAN-HUB.exe",
        r"HUAN HUB\HUAN-HUB.exe",
        r"WLMouse\HUAN-HUB\HUAN-HUB.exe",
        r"Programs\HUAN-HUB\HUAN-HUB.exe",
        r"WL MOUSE HUB\WL MOUSE HUB.exe",
    ];
        for root in roots {
            for suffix in suffixes {
                let candidate = root.join(suffix);
                if candidate.is_file() {
                    return Some(candidate.to_string_lossy().into_owned());
                }
            }
        }
        None
    }

    /// Launch the official HUB executable as the firmware/driver update entry.
    /// This application only bridges the launch; it never flashes firmware.
    pub fn launch_official_hub(&self, path: Option<String>) -> Result<String, String> {
        let saved_path = self.store.settings().official_hub_path;
        let raw = path
            .filter(|value| !value.trim().is_empty())
            .or_else(|| saved_path.clone())
            .ok_or_else(|| "尚未配置官方 HUB 路径，请先填写并保存官方 HUAN HUB 可执行文件位置".to_string())?;
        let trimmed = raw.trim();
        let exe = PathBuf::from(trimmed);
        if crate::models::is_disallowed_network_or_device_path(trimmed) {
            return Err("官方 HUB 路径不支持网络共享或 UNC 路径".into());
        }
        if !exe.is_absolute()
            || exe.extension().and_then(|ext| ext.to_str()).map(|ext| ext.eq_ignore_ascii_case("exe")) != Some(true)
        {
            return Err("官方 HUB 路径必须是绝对 .exe 文件路径".into());
        }
        let matches_saved = saved_path
            .as_deref()
            .map(|saved| saved.trim().eq_ignore_ascii_case(raw.trim()))
            .unwrap_or(false);
        let allowed_official_name = exe
            .file_name()
            .and_then(|name| name.to_str())
            .map(|name| {
                matches!(
                    name.to_ascii_lowercase().as_str(),
                    "huan-hub.exe" | "wl mouse hub.exe" | "wlmousehub.exe"
                )
            })
            .unwrap_or(false);
        if !matches_saved && !allowed_official_name {
            return Err("仅允许启动已保存路径或官方 HUAN-HUB.exe / WL MOUSE HUB.exe".into());
        }
        if !exe.is_file() {
            return Err(format!("找不到官方 HUB 可执行文件：{}", exe.display()));
        }
        let working_dir = exe.parent().map(|dir| dir.to_path_buf());
        let mut command = Command::new(&exe);
        if let Some(dir) = working_dir {
            command.current_dir(dir);
        }
        command
            .spawn()
            .map_err(|err| format!("启动官方 HUB 失败：{err}"))?;
        let display = exe.display().to_string();
        log_event(
            &self.store,
            "settings",
            "已启动官方 HUB / 固件升级入口",
            format!("官方程序：{display} · 本程序未执行任何固件刷写；升级完成后请返回并刷新设备快照"),
            None,
            None,
            "manual",
        );
        Ok(format!("已启动官方 HUB：{display}"))
    }

    pub fn read_receiver_state(&self, device_id: Option<&str>) -> Result<ReceiverState, String> {
        let id = self.resolve_device_id(device_id)?;
        let record = self.record_for(&id)?;
        let model = catalog::find_by_key(&record.model_key)
            .ok_or_else(|| "设备型号不在官方目录中".to_string())?;
        if !model.capabilities.receiver_state {
            return Ok(ReceiverState {
                supported: false,
                connection: if record.demo { "demo".into() } else { "wired".into() },
                lcd_enabled: None,
                parameter_enabled: None,
                mic_enabled: None,
            });
        }
        if record.demo {
            let backend = self.backend.lock().unwrap();
            let device = backend.find(&id).ok_or_else(|| "演示设备不存在".to_string())?;
            return Ok(ReceiverState {
                supported: true,
                connection: "demo".into(),
                lcd_enabled: Some(device.receiver_lcd),
                parameter_enabled: Some(device.receiver_parameter),
                mic_enabled: Some(device.receiver_mic),
            });
        }
        let _hid_guard = self.hid_lock.lock().unwrap();
        let mut link = HuanHid::open_catalog().map_err(|err| err.to_string())?;
        let lcd = link.read_dongle_lcd_state().map_err(|err| format!("读取接收器 LCD 状态失败：{err}"))?;
        let parameter = link.read_lcd_parameter_state().map_err(|err| format!("读取接收器参数显示状态失败：{err}"))?;
        let mic = link.read_audio_mic_state().map_err(|err| format!("读取接收器麦克风状态失败：{err}"))?;
        Ok(ReceiverState {
            supported: lcd.is_some() || parameter.is_some() || mic.is_some(),
            connection: link.connection().to_string(),
            lcd_enabled: lcd,
            parameter_enabled: parameter,
            mic_enabled: mic,
        })
    }

    /// Toggle one receiver-only state. The previous value is read first and
    /// restored automatically if readback does not match the requested value.
    pub fn set_receiver_state(
        &self,
        device_id: Option<&str>,
        kind: &str,
        enabled: bool,
    ) -> Result<ReceiverState, String> {
        self.reject_oyrein_target(device_id)?;
        if !matches!(kind, "lcd" | "parameter" | "mic") {
            return Err(format!("未知的接收器状态类型：{kind}"));
        }
        let id = self.resolve_device_id(device_id)?;
        let record = self.record_for(&id)?;
        ensure_real_device_writable(&record)?;
        let model = catalog::find_by_key(&record.model_key)
            .ok_or_else(|| "设备型号不在官方目录中".to_string())?;
        if !model.capabilities.receiver_state {
            return Err(format!("{} 的官方能力表未开放接收器 LCD/麦克风状态", record.display_name));
        }
        let label = match kind { "lcd" => "接收器屏幕显示状态", "parameter" => "接收器参数显示状态", _ => "接收器麦克风状态" };
        if record.demo {
            let previous = {
                let mut backend = self.backend.lock().unwrap();
                let device = backend.find_mut(&id).ok_or_else(|| "演示设备不存在".to_string())?;
                let previous = match kind { "lcd" => device.receiver_lcd, "parameter" => device.receiver_parameter, _ => device.receiver_mic };
                match kind { "lcd" => device.receiver_lcd = enabled, "parameter" => device.receiver_parameter = enabled, _ => device.receiver_mic = enabled }
                previous
            };
            log_event(
                &self.store,
                "settings",
                format!("已{}（{} · 演示设备）", if enabled { format!("开启{label}") } else { format!("关闭{label}") }, record.display_name),
                format!("原值：{} · 新值：{}", if previous { "开启" } else { "关闭" }, if enabled { "开启" } else { "关闭" }),
                None,
                None,
                "manual",
            );
            return self.read_receiver_state(Some(&id));
        }
        let result = (|| -> Result<bool, String> {
            let _interactive = self.interactive_hid_guard();
            let _hid_guard = self.hid_lock.lock().unwrap();
            let mut link = HuanHid::open_catalog().map_err(|err| err.to_string())?;
            let original = match kind {
                "lcd" => link.read_dongle_lcd_state(),
                "parameter" => link.read_lcd_parameter_state(),
                _ => link.read_audio_mic_state(),
            }
            .map_err(|err| format!("读取{label}原值失败：{err}"))?
            .ok_or_else(|| "当前不是接收器通道，接收器专属状态不可用".to_string())?;
            let write_result = match kind {
                "lcd" => link.set_dongle_lcd_state(enabled),
                "parameter" => link.set_lcd_parameter_state(enabled),
                _ => link.set_audio_mic_state(enabled),
            };
            if let Err(err) = write_result {
                return Err(format!("写入{label}失败：{err}；原值 {} 未改变", if original { "开启" } else { "关闭" }));
            }
            // Device setters already wait 260-320ms and reads retry transient 0xA3.
            let actual = match kind {
                "lcd" => link.read_dongle_lcd_state(),
                "parameter" => link.read_lcd_parameter_state(),
                _ => link.read_audio_mic_state(),
            }
            .map_err(|err| format!("写入{label}后回读失败：{err}"))?;
            if actual != Some(enabled) {
                let _ = match kind {
                    "lcd" => link.set_dongle_lcd_state(original),
                    "parameter" => link.set_lcd_parameter_state(original),
                    _ => link.set_audio_mic_state(original),
                };
                return Err(format!("{label}回读不一致，已尝试恢复原值 {}", if original { "开启" } else { "关闭" }));
            }
            Ok(original)
        })();
        match result {
            Ok(previous) => {
                log_event(
                    &self.store,
                    "settings",
                    format!("已{}（{}）", if enabled { format!("开启{label}") } else { format!("关闭{label}") }, record.display_name),
                    format!("原值：{} · 新值：{} · 已回读确认", if previous { "开启" } else { "关闭" }, if enabled { "开启" } else { "关闭" }),
                    None,
                    None,
                    "manual",
                );
                self.read_receiver_state(Some(&id))
            }
            Err(err) => {
                log_event(
                    &self.store,
                    "error",
                    format!("切换{label}未完成（{}）", record.display_name),
                    err.clone(),
                    None,
                    None,
                    "manual",
                );
                Err(err)
            }
        }
    }

    pub fn read_receiver_images(&self, device_id: Option<&str>) -> Result<Vec<ReceiverImageInfo>, String> {
        let id = self.resolve_device_id(device_id)?;
        let record = self.record_for(&id)?;
        let model = catalog::find_by_key(&record.model_key)
            .ok_or_else(|| "设备型号不在官方目录中".to_string())?;
        if !model.capabilities.receiver_state || record.demo {
            return Ok(Vec::new());
        }
        let _hid_guard = self.hid_lock.lock().unwrap();
        let mut link = open_wireless_receiver_link()?;
        link.read_receiver_images().map_err(|err| format!("读取接收器图片信息失败：{err}"))
    }

    /// Read the images currently stored in the receiver and return local,
    /// read-only browser previews. RGB565 main images are decoded to PNG;
    /// receiver-supplied GIF/PNG/JPEG animation payloads are passed through.
    /// The HID transport is read-only and no image is modified or uploaded.
    pub fn read_receiver_image_previews(&self, device_id: Option<&str>) -> Result<Vec<ReceiverImagePreview>, String> {
        let id = self.resolve_device_id(device_id)?;
        let record = self.record_for(&id)?;
        let model = catalog::find_by_key(&record.model_key)
            .ok_or_else(|| "设备型号不在官方目录中".to_string())?;
        if !model.capabilities.receiver_state || record.demo {
            return Ok(Vec::new());
        }
        let _hid_guard = self.hid_lock.lock().unwrap();
        let mut link = open_wireless_receiver_link()?;
        let metas = link.read_receiver_images().map_err(|err| format!("读取接收器图片清单失败：{err}"))?;
        let mut previews = Vec::new();
        for meta in metas {
            let (actual, payload) = link.read_receiver_image_interruptible(meta.index, self.hid_interactive.clone())
                .map_err(|err| format!("读取接收器图片 {} 失败：{err}", meta.index))?;
            if payload.len() != actual.size as usize {
                return Err(format!("图片 {} 长度不一致：期望 {}，实际 {}", actual.index, actual.size, payload.len()));
            }
            let (mime, bytes) = if actual.kind == 1
                && payload.len() == actual.width as usize * actual.height as usize * 2
            {
                ("image/png", encode_type1_png(&payload, actual.width, actual.height)?)
            } else if payload.starts_with(b"GIF87a") || payload.starts_with(b"GIF89a") {
                ("image/gif", payload)
            } else if payload.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
                ("image/png", payload)
            } else if payload.starts_with(&[0xFF, 0xD8, 0xFF]) {
                ("image/jpeg", payload)
            } else {
                previews.push(ReceiverImagePreview {
                    index: actual.index,
                    size: actual.size,
                    width: actual.width,
                    height: actual.height,
                    kind: actual.kind,
                    mime: "application/octet-stream".into(),
                    data_url: String::new(),
                });
                continue;
            };
            previews.push(ReceiverImagePreview {
                index: actual.index,
                size: actual.size,
                width: actual.width,
                height: actual.height,
                kind: actual.kind,
                mime: mime.into(),
                data_url: format!("data:{mime};base64,{}", base64_encode(&bytes)),
            });
        }
        Ok(previews)
    }

    /// Apply the user's staged receiver screen image set. Static PNGs are
    /// converted to official 360x360 RGB565 type-1 payloads; GIFs retain their
    /// original animation bytes as type-4 payloads. Existing raw images can be
    /// retained by index. The complete previous set is backed up and restored
    /// automatically when programming or byte-level readback fails.
    pub fn apply_receiver_image_set(
        &self,
        device_id: Option<&str>,
        selections: Vec<ReceiverImageSelection>,
    ) -> Result<ReceiverImageApplyResult, String> {
        ensure_receiver_image_writes_enabled()?;
        self.reject_oyrein_target(device_id)?;
        let id = self.resolve_device_id(device_id)?;
        let record = self.record_for(&id)?;
        let model = catalog::find_by_key(&record.model_key).ok_or_else(|| "设备型号不在官方目录中".to_string())?;
        if !model.capabilities.receiver_state || record.demo {
            return Err("当前设备不支持写入接收器屏幕图片".into());
        }
        if selections.is_empty() || selections.len() > 8 {
            return Err("请至少保留一张主图，最多可写入 8 张图片".into());
        }
        let _interactive = self.interactive_hid_guard();
        let _hid_guard = self.hid_lock.lock().unwrap();
        let mut link = open_wireless_receiver_link()?;
        let metas = link.read_receiver_images().map_err(|err| format!("读取写入前图片清单失败：{err}"))?;
        let mut previous = Vec::new();
        for meta in &metas {
            let (actual, raw) = link.read_receiver_image(meta.index).map_err(|err| format!("备份原图片 {} 失败：{err}", meta.index))?;
            previous.push((actual.width, actual.height, actual.kind, raw));
        }
        let backup_dir = PathBuf::from(self.data_dir()).join("receiver-images").join(format!("apply-{}", now_iso().replace([':', '.', 'T', 'Z'], "-")));
        std::fs::create_dir_all(&backup_dir).map_err(|err| format!("创建写入前图片备份目录失败：{err}"))?;
        for (index, (_, _, kind, raw)) in previous.iter().enumerate() {
            std::fs::write(backup_dir.join(format!("before-{}-{}.raw", index + 1, kind)), raw).map_err(|err| format!("保存写入前图片备份失败：{err}"))?;
        }
        let mut next: Vec<(u16, u16, u8, Vec<u8>)> = Vec::new();
        for selection in selections {
            if let Some(index) = selection.keep_index {
                let item = metas.iter().position(|meta| meta.index == index).ok_or_else(|| format!("原图片槽 {index} 不存在"))?;
                next.push(previous[item].clone());
                continue;
            }
            match selection.mime.as_str() {
                "image/gif" => {
                    if selection.bytes.len() < 10 || !(selection.bytes.starts_with(b"GIF87a") || selection.bytes.starts_with(b"GIF89a")) {
                        return Err(format!("{} 不是有效的 GIF 动图", selection.name));
                    }
                    let width = u16::from_le_bytes([selection.bytes[6], selection.bytes[7]]);
                    let height = u16::from_le_bytes([selection.bytes[8], selection.bytes[9]]);
                    if width == 0 || height == 0 || width > 360 || height > 360 {
                        return Err(format!("{} 的尺寸超出接收器支持范围", selection.name));
                    }
                    next.push((width, height, 4, selection.bytes));
                }
                "image/png" => {
                    let raw = png_to_type1_rgb565(&selection.bytes, 360, 360)
                        .map_err(|err| format!("{} 转换失败：{err}", selection.name))?;
                    next.push((360, 360, 1, raw));
                }
                other => return Err(format!("{} 的图片格式 {other} 不受支持", selection.name)),
            }
        }
        let total_bytes: usize = next.iter().map(|item| item.3.len()).sum();
        if next[0].2 != 1 {
            return Err("主图须为静态 PNG/JPG（类型 1）；GIF 动图请加入随机图槽".into());
        }
        if total_bytes > crate::receiver_image::MAX_RECEIVER_IMAGE_BYTES {
            return Err("图片总体积须不超过 650 KiB".into());
        }
        let restore_previous = |link: &mut HuanHid| -> Result<(), String> {
            if previous.is_empty() { return Ok(()); }
            link.program_receiver_images_raw(&previous)
                .map_err(|err| format!("回滚写入失败：{err}"))?;
            sleep(Duration::from_millis(600));
            let after = link.read_receiver_images()
                .map_err(|err| format!("回滚后读取图片清单失败：{err}"))?;
            if after.len() != previous.len() {
                return Err(format!("回滚后图片数量不一致：期望 {}，实际 {}", previous.len(), after.len()));
            }
            for (slot, expected) in previous.iter().enumerate() {
                let (actual, raw) = link.read_receiver_image((slot + 1) as u8)
                    .map_err(|err| format!("回滚回读图片 {} 失败：{err}", slot + 1))?;
                if actual.width != expected.0 || actual.height != expected.1 || actual.kind != expected.2 || raw != expected.3 {
                    return Err(format!("回滚图片 {} 字节校验不一致", slot + 1));
                }
            }
            Ok(())
        };
        let write_result = (|| -> Result<(), String> {
            link.program_receiver_images_raw(&next).map_err(|err| format!("写入接收器图片失败：{err}"))?;
            sleep(Duration::from_millis(800));
            let after = link.read_receiver_images().map_err(|err| format!("写入后读取图片清单失败：{err}"))?;
            if after.len() != next.len() {
                return Err(format!("写入后图片数量不一致：期望 {}，实际 {}", next.len(), after.len()));
            }
            for (slot, expected) in next.iter().enumerate() {
                let (actual, raw) = link.read_receiver_image((slot + 1) as u8).map_err(|err| format!("回读图片 {} 失败：{err}", slot + 1))?;
                if actual.width != expected.0 || actual.height != expected.1 || actual.kind != expected.2 || raw != expected.3 {
                    return Err(format!("图片 {} 回读校验不一致", slot + 1));
                }
            }
            Ok(())
        })();
        if let Err(err) = write_result {
            let suffix = if previous.is_empty() {
                String::new()
            } else {
                match restore_previous(&mut link) {
                    Ok(()) => "；已自动恢复写入前的全部图片并逐字节回读一致".into(),
                    Err(restore_err) => format!("；自动恢复未确认（{restore_err}），原始字节备份位于 {}", backup_dir.display()),
                }
            };
            log_event(&self.store, "error", format!("接收器屏幕图片写入未完成（{}）", record.display_name), format!("{err}{suffix}"), None, None, "manual");
            return Err(format!("{err}{suffix}"));
        }
        log_event(&self.store, "settings", format!("已应用接收器屏幕图片 {} 张（{}）", next.len(), record.display_name), format!("{} 字节 · 全部槽位逐字节回读一致 · 写入前备份 {}", total_bytes, backup_dir.display()), None, None, "manual");
        Ok(ReceiverImageApplyResult { count: next.len(), total_bytes, backup_dir: backup_dir.to_string_lossy().into_owned() })
    }

    /// Export raw bytes of all stored receiver LCD images into a local backup
    /// folder. This is strictly read-only with respect to the receiver.
    pub fn export_receiver_images(&self, device_id: Option<&str>) -> Result<Vec<ReceiverImageExport>, String> {
        let id = self.resolve_device_id(device_id)?;
        let record = self.record_for(&id)?;
        let model = catalog::find_by_key(&record.model_key)
            .ok_or_else(|| "设备型号不在官方目录中".to_string())?;
        if !model.capabilities.receiver_state || record.demo {
            return Ok(Vec::new());
        }
        let _hid_guard = self.hid_lock.lock().unwrap();
        let mut link = open_wireless_receiver_link()?;
        let metas = link.read_receiver_images().map_err(|err| format!("读取接收器图片清单失败：{err}"))?;
        if metas.is_empty() { return Ok(Vec::new()); }
        let folder = PathBuf::from(self.data_dir())
            .join("receiver-images")
            .join(format!("export-{}", now_iso().replace([':', '.', 'T', 'Z'], "-")));
        std::fs::create_dir_all(&folder).map_err(|err| format!("创建图片导出目录失败：{err}"))?;
        let mut exported = Vec::new();
        for meta in metas {
            let (actual, payload) = link.read_receiver_image(meta.index)
                .map_err(|err| format!("读取接收器图片 {} 失败：{err}", meta.index))?;
            if payload.len() != actual.size as usize {
                return Err(format!("图片 {} 长度不一致：期望 {}，实际 {}", actual.index, actual.size, payload.len()));
            }
            let path = folder.join(format!("image-{}-{}.raw", actual.index, actual.kind));
            std::fs::write(&path, &payload).map_err(|err| format!("写入图片备份失败：{err}"))?;
            let mut png_path = None;
            if actual.kind == 1 && payload.len() == actual.width as usize * actual.height as usize * 2 {
                let png = encode_type1_png(&payload, actual.width, actual.height)?;
                let png_file = folder.join(format!("image-{}-{}.png", actual.index, actual.kind));
                std::fs::write(&png_file, png).map_err(|err| format!("写入 PNG 预览失败：{err}"))?;
                png_path = Some(png_file.to_string_lossy().into_owned());
            }
            exported.push(ReceiverImageExport {
                index: actual.index,
                size: actual.size,
                width: actual.width,
                height: actual.height,
                kind: actual.kind,
                path: path.to_string_lossy().into_owned(),
                png_path,
            });
        }
        log_event(
            &self.store,
            "settings",
            format!("已只读导出接收器图片 {} 张（{}）", exported.len(), record.display_name),
            format!("原始字节保存到 {} · 未向接收器写入/删除任何图片", folder.display()),
            None,
            None,
            "manual",
        );
        Ok(exported)
    }

    /// Replace only the main LCD image (index 1, type 1 RGB565) from a 360x360 PNG.
    /// Current bytes are backed up first; failure or readback mismatch attempts rollback.
    pub fn replace_receiver_main_image(&self, device_id: Option<&str>, png: Vec<u8>) -> Result<ReceiverImageWriteResult, String> {
        ensure_receiver_image_writes_enabled()?;
        self.reject_oyrein_target(device_id)?;
        let id = self.resolve_device_id(device_id)?;
        let record = self.record_for(&id)?;
        let model = catalog::find_by_key(&record.model_key)
            .ok_or_else(|| "设备型号不在官方目录中".to_string())?;
        if !model.capabilities.receiver_state {
            return Err(format!("{} 的官方能力表未开放接收器 LCD 图片写入", record.display_name));
        }
        if record.demo {
            return Err("演示模式不执行真实 LCD 图片写入".into());
        }
        let new_raw = png_to_type1_rgb565(&png, 360, 360)?;
        let _interactive = self.interactive_hid_guard();
        let _hid_guard = self.hid_lock.lock().unwrap();
        let mut link = open_wireless_receiver_link()?;
        let images = link.read_receiver_images().map_err(|err| format!("读取当前图片清单失败：{err}"))?;
        let main = images.iter().find(|image| image.index == 1).ok_or_else(|| "接收器当前没有主图（索引 1），请先完整备份并确认设备状态".to_string())?;
        if main.kind != 1 || main.width != 360 || main.height != 360 {
            return Err(format!("当前主图格式不是已知的 360x360 类型1：kind={} {}x{}", main.kind, main.width, main.height));
        }
        let (_, old_raw) = link.read_receiver_image(1).map_err(|err| format!("读取主图原值失败：{err}"))?;
        let folder = PathBuf::from(self.data_dir())
            .join("receiver-images")
            .join(format!("pre-write-{}", now_iso().replace([':', '.', 'T', 'Z'], "-")));
        std::fs::create_dir_all(&folder).map_err(|err| format!("创建写入前备份目录失败：{err}"))?;
        let backup_path = folder.join("image-1-1-before.raw");
        std::fs::write(&backup_path, &old_raw).map_err(|err| format!("写入前备份失败，已停止：{err}"))?;
        let backup_text = backup_path.to_string_lossy().into_owned();
        if let Err(err) = link.program_receiver_image_raw(360, 360, 1, &new_raw) {
            let restored = link.program_receiver_image_raw(360, 360, 1, &old_raw)
                .and_then(|_| { sleep(Duration::from_millis(500)); let (_, check) = link.read_receiver_image(1)?; if check == old_raw { Ok(()) } else { Err(DeviceError::Verification("原主图恢复后回读不一致".into())) } });
            return Err(format!("主图写入失败：{err}；{}；写入前备份：{backup_text}", if restored.is_ok() { "已自动恢复原主图并回读一致" } else { "自动恢复未确认，请保留备份" }));
        }
        sleep(Duration::from_millis(600));
        // A post-write read can fail transiently even though the acknowledged
        // write completed. Treat both read errors and byte mismatches as
        // unverified writes and attempt the same checked rollback path.
        let readback_failure = match link.read_receiver_image(1) {
            Ok((_, readback)) if readback == new_raw => None,
            Ok((_, _)) => Some("回读与写入数据不一致".to_string()),
            Err(err) => Some(format!("回读失败：{err}")),
        };
        if let Some(reason) = readback_failure {
            let restored = link.program_receiver_image_raw(360, 360, 1, &old_raw)
                .and_then(|_| { sleep(Duration::from_millis(500)); let (_, check) = link.read_receiver_image(1)?; if check == old_raw { Ok(()) } else { Err(DeviceError::Verification("原主图恢复后回读不一致".into())) } });
            return Err(format!("主图写入后{reason}；{}；写入前备份：{backup_text}", if restored.is_ok() { "已自动恢复原主图并回读一致" } else { "自动恢复未确认，请保留备份" }));
        }
        log_event(
            &self.store,
            "settings",
            format!("已替换并回读验证接收器主图（{}）", record.display_name),
            format!("新主图 360x360 RGB565 · 原主图备份到 {backup_text} · 第二张图片未改动"),
            None,
            None,
            "manual",
        );
        Ok(ReceiverImageWriteResult {
            index: 1,
            size: new_raw.len() as u32,
            width: 360,
            height: 360,
            backup_path: backup_text,
            readback_verified: true,
        })
    }

    /// HUAN 8K RF pairing following the official UI sequence. Both the mouse
    /// (wired USB) and the 8K receiver must be present before any command is sent.
    pub fn pair_huan_receiver(&self, device_id: Option<&str>) -> Result<String, String> {
        self.reject_oyrein_target(device_id)?;
        let id = self.resolve_device_id(device_id)?;
        let record = self.record_for(&id)?;
        if record.model_key != "huan" {
            return Err("RF 自动配对当前只对幻 HUAN 8K 开放；其他型号请自行适配".into());
        }
        if record.demo {
            return Err("演示模式不执行真实 RF 配对".into());
        }
        let _hid_guard = self.hid_lock.lock().unwrap();
        let (mut mouse, mut receiver) = HuanHid::open_for_pairing().map_err(|err| err.to_string())?;
        let address = mouse.get_rf_addr().map_err(|err| format!("读取鼠标 RF 地址失败：{err}"))?;
        sleep(Duration::from_millis(50));
        receiver.get_rf_addr().map_err(|err| format!("读取接收器原 RF 地址失败：{err}"))?;
        sleep(Duration::from_millis(50));
        receiver.set_rf_addr(address).map_err(|err| format!("写入接收器 RF 地址失败：{err}"))?;
        sleep(Duration::from_millis(50));
        receiver.write_mouse_pid_to_dongle(0, crate::VENDOR_ID, crate::PID_WIRED)
            .map_err(|err| format!("写入接收器鼠标 PID 失败：{err}"))?;
        sleep(Duration::from_millis(500));
        receiver.default_device_4_7_02_c0(1).map_err(|err| format!("接收器进入配对状态失败：{err}"))?;
        drop(receiver);
        sleep(Duration::from_millis(2000));
        // Official pairing polls getFirmwareVersionDeviceID(1) with report type
        // 1, declared length 16. The previous implementation used the normal
        // type-0/length-0 handshake here, which could report ready too early.
        let mut receiver = match HuanHid::wait_receiver_firmware_ready(1) {
            Ok(receiver) => receiver,
            Err(wait_err) => {
                // Official still sends c0(0) after its bounded wait. Never leave
                // a receiver sitting in pairing state after a local timeout.
                let cleanup = HuanHid::open_receiver_standalone()
                    .and_then(|mut link| link.default_device_4_7_02_c0(0));
                return Err(format!(
                    "等待接收器进入配对重启阶段超时：{wait_err}；{}",
                    if cleanup.is_ok() { "已尽力发送 c0(0) 退出配对状态，未切换鼠标类型" } else { "发送 c0(0) 退出配对状态也未确认，请使用官方 HUB 恢复接收器默认" }
                ));
            }
        };
        receiver.default_device_4_7_02_c0(0).map_err(|err| format!("接收器退出配对状态失败：{err}"))?;
        drop(receiver);
        sleep(Duration::from_millis(2000));
        // Official second wait polls getFirmwareVersionDeviceID(0), still with
        // declared length 16. Only after normal-operation firmware answers may
        // the mouse be switched to the 8K receiver type.
        let _receiver = HuanHid::wait_receiver_firmware_ready(0).map_err(|err| format!("等待接收器退出配对状态后固件就绪失败：{err}"))?;
        mouse.switch_dongle_type(2, 3).map_err(|err| format!("切换鼠标到 8K 接收器类型失败：{err}"))?;
        log_event(
            &self.store,
            "settings",
            "已执行 HUAN 8K 接收器 RF 配对流程",
            format!("按官方顺序写入 RF 地址与 VID/PID；重启等待使用阶段探测 type1/len16、type0/len16 后切换接收器类型；鼠标地址 {}.{}.{}.{}", address[0], address[1], address[2], address[3]),
            None,
            None,
            "manual",
        );
        Ok("已按官方流程完成 RF 配对请求；请确认鼠标无线连接恢复后重新读取设备状态".into())
    }

    /// Official logical delete of the active main/random expression selection.
    /// Firmware 0.1.1.4 echoes [02] but keeps both stored raw image slots intact;
    /// this method intentionally does not claim a physical erase or rewrite them.
    pub fn clear_receiver_image_expressions(&self, device_id: Option<&str>) -> Result<String, String> {
        ensure_receiver_image_writes_enabled()?;
        self.reject_oyrein_target(device_id)?;
        let id = self.resolve_device_id(device_id)?;
        let record = self.record_for(&id)?;
        let model = catalog::find_by_key(&record.model_key)
            .ok_or_else(|| "设备型号不在官方目录中".to_string())?;
        if !model.capabilities.receiver_state {
            return Err("主/随机表情逻辑清除当前只对支持接收器屏幕的型号开放".into());
        }
        if record.demo {
            return Err("演示模式不执行真实接收器清除命令".into());
        }
        let _hid_guard = self.hid_lock.lock().unwrap();
        let mut link = open_wireless_receiver_link()?;
        let echo = link.clear_receiver_image_expressions()
            .map_err(|err| format!("清除主/随机表情关联失败：{err}"))?;
        log_event(
            &self.store,
            "settings",
            format!("已清除主/随机表情关联（{} · 官方逻辑删除）", record.display_name),
            format!("官方 cmd0x09 data[02] 回显 [{echo:02X}] · 未擦除原始图片槽，设备原图仍可只读导出"),
            None,
            None,
            "manual",
        );
        Ok("已清除主/随机表情关联（官方逻辑删除）；接收器回显 [02]。原始图片槽未被擦除，仍可导出。".into())
    }

    /// Restore all stored receiver images from the most recent raw export folder.
    /// Saves current images first, programs in one official session, reads every
    /// image back, and attempts rollback if any byte differs.
    pub fn restore_receiver_images_from_latest_export(&self, device_id: Option<&str>) -> Result<String, String> {
        ensure_receiver_image_writes_enabled()?;
        self.reject_oyrein_target(device_id)?;
        let id = self.resolve_device_id(device_id)?;
        let record = self.record_for(&id)?;
        let model = catalog::find_by_key(&record.model_key).ok_or_else(|| "设备型号不在官方目录中".to_string())?;
        if !model.capabilities.receiver_state { return Err("全图备份恢复当前只对支持接收器屏幕的型号开放".into()); }
        if record.demo { return Err("演示模式不执行真实 LCD 写入".into()); }
        let root = PathBuf::from(self.data_dir()).join("receiver-images");
        let latest = std::fs::read_dir(&root).map_err(|err| format!("读取导出目录失败：{err}"))?
            .filter_map(|entry| entry.ok().map(|item| item.path()))
            .filter(|path| path.is_dir() && path.file_name().and_then(|name| name.to_str()).map(|name| name.starts_with("export-")).unwrap_or(false))
            .filter(|path| path.join("image-1-1.raw").is_file() && path.join("image-2-4.raw").is_file())
            .max().ok_or_else(|| "没有找到包含主图与第二张图的导出备份，请先点击“导出原始备份”".to_string())?;
        let raw1 = std::fs::read(latest.join("image-1-1.raw")).map_err(|err| format!("读取主图备份失败：{err}"))?;
        let raw2 = std::fs::read(latest.join("image-2-4.raw")).map_err(|err| format!("读取第二张图备份失败：{err}"))?;
        if raw1.len() != 259200 || raw2.len() != 76872 { return Err("导出备份尺寸不是已确认的 259200 / 76872 字节，已停止".into()); }
        let _hid_guard = self.hid_lock.lock().unwrap();
        let mut link = open_wireless_receiver_link()?;
        let current = link.read_receiver_images().map_err(|err| format!("读取当前图片清单失败：{err}"))?;
        let mut old_images = Vec::new();
        let folder = root.join(format!("pre-restore-{}", now_iso().replace([':', '.', 'T', 'Z'], "-")));
        std::fs::create_dir_all(&folder).map_err(|err| format!("创建恢复前备份目录失败：{err}"))?;
        for image in &current {
            let (_, raw) = link.read_receiver_image(image.index).map_err(|err| format!("备份当前图片 {} 失败：{err}", image.index))?;
            std::fs::write(folder.join(format!("image-{}-{}-before.raw", image.index, image.kind)), &raw).map_err(|err| format!("保存当前图片失败：{err}"))?;
            old_images.push((image.width, image.height, image.kind, raw));
        }
        let new_images = vec![(360u16, 360u16, 1u8, raw1), (224, 224, 4, raw2)];
        if let Err(err) = link.program_receiver_images_raw(&new_images) {
            let restored = link.program_receiver_images_raw(&old_images).is_ok();
            return Err(format!("全图恢复写入失败：{err}；{}；原图备份 {}", if restored { "已尝试写回原图" } else { "写回原图未确认" }, folder.display()));
        }
        sleep(Duration::from_millis(800));
        let after_meta = link.read_receiver_images().map_err(|err| format!("恢复后读取清单失败：{err}"))?;
        let mut verified = after_meta.len() == new_images.len();
        for (index, (_, _, kind, expected)) in new_images.iter().enumerate() {
            match link.read_receiver_image((index + 1) as u8) {
                Ok((_, actual)) if actual == *expected && index < 8 => {}
                _ => { verified = false; break; }
            }
            let _ = kind;
        }
        if !verified {
            let restored = link.program_receiver_images_raw(&old_images).is_ok();
            return Err(format!("全图恢复回读不一致；{}；原图备份 {}", if restored { "已尝试写回原图" } else { "写回原图未确认" }, folder.display()));
        }
        log_event(&self.store, "settings", format!("已从导出备份恢复全部接收器图片并逐张回读（{}）", record.display_name), format!("来源 {} · 恢复前原图备份 {}", latest.display(), folder.display()), None, None, "manual");
        Ok(format!("已恢复并回读验证 2 张图片；恢复前原图备份：{}", folder.display()))
    }

    pub fn restore_backup(&self, id: &str) -> Result<LiveState, String> {
        let backup = self.store.read_backup(id)?;
        let settings = self.store.settings();
        if backup.snapshot.demo != settings.demo_mode {
            return Err("演示备份与真实设备备份不能跨模式恢复".into());
        }
        let device_id = backup
            .device_id
            .clone()
            .unwrap_or_else(|| {
                if settings.demo_mode {
                    crate::store::DEMO_HUAN_ID.to_string()
                } else {
                    DEFAULT_REAL_DEVICE_ID.to_string()
                }
            });
        let record = self.record_for(&device_id).map_err(|_| {
            format!("备份所属设备 {device_id} 不在当前运行模式中，不能恢复")
        })?;
        ensure_real_device_writable(&record)?;
        let model = catalog::find_by_key(&record.model_key)
            .ok_or_else(|| "备份所属型号不在官方目录中".to_string())?;
        let (_, channel, _, _) = self.model_and_channel(&device_id)?;
        for profile in &backup.snapshot.profiles {
            let mut copy = profile.clone();
            catalog::validate_profile_for_model(model, &mut copy, &channel)
                .map_err(|err| format!("备份中的配置 {} 无效：{err}", profile.id))?;
        }
        if settings.demo_mode {
            return self.restore_demo_backup(&backup, &device_id);
        }
        let result = (|| -> Result<(), String> {
            let _interactive = self.interactive_hid_guard();
            let _hid_guard = self.hid_lock.lock().unwrap();
            *self.hid_session.lock().unwrap_or_else(|err| err.into_inner()) = None;
            let mut link = HuanHid::open_catalog().map_err(|err| err.to_string())?;
            let before = link.read_snapshot().map_err(|err| err.to_string())?;
            let safety = self
                .store
                .create_backup_for(Some(&device_id), &before, "恢复备份前自动备份")?;
            for mut target in backup.snapshot.profiles.clone() {
                catalog::validate_profile_for_model(model, &mut target, &channel)?;
                let current = before
                    .profiles
                    .iter()
                    .find(|profile| profile.id == target.id)
                    .cloned()
                    .ok_or_else(|| "当前设备配置不完整".to_string())?;
                if current.semantically_equal(&target) {
                    continue;
                }
                link.write_profile_diff(&current, &target)
                    .map_err(|err| format!("恢复配置 {} 失败：{err}", target.id))?;
                sleep(Duration::from_millis(180));
                let (actual, _) = link
                    .read_profile_only(target.id)
                    .map_err(|err| format!("恢复配置 {} 后回读失败：{err}", target.id))?;
                let mismatches = changed_fields(&target, &actual);
                if !mismatches.is_empty() {
                    return Err(format!(
                        "恢复配置 {} 后回读不一致：{}；恢复前备份 {}",
                        target.id,
                        mismatches.join("、"),
                        safety.id
                    ));
                }
            }
            if let Some(macro_backup) = &backup.macro_backup {
                if macro_backup.device_id == device_id {
                    if macro_backup.payload.is_empty() {
                        link.delete_macro(macro_backup.slot)
                            .map_err(|err| format!("恢复空宏槽 {} 失败：{err}", macro_backup.slot))?;
                    } else {
                        link.write_macro_raw(macro_backup.slot, &macro_backup.name, &macro_backup.payload)
                            .map_err(|err| format!("恢复宏槽 {} 失败：{err}", macro_backup.slot))?;
                    }
                    sleep(Duration::from_millis(220));
                    let (name, payload) = link
                        .read_macro_raw(macro_backup.slot)
                        .map_err(|err| format!("恢复宏槽 {} 后回读失败：{err}", macro_backup.slot))?;
                    let name_ok = payload.is_empty() || name == macro_backup.name;
                    if payload != macro_backup.payload || !name_ok {
                        return Err(format!(
                            "恢复宏槽 {} 后回读不一致；恢复前备份 {}",
                            macro_backup.slot, safety.id
                        ));
                    }
                }
            }
            link.switch_profile(backup.snapshot.active_profile)
                .map_err(|err| format!("恢复活动配置失败：{err}"))?;
            sleep(Duration::from_millis(200));
            let restored = link.read_snapshot().map_err(|err| err.to_string())?;
            {
                let mut backend = self.backend.lock().unwrap();
                if let Some(device) = backend.find_mut(&device_id) {
                    device.real_snapshot = Some(restored);
                    device.error = None;
                    device.software_session = None;
                    device.auto_origin_profile = None;
                }
                backend.last_scan = Some(Instant::now());
            }
            self.store.clear_software_session(&device_id)?;
            self.store.set_auto_origin(&device_id, None)?;
            log_event(
                &self.store,
                "settings",
                "已恢复设备备份",
                format!(
                    "备份 {} · 创建于 {} · 恢复前备份 {}",
                    backup.id, backup.created_at, safety.id
                ),
                Some(backup.snapshot.active_profile),
                None,
                "manual",
            );
            Ok(())
        })();
        result.map(|_| self.live_state())
    }

    fn restore_demo_backup(
        &self,
        backup: &BackupFile,
        device_id: &str,
    ) -> Result<LiveState, String> {
        let before = {
            let backend = self.backend.lock().unwrap();
            backend
                .find(device_id)
                .and_then(|device| device.snapshot())
                .ok_or_else(|| "演示设备不存在".to_string())?
        };
        let _ = self
            .store
            .create_backup_for(Some(device_id), &before, "恢复备份前自动备份")?;
        {
            let mut backend = self.backend.lock().unwrap();
            let device = backend
                .find_mut(device_id)
                .ok_or_else(|| "演示设备不存在".to_string())?;
            device
                .mock
                .as_mut()
                .ok_or_else(|| "虚拟设备不可用".to_string())?
                .replace_snapshot(backup.snapshot.clone())?;
            device.software_session = None;
            device.auto_origin_profile = None;
            if let Some(macro_backup) = &backup.macro_backup {
                if macro_backup.device_id == device_id && (1..=MACRO_SLOT_COUNT).contains(&macro_backup.slot) {
                    device.macros[(macro_backup.slot - 1) as usize] = macro_slot_from_raw(
                        macro_backup.slot,
                        macro_backup.name.clone(),
                        macro_backup.payload.clone(),
                    );
                }
            }
        }
        log_event(
            &self.store,
            "settings",
            "已恢复演示设备备份",
            format!("备份 {} · 创建于 {}", backup.id, backup.created_at),
            Some(backup.snapshot.active_profile),
            None,
            "manual",
        );
        Ok(self.live_state())
    }
}

fn validate_mode_prerequisite(profile: &ProfileSettings) -> Result<(), String> {
    if profile.tracking_mode && !profile.hyper_mode {
        Err("极速模式需要先开启高速模式".into())
    } else {
        Ok(())
    }
}

fn default_runtime_view(info: &DeviceInfo) -> DeviceRuntimeView {
    DeviceRuntimeView {
        device_id: info.id.clone(),
        display_name: info.display_name.clone(),
        model_key: info.model_key.clone(),
        state: if info.connected { "observing" } else { "offline" }.into(),
        message: if info.connected {
            "等待自动引擎评估".into()
        } else {
            info.error
                .clone()
                .unwrap_or_else(|| "等待设备连接".into())
        },
        matched_rule_id: None,
        target: None,
        target_label: "保持当前".into(),
        active_profile: info.active_profile,
        active_local_profile_id: info.active_local_profile_id.clone(),
        candidate_since: None,
        suppressed_process: None,
        last_switch: None,
        connected: info.connected,
        error: info.error.clone(),
    }
}

fn ensure_view<'a>(
    runtime: &'a mut AutoRuntime,
    record: &DeviceRecord,
    snapshot: Option<&DeviceSnapshot>,
) -> &'a mut DeviceRuntimeView {
    if !runtime
        .devices
        .iter()
        .any(|view| view.device_id == record.id)
    {
        runtime.devices.push(DeviceRuntimeView {
            device_id: record.id.clone(),
            display_name: record.display_name.clone(),
            model_key: record.model_key.clone(),
            state: if snapshot.is_some() { "observing" } else { "offline" }.into(),
            message: String::new(),
            matched_rule_id: None,
            target: None,
            target_label: "保持当前".into(),
            active_profile: snapshot.map(|s| s.active_profile).unwrap_or(1),
            active_local_profile_id: None,
            candidate_since: None,
            suppressed_process: None,
            last_switch: None,
            connected: snapshot.is_some(),
            error: None,
        });
    }
    runtime
        .devices
        .iter_mut()
        .find(|view| view.device_id == record.id)
        .expect("view was inserted above")
}

fn mirror_selected(runtime: &mut AutoRuntime, selected_id: Option<&str>) {
    let selected = selected_id
        .and_then(|id| runtime.devices.iter().find(|view| view.device_id == id))
        .or_else(|| runtime.devices.first());
    if let Some(view) = selected {
        runtime.state = view.state.clone();
        runtime.message = view.message.clone();
        runtime.matched_rule_id = view.matched_rule_id.clone();
        runtime.target_profile = match &view.target {
            Some(TargetSpec::Onboard { slot }) => Some(*slot),
            _ => None,
        };
        runtime.candidate_since = view.candidate_since.clone();
        runtime.suppressed_process = view.suppressed_process.clone();
        runtime.last_switch = view.last_switch.clone();
        runtime.device_connected = view.connected;
    } else {
        runtime.state = "no_device".into();
        runtime.message = "等待万灵设备连接".into();
        runtime.device_connected = false;
        runtime.target_profile = None;
        runtime.matched_rule_id = None;
        runtime.candidate_since = None;
        runtime.suppressed_process = None;
    }
}

fn target_label_plain(target: &TargetSpec) -> String {
    match target {
        TargetSpec::Onboard { slot } => format!("配置 {slot}"),
        TargetSpec::Local { profile_id } => format!("本地配置（{profile_id}）"),
        TargetSpec::Keep => "保持当前".into(),
    }
}

fn target_label(target: &TargetSpec, profiles: &[LocalProfile], device_id: &str) -> String {
    match target {
        TargetSpec::Onboard { slot } => format!("配置 {slot}"),
        TargetSpec::Local { profile_id } => profiles
            .iter()
            .find(|profile| profile.device_id == device_id && profile.id == *profile_id)
            .map(|profile| format!("本地配置 · {}", profile.name))
            .unwrap_or_else(|| format!("本地配置（缺失 {profile_id}）")),
        TargetSpec::Keep => "保持当前".into(),
    }
}

fn scene_summary(scene: &SceneRule) -> String {
    let mut parts = Vec::new();
    for (key, target) in &scene.targets {
        parts.push(format!("{key} → {}", target_label_plain(target)));
    }
    if parts.is_empty() {
        "无设备目标（保持当前）".into()
    } else {
        parts.join("；")
    }
}

fn action_key(action: &DeviceAction) -> String {
    match action {
        DeviceAction::Onboard(slot) => format!("onboard:{slot}"),
        DeviceAction::Local { profile_id, .. } => format!("local:{profile_id}"),
    }
}

fn sync_autostart(settings: &AppSettings) -> Result<(), String> {
    if std::env::var("HUAN_HUB_SKIP_AUTOSTART").ok().as_deref() == Some("1") {
        return Ok(());
    }
    autostart::sync(settings.start_on_login, settings.start_minimized)
}

/// Receiver enumeration reports this pair of hints when the dongle is present
/// but its paired mouse is asleep or powered off. Only a previously-read
/// snapshot may be retained as "sleeping"; a cold start still shows pairing.
fn is_sleep_error(message: &str) -> bool {
    message.contains("未检测到已配对的 HUAN 鼠标")
        || message.contains("请确认鼠标已开机")
}

fn log_event(
    store: &Store,
    kind: &str,
    title: impl Into<String>,
    detail: impl Into<String>,
    profile: Option<u8>,
    process: Option<String>,
    source: &str,
) {
    store.add_activity(ActivityEvent::new(
        kind, title, detail, profile, process, source,
    ));
}

fn changed_fields(old: &ProfileSettings, new: &ProfileSettings) -> Vec<String> {
    let mut fields = Vec::new();
    if old.dpi_stage_count != new.dpi_stage_count
        || !old.active_dpi_stages_equal(new)
        || old.independent_xy != new.independent_xy
    {
        fields.push("DPI 阶段".into());
    }
    if old.active_dpi_stage != new.active_dpi_stage {
        fields.push("当前 DPI 阶段".into());
    }
    if old.polling_rate != new.polling_rate {
        fields.push("回报率".into());
    }
    if (old.lod_mm - new.lod_mm).abs() >= 0.005 {
        fields.push("静默高度".into());
    }
    if old.debounce_ms != new.debounce_ms {
        fields.push("按键消抖".into());
    }
    if old.sleep_seconds != new.sleep_seconds {
        fields.push("休眠时间".into());
    }
    if old.angle_tune_deg != new.angle_tune_deg {
        fields.push("角度调整".into());
    }
    if old.angle_snap != new.angle_snap {
        fields.push("直线修正".into());
    }
    if old.motion_sync != new.motion_sync {
        fields.push("移动同步".into());
    }
    if old.button_combine != new.button_combine {
        fields.push("按键组合".into());
    }
    if old.hyper_mode != new.hyper_mode {
        fields.push("高速模式".into());
    }
    if old.ripple_control != new.ripple_control {
        fields.push("波纹控制".into());
    }
    if old.tracking_mode != new.tracking_mode {
        fields.push("极速模式".into());
    }
    if old.dpi_stage_colors != new.dpi_stage_colors {
        fields.push("DPI 阶段指示灯色".into());
    }
    if old.dpi_indicator != new.dpi_indicator {
        fields.push("DPI 指示灯".into());
    }
    if old.beast_x_v2 != new.beast_x_v2 {
        fields.push("BEAST X V2 专属设置".into());
    }
    if !new.buttons.is_empty() && old.buttons != new.buttons {
        fields.push("按键映射".into());
    }
    if old.lighting.raw_effect != new.lighting.raw_effect {
        fields.push("滚轮灯效".into());
    }
    if old.lighting.brightness != new.lighting.brightness {
        fields.push("滚轮亮度".into());
    }
    fields
}

fn huan_monitor_loop(weak: Weak<HubService>) {
    let Some(service) = weak.upgrade() else {
        return;
    };
    if service.quit.load(Ordering::SeqCst) {
        return;
    }
    service.scan_real(false).ok();
    drop(service);
    loop {
        sleep(Duration::from_millis(900));
        let Some(service) = weak.upgrade() else {
            return;
        };
        if service.quit.load(Ordering::SeqCst) {
            return;
        }
        service.scan_real(false).ok();
    }
}

/// Non-Huan providers have independent transports and must not wait behind a
/// slow/failing Huan catalog scan at cold start. This worker starts its first
/// probe immediately and retries regardless of the Huan monitor result.
fn scyrox_monitor_loop(weak: Weak<HubService>) {
    loop {
        let Some(service) = weak.upgrade() else {
            return;
        };
        if service.quit.load(Ordering::SeqCst) {
            return;
        }
        service.refresh_scyrox_presence();
        drop(service);
        sleep(Duration::from_millis(900));
    }
}

/// V6S branch of the same foreground-driven auto-switch loop. It shares the
/// stored scenes, debounce setting, foreground sample and activity log. It is
/// invoked only when the foreground identity or enabled state changes, so HID
/// is not polled at the 100ms loop cadence.
fn v6s_reset_candidate(state: &mut DeviceLoopState) {
    state.candidate_key = None;
    state.candidate_since = None;
    state.candidate_iso = None;
}

fn drive_v6s_auto_switch(
    service: &Arc<HubService>,
    settings: &AppSettings,
    scenes: &[SceneRule],
    app: Option<&ForegroundApp>,
    is_self: bool,
    wired_default: &TargetSpec,
    receiver_default: &TargetSpec,
    state: &mut DeviceLoopState,
    origin: &mut Option<u8>,
) {
    // Pure rule precheck: unrelated foreground apps must not touch HID at all.
    // A restore still needs the device even when the current app is unrelated.
    if origin.is_none() && !settings.demo_mode && settings.auto_switch_enabled && !is_self {
        if let Some(app_ref) = app {
            let wanted = ["scyrox-v6s-wired", "scyrox-v6s-receiver"].iter().any(|id| {
                let fallback = if *id == "scyrox-v6s-wired" {
                    wired_default
                } else {
                    receiver_default
                };
                let (_, desired) = rules::desired_target_for_identity(
                    scenes,
                    app_ref,
                    id,
                    scyrox::V6S_MODEL_KEY,
                    fallback,
                );
                !matches!(desired, TargetSpec::Keep)
            });
            if !wanted {
                v6s_reset_candidate(state);
                return;
            }
        } else {
            if wired_default.is_keep() && receiver_default.is_keep() {
                v6s_reset_candidate(state);
                return;
            }
        }
    }
    if app.is_none()
        && origin.is_none()
        && wired_default.is_keep()
        && receiver_default.is_keep()
    {
        v6s_reset_candidate(state);
        return;
    }
    let overview = match service.refresh_scyrox_overview() {
        Ok(Some(overview)) => overview,
        Ok(None) => {
            v6s_reset_candidate(state);
            // Device is gone: publish nothing. The transport monitor owns
            // presence, so this worker must not invent an offline card for a
            // device it can no longer see.
            state.view = DeviceRuntimeView::default();
            return;
        }
        Err(error) => {
            v6s_reset_candidate(state);
            let key = "v6s-auto-state-read".to_string();
            state.last_failure = Some((key.clone(), Instant::now()));
            state.view.connected = false;
            state.view.state = "offline".into();
            state.view.message = "赛洛斯 V6S 未连接".into();
            state.view.error = Some(format!("赛洛斯 V6S 状态读取失败：{error}"));
            state.view.candidate_since = None;
            let should_log = state.last_logged_failure.as_ref().is_none_or(|(last, at)| last != &key || at.elapsed() >= Duration::from_secs(15));
            if should_log {
                log_event(&service.store, "error", "V6S 自动切换状态读取失败", error.to_string(), None, app.map(|item| item.process_name.clone()), "auto");
                state.last_logged_failure = Some((key, Instant::now()));
            }
            return;
        }
    };
    let pid = match overview.role {
        scyrox::V6sConnectionRole::WiredMouse => scyrox::V6S_WIRED_PID,
        scyrox::V6sConnectionRole::Receiver => scyrox::V6S_RECEIVER_PID,
    };
    let active = overview.snapshot.active_profile_index;
    let device_id = if pid == scyrox::V6S_WIRED_PID { "scyrox-v6s-wired" } else { "scyrox-v6s-receiver" };
    let product_label = "赛洛斯 V6S";
    let default_target = if pid == scyrox::V6S_WIRED_PID {
        wired_default
    } else {
        receiver_default
    };
    let has_device_default = !default_target.is_keep();
    if has_device_default {
        *origin = None;
    }
    state.view.device_id = device_id.into();
    state.view.display_name = product_label.into();
    state.view.model_key = scyrox::V6S_MODEL_KEY.into();
    state.view.connected = true;
    state.view.active_profile = active + 1;
    state.view.error = None;
    let target = if settings.demo_mode || !settings.auto_switch_enabled || is_self {
        (None, TargetSpec::Keep)
    } else {
        match app {
            Some(app_ref) => rules::desired_target_for_identity(
                scenes,
                app_ref,
                device_id,
                scyrox::V6S_MODEL_KEY,
                default_target,
            ),
            None => (None, default_target.clone()),
        }
    };
    let (rule_id, target) = target;
    let uses_default = rule_id.is_none() && has_device_default;
    let TargetSpec::Onboard { slot } = target else {
        v6s_reset_candidate(state);
        // Keep/none: restore the slot that was active before automatic
        // override. Manual selections are never overwritten while no rule
        // applies.
        if let Some(original) = *origin {
            if active == original {
                *origin = None;
                state.view.state = "observing".into();
                state.view.message = "等待目标应用".into();
                return;
            }
            let reason = if is_self { "已切换到 Super WLHUB" } else if !settings.auto_switch_enabled { "自动切换已暂停" } else { "已离开目标应用" };
            let switch_result = {
                let Ok(_io_guard) = service.scyrox_io_lock.try_lock() else {
                    return;
                };
                scyrox::switch_v6s_profile(pid, original)
            };
            match switch_result {
                Ok(outcome) if outcome.success => {
                    service.record_scyrox_write_outcome(&outcome);
                    *origin = None;
                    state.last_failure = None;
                    state.view.state = "restored".into();
                    state.view.message = format!("{reason}，已恢复配置 {}", original + 1);
                    state.view.active_profile = original + 1;
                    log_event(&service.store, "auto", format!("已恢复 {product_label} 配置"), format!("{reason}，恢复配置 {}", original + 1), Some(original + 1), app.map(|a| a.process_name.clone()), "auto");
                }
                Ok(outcome) => {
                    service.record_scyrox_write_outcome(&outcome);
                    let message = format!("{product_label} 恢复失败：{}", outcome.message);
                    state.last_failure = Some((format!("restore:{original}"), Instant::now()));
                    state.view.state = "error".into();
                    state.view.message = format!("{message}，将自动重试");
                    state.view.error = Some(message.clone());
                    log_event(&service.store, "error", format!("自动恢复失败 · {product_label}"), message, Some(original + 1), app.map(|a| a.process_name.clone()), "auto");
                }
                Err(error) => {
                    state.last_failure = Some((format!("restore:{original}"), Instant::now()));
                    let message = format!("{product_label} 恢复失败：{error}");
                    state.view.state = "error".into();
                    state.view.message = format!("{message}，将自动重试");
                    state.view.error = Some(error.to_string());
                    log_event(&service.store, "error", format!("自动恢复失败 · {product_label}"), error.to_string(), Some(original + 1), app.map(|a| a.process_name.clone()), "auto");
                }
            }
        } else {
            state.view.target = None;
            state.view.target_label = "保持当前".into();
            state.view.matched_rule_id = None;
            state.view.candidate_since = None;
            if !settings.auto_switch_enabled {
                state.view.state = "disabled".into();
                state.view.message = "自动切换已暂停；仍可手动切换或编辑配置".into();
            } else if is_self {
                state.view.state = "observing".into();
                state.view.message = "正在使用 Super WLHUB 调整设备，保持当前配置".into();
            } else if app.is_none() {
                state.view.state = "observing".into();
                state.view.message = "等待前台窗口切换".into();
            } else {
                state.view.state = "observing".into();
                state.view.message = "等待目标应用".into();
            }
        }
        return;
    };
    if !(1..=4).contains(&slot) {
        v6s_reset_candidate(state);
        return;
    }
    let target_index = slot - 1;
    if active == target_index {
        v6s_reset_candidate(state);
        state.view.state = "switched".into();
        state.view.message = if uses_default {
            format!("当前已是默认配置 {slot}")
        } else {
            format!("当前配置 {slot} 已匹配目标应用")
        };
        state.view.target = Some(TargetSpec::Onboard { slot });
        state.view.matched_rule_id = rule_id.clone();
        if *origin == Some(target_index) {
            *origin = None;
        }
        return;
    }
    let process_key = app.map(|a| a.process_name.to_lowercase()).unwrap_or_default();
    let key = format!(
        "{process_key}|{slot}|{}",
        rule_id
            .as_deref()
            .unwrap_or(if uses_default { "default" } else { "fallback" })
    );
    if state.candidate_key.as_deref() != Some(key.as_str()) {
        state.candidate_key = Some(key.clone());
        state.candidate_since = Some(Instant::now());
        state.candidate_iso = Some(now_iso());
        state.last_failure = None;
    }
    state.view.state = "candidate".into();
    state.view.message = if uses_default {
        format!("等待切换至默认配置 {slot}")
    } else {
        format!("观察到目标应用，等待切换至配置 {slot}")
    };
    state.view.target = Some(TargetSpec::Onboard { slot });
    state.view.matched_rule_id = rule_id.clone();
    state.view.candidate_since = state.candidate_iso.clone();
    let elapsed = state.candidate_since.map(|since| since.elapsed().as_millis() as u64).unwrap_or(0);
    if elapsed < settings.debounce_ms {
        return;
    }
    if let Some((failure_key, at)) = &state.last_failure {
        if failure_key == &key && at.elapsed() < AUTO_FAILURE_RETRY {
            return;
        }
    }
    let switch_result = {
        let Ok(_io_guard) = service.scyrox_io_lock.try_lock() else {
            return;
        };
        scyrox::switch_v6s_profile(pid, target_index)
    };
    match switch_result {
        Ok(outcome) if outcome.success => {
            service.record_scyrox_write_outcome(&outcome);
            if !has_device_default && origin.is_none() {
                *origin = Some(active);
            }
            v6s_reset_candidate(state);
            state.last_failure = None;
            state.view.state = "switched".into();
            state.view.message = if uses_default {
                format!("已切换到默认配置 {slot}")
            } else {
                format!("已自动切换到配置 {slot}")
            };
            state.view.active_profile = target_index + 1;
            state.view.candidate_since = None;
            let process = app.map(|a| a.process_name.clone());
            let process_name = process.clone().unwrap_or_default();
            let (title, detail) = if uses_default {
                (
                    if process_name.is_empty() {
                        format!("已切换 {product_label} 到默认配置 {slot}")
                    } else {
                        format!("已为 {process_name} 将 {product_label} 切换到默认配置 {slot}")
                    },
                    format!("{product_label} · 默认配置 {slot}"),
                )
            } else {
                (
                    format!("已为 {process_name} 将 {product_label} 切换到配置 {slot}"),
                    format!("{product_label} · 配置 {slot} · 由共用自动切换规则应用"),
                )
            };
            log_event(
                &service.store,
                "auto",
                title,
                detail,
                Some(slot),
                process,
                "auto",
            );
        }
        Ok(outcome) => {
            service.record_scyrox_write_outcome(&outcome);
            state.last_failure = Some((key, Instant::now()));
            let message = format!("自动切换失败：{}，将自动重试", outcome.message);
            state.view.state = "error".into();
            state.view.message = message.clone();
            state.view.error = Some(message);
            log_event(&service.store, "error", format!("自动切换失败 · {product_label}"), outcome.message, Some(slot), app.map(|a| a.process_name.clone()), "auto");
        }
        Err(error) => {
            state.last_failure = Some((key, Instant::now()));
            let message = format!("自动切换失败：{error}，将自动重试");
            state.view.state = "error".into();
            state.view.message = message.clone();
            state.view.error = Some(message);
            log_event(&service.store, "error", format!("自动切换失败 · {product_label}"), error.to_string(), Some(slot), app.map(|a| a.process_name.clone()), "auto");
        }
    }
}

/// The V6S state machine must run again while a debounce candidate is pending
/// or after a failed transaction's retry backoff expires. Stable switched /
/// restored / observing states still avoid polling HID at the 100 ms cadence.
fn v6s_auto_evaluation_due(app_key: &str, last_key: &str, state: &DeviceLoopState) -> bool {
    external_auto::evaluation_due(app_key, last_key, state)
}

/// Apply one authoritative transport observation to the shared runtime list.
/// Absent removes every V6S entry; unreachable keeps the last known V6S
/// identity as a stable offline entry; online restores only the observed role.
fn apply_scyrox_presence_to_runtime(
    runtime: &mut AutoRuntime,
    observed: &ScyroxReadResult,
    presence: &ScyroxPresence,
) {
    runtime.devices.retain(|view| {
        if !view.device_id.starts_with("scyrox-v6s-") {
            return true;
        }
        if presence.availability == ScyroxAvailability::Absent {
            return false;
        }
        presence.device_id.as_deref() == Some(view.device_id.as_str())
    });
    match (observed, presence.availability) {
        (Ok(Some(overview)), ScyroxAvailability::Online) => {
            let id = scyrox_device_id_for_role(overview.role);
            let active = overview.snapshot.active_profile_index + 1;
            if let Some(view) = runtime.devices.iter_mut().find(|view| view.device_id == id) {
                let was_offline = view.state == "offline" || !view.connected;
                view.connected = true;
                view.error = None;
                if was_offline {
                    // Reconnected / newly attached: adopt the fresh active slot
                    // and let the auto-switch engine rebuild its target state.
                    view.active_profile = active;
                    view.state = "observing".into();
                    view.message = "等待目标应用".into();
                }
                // While already online, presence polling must not overwrite a
                // slot committed by a concurrent manual/auto transaction with
                // an older snapshot read.
            } else {
                runtime.devices.push(DeviceRuntimeView {
                    device_id: id.into(),
                    display_name: "赛洛斯 V6S".into(),
                    model_key: scyrox::V6S_MODEL_KEY.into(),
                    connected: true,
                    active_profile: active,
                    state: "observing".into(),
                    message: "V6S 在线，等待共用自动切换引擎评估".into(),
                    ..DeviceRuntimeView::default()
                });
            }
        }
        (_, ScyroxAvailability::Unreachable) => {
            if let Some(id) = presence.device_id.as_deref() {
                let index = match runtime.devices.iter().position(|view| view.device_id == id) {
                    Some(index) => index,
                    None => {
                        runtime.devices.push(DeviceRuntimeView {
                            device_id: id.into(),
                            display_name: "赛洛斯 V6S".into(),
                            model_key: scyrox::V6S_MODEL_KEY.into(),
                            ..DeviceRuntimeView::default()
                        });
                        runtime.devices.len() - 1
                    }
                };
                if let Some(view) = runtime.devices.get_mut(index) {
                    view.connected = false;
                    view.state = "offline".into();
                    view.message = "赛洛斯 V6S 未连接".into();
                    view.error = presence.error.clone();
                    view.candidate_since = None;
                }
            }
        }
        _ => {
            // Absent: the retain above already removed every stale V6S view.
            // A failed first probe (never online) must not invent a card.
        }
    }
}

/// Choose the one V6S runtime view that may be published for the current
/// transport state. The transport monitor owns presence; the auto-switch
/// worker may only enrich an online entry with its latest switch result.
fn v6s_runtime_view_for_presence(
    presence: &ScyroxPresence,
    local: &DeviceRuntimeView,
    existing: Option<&DeviceRuntimeView>,
) -> Option<DeviceRuntimeView> {
    match presence.availability {
        ScyroxAvailability::Online => {
            let expected = presence.device_id.as_deref()?;
            if !local.device_id.is_empty() && local.device_id == expected && local.connected {
                let mut view = local.clone();
                view.connected = true;
                Some(view)
            } else {
                existing
                    .filter(|view| view.device_id == expected)
                    .cloned()
                    .map(|mut view| {
                        view.connected = true;
                        view
                    })
            }
        }
        ScyroxAvailability::Unreachable => {
            let id = presence.device_id.as_deref()?;
            let mut view = existing
                .filter(|view| view.device_id == id)
                .cloned()
                .unwrap_or_else(|| DeviceRuntimeView {
                    device_id: id.into(),
                    display_name: "赛洛斯 V6S".into(),
                    model_key: scyrox::V6S_MODEL_KEY.into(),
                    ..DeviceRuntimeView::default()
                });
            view.connected = false;
            view.state = "offline".into();
            view.message = "赛洛斯 V6S 未连接".into();
            view.error = presence.error.clone();
            view.candidate_since = None;
            Some(view)
        }
        ScyroxAvailability::Absent => None,
    }
}

/// Oyrein has one logical identity, independent of whether the host currently
/// sees its wired mouse or its 2.4 GHz receiver. A transport observation is
/// authoritative for online/offline state and must never overwrite an active
/// candidate/manual result merely because a poll returned slightly earlier.
fn apply_oyrein_presence_to_runtime(runtime: &mut AutoRuntime, snapshot: &OyreinSnapshot) {
    use crate::oyrein_session::OyreinAvailability;
    if snapshot.availability == OyreinAvailability::Absent {
        runtime.devices.retain(|view| view.device_id != OYREIN_DEVICE_ID);
        return;
    }
    let index = match runtime.devices.iter().position(|view| view.device_id == OYREIN_DEVICE_ID) {
        Some(index) => index,
        None => {
            runtime.devices.push(DeviceRuntimeView {
                device_id: OYREIN_DEVICE_ID.into(),
                display_name: "由刃 PONG ZERO".into(),
                model_key: OYREIN_MODEL_KEY.into(),
                ..DeviceRuntimeView::default()
            });
            runtime.devices.len() - 1
        }
    };
    let view = &mut runtime.devices[index];
    if snapshot.availability == OyreinAvailability::Unreachable {
        view.connected = false;
        view.state = "offline".into();
        view.message = "由刃 PONG ZERO 未连接".into();
        view.error = snapshot.error.clone();
        view.candidate_since = None;
        view.active_profile = snapshot.active_profile.unwrap_or(view.active_profile).clamp(1, 3);
        return;
    }
    let was_offline = !view.connected || view.state == "offline";
    view.connected = true;
    view.model_key = OYREIN_MODEL_KEY.into();
    view.display_name = "由刃 PONG ZERO".into();
    if let Some(active) = snapshot.active_profile {
        if was_offline || view.state == "observing" || view.state == "idle" {
            view.active_profile = active.clamp(1, 3);
        }
    }
    if was_offline {
        view.state = "observing".into();
        view.message = "等待目标应用".into();
        view.error = None;
        view.candidate_since = None;
    } else {
        // Keep a more specific activity state (candidate / switched / manual
        // hold / error.) Transport health alone does not cancel an override.
        view.error = if view.state == "error" { view.error.clone() } else { None };
    }
}

fn oyrein_online_runtime_view(
    snapshot: &OyreinSnapshot,
    local: &DeviceRuntimeView,
    existing: Option<&DeviceRuntimeView>,
) -> DeviceRuntimeView {
    let mut view = if !local.connected {
        existing.cloned().unwrap_or_else(|| DeviceRuntimeView {
            device_id: OYREIN_DEVICE_ID.into(),
            ..DeviceRuntimeView::default()
        })
    } else {
        local.clone()
    };
    view.device_id = OYREIN_DEVICE_ID.into();
    view.display_name = "由刃 PONG ZERO".into();
    view.model_key = OYREIN_MODEL_KEY.into();
    view.connected = true;
    view.active_profile = snapshot.active_profile.unwrap_or(view.active_profile).clamp(1, 3);
    view.error = None;
    view
}

/// Per-evaluation I/O for Oyrein. No reads are issued before a matching rule
/// or an outstanding override requires them. The provider's one-write-and-
/// readback switch is returned to the shared controller as its confirmed slot.
fn drive_oyrein_auto_switch(
    oyrein: &OyreinManager,
    settings: &AppSettings,
    scenes: &[SceneRule],
    app: Option<&ForegroundApp>,
    is_self: bool,
    default_target: &TargetSpec,
    state: &mut DeviceLoopState,
    origin: &mut Option<u8>,
) -> (
    bool,
    bool,
    Vec<(String, String, String, Option<u8>, Option<String>)>,
) {
    let ctx = EngineContext {
        device_id: OYREIN_DEVICE_ID,
        model_key: OYREIN_MODEL_KEY,
        product_label: "由刃 PONG ZERO",
        profile_count: oyrein::OYREIN_PROFILE_COUNT,
        settings,
        scenes,
        app,
        is_self,
        default_target,
    };
    let manager = oyrein;
    let mut logs: Vec<(String, String, String, Option<u8>, Option<String>)> = Vec::new();
    let mut busy = false;
    let mut io = EngineIo {
        read: || match manager.read_active() {
            Ok(snapshot) => Ok(snapshot
                .active_profile
                .map(ReadProfile::Active)
                .unwrap_or(ReadProfile::Absent)),
            Err(oyrein::OyreinError::Busy) => {
                busy = true;
                Ok(ReadProfile::Busy)
            }
            Err(error) => Err(error.to_string()),
        },
        switch: |slot| {
            manager
                .switch_active(slot, false)
                .map(|snapshot| snapshot.active_profile.unwrap_or(0))
                .map_err(|error| error.to_string())
        },
        log: |kind: &str, title: &str, detail: &str, profile: Option<u8>, process: Option<String>| {
            logs.push((kind.into(), title.into(), detail.into(), profile, process));
        },
    };
    let evaluated = external_auto::evaluate(&ctx, state, origin, &mut io);
    if !evaluated && busy {
        let pending = if settings.auto_switch_enabled && !settings.demo_mode && !is_self {
            match app {
                Some(app) => rules::desired_target_for_identity(
                    scenes,
                    app,
                    OYREIN_DEVICE_ID,
                    OYREIN_MODEL_KEY,
                    default_target,
                )
                .1,
                None => default_target.clone(),
            }
        } else {
            TargetSpec::Keep
        };
        state.view.device_id = OYREIN_DEVICE_ID.into();
        state.view.display_name = "由刃 PONG ZERO".into();
        state.view.model_key = OYREIN_MODEL_KEY.into();
        state.view.connected = true;
        state.view.error = None;
        state.view.matched_rule_id = None;
        state.view.candidate_since = None;
        state.view.state = "pending".into();
        state.view.message = "由刃配置页占用中，离开页面后继续自动切换".into();
        state.view.target = if pending.is_keep() {
            None
        } else {
            Some(pending.clone())
        };
        state.view.target_label = match pending {
            TargetSpec::Onboard { slot } => format!("配置 {slot}"),
            _ => "保持当前".into(),
        };
    }
    (evaluated, busy, logs)
}

#[derive(Default)]
struct OyreinLoop {
    state: ExternalLoopState,
    seen_epoch: u64,
    seen_presence_revision: u64,
    last_key: String,
    /// A failed/unconfirmed manual attempt may have reached the mouse. Its
    /// last-known slot is held for this app until a fresh read succeeds.
    manual_uncertain: bool,
    last_busy_key: String,
}

impl OyreinLoop {
    fn new() -> Self {
        Self { last_key: "__init__".into(), ..Self::default() }
    }
}

fn oyrein_auto_tick(
    service: &HubService,
    settings: &AppSettings,
    scenes: &[SceneRule],
    app: Option<&ForegroundApp>,
    is_self: bool,
    tick: &mut OyreinLoop,
) {
    let default_target = service.store.device_default_target(OYREIN_DEVICE_ID);
    let app_key = format!(
        "{}|{}|{}|{}|{:?}",
        app.map(|a| a.process_name.to_lowercase()).unwrap_or_default(),
        app.map(|a| a.window_title.as_str()).unwrap_or(""),
        settings.auto_switch_enabled,
        is_self,
        default_target,
    );
    if settings.demo_mode {
        tick.state = ExternalLoopState::default();
        tick.last_key = "__init__".into();
        tick.seen_presence_revision = 0;
        tick.manual_uncertain = false;
        tick.last_busy_key.clear();
        let mut shared = service.oyrein_auto.lock().unwrap();
        shared.origin = None;
        shared.manual_view = None;
                shared.manual_epoch = service.oyrein.snapshot().manual_epoch.max(shared.manual_epoch);
        tick.seen_epoch = shared.manual_epoch;
        return;
    }
    let snapshot = service.oyrein.snapshot();
    if snapshot.presence_revision != tick.seen_presence_revision {
        // A disconnect, reconnect or wired/receiver role change invalidates
        // every older local candidate and manual snapshot.
        let first_observation = tick.seen_presence_revision == 0;
        tick.seen_presence_revision = snapshot.presence_revision;
        tick.state.reset_for_presence();
        tick.last_key = "__presence__".into();
        let mut shared = service.oyrein_auto.lock().unwrap();
        shared.origin = None;
        // The controller can start after a hub button already recorded its
        // pending manual view. First observation must not discard that
        // current-generation handoff; a later real presence change still does.
        if !first_observation {
            shared.manual_view = None;
            tick.manual_uncertain = false;
        }
        tick.seen_epoch = snapshot.manual_epoch.max(shared.manual_epoch);
    }
    let mut origin = {
        let mut shared = service.oyrein_auto.lock().unwrap();
        // A button sampled before this iteration must not be rolled back by
        // an older manager snapshot still in flight.
        let latest_epoch = snapshot.manual_epoch.max(shared.manual_epoch);
        let manual_changed = latest_epoch != tick.seen_epoch;
        let pending_manual_view = shared.manual_view.is_some();
        if manual_changed || pending_manual_view {
            tick.seen_epoch = latest_epoch;
            shared.manual_epoch = latest_epoch;
            shared.origin = None;
            tick.state.reset_candidate();
            tick.state.last_failure = None;
            if let Some(mut view) = shared.manual_view.take() {
                tick.manual_uncertain = view.state == "error" && view.error.is_some();
                if let Some(slot) = snapshot.manual_slot {
                    view.active_profile = slot.clamp(1, 3);
                }
                tick.state.view = view;
            } else if let Some(slot) = snapshot.manual_slot {
                tick.manual_uncertain = false;
                let mut view = if tick.state.view.device_id == OYREIN_DEVICE_ID {
                    tick.state.view.clone()
                } else {
                    DeviceRuntimeView {
                        device_id: OYREIN_DEVICE_ID.into(),
                        display_name: "由刃 PONG ZERO".into(),
                        model_key: OYREIN_MODEL_KEY.into(),
                        ..DeviceRuntimeView::default()
                    }
                };
                let slot = slot.clamp(1, 3);
                view.connected = true;
                view.active_profile = slot;
                view.state = "switched".into();
                view.message = format!("已在由刃页面手动切换到配置 {slot}");
                view.target = Some(TargetSpec::Onboard { slot });
                view.target_label = format!("配置 {slot}");
                view.matched_rule_id = None;
                view.candidate_since = None;
                view.error = None;
                view.last_switch = Some(LastSwitch {
                    timestamp: now_iso(),
                    process_name: String::new(),
                    profile: slot,
                    rule_id: None,
                    source: "manual".into(),
                    success: true,
                    message: view.message.clone(),
                });
                tick.state.view = view;
                log_event(
                    &service.store,
                    "manual",
                    format!("已在由刃页面手动切换到配置 {slot}"),
                    "由原站界面发起；自动规则暂不覆盖当前应用",
                    Some(slot),
                    None,
                    "manual",
                );
            } else {
                tick.manual_uncertain = false;
            }
            // A manual choice is a fresh baseline for the current app. It is
            // held until the foreground application actually changes.
            tick.last_key = app_key.clone();
        }
        shared.origin
    };
    if tick.manual_uncertain && snapshot.error.is_none() {
        if let Some(slot) = snapshot.active_profile.filter(|slot| (1..=3).contains(slot)) {
            // An independent successful probe resolves the unknown outcome.
            // The current app remains a held manual baseline (`last_key` is
            // unchanged), so nothing is resent automatically for it.
            if tick.state.view.state == "error" {
                tick.state.view.active_profile = slot;
                tick.state.view.state = "observing".into();
                tick.state.view.message = format!("已重新读取由刃当前配置 {slot}");
                tick.state.view.error = None;
                tick.state.view.target = None;
                tick.state.view.target_label = "保持当前".into();
            }
            // Publish the resolved observation immediately so a poll issued
            // before the next auto projection does not display stale error.
            let mut runtime = service.runtime.lock().unwrap();
            if let Some(view) = runtime.devices.iter_mut().find(|v| v.device_id == OYREIN_DEVICE_ID) {
                view.connected = true;
                view.active_profile = slot;
                view.state = tick.state.view.state.clone();
                view.message = tick.state.view.message.clone();
                view.error = None;
                view.target = None;
                view.target_label = "保持当前".into();
            }
            tick.manual_uncertain = false;
        }
    }
    if snapshot.availability == OyreinAvailability::Online
        && external_auto::evaluation_due(&app_key, &tick.last_key, &tick.state)
    {
        // The typed manager exposes one confirmed SET+readback per call.
        let (evaluated, busy, logs) = drive_oyrein_auto_switch(
            &service.oyrein,
            settings,
            scenes,
            app,
            is_self,
            &default_target,
            &mut tick.state,
            &mut origin,
        );
        for (kind, title, detail, profile, process) in logs {
            log_event(&service.store, &kind, title, detail, profile, process, "auto");
        }
        if evaluated {
            tick.manual_uncertain = false;
            tick.last_busy_key.clear();
        } else if busy && tick.last_busy_key != app_key {
            log_event(
                &service.store,
                "auto",
                "由刃配置页占用中，自动切换暂挂",
                "离开由刃配置页或隐藏窗口后继续评估",
                None,
                app.map(|item| item.process_name.clone()),
                "auto",
            );
            tick.last_busy_key = app_key.clone();
        }
        let mut shared = service.oyrein_auto.lock().unwrap();
        let latest_epoch = service.oyrein.snapshot().manual_epoch.max(shared.manual_epoch);
        if latest_epoch == tick.seen_epoch {
            if evaluated {
                shared.origin = origin;
            }
        } else {
            // A page or hub manual action won while evaluation was running.
            // Discard its stale origin. Keep the confirmed manual view for a
            // later tick instead of dropping the takeover notification here.
            tick.state.reset_candidate();
            tick.last_key = "__manual__".into();
        }
        if evaluated {
            tick.last_key = app_key;
        }
    }
}

fn oyrein_runtime_project(
    runtime: &mut AutoRuntime,
    snapshot: &OyreinSnapshot,
    shared: &Mutex<ExternalShared>,
    tick: Option<&OyreinLoop>,
) {
    let existing = runtime.devices.iter().find(|v| v.device_id == OYREIN_DEVICE_ID).cloned();
    match snapshot.availability {
        OyreinAvailability::Absent => {}
        OyreinAvailability::Unreachable => {
            let mut view = existing.unwrap_or_else(|| DeviceRuntimeView {
                device_id: OYREIN_DEVICE_ID.into(),
                display_name: "由刃 PONG ZERO".into(),
                model_key: OYREIN_MODEL_KEY.into(),
                ..DeviceRuntimeView::default()
            });
            view.connected = false;
            view.state = "offline".into();
            view.message = "由刃 PONG ZERO 未连接".into();
            view.error = snapshot.error.clone();
            view.candidate_since = None;
            runtime.devices.push(view);
        }
        OyreinAvailability::Online => {
            let pending = shared.lock().unwrap().manual_view.clone();
            let manual_in_flight = pending.is_some()
                || tick.is_some_and(|t| snapshot.manual_epoch != t.seen_epoch);
            let mut view = if let Some(view) = pending {
                view
            } else {
                tick.map(|t| t.state.view.clone())
                    .filter(|v| v.device_id == OYREIN_DEVICE_ID && v.connected)
                    .unwrap_or_else(|| existing.unwrap_or_else(|| oyrein_online_runtime_view(
                        snapshot, &DeviceRuntimeView::default(), None,
                    )))
            };
            view.device_id = OYREIN_DEVICE_ID.into();
            view.display_name = "由刃 PONG ZERO".into();
            view.model_key = OYREIN_MODEL_KEY.into();
            view.connected = true;
            if manual_in_flight || matches!(view.state.as_str(), "observing" | "disabled") {
                if let Some(slot) = snapshot.active_profile {
                    view.active_profile = slot.clamp(1, 3);
                }
            } else if view.state == "switched" && view.error.is_none() {
                // A confirmed manual view owns its slot; a probe taken before
                // the cooperative settle can briefly lag behind that action.
            }
            if view.state == "error"
                && tick.is_some_and(|t| t.manual_uncertain)
                && snapshot.error.is_none()
            {
                // A fresh independent read after an unconfirmed manual SET
                // replaces the last-known slot. It is still not an automatic
                // write: the controller holds this app as the manual baseline.
                if let Some(slot) = snapshot.active_profile.filter(|slot| (1..=3).contains(slot)) {
                    view.active_profile = slot;
                    view.state = "observing".into();
                    view.message = format!("已重新读取由刃当前配置 {slot}");
                    view.error = None;
                    view.target = None;
                    view.target_label = "保持当前".into();
                }
            }
            if manual_in_flight && snapshot.manual_slot.is_some() {
                view.active_profile = snapshot.manual_slot.unwrap().clamp(1, 3);
            }
            runtime.devices.push(view);
        }
    }
}

fn oyrein_monitor_loop(weak: Weak<HubService>) {
    loop {
        let Some(service) = weak.upgrade() else {
            return;
        };
        if service.quit.load(Ordering::SeqCst) {
            return;
        }
        service.refresh_oyrein_presence();
        drop(service);
        sleep(Duration::from_millis(900));
    }
}

fn auto_switch_loop(weak: Weak<HubService>) {
    let self_exe = std::env::current_exe()
        .ok()
        .and_then(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().to_lowercase())
        })
        .unwrap_or_default();
    let mut states: HashMap<String, DeviceLoopState> = HashMap::new();
    let mut v6s_state = DeviceLoopState::default();
    let mut v6s_seen_epoch: u64 = 0;
    let mut v6s_seen_presence_revision: u64 = 0;
    let mut v6s_last_key = String::from("__init__");
    let mut oyrein_loop = OyreinLoop::new();

    loop {
        sleep(AUTO_LOOP_INTERVAL);
        let Some(service) = weak.upgrade() else {
            return;
        };
        if service.quit.load(Ordering::SeqCst) {
            return;
        }
        let settings = service.store.settings();
        let default_targets = service.store.device_default_targets();
        let (inputs, foreground_override) = {
            let backend = service.backend.lock().unwrap();
            let override_app = if settings.demo_mode {
                backend.demo_foreground_override.clone()
            } else {
                None
            };
            let inputs = backend
                .devices
                .iter()
                .map(|device| DeviceInput {
                    record: device.record.clone(),
                    snapshot: device.snapshot(),
                    error: device.error.clone(),
                    sleeping: device.sleeping,
                    suppressed: device.manual_suppressed_process.clone(),
                    software_profile: device
                        .software_session
                        .as_ref()
                        .map(|session| (session.profile_id.clone(), session.workspace_slot)),
                    auto_origin_profile: device.auto_origin_profile,
                    default_target: default_targets
                        .get(&device.record.id)
                        .cloned()
                        .unwrap_or(TargetSpec::Keep),
                })
                .collect::<Vec<_>>();
            (inputs, override_app)
        };
        let app = foreground_override.or_else(foreground::get_foreground_app);
        let process_key = app
            .as_ref()
            .map(|item| item.process_name.to_lowercase())
            .unwrap_or_default();
        let is_self = !process_key.is_empty()
            && (process_key == self_exe
                || process_key == "huan-hub-local.exe"
                || process_key == "huan-hub-local");
        let scenes = service.store.scenes();
        let local_profiles = service.store.local_profiles();
        states.retain(|id, _| inputs.iter().any(|input| &input.record.id == id));

        for input in &inputs {
            let id = input.record.id.clone();
            let state = states.entry(id.clone()).or_insert_with(|| DeviceLoopState {
                view: DeviceRuntimeView {
                    device_id: id.clone(),
                    display_name: input.record.display_name.clone(),
                    model_key: input.record.model_key.clone(),
                    state: "idle".into(),
                    message: "等待自动引擎评估".into(),
                    ..DeviceRuntimeView::default()
                },
                ..DeviceLoopState::default()
            });
            refresh_view_basics(&mut state.view, input);

            // Manual hold is per device and cleared as soon as foreground changes.
            let mut suppressed = input.suppressed.clone();
            if let (Some(sup), Some(_)) = (suppressed.as_deref(), app.as_ref()) {
                if sup != process_key {
                    if let Some(device) = service.backend.lock().unwrap().find_mut(&id) {
                        device.manual_suppressed_process = None;
                    }
                    suppressed = None;
                }
            }
            state.view.suppressed_process = suppressed.clone();
            state.view.last_switch = state.last_switch.clone();

            let reset_candidate = |state: &mut DeviceLoopState| {
                state.candidate_key = None;
                state.candidate_since = None;
                state.candidate_iso = None;
            };

            if input.sleeping {
                reset_candidate(state);
                state.view.state = "sleeping".into();
                state.view.message = "设备睡眠中，移动鼠标即可唤醒".into();
                state.view.target = None;
                state.view.target_label = "保持原选择".into();
                state.view.matched_rule_id = None;
                state.view.candidate_since = None;
                state.view.connected = true;
                state.view.error = None;
                continue;
            }

            // Offline is a transport fact, independent of the foreground app,
            // pause state or whether the UI itself is focused. Never present a
            // missing device as observing/guarding.
            if input.snapshot.is_none() {
                reset_candidate(state);
                state.view.state = "offline".into();
                state.view.message = input
                    .error
                    .clone()
                    .unwrap_or_else(|| "设备离线；连接后将自动补齐目标配置".into());
                state.view.connected = false;
                state.view.error = input.error.clone();
                state.view.candidate_since = None;
                continue;
            }

            let Some(app_ref) = app.as_ref() else {
                reset_candidate(state);
                if restore_auto_override_now(&service, state, input, None, "已离开目标应用") {
                    continue;
                }
                state.last_failure = None;
                state.view.state = "observing".into();
                state.view.message = if settings.demo_mode {
                    "演示模式：等待模拟前台应用".into()
                } else {
                    "等待前台窗口切换".into()
                };
                state.view.target = None;
                state.view.target_label = "保持当前".into();
                state.view.matched_rule_id = None;
                state.view.candidate_since = None;
                continue;
            };
            if !settings.auto_switch_enabled {
                reset_candidate(state);
                if restore_auto_override_now(
                    &service,
                    state,
                    input,
                    app.as_ref(),
                    "自动切换已暂停",
                ) {
                    continue;
                }
                state.view.state = "disabled".into();
                state.view.message = "自动切换已暂停；仍可手动切换或编辑配置".into();
                state.view.target = None;
                state.view.target_label = "保持当前".into();
                state.view.matched_rule_id = None;
                state.view.candidate_since = None;
                continue;
            }
            if is_self {
                reset_candidate(state);
                if restore_auto_override_now(
                    &service,
                    state,
                    input,
                    app.as_ref(),
                    "已切换到 HUAN HUB Local",
                ) {
                    continue;
                }
                state.view.state = "observing".into();
                state.view.message = "正在使用 HUAN HUB Local 调整设备，保持当前配置".into();
                state.view.target = None;
                state.view.target_label = "保持当前".into();
                state.view.matched_rule_id = None;
                state.view.candidate_since = None;
                continue;
            }

            let (rule_id, target) = rules::desired_target_for_device_with_fallback(
                &scenes,
                app_ref,
                &input.record,
                &input.default_target,
            );
            let using_default = rule_id.is_none() && !input.default_target.is_keep();
            let label = target_label(&target, &local_profiles, &id);
            state.view.target = Some(target.clone());
            state.view.target_label = label.clone();
            state.view.matched_rule_id = rule_id.clone();
            if suppressed.as_deref() == Some(process_key.as_str()) {
                reset_candidate(state);
                state.view.state = "manual_hold".into();
                state.view.message = format!(
                    "已手动选择配置 {}，并作为 {} 新的原选择配置；当前应用期间不再自动覆盖，离开后仍保持",
                    input.snapshot.as_ref().map(|s| s.active_profile).unwrap_or(1),
                    input.record.display_name
                );
                state.view.candidate_since = None;
                continue;
            }

            let Some(snapshot) = input.snapshot.as_ref() else {
                reset_candidate(state);
                state.view.state = "offline".into();
                state.view.message = input
                    .error
                    .clone()
                    .unwrap_or_else(|| "设备离线；连接后将自动补齐目标配置".into());
                state.view.connected = false;
                state.view.error = input.error.clone();
                state.view.candidate_since = None;
                continue;
            };

            let mut action: Option<DeviceAction> = None;
            let mut already_message: Option<String> = None;
            let mut action_error: Option<String> = None;
            let mut keep_original = false;
            match &target {
                TargetSpec::Keep => {
                    keep_original = true;
                    let reason = format!("{} 不是自动切换目标", app_ref.process_name);
                    if restore_auto_override_now(
                        &service,
                        state,
                        input,
                        Some(app_ref),
                        &reason,
                    ) {
                        continue;
                    }
                    {
                        already_message = Some(if rule_id.is_some() {
                            format!("{} 的目标为保持原配置，{} 保持配置 {}", app_ref.process_name, input.record.display_name, snapshot.active_profile)
                        } else {
                            format!(
                                "{} 不是自动切换目标，{} 保持原选择配置 {}",
                                app_ref.process_name, input.record.display_name, snapshot.active_profile
                            )
                        });
                    }
                }
                TargetSpec::Onboard { slot } => {
                    let model = catalog::find_by_key(&input.record.model_key)
                        .expect("device records are validated against the catalog");
                    if !(1..=model.capabilities.profile_count).contains(slot) {
                        action_error = Some(format!(
                            "场景请求配置 {slot}，但 {} 仅支持 1..={}",
                            input.record.display_name, model.capabilities.profile_count
                        ));
                    } else if input.software_profile.is_some() || snapshot.active_profile != *slot {
                        action = Some(DeviceAction::Onboard(*slot));
                    } else {
                        already_message = Some(if rule_id.is_some() {
                            format!(
                                "{} 匹配 {} → 配置 {slot}，当前已生效",
                                app_ref.process_name, input.record.display_name
                            )
                        } else {
                            format!(
                                "{} 使用 {} 默认配置：配置 {slot}，当前已生效",
                                app_ref.process_name, input.record.display_name
                            )
                        });
                    }
                }
                TargetSpec::Local { profile_id } => {
                    if let Some(local) = local_profiles
                        .iter()
                        .find(|profile| profile.device_id == id && profile.id == *profile_id)
                    {
                        let already_applied = input.software_profile.as_ref().is_some_and(
                            |(current_profile, workspace_slot)| {
                                current_profile == profile_id
                                    && snapshot
                                        .profiles
                                        .get((*workspace_slot - 1) as usize)
                                        .is_some_and(|actual| {
                                            let mut desired = local.settings.clone();
                                            desired.id = *workspace_slot;
                                            desired.semantically_equal(actual)
                                        })
                            },
                        );
                        if already_applied {
                            already_message = Some(format!(
                                "{} 对 {} 使用本地配置“{}”，当前已生效",
                                app_ref.process_name, input.record.display_name, local.name
                            ));
                        } else {
                            action = Some(DeviceAction::Local {
                                profile_id: profile_id.clone(),
                            });
                        }
                    } else {
                        action_error = Some(format!(
                            "场景目标引用本地配置“{profile_id}”，但它不属于 {}",
                            input.record.display_name
                        ));
                    }
                }
            }
            if let Some(err) = action_error {
                reset_candidate(state);
                state.view.state = "error".into();
                state.view.message = err.clone();
                state.view.error = Some(err);
                state.view.candidate_since = None;
                continue;
            }
            if let Some(message) = already_message {
                reset_candidate(state);
                state.last_failure = None;
                state.view.state = if keep_original { "restored" } else { "observing" }.into();
                state.view.message = message;
                state.view.error = None;
                state.view.candidate_since = None;
                state.view.active_profile = snapshot.active_profile;
                state.view.active_local_profile_id =
                    input.software_profile.as_ref().map(|(pid, _)| pid.clone());
                continue;
            }
            let Some(action) = action else {
                continue;
            };
            let key = format!(
                "{}|{}|{}",
                process_key,
                action_key(&action),
                rule_id.as_deref().unwrap_or("fallback")
            );
            if state.candidate_key.as_deref() != Some(key.as_str()) {
                state.candidate_key = Some(key.clone());
                state.candidate_since = Some(Instant::now());
                state.candidate_iso = Some(now_iso());
                state.last_failure = None;
            }
            let elapsed = state
                .candidate_since
                .map(|since| since.elapsed().as_millis() as u64)
                .unwrap_or(0);
            if elapsed < settings.debounce_ms {
                let remaining = settings.debounce_ms.saturating_sub(elapsed);
                state.view.state = "candidate".into();
                state.view.message = format!(
                    "检测到 {}，{remaining} ms 后为 {} 应用“{}”",
                    app_ref.process_name, input.record.display_name, label
                );
                state.view.candidate_since = state.candidate_iso.clone();
                continue;
            }
            if let Some((failure_key, at)) = &state.last_failure {
                if failure_key == &key && at.elapsed() < AUTO_FAILURE_RETRY {
                    let remaining = AUTO_FAILURE_RETRY
                        .saturating_sub(at.elapsed())
                        .as_millis()
                        .max(1);
                    state.view.state = "error".into();
                    state.view.message = format!(
                        "{} 上次应用失败，{} ms 后重试",
                        input.record.display_name, remaining
                    );
                    state.view.candidate_since = state.candidate_iso.clone();
                    continue;
                }
            }

            let outcome: Result<LastSwitch, String> = match &action {
                DeviceAction::Onboard(slot) => match service.perform_switch(
                    *slot,
                    &id,
                    rule_id.clone(),
                    Some(app_ref.clone()),
                    "auto",
                ) {
                    Ok(()) => {
                        let message = if using_default {
                            format!(
                                "已为 {} 将 {} 切换到默认配置 {slot}",
                                app_ref.process_name, input.record.display_name
                            )
                        } else {
                            format!(
                                "已为 {} 将 {} 切换到配置 {slot}",
                                app_ref.process_name, input.record.display_name
                            )
                        };
                        Ok(LastSwitch {
                            timestamp: now_iso(),
                            process_name: app_ref.process_name.clone(),
                            profile: *slot,
                            rule_id: rule_id.clone(),
                            source: "auto".into(),
                            success: true,
                            message,
                        })
                    }
                    Err(err) => Err(err),
                },
                DeviceAction::Local { profile_id } => match service.apply_local_profile(
                    &id,
                    profile_id,
                    Some(app_ref.clone()),
                    rule_id.clone(),
                    "auto",
                ) {
                    Ok((workspace_slot, local_name)) => Ok(LastSwitch {
                        timestamp: now_iso(),
                        process_name: app_ref.process_name.clone(),
                        profile: workspace_slot,
                        rule_id: rule_id.clone(),
                        source: "auto".into(),
                        success: true,
                        message: format!(
                            "已为 {} 在 {} 上应用本地配置“{}”",
                            app_ref.process_name, input.record.display_name, local_name
                        ),
                    }),
                    Err(err) => Err(err),
                },
            };
            match outcome {
                Ok(last) => {
                    reset_candidate(state);
                    state.last_failure = None;
                    state.last_switch = Some(last.clone());
                    state.view.last_switch = Some(last.clone());
                    state.view.state = "switched".into();
                    state.view.message = last.message.clone();
                    state.view.error = None;
                    state.view.target = Some(target.clone());
                    state.view.target_label = label.clone();
                    state.view.matched_rule_id = rule_id;
                    state.view.candidate_since = None;
                    let fresh = {
                        let backend = service.backend.lock().unwrap();
                        backend.find(&id).and_then(|device| device.snapshot())
                    };
                    if let Some(fresh) = fresh {
                        state.view.active_profile = fresh.active_profile;
                        state.view.connected = fresh.connected;
                    }
                    state.view.active_local_profile_id = match &action {
                        DeviceAction::Local { .. } => {
                            service
                                .backend
                                .lock()
                                .unwrap()
                                .find(&id)
                                .and_then(|device| device.software_session.as_ref())
                                .map(|session| session.profile_id.clone())
                        }
                        _ => None,
                    };
                }
                Err(err) => {
                    state.last_failure = Some((key.clone(), Instant::now()));
                    let message = format!("{} 自动切换失败：{err}", input.record.display_name);
                    let should_log = match &state.last_logged_failure {
                        Some((logged_key, at))
                            if logged_key == &key && at.elapsed() < Duration::from_secs(15) =>
                        {
                            false
                        }
                        _ => true,
                    };
                    if should_log {
                        log_event(
                            &service.store,
                            "error",
                            format!("自动切换失败 · {}", input.record.display_name),
                            message.clone(),
                            match &target {
                                TargetSpec::Onboard { slot } => Some(*slot),
                                _ => None,
                            },
                            Some(app_ref.process_name.clone()),
                            "auto",
                        );
                        state.last_logged_failure = Some((key, Instant::now()));
                    }
                    state.view.state = "error".into();
                    state.view.message = message.clone();
                    state.view.error = Some(message);
                    state.view.candidate_since = state.candidate_iso.clone();
                    state.view.target = Some(target);
                    state.view.target_label = label;
                    state.view.matched_rule_id = rule_id;
                    if let Some(device) = service.backend.lock().unwrap().find(&id) {
                        if let Some(fresh) = device.snapshot() {
                            state.view.active_profile = fresh.active_profile;
                            state.view.connected = fresh.connected;
                        }
                        state.view.active_local_profile_id = device
                            .software_session
                            .as_ref()
                            .map(|session| session.profile_id.clone());
                    }
                }
            }
        }

        if settings.demo_mode {
            v6s_state = DeviceLoopState::default();
            v6s_last_key = String::from("__init__");
            v6s_seen_presence_revision = 0;
            let mut v6s_auto = service.v6s_auto.lock().unwrap();
            v6s_auto.origin = None;
            v6s_auto.manual_view = None;
            v6s_seen_epoch = v6s_auto.manual_epoch;
        } else {
            let presence = service.scyrox_presence();
            if presence.revision != v6s_seen_presence_revision {
                // Presence is owned by the dedicated transport monitor. A
                // disconnect, reconnect or wired/receiver role change makes
                // every older local view and manual snapshot stale.
                v6s_seen_presence_revision = presence.revision;
                v6s_reset_candidate(&mut v6s_state);
                v6s_state.last_failure = None;
                v6s_state.last_logged_failure = None;
                v6s_state.view = DeviceRuntimeView::default();
                v6s_last_key = String::from("__presence__");
                let mut v6s_auto = service.v6s_auto.lock().unwrap();
                v6s_seen_epoch = v6s_auto.manual_epoch;
                v6s_auto.manual_view = None;
            }
            let (mut v6s_origin, epoch_before) = {
                let v6s_auto = service.v6s_auto.lock().unwrap();
                if v6s_auto.manual_epoch != v6s_seen_epoch {
                    v6s_seen_epoch = v6s_auto.manual_epoch;
                    v6s_reset_candidate(&mut v6s_state);
                    v6s_state.last_failure = None;
                    if let Some(view) = v6s_auto.manual_view.clone() {
                        v6s_state.view = view;
                    }
                }
                (v6s_auto.origin, v6s_seen_epoch)
            };
            let wired_default = default_targets
                .get("scyrox-v6s-wired")
                .cloned()
                .unwrap_or(TargetSpec::Keep);
            let receiver_default = default_targets
                .get("scyrox-v6s-receiver")
                .cloned()
                .unwrap_or(TargetSpec::Keep);
            let app_key = format!(
                "{}|{}|{}|{}|{:?}|{:?}",
                process_key,
                app.as_ref().map(|a| a.window_title.as_str()).unwrap_or(""),
                settings.auto_switch_enabled,
                is_self,
                wired_default,
                receiver_default,
            );
            if presence.availability == ScyroxAvailability::Online
                && v6s_auto_evaluation_due(&app_key, &v6s_last_key, &v6s_state)
            {
                drive_v6s_auto_switch(
                    &service,
                    &settings,
                    &scenes,
                    app.as_ref(),
                    is_self,
                    &wired_default,
                    &receiver_default,
                    &mut v6s_state,
                    &mut v6s_origin,
                );
                let mut v6s_auto = service.v6s_auto.lock().unwrap();
                if v6s_auto.manual_epoch == epoch_before {
                    v6s_auto.origin = v6s_origin;
                } else {
                    v6s_seen_epoch = v6s_auto.manual_epoch;
                    v6s_reset_candidate(&mut v6s_state);
                    v6s_state.last_failure = None;
                    if let Some(view) = v6s_auto.manual_view.clone() {
                        v6s_state.view = view;
                    }
                }
                v6s_last_key = app_key;
            }
        }

        oyrein_auto_tick(
            &service,
            &settings,
            &scenes,
            app.as_ref(),
            is_self,
            &mut oyrein_loop,
        );

        let selected_id = service.store.selected_device_id();
        let mut runtime = service.runtime.lock().unwrap();
        let presence = if settings.demo_mode {
            ScyroxPresence::default()
        } else {
            service.scyrox_presence()
        };
        let existing_v6s = if settings.demo_mode {
            None
        } else {
            runtime
                .devices
                .iter()
                .find(|view| view.device_id.starts_with("scyrox-v6s-"))
                .cloned()
        };
        let oyrein_snapshot = service.oyrein.snapshot();
        runtime.devices = inputs
            .iter()
            .filter_map(|input| states.get(&input.record.id).map(|state| state.view.clone()))
            .collect();
        if !settings.demo_mode {
            if let Some(view) = v6s_runtime_view_for_presence(
                &presence,
                &v6s_state.view,
                existing_v6s.as_ref(),
            ) {
                runtime.devices.push(view);
            }
            oyrein_runtime_project(
                &mut runtime,
                &oyrein_snapshot,
                &service.oyrein_auto,
                Some(&oyrein_loop),
            );
        }
        runtime.current_app = app;
        runtime.demo_mode = settings.demo_mode;
        mirror_selected(&mut runtime, selected_id.as_deref());
    }
}

/// Immediately undo a temporary automatic target. Returns true when this
/// device had an override (including a failed restore that is in backoff).
fn restore_auto_override_now(
    service: &HubService,
    state: &mut DeviceLoopState,
    input: &DeviceInput,
    app: Option<&ForegroundApp>,
    reason: &str,
) -> bool {
    if input.software_profile.is_none() && input.auto_origin_profile.is_none() {
        return false;
    }
    state.candidate_key = None;
    state.candidate_since = None;
    state.candidate_iso = None;
    state.view.candidate_since = None;
    let key = "restore-auto-origin".to_string();
    if let Some((failure_key, at)) = &state.last_failure {
        if failure_key == &key && at.elapsed() < AUTO_FAILURE_RETRY {
            let remaining = AUTO_FAILURE_RETRY
                .saturating_sub(at.elapsed())
                .as_millis()
                .max(1);
            state.view.state = "error".into();
            state.view.message = format!(
                "{} 恢复原选择配置失败，{} ms 后重试",
                input.record.display_name, remaining
            );
            return true;
        }
    }
    match service.restore_auto_override(&input.record.id, app, reason) {
        Ok(Some(last)) => {
            state.last_failure = None;
            state.last_switch = Some(last.clone());
            state.view.last_switch = Some(last.clone());
            state.view.state = "restored".into();
            state.view.message = last.message.clone();
            state.view.error = None;
            state.view.target = Some(TargetSpec::Onboard { slot: last.profile });
            state.view.target_label = format!("原配置 {}", last.profile);
            state.view.matched_rule_id = None;
            state.view.suppressed_process = None;
            let backend = service.backend.lock().unwrap();
            if let Some(device) = backend.find(&input.record.id) {
                if let Some(snapshot) = device.snapshot() {
                    state.view.active_profile = snapshot.active_profile;
                    state.view.connected = snapshot.connected;
                }
                state.view.active_local_profile_id = device
                    .software_session
                    .as_ref()
                    .map(|session| session.profile_id.clone());
            }
            true
        }
        Ok(None) => {
            state.last_failure = None;
            state.view.state = "observing".into();
            state.view.error = None;
            state.view.target = None;
            state.view.target_label = "保持当前".into();
            state.view.matched_rule_id = None;
            let backend = service.backend.lock().unwrap();
            if let Some(device) = backend.find(&input.record.id) {
                if let Some(snapshot) = device.snapshot() {
                    state.view.active_profile = snapshot.active_profile;
                    state.view.connected = snapshot.connected;
                    state.view.message = format!(
                        "{} {}，{} 保持原选择配置 {}",
                        app.map(|item| item.process_name.as_str()).unwrap_or("当前前台"),
                        reason,
                        input.record.display_name,
                        snapshot.active_profile
                    );
                }
                state.view.active_local_profile_id = device
                    .software_session
                    .as_ref()
                    .map(|session| session.profile_id.clone());
            }
            true
        }
        Err(err) => {
            state.last_failure = Some((key.clone(), Instant::now()));
            let message = format!("{} 恢复原选择配置失败：{err}", input.record.display_name);
            let should_log = match &state.last_logged_failure {
                Some((logged_key, at))
                    if logged_key == &key && at.elapsed() < Duration::from_secs(15) => false,
                _ => true,
            };
            if should_log {
                log_event(
                    &service.store,
                    "error",
                    format!("恢复原选择配置失败 · {}", input.record.display_name),
                    message.clone(),
                    input.auto_origin_profile,
                    app.map(|item| item.process_name.clone()),
                    "auto",
                );
                state.last_logged_failure = Some((key, Instant::now()));
            }
            state.view.state = "error".into();
            state.view.message = message.clone();
            state.view.error = Some(message);
            state.view.target = input.auto_origin_profile.map(|slot| TargetSpec::Onboard { slot });
            state.view.target_label = input
                .auto_origin_profile
                .map(|slot| format!("原配置 {slot}"))
                .unwrap_or_else(|| "保持当前".into());
            state.view.matched_rule_id = None;
            state.view.candidate_since = None;
            true
        }
    }
}

fn refresh_view_basics(view: &mut DeviceRuntimeView, input: &DeviceInput) {
    view.device_id = input.record.id.clone();
    view.display_name = input.record.display_name.clone();
    view.model_key = input.record.model_key.clone();
    view.connected = input.snapshot.is_some() && !input.sleeping;
    view.error = input.error.clone();
    if let Some(snapshot) = &input.snapshot {
        view.active_profile = snapshot.active_profile;
    }
    view.active_local_profile_id = input
        .software_profile
        .as_ref()
        .map(|(profile_id, _)| profile_id.clone());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ButtonAction;
    use crate::store::{DEMO_BEASTX_ID, DEMO_HUAN_ID, DEMO_YING_ID};
    use std::fs;

    fn wait_until(timeout: Duration, mut predicate: impl FnMut() -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if predicate() {
                return true;
            }
            sleep(Duration::from_millis(60));
        }
        predicate()
    }

    #[derive(Clone)]
    enum FakeAction {
        Success,
        UnconfirmedReadback,
        TransportFailure,
    }

    struct FakeOyreinDevice {
        interface: crate::oyrein::OyreinInterface,
        active: u8,
        actions: Arc<Mutex<std::collections::VecDeque<FakeAction>>>,
        writes: Arc<Mutex<Vec<[u8; 64]>>>,
        replies: std::collections::VecDeque<crate::oyrein::OyreinReport>,
    }

    impl crate::oyrein::OyreinTransport for FakeOyreinDevice {
        fn send_raw(&mut self, report: &[u8]) -> Result<(), crate::oyrein::OyreinError> {
            let mut frame = [0u8; 64];
            frame.copy_from_slice(report);
            self.writes.lock().unwrap().push(frame);
            let target = self.interface.endpoint.target();
            if frame[5] == 0x05 && frame[4] == 0 && frame[6] >= 1 && frame[6] <= 3 {
                let action = self.actions.lock().unwrap().pop_front().unwrap_or(FakeAction::Success);
                match action {
                    FakeAction::Success => self.active = frame[6],
                    FakeAction::UnconfirmedReadback => {
                        // The device consumed the SET but its acknowledgement
                        // never arrives; the typed path times out unconfirmed.
                        self.active = if frame[6] == 1 { 3 } else { 1 };
                        return Ok(());
                    }
                    FakeAction::TransportFailure => {
                        return Err(crate::oyrein::OyreinError::Transport("cable removed".into()))
                    }
                }
                let mut ack = [0u8; 64];
                ack[0] = 0xA1; ack[2] = target; ack[3] = 1; ack[5] = 0x85; ack[6] = frame[6];
                self.replies.push_back(ack);
            } else if frame[5] == 0x85 && frame[4] == 0 {
                let mut ack = [0u8; 64];
                ack[0] = 0xA1; ack[2] = frame[2]; ack[3] = 1; ack[5] = 0x85; ack[6] = self.active;
                self.replies.push_back(ack);
            } else if frame[5] == 0x81 && frame[4] == 0 {
                let mut ack = [0u8; 64];
                ack[0] = 0xA1; ack[2] = frame[2]; ack[3] = 7; ack[5] = 0x81;
                let pid = self.interface.product_id;
                // Positive production version + exact endpoint PID (receiver 7 bytes, mouse 6).
                ack[6..13].copy_from_slice(&[0, 0, 4, 11, (pid >> 8) as u8, pid as u8, 1]);
                if self.interface.endpoint == crate::oyrein::OyreinEndpoint::Mouse { ack[3] = 6; }
                self.replies.push_back(ack);
            } else if frame[5] == 0x86 && frame[4] == 0 {
                let mut ack = [0u8; 64];
                ack[0] = 0xA1; ack[2] = frame[2]; ack[3] = 1; ack[5] = 0x86; ack[6] = 3;
                self.replies.push_back(ack);
            }
            Ok(())
        }
        fn receive_raw(&mut self) -> Result<crate::oyrein::OyreinReport, crate::oyrein::OyreinError> {
            self.replies.pop_front().ok_or(crate::oyrein::OyreinError::Timeout("测试悬停"))
        }
        fn interface(&self) -> &crate::oyrein::OyreinInterface { &self.interface }
    }

    struct FakeOyrein {
        manager: Arc<OyreinManager>,
        present: Arc<Mutex<bool>>,
        pid: Arc<Mutex<u16>>,
        actions: Arc<Mutex<std::collections::VecDeque<FakeAction>>>,
        writes: Arc<Mutex<Vec<[u8; 64]>>>,
    }

    fn fake_oyrein(pid: u16) -> FakeOyrein {
        let present = Arc::new(Mutex::new(true));
        let current_pid = Arc::new(Mutex::new(pid));
        let actions = Arc::new(Mutex::new(std::collections::VecDeque::new()));
        let writes = Arc::new(Mutex::new(Vec::new()));
        let list_present = Arc::clone(&present);
        let list_pid = Arc::clone(&current_pid);
        let list = Arc::new(move || {
            if !*list_present.lock().unwrap() { return Ok(Vec::new()); }
            let pid = *list_pid.lock().unwrap();
            Ok(vec![crate::oyrein::OyreinInterface {
                id: format!("373e:{pid:04x}:fake"), vendor_id: 0x373e, product_id: pid,
                endpoint: if pid == 0x0085 { crate::oyrein::OyreinEndpoint::Mouse } else { crate::oyrein::OyreinEndpoint::Receiver },
            }])
        });
        let open_pid = Arc::clone(&current_pid);
        let open_actions = Arc::clone(&actions);
        let open_writes = Arc::clone(&writes);
        let open = Arc::new(move |id: &str| {
            let pid = *open_pid.lock().unwrap();
            Ok(Box::new(FakeOyreinDevice {
                interface: crate::oyrein::OyreinInterface {
                    id: id.into(), vendor_id: 0x373e, product_id: pid,
                    endpoint: if pid == 0x0085 { crate::oyrein::OyreinEndpoint::Mouse } else { crate::oyrein::OyreinEndpoint::Receiver },
                },
                active: 1, actions: Arc::clone(&open_actions), writes: Arc::clone(&open_writes),
                replies: std::collections::VecDeque::new(),
            }) as Box<dyn crate::oyrein::OyreinTransport>)
        });
        FakeOyrein {
            manager: Arc::new(OyreinManager::with_transport(list, open)),
            present, pid: current_pid, actions, writes,
        }
    }

    fn real_service(dir: &std::path::Path, fake: &FakeOyrein) -> Arc<HubService> {
        let service = HubService::open_with_oyrein(dir, false, Arc::clone(&fake.manager)).unwrap();
        let mut settings = service.store.settings();
        settings.debounce_ms = 0;
        settings.auto_switch_enabled = true;
        service.store.set_settings_quiet(settings);
        service
    }

    fn scene_for(process: &str, target: TargetSpec) -> SceneRule {
        SceneRule {
            id: "oyrein-test-scene".into(), process_name: process.into(), window_title_contains: String::new(),
            enabled: true, scope: "devices".into(), device_ids: vec![OYREIN_DEVICE_ID.into()],
            targets: std::collections::BTreeMap::from([(format!("device:{OYREIN_DEVICE_ID}"), target)]),
            note: String::new(), created_at: now_iso(),
        }
    }

    fn fake_app(process: &str) -> ForegroundApp {
        ForegroundApp { process_name: process.into(), executable_path: String::new(), window_title: "测试".into(), pid: 42 }
    }

    #[test]
    fn oyrein_demo_and_mutations_are_isolated_from_huan_and_real_device() {
        let temp = tempfile::tempdir().unwrap();
        let fake = fake_oyrein(0x0086);
        let service = real_service(temp.path(), &fake);
        let live = service.select_device(OYREIN_DEVICE_ID).unwrap();
        assert_eq!(service.store.selected_device_id().as_deref(), Some(OYREIN_DEVICE_ID));
        assert_eq!(live.selected_device_id.as_deref(), Some(OYREIN_DEVICE_ID), "devices={:?}", live.devices.iter().map(|d| (&d.id, d.connected)).collect::<Vec<_>>());
        assert_eq!(live.devices.iter().filter(|d| d.id == OYREIN_DEVICE_ID).count(), 1);
        assert_eq!(service.store.selected_device_id().as_deref(), Some(OYREIN_DEVICE_ID));

        assert!(service.switch_profile_manual(1, Some(OYREIN_DEVICE_ID)).is_err());
        assert!(service.switch_profile_manual(1, None).is_err());
        assert!(service.read_macros(None).is_err());
        assert!(service.write_macro(None, 1, "x".into(), Vec::new()).is_err());
        assert!(service.delete_macro(None, 1).is_err());
        assert!(service.set_receiver_state(None, "lcd", true).is_err());
        assert!(service.pair_huan_receiver(None).is_err());
        assert!(service.rename_profile(None, 1, "x".into()).is_err());
        assert!(service.reset_profile(None, 1).is_err());
        assert!(service.set_device_fallback(OYREIN_DEVICE_ID, TargetSpec::Onboard { slot: 1 }).is_err());
        assert!(service.apply_profile(ProfileSettings::default_for(1), Some(OYREIN_DEVICE_ID)).is_err());
        assert!(service.read_receiver_state(Some(OYREIN_DEVICE_ID)).is_err());
        assert!(service.read_receiver_images(Some(OYREIN_DEVICE_ID)).is_err());
        assert!(service.read_receiver_image_previews(Some(OYREIN_DEVICE_ID)).is_err());
        assert!(service.export_receiver_images(Some(OYREIN_DEVICE_ID)).is_err());
        assert!(service.switch_oyrein_profile_manual_checked(0, OYREIN_DEVICE_ID).is_err());
        assert!(service.switch_oyrein_profile_manual_checked(4, OYREIN_DEVICE_ID).is_err());
        assert!(service.switch_oyrein_profile_manual_checked(1, "demo-huan").is_err());

        assert!(fake.writes.lock().unwrap().iter().all(|f| f[5] != 0x05), "blocked Huan routes must not write the Oyrein HID");
        assert!(service.oyrein_bridge_open("373e:0086:fake").is_ok());
        assert!(service.set_demo_mode(true).is_ok());
        assert!(service.oyrein_bridge_open("373e:0086:fake").is_err());
        assert!(service.switch_oyrein_profile_manual_checked(1, OYREIN_DEVICE_ID).is_err());
        assert!(service.live_state().devices.iter().all(|d| d.id != OYREIN_DEVICE_ID));
        assert!(service.set_demo_mode(false).is_ok());
        assert!(service.oyrein_bridge_open("373e:0086:fake").is_ok());
    }

    #[test]
    fn hidden_window_releases_oyrein_page_lane_and_background_probe_updates_presence() {
        let temp = tempfile::tempdir().unwrap();
        let fake = fake_oyrein(0x0086);
        let service = real_service(temp.path(), &fake);
        // Simulate minimized startup: the page reports itself active while
        // the native window is hidden. Background probing must still work.
        service.oyrein_set_window_visible(false);
        service.oyrein_set_page_active(true);
        assert!(!service.oyrein_page_active_for_test());
        service.refresh_oyrein_presence();
        let live = service.live_state();
        assert!(live.devices.iter().any(|d| d.id == OYREIN_DEVICE_ID && d.connected));
        // Window shown with page still on the device view: lane is owned by page.
        service.oyrein_set_window_visible(true);
        assert!(service.oyrein_page_active_for_test());
        let writes_before = fake.writes.lock().unwrap().len();
        service.refresh_oyrein_presence();
        assert_eq!(fake.writes.lock().unwrap().len(), writes_before);
        // Tray hide (native event) releases the lane without waiting for JS.
        service.oyrein_set_window_visible(false);
        assert!(!service.oyrein_page_active_for_test());
        service.refresh_oyrein_presence();
        assert!(fake.writes.lock().unwrap().len() > writes_before);
    }

    #[test]
    fn oyrein_view_switch_keeps_bridge_token_and_lets_auto_switch_resume() {
        let temp = tempfile::tempdir().unwrap();
        let fake = fake_oyrein(0x0086);
        let service = real_service(temp.path(), &fake);
        service.refresh_oyrein_presence();
        assert!(service.select_device(OYREIN_DEVICE_ID).is_ok());
        service
            .upsert_scene(scene_for("game.exe", TargetSpec::Onboard { slot: 2 }))
            .unwrap();
        let mut settings = service.store.settings();
        settings.debounce_ms = 40;
        let scenes = service.store.scenes();
        let game = fake_app("game.exe");
        let mut tick = OyreinLoop::new();
        let switch_writes = || {
            fake.writes
                .lock()
                .unwrap()
                .iter()
                .filter(|frame| frame[4] == 0 && frame[5] == 0x05)
                .count()
        };
        // The device/config view owns the lane with a live SuperOyrein session.
        service.oyrein_set_window_visible(true);
        service.oyrein_set_page_active(true);
        let interface = service.oyrein_snapshot().interface.unwrap();
        let token = service.oyrein_bridge_open(&interface.id).unwrap();
        oyrein_auto_tick(&service, &settings, &scenes, Some(&game), false, &mut tick);
        assert_eq!(switch_writes(), 0, "auto must yield to a visible original page");
        assert_eq!(tick.state.view.state, "pending");
        assert!(service
            .store
            .activity()
            .iter()
            .any(|event| event.title.contains("由刃配置页占用中")));
        // Switch to the Auto switch view: same iframe, same token; lane yields.
        service.oyrein_set_page_active(false);
        assert!(!service.oyrein_page_active_for_test());
        let reply = service.oyrein_bridge_receive(token).unwrap();
        assert!(
            reply.iter().all(|byte| *byte == 0),
            "the old page token must survive the view switch"
        );
        // Let the bridge quiet window pass, then automatic switching runs.
        sleep(Duration::from_millis(420));
        oyrein_auto_tick(&service, &settings, &scenes, Some(&game), false, &mut tick);
        assert_eq!(tick.state.view.state, "candidate");
        tick.state.candidate_since = Some(Instant::now() - Duration::from_millis(60));
        oyrein_auto_tick(&service, &settings, &scenes, Some(&game), false, &mut tick);
        assert_eq!(switch_writes(), 1, "automatic switching must take the yielded lane");
        assert_eq!(service.oyrein_snapshot().active_profile, Some(2));
        // Back to device/config: the page owns the lane and reuses its token.
        service.oyrein_set_page_active(true);
        let before = fake.writes.lock().unwrap().len();
        service.refresh_oyrein_presence();
        assert_eq!(
            fake.writes.lock().unwrap().len(),
            before,
            "returned page must gate background probes"
        );
        let mut read = [0u8; 64];
        read[..7].copy_from_slice(&[0, 0, 2, 1, 0, 0x85, 2]);
        service.oyrein_bridge_send(token, &read).unwrap();
        let ack = service.oyrein_bridge_receive(token).unwrap();
        assert_eq!(ack[0], 0xA1);
        assert_eq!(ack[5], 0x85);
        // A real iframe remount/reload drops the old session for a fresh page.
        service.oyrein_bridge_close(token);
        let reopened = service.oyrein_bridge_open(&interface.id).unwrap();
        service.oyrein_bridge_close(reopened);
    }

    #[test]
    fn fake_device_selection_manual_switch_readback_and_uncertain_result() {
        let temp = tempfile::tempdir().unwrap();
        let fake = fake_oyrein(0x0085);
        let service = real_service(temp.path(), &fake);
        let live = service.select_device(OYREIN_DEVICE_ID).unwrap();
        assert_eq!(live.selected_device_id.as_deref(), Some(OYREIN_DEVICE_ID));
        assert_eq!(fake.writes.lock().unwrap().iter().filter(|f| f[5] == 0x05).count(), 0);
        let state = service.live_state();
        let info = state.devices.iter().find(|d| d.id == OYREIN_DEVICE_ID).unwrap();
        assert_eq!(info.profile_count, 3);
        assert_eq!(info.battery_percent, None);
        assert!(info.connected);

        fake.writes.lock().unwrap().clear();
        let switched = service.switch_oyrein_profile_manual_checked(3, OYREIN_DEVICE_ID).unwrap();
        assert_eq!(service.oyrein_snapshot().active_profile, Some(3));
        assert_eq!(service.oyrein_snapshot().manual_epoch, 1);
        let runtime = switched.runtime.devices.iter().find(|v| v.device_id == OYREIN_DEVICE_ID).unwrap();
        assert_eq!(runtime.state, "switched");
        assert_eq!(runtime.active_profile, 3);
        let writes = fake.writes.lock().unwrap().clone();
        assert_eq!(writes.iter().filter(|f| f[5] == 0x05).count(), 1);
        assert_eq!(
            writes.iter().filter(|f| f[5] == 0x85).count(),
            0,
            "ack-first typed switch must not wait for the settling readback"
        );

        // Confirmed acknowledgement but mismatching readback: error, no retry.
        fake.actions.lock().unwrap().push_back(FakeAction::UnconfirmedReadback);
        let err = service.switch_oyrein_profile_manual_checked(2, OYREIN_DEVICE_ID).unwrap_err();
        assert!(err.contains("未确认"));
        assert_eq!(fake.writes.lock().unwrap().iter().filter(|f| f[5] == 0x05).count(), 2);
        let state = service.live_state();
        let view = state.runtime.devices.iter().find(|v| v.device_id == OYREIN_DEVICE_ID).unwrap();
        assert_eq!(view.state, "error");
        assert!(view.error.as_deref().unwrap_or("").contains("未确认"));
        assert!(!state.activity.is_empty());
    }

    #[test]
    fn oyrein_auto_debounces_writes_once_restores_and_acknowledges_manual_takeover() {
        let temp = tempfile::tempdir().unwrap();
        let fake = fake_oyrein(0x0086);
        let service = real_service(temp.path(), &fake);
        service.refresh_oyrein_presence();
        assert!(service.select_device(OYREIN_DEVICE_ID).is_ok());
        service.upsert_scene(scene_for("game.exe", TargetSpec::Onboard { slot: 2 })).unwrap();
        let mut tick = OyreinLoop::new();
        let mut settings = service.store.settings();
        settings.debounce_ms = 60;
        let scenes = service.store.scenes();
        let game = fake_app("game.exe");
        let other = fake_app("notes.exe");
        oyrein_auto_tick(&service, &settings, &scenes, Some(&other), false, &mut tick);
        let after_unrelated = fake.writes.lock().unwrap().iter().filter(|f| f[5] == 0x05).count();
        oyrein_auto_tick(&service, &settings, &scenes, Some(&game), false, &mut tick);
        // First evaluation only starts the debounce at current time.
        assert_eq!(fake.writes.lock().unwrap().iter().filter(|f| f[5] == 0x05).count(), after_unrelated, "first target evaluation must only arm the debounce");
        assert_eq!(tick.state.view.state, "candidate");
        tick.state.candidate_since = Some(Instant::now() - Duration::from_millis(100));
        oyrein_auto_tick(&service, &settings, &scenes, Some(&game), false, &mut tick);
        assert_eq!(fake.writes.lock().unwrap().iter().filter(|f| f[5] == 0x05).count(), 1);
        assert_eq!(service.oyrein_auto.lock().unwrap().origin, Some(0));
        let snapshot = service.oyrein_snapshot();
        assert_eq!(snapshot.active_profile, Some(2));
        let mut runtime = AutoRuntime::default();
        oyrein_runtime_project(&mut runtime, &snapshot, &service.oyrein_auto, Some(&tick));
        assert_eq!(runtime.devices[0].state, "switched");
        assert_eq!(runtime.devices[0].active_profile, 2);
        assert!(service.store.activity().iter().any(|e| e.source == "auto" && e.kind == "auto" && e.profile == Some(2) && e.title.contains("由刃")), "confirmed automatic switch must be recorded");
        // Repeated tick on the same foreground must not write again.
        oyrein_auto_tick(&service, &settings, &scenes, Some(&game), false, &mut tick);
        assert_eq!(fake.writes.lock().unwrap().iter().filter(|f| f[5] == 0x05).count(), 1);
        // Leaving the target restores exactly once to original slot 1.
        oyrein_auto_tick(&service, &settings, &scenes, Some(&other), false, &mut tick);
        assert_eq!(service.oyrein_snapshot().active_profile, Some(1));
        assert_eq!(service.oyrein_auto.lock().unwrap().origin, None);
        assert_eq!(tick.state.view.state, "restored");
        assert!(service.store.activity().iter().any(|e| e.source == "auto" && e.kind == "auto" && e.profile == Some(1)), "restore must be recorded");

        // Again target game.exe; tick starts a fresh candidate and switches.
        oyrein_auto_tick(&service, &settings, &scenes, Some(&game), false, &mut tick);
        tick.state.candidate_since = Some(Instant::now() - Duration::from_millis(100));
        oyrein_auto_tick(&service, &settings, &scenes, Some(&game), false, &mut tick);
        assert_eq!(service.oyrein_snapshot().active_profile, Some(2));
        let before_page = fake.writes.lock().unwrap().iter().filter(|f| f[5] == 0x05).count();
        // Original page SET through the raw bridge sets manual epoch on its ack.
        let token = service.oyrein_bridge_open("373e:0086:fake").unwrap();
        let mut lease = [0u8; 64]; lease[2] = 2; lease[3] = 1; lease[5] = 0x05; lease[6] = 3;
        service.oyrein_bridge_send(token, &lease).unwrap();
        let ack = service.oyrein_bridge_receive(token).unwrap();
        assert_eq!(ack[0], 0xA1);
        assert_eq!(service.oyrein_snapshot().manual_epoch, 1);
        service.oyrein_bridge_close(token);
        assert_eq!(fake.writes.lock().unwrap().iter().filter(|f| f[5] == 0x05).count(), before_page + 1);
        // Same application: manual page choice is the new baseline, no overwrite.
        oyrein_auto_tick(&service, &settings, &scenes, Some(&game), false, &mut tick);
        assert_eq!(fake.writes.lock().unwrap().iter().filter(|f| f[5] == 0x05).count(), before_page + 1);
        assert_eq!(tick.state.view.active_profile, 3);
        assert_eq!(service.oyrein_auto.lock().unwrap().origin, None);
        // Manual takeover cleared the old restore point; leaving doesn't restore.
        oyrein_auto_tick(&service, &settings, &scenes, Some(&other), false, &mut tick);
        assert_eq!(service.oyrein_snapshot().active_profile, Some(3));
        assert_eq!(fake.writes.lock().unwrap().iter().filter(|f| f[5] == 0x05).count(), before_page + 1);
        // A new foreground application resumes normal rule behavior.
        oyrein_auto_tick(&service, &settings, &scenes, Some(&game), false, &mut tick);
        tick.state.candidate_since = Some(Instant::now() - Duration::from_millis(100));
        oyrein_auto_tick(&service, &settings, &scenes, Some(&game), false, &mut tick);
        assert_eq!(service.oyrein_snapshot().active_profile, Some(2));
        assert_eq!(service.oyrein_auto.lock().unwrap().origin, Some(2));
    }

    #[test]
    fn unconfirmed_auto_backs_off_and_records_error_until_one_bounded_retry() {
        let temp = tempfile::tempdir().unwrap();
        let fake = fake_oyrein(0x0086);
        let service = real_service(temp.path(), &fake);
        service.refresh_oyrein_presence();
        service.upsert_scene(scene_for("game.exe", TargetSpec::Onboard { slot: 2 })).unwrap();
        let settings = service.store.settings();
        let scenes = service.store.scenes();
        let game = fake_app("game.exe");
        let mut tick = OyreinLoop::new();
        fake.actions.lock().unwrap().push_back(FakeAction::UnconfirmedReadback);
        oyrein_auto_tick(&service, &settings, &scenes, Some(&game), false, &mut tick);
        oyrein_auto_tick(&service, &settings, &scenes, Some(&game), false, &mut tick);
        assert_eq!(fake.writes.lock().unwrap().iter().filter(|f| f[5] == 0x05).count(), 1);
        assert_eq!(tick.state.view.state, "error");
        assert!(tick.state.view.error.as_deref().is_some_and(|e| !e.is_empty()));
        assert!(service.store.activity().iter().any(|e| e.source == "auto" && e.kind == "error"));
        // The foreground is unchanged. Only the elapsed retry window unlocks
        // another evaluation; no immediate tight-loop SET is emitted.
        tick.state.last_failure = Some(("expired-for-test".into(), Instant::now() - Duration::from_secs(4)));
        oyrein_auto_tick(&service, &settings, &scenes, Some(&game), false, &mut tick);
        assert_eq!(fake.writes.lock().unwrap().iter().filter(|f| f[5] == 0x05).count(), 2);
        assert_eq!(service.oyrein_snapshot().active_profile, Some(2));
        assert_eq!(tick.state.view.state, "switched");
    }

    #[test]
    fn unconfirmed_manual_holds_current_app_and_fresh_probe_resolves_the_slot() {
        let temp = tempfile::tempdir().unwrap();
        let fake = fake_oyrein(0x0085);
        let service = real_service(temp.path(), &fake);
        service.refresh_oyrein_presence();
        service.select_device(OYREIN_DEVICE_ID).unwrap();
        assert!(service.switch_oyrein_profile_manual_checked(3, OYREIN_DEVICE_ID).is_ok());
        fake.writes.lock().unwrap().clear();
        // Acknowledged, but independent readback returns slot 1.
        fake.actions.lock().unwrap().push_back(FakeAction::UnconfirmedReadback);
        assert!(service.switch_oyrein_profile_manual_checked(2, OYREIN_DEVICE_ID).is_err());
        assert_eq!(fake.writes.lock().unwrap().iter().filter(|f| f[5] == 0x05).count(), 1);
        assert!(service.live_state().runtime.devices.iter().find(|v| v.device_id == OYREIN_DEVICE_ID).unwrap().error.is_some());
        service.upsert_scene(scene_for("game.exe", TargetSpec::Onboard { slot: 2 })).unwrap();
        let settings = service.store.settings();
        let scenes = service.store.scenes();
        let game = fake_app("game.exe");
        let mut tick = OyreinLoop::new();
        oyrein_auto_tick(&service, &settings, &scenes, Some(&game), false, &mut tick);
        assert_eq!(fake.writes.lock().unwrap().iter().filter(|f| f[5] == 0x05).count(), 1, "same app must not automatically resend the uncertain manual SET");
        assert_eq!(tick.state.view.state, "error", "uncertain outcome is held until an independent read succeeds");
        assert_eq!(tick.state.view.active_profile, 3, "last confirmed slot stays distinct from the unknown outcome");
        assert!(tick.state.view.error.is_some());
        assert_eq!(service.oyrein_auto.lock().unwrap().origin, None);
        // The background read-only probe is the independent evidence. It
        // learns the actual slot without sending any SET.
        service.refresh_oyrein_presence();
        assert_eq!(service.oyrein_snapshot().active_profile, Some(1));
        assert!(service.oyrein_snapshot().error.is_none());
        oyrein_auto_tick(&service, &settings, &scenes, Some(&game), false, &mut tick);
        assert_eq!(fake.writes.lock().unwrap().iter().filter(|f| f[5] == 0x05).count(), 1, "resolved slot is a baseline, not an automatic rule target");
        assert_eq!(tick.state.view.state, "observing");
        assert_eq!(tick.state.view.active_profile, 1, "fresh independent readback reports actual slot");
        assert!(tick.state.view.error.is_none());
        let live = service.live_state();
        let view = live.runtime.devices.iter().find(|v| v.device_id == OYREIN_DEVICE_ID).unwrap();
        assert_eq!(view.state, "observing");
        assert_eq!(view.active_profile, 1);
        assert!(view.error.is_none());
        // Old app leaves; the failed attempt does not leave a restore target.
        oyrein_auto_tick(&service, &settings, &scenes, Some(&fake_app("notes.exe")), false, &mut tick);
        assert_eq!(fake.writes.lock().unwrap().iter().filter(|f| f[5] == 0x05).count(), 1);
        assert_eq!(service.oyrein_snapshot().active_profile, Some(1));
        // A new app can use normal automatic rules and save the observed
        // slot 1 as its origin for a later restore.
        oyrein_auto_tick(&service, &settings, &scenes, Some(&game), false, &mut tick);
        oyrein_auto_tick(&service, &settings, &scenes, Some(&game), false, &mut tick);
        assert_eq!(fake.writes.lock().unwrap().iter().filter(|f| f[5] == 0x05).count(), 2);
        assert_eq!(service.oyrein_snapshot().active_profile, Some(2));
        assert_eq!(service.oyrein_auto.lock().unwrap().origin, Some(0));
    }

    #[test]
    fn oyrein_device_default_persists_and_restores_on_other_app() {
        let temp = tempfile::tempdir().unwrap();
        let fake = fake_oyrein(0x0086);
        let service = real_service(temp.path(), &fake);
        service.refresh_oyrein_presence();
        assert!(service.select_device(OYREIN_DEVICE_ID).is_ok());
        let live = service
            .set_device_default(OYREIN_DEVICE_ID, TargetSpec::Onboard { slot: 3 })
            .unwrap();
        assert_eq!(
            live.devices
                .iter()
                .find(|device| device.id == OYREIN_DEVICE_ID)
                .unwrap()
                .default_target,
            TargetSpec::Onboard { slot: 3 }
        );
        assert_eq!(
            service.store.device_default_target(OYREIN_DEVICE_ID),
            TargetSpec::Onboard { slot: 3 }
        );
        assert!(service
            .set_device_default(
                OYREIN_DEVICE_ID,
                TargetSpec::Local {
                    profile_id: "not-allowed".into()
                }
            )
            .is_err());
        assert!(service
            .set_device_default(OYREIN_DEVICE_ID, TargetSpec::Onboard { slot: 4 })
            .is_err());
        service
            .upsert_scene(scene_for("game.exe", TargetSpec::Onboard { slot: 2 }))
            .unwrap();
        let settings = service.store.settings();
        let scenes = service.store.scenes();
        let mut tick = OyreinLoop::new();
        oyrein_auto_tick(&service, &settings, &scenes, Some(&fake_app("game.exe")), false, &mut tick);
        assert_eq!(service.oyrein_snapshot().active_profile, Some(2));
        assert_eq!(service.oyrein_auto.lock().unwrap().origin, None);
        oyrein_auto_tick(&service, &settings, &scenes, Some(&fake_app("notes.exe")), false, &mut tick);
        assert_eq!(service.oyrein_snapshot().active_profile, Some(3));
        assert_eq!(service.oyrein_auto.lock().unwrap().origin, None);
        assert_eq!(tick.state.view.message, "已切换到默认配置 3");
        assert!(service
            .store
            .activity()
            .iter()
            .any(|event| event.title.contains("默认配置 3")));
        drop(service);
        let reopened = crate::store::Store::open(temp.path()).unwrap();
        assert_eq!(
            reopened.device_default_target(OYREIN_DEVICE_ID),
            TargetSpec::Onboard { slot: 3 }
        );
    }

    #[test]
    fn foreground_hid_guard_sets_priority_only_for_its_lifetime() {
        let count = Mutex::new(0usize);
        let flag = AtomicBool::new(false);
        {
            let _outer = InteractiveHidGuard::new(&count, &flag);
            assert!(flag.load(Ordering::Acquire), "foreground operation must interrupt read-only previews");
            {
                let _inner = InteractiveHidGuard::new(&count, &flag);
                assert!(flag.load(Ordering::Acquire));
            }
            assert!(flag.load(Ordering::Acquire), "outer guard must keep flag raised after inner drop");
        }
        assert!(!flag.load(Ordering::Acquire), "preview priority must be released when the foreground operation ends");
    }

    #[test]
    fn receiver_image_writes_remain_disabled_until_real_device_issue_is_resolved() {
        assert!(!receiver_image_writes_enabled_with(None));
        assert!(!receiver_image_writes_enabled_with(Some("0")));
        assert!(receiver_image_writes_enabled_with(Some("1")));
        assert!(receiver_image_writes_enabled_with(Some("true")));
        assert!(ensure_receiver_image_writes_enabled_with(Some("1")).is_ok());
        let error = ensure_receiver_image_writes_enabled_with(None).unwrap_err();
        assert!(error.contains("仅开放只读预览") && error.contains("未访问或修改接收器"), "{error}");
    }

    #[test]
    fn extreme_mode_requires_high_speed_mode() {
        let mut profile = ProfileSettings::default_for(1);
        profile.hyper_mode = false;
        profile.tracking_mode = true;
        assert_eq!(validate_mode_prerequisite(&profile).unwrap_err(), "极速模式需要先开启高速模式");
        profile.tracking_mode = false;
        assert!(validate_mode_prerequisite(&profile).is_ok());
        profile.hyper_mode = true;
        profile.tracking_mode = true;
        assert!(validate_mode_prerequisite(&profile).is_ok());
    }

    fn demo_service(dir: &std::path::Path) -> Arc<HubService> {
        std::env::set_var("HUAN_HUB_SKIP_AUTOSTART", "1");
        let service = HubService::open(dir, false).unwrap();
        service.set_demo_mode(true).unwrap();
        let mut settings = service.store.settings();
        settings.debounce_ms = 160;
        service.update_settings(settings).unwrap();
        service
    }

    fn device_state<'a>(live: &'a LiveState, id: &str) -> &'a DeviceRuntimeView {
        live.runtime
            .devices
            .iter()
            .find(|view| view.device_id == id)
            .unwrap()
    }

    fn demo_profile(service: &HubService, id: &str) -> ProfileSettings {
        service
            .live_state()
            .local_profiles
            .iter()
            .find(|profile| profile.id == id)
            .unwrap()
            .settings
            .clone()
    }

    #[test]
    fn demo_mode_seeds_three_models_with_catalog_limits_and_local_profiles() {
        let dir = tempfile::tempdir().unwrap();
        let service = demo_service(dir.path());
        let live = service.live_state();
        assert_eq!(live.devices.len(), 3);
        let keys: Vec<&str> = live.devices.iter().map(|d| d.model_key.as_str()).collect();
        assert_eq!(keys, vec!["huan", "ying", "beast-x"]);
        assert_eq!(live.selected_device_id.as_deref(), Some(DEMO_HUAN_ID));
        let beast = live.devices.iter().find(|d| d.id == DEMO_BEASTX_ID).unwrap();
        assert_eq!(beast.capabilities.dpi_max, 26_000);
        assert_eq!(beast.capabilities.lod_values, vec![1.0, 2.0]);
        assert_eq!(beast.capabilities.polling_rates_wired, vec![125, 250, 500, 1000]);
        assert_eq!(beast.support_level, "protocol-ready");
        let ying = live.devices.iter().find(|d| d.id == DEMO_YING_ID).unwrap();
        assert_eq!(ying.capabilities.light_device_id, 0);
        assert_eq!(ying.capabilities.light_effects, vec![1, 2, 4, 5]);
        assert_eq!(live.scenes.len(), 3);
        assert!(live.local_profiles.len() >= 4);
        assert!(live.deep_sanity_check());

        // Selected-device view follows device switching without disturbing other devices.
        let switched = service.select_device(DEMO_BEASTX_ID).unwrap();
        assert_eq!(switched.selected_device_id.as_deref(), Some(DEMO_BEASTX_ID));
        assert_eq!(switched.device.as_ref().unwrap().device_pid, 0xA884);
        assert!(switched.profile_meta_matches("花•兽 X"));
        let ying = service.select_device(DEMO_YING_ID).unwrap();
        assert_eq!(ying.device.as_ref().unwrap().device_pid, 0xA875);
        service.shutdown();
    }

    #[test]
    fn one_foreground_scene_switches_all_devices_to_individual_targets() {
        let dir = tempfile::tempdir().unwrap();
        let service = demo_service(dir.path());
        service.start_background();
        service
            .set_demo_foreground(Some("HuanDemo-Work.exe".into()), Some("工作计划".into()))
            .unwrap();
        assert!(wait_until(Duration::from_secs(4), || {
            let live = service.live_state();
            let huan = live.devices.iter().find(|d| d.id == DEMO_HUAN_ID).unwrap();
            let ying = live.devices.iter().find(|d| d.id == DEMO_YING_ID).unwrap();
            let beast = live.devices.iter().find(|d| d.id == DEMO_BEASTX_ID).unwrap();
            huan.active_profile == 2
                && ying.active_profile == 3
                && beast.active_local_profile_id.as_deref() == Some("local-demo-beastx-office")
        }));
        let live = service.live_state();
        let huan = device_state(&live, DEMO_HUAN_ID);
        assert_eq!(huan.target, Some(TargetSpec::Onboard { slot: 2 }));
        assert_eq!(huan.matched_rule_id.as_deref(), Some("demo-work"));
        assert_eq!(huan.last_switch.as_ref().unwrap().profile, 2);

        let ying = device_state(&live, DEMO_YING_ID);
        assert_eq!(ying.target, Some(TargetSpec::Onboard { slot: 3 }));
        assert_eq!(ying.last_switch.as_ref().unwrap().profile, 3);

        let beast = device_state(&live, DEMO_BEASTX_ID);
        assert_eq!(beast.active_local_profile_id.as_deref(), Some("local-demo-beastx-office"));
        assert!(beast.message.contains("本地配置“办公低延迟”"));
        assert!(beast.last_switch.is_some());
        // Selected device (HUAN) legacy fields mirror its own per-device result.
        assert_eq!(live.runtime.state, "switched");
        assert_eq!(live.runtime.target_profile, Some(2));
        let activities = service.store.activity();
        assert!(activities.iter().filter(|e| e.kind == "auto-switch" && e.source == "auto").count() >= 3);

        // Switching app: HUAN and YING use board slots; BEAST X changes local profile
        // without needing another onboard slot. All three converge independently.
        service
            .set_demo_foreground(Some("HuanDemo-Game.exe".into()), Some("演示游戏".into()))
            .unwrap();
        assert!(wait_until(Duration::from_secs(4), || {
            let live = service.live_state();
            let huan = live.devices.iter().find(|d| d.id == DEMO_HUAN_ID).unwrap();
            let ying = live.devices.iter().find(|d| d.id == DEMO_YING_ID).unwrap();
            let beast = live.devices.iter().find(|d| d.id == DEMO_BEASTX_ID).unwrap();
            huan.active_profile == 1
                && ying.active_profile == 3
                && beast.active_local_profile_id.as_deref() == Some("local-demo-beastx-aim")
        }));
        service.shutdown();
    }

    #[test]
    fn auto_override_restores_original_immediately_on_leave_without_debounce() {
        let dir = tempfile::tempdir().unwrap();
        let service = demo_service(dir.path());
        service.start_background();
        service
            .set_demo_foreground(Some("HuanDemo-Work.exe".into()), Some("工作计划".into()))
            .unwrap();
        assert!(wait_until(Duration::from_secs(4), || {
            let live = service.live_state();
            live.devices.iter().find(|d| d.id == DEMO_HUAN_ID).unwrap().active_profile == 2
                && live.devices.iter().find(|d| d.id == DEMO_YING_ID).unwrap().active_profile == 3
                && live.devices.iter().find(|d| d.id == DEMO_BEASTX_ID).unwrap().active_local_profile_id.as_deref()
                    == Some("local-demo-beastx-office")
        }));
        {
            let backend = service.backend.lock().unwrap();
            assert_eq!(backend.find(DEMO_HUAN_ID).unwrap().auto_origin_profile, Some(1));
            assert_eq!(backend.find(DEMO_YING_ID).unwrap().auto_origin_profile, Some(1));
            assert_eq!(backend.find(DEMO_BEASTX_ID).unwrap().auto_origin_profile, Some(1));
        }
        // The configured debounce applies to entering target apps, not to
        // returning the user's original selection.
        let mut settings = service.store.settings();
        settings.debounce_ms = 3000;
        service.update_settings(settings).unwrap();
        let started = Instant::now();
        service
            .set_demo_foreground(Some("Explorer.exe".into()), Some("桌面".into()))
            .unwrap();
        assert!(wait_until(Duration::from_millis(2400), || {
            let live = service.live_state();
            let huan = live.devices.iter().find(|d| d.id == DEMO_HUAN_ID).unwrap();
            let ying = live.devices.iter().find(|d| d.id == DEMO_YING_ID).unwrap();
            let beast = live.devices.iter().find(|d| d.id == DEMO_BEASTX_ID).unwrap();
            huan.active_profile == 1
                && ying.active_profile == 1
                && beast.active_profile == 1
                && beast.active_local_profile_id.is_none()
        }), "离开目标应用后未在防抖时长内恢复原配置");
        assert!(started.elapsed() < Duration::from_millis(2500));
        let restored = service.live_state();
        let huan = device_state(&restored, DEMO_HUAN_ID);
        assert!(huan.last_switch.as_ref().is_some_and(|last| last.profile == 1
            && last.message.contains("恢复原选择配置 1")));
        {
            let backend = service.backend.lock().unwrap();
            for id in [DEMO_HUAN_ID, DEMO_YING_ID, DEMO_BEASTX_ID] {
                let device = backend.find(id).unwrap();
                assert_eq!(device.auto_origin_profile, None);
                assert!(device.software_session.is_none());
            }
        }
        assert!(service.store.activity().iter().any(|event| event.title.contains("退出目标应用")
            && event.title.contains("恢复原配置 1")));
        // Stable after the restore: no fallback profile is applied later.
        sleep(Duration::from_millis(550));
        assert!(service.live_state().devices.iter().all(|device| device.active_profile == 1));
        service.shutdown();
    }

    #[test]
    fn huan_device_default_restores_after_target_app_exits() {
        let dir = tempfile::tempdir().unwrap();
        let service = demo_service(dir.path());
        service.start_background();
        service
            .set_device_default(DEMO_HUAN_ID, TargetSpec::Onboard { slot: 3 })
            .unwrap();
        service
            .set_demo_foreground(Some("HuanDemo-Work.exe".into()), None)
            .unwrap();
        assert!(wait_until(Duration::from_secs(4), || {
            service
                .live_state()
                .devices
                .iter()
                .find(|device| device.id == DEMO_HUAN_ID)
                .unwrap()
                .active_profile
                == 2
        }));
        service
            .set_demo_foreground(Some("Explorer.exe".into()), None)
            .unwrap();
        assert!(wait_until(Duration::from_secs(3), || {
            let live = service.live_state();
            live.devices
                .iter()
                .find(|device| device.id == DEMO_HUAN_ID)
                .unwrap()
                .active_profile
                == 3
                && device_state(&live, DEMO_HUAN_ID).matched_rule_id.is_none()
        }));
        let live = service.live_state();
        let huan = device_state(&live, DEMO_HUAN_ID);
        assert_eq!(huan.target, Some(TargetSpec::Onboard { slot: 3 }));
        assert!(huan
            .last_switch
            .as_ref()
            .is_some_and(|last| last.message.contains("默认配置 3")));
        assert_eq!(
            service
                .backend
                .lock()
                .unwrap()
                .find(DEMO_HUAN_ID)
                .unwrap()
                .auto_origin_profile,
            None
        );
        service.shutdown();
    }

    #[test]
    fn direct_target_to_target_keeps_the_first_original_until_exit() {
        let dir = tempfile::tempdir().unwrap();
        let service = demo_service(dir.path());
        service.start_background();
        service
            .set_demo_foreground(Some("HuanDemo-Work.exe".into()), None)
            .unwrap();
        assert!(wait_until(Duration::from_secs(4), || {
            service.live_state().devices.iter().find(|d| d.id == DEMO_HUAN_ID).unwrap().active_profile == 2
        }));
        // Direct A -> B without an unrelated app in between. B targets
        // profile 3, but the original profile 1 remains the restore point.
        service
            .set_demo_foreground(Some("HuanDemo-Music.exe".into()), None)
            .unwrap();
        assert!(wait_until(Duration::from_secs(4), || {
            let live = service.live_state();
            live.devices.iter().find(|d| d.id == DEMO_HUAN_ID).unwrap().active_profile == 3
                && live.devices.iter().find(|d| d.id == DEMO_YING_ID).unwrap().active_local_profile_id.as_deref()
                    == Some("local-demo-ying-movie")
                && live.devices.iter().find(|d| d.id == DEMO_BEASTX_ID).unwrap().active_profile == 3
        }));
        assert_eq!(service.backend.lock().unwrap().find(DEMO_HUAN_ID).unwrap().auto_origin_profile, Some(1));
        service
            .set_demo_foreground(Some("NotATarget.exe".into()), None)
            .unwrap();
        assert!(wait_until(Duration::from_secs(2), || {
            let live = service.live_state();
            live.devices.iter().all(|device| device.active_profile == 1 && device.active_local_profile_id.is_none())
        }), "连续切换目标应用后未恢复最初的配置 1");
        assert!(service.backend.lock().unwrap().find(DEMO_HUAN_ID).unwrap().software_session.is_none());
        service.shutdown();
    }

    #[test]
    fn manual_selection_during_override_replaces_the_restore_point() {
        let dir = tempfile::tempdir().unwrap();
        let service = demo_service(dir.path());
        service.start_background();
        service
            .set_demo_foreground(Some("HuanDemo-Work.exe".into()), None)
            .unwrap();
        assert!(wait_until(Duration::from_secs(4), || {
            service.live_state().devices.iter().find(|d| d.id == DEMO_HUAN_ID).unwrap().active_profile == 2
        }));
        let manual = service.switch_profile_manual(3, Some(DEMO_HUAN_ID)).unwrap();
        assert_eq!(manual.device.as_ref().unwrap().active_profile, 3);
        assert_eq!(service.backend.lock().unwrap().find(DEMO_HUAN_ID).unwrap().auto_origin_profile, None);
        service
            .set_demo_foreground(Some("Explorer.exe".into()), None)
            .unwrap();
        sleep(Duration::from_millis(650));
        let live = service.live_state();
        assert_eq!(live.devices.iter().find(|d| d.id == DEMO_HUAN_ID).unwrap().active_profile, 3);
        assert_eq!(device_state(&live, DEMO_HUAN_ID).suppressed_process, None);
        service.shutdown();
    }

    #[test]
    fn pausing_auto_restores_origin_and_reenabling_overrides_again() {
        let dir = tempfile::tempdir().unwrap();
        let service = demo_service(dir.path());
        service.start_background();
        service
            .set_demo_foreground(Some("HuanDemo-Work.exe".into()), None)
            .unwrap();
        assert!(wait_until(Duration::from_secs(4), || {
            service.live_state().devices.iter().find(|d| d.id == DEMO_HUAN_ID).unwrap().active_profile == 2
        }));
        let mut settings = service.store.settings();
        settings.auto_switch_enabled = false;
        settings.debounce_ms = 3000;
        service.update_settings(settings.clone()).unwrap();
        assert!(wait_until(Duration::from_millis(2400), || {
            let live = service.live_state();
            live.devices.iter().find(|d| d.id == DEMO_HUAN_ID).unwrap().active_profile == 1
                && device_state(&live, DEMO_HUAN_ID).state == "disabled"
        }), "暂停自动后未恢复原选择配置");
        assert_eq!(service.backend.lock().unwrap().find(DEMO_HUAN_ID).unwrap().auto_origin_profile, None);
        settings.auto_switch_enabled = true;
        service.update_settings(settings).unwrap();
        assert!(wait_until(Duration::from_secs(6), || {
            let live = service.live_state();
            live.devices.iter().find(|d| d.id == DEMO_HUAN_ID).unwrap().active_profile == 2
                && device_state(&live, DEMO_HUAN_ID).state == "switched"
        }), "重新开启自动后未再次应用目标应用配置");
        assert_eq!(service.backend.lock().unwrap().find(DEMO_HUAN_ID).unwrap().auto_origin_profile, Some(1));
        service.shutdown();
    }

    #[test]
    fn manual_override_is_per_device_and_clears_when_foreground_changes() {
        let dir = tempfile::tempdir().unwrap();
        let service = demo_service(dir.path());
        service.start_background();
        service
            .set_demo_foreground(Some("HuanDemo-Work.exe".into()), None)
            .unwrap();
        assert!(wait_until(Duration::from_secs(4), || {
            let live = service.live_state();
            live.devices.iter().find(|d| d.id == DEMO_HUAN_ID).unwrap().active_profile == 2
                && live.devices.iter().find(|d| d.id == DEMO_YING_ID).unwrap().active_profile == 3
                && live.devices.iter().find(|d| d.id == DEMO_BEASTX_ID).unwrap().active_local_profile_id.is_some()
        }));
        // Manual switch only the selected HUAN device.
        let manual = service.switch_profile_manual(3, Some(DEMO_HUAN_ID)).unwrap();
        assert_eq!(manual.device.as_ref().unwrap().active_profile, 3);
        assert_eq!(device_state(&manual, DEMO_HUAN_ID).state, "manual_hold");
        assert_eq!(
            device_state(&manual, DEMO_HUAN_ID).suppressed_process.as_deref(),
            Some("huandemo-work.exe")
        );
        sleep(Duration::from_millis(650));
        let held = service.live_state();
        assert_eq!(held.devices.iter().find(|d| d.id == DEMO_HUAN_ID).unwrap().active_profile, 3);
        // YING was never suppressed and remains at its rule target.
        assert_eq!(held.devices.iter().find(|d| d.id == DEMO_YING_ID).unwrap().active_profile, 3);
        assert_eq!(device_state(&held, DEMO_YING_ID).state, "observing");
        // YING local profile still active on BEAST X.
        assert_eq!(
            held.devices.iter().find(|d| d.id == DEMO_BEASTX_ID).unwrap().active_local_profile_id.as_deref(),
            Some("local-demo-beastx-office")
        );

        // Changing foreground releases HUAN manual hold and resumes its rule.
        service
            .set_demo_foreground(Some("HuanDemo-Music.exe".into()), None)
            .unwrap();
        assert!(wait_until(Duration::from_secs(4), || {
            let live = service.live_state();
            live.devices.iter().find(|d| d.id == DEMO_HUAN_ID).unwrap().active_profile == 3
                && device_state(&live, DEMO_HUAN_ID).suppressed_process.is_none()
                && live.devices.iter().find(|d| d.id == DEMO_BEASTX_ID).unwrap().active_local_profile_id.is_none()
                && live.devices.iter().find(|d| d.id == DEMO_BEASTX_ID).unwrap().active_profile == 3
                && live.devices.iter().find(|d| d.id == DEMO_YING_ID).unwrap().active_local_profile_id.as_deref() == Some("local-demo-ying-movie")
        }));
        service.shutdown();
    }

    #[test]
    fn local_profiles_apply_restore_baseline_and_switch_between_profiles() {
        let dir = tempfile::tempdir().unwrap();
        let service = demo_service(dir.path());
        let beast_before = service
            .live_state()
            .devices
            .iter()
            .find(|d| d.id == DEMO_BEASTX_ID)
            .unwrap()
            .active_profile;
        let local_a = demo_profile(&service, "local-demo-beastx-aim");
        let local_b = demo_profile(&service, "local-demo-beastx-office");
        let (slot, _) = service
            .apply_local_profile(DEMO_BEASTX_ID, "local-demo-beastx-aim", None, None, "manual")
            .unwrap();
        assert_eq!(slot, beast_before);
        let live = service.live_state();
        let beast = live.devices.iter().find(|d| d.id == DEMO_BEASTX_ID).unwrap();
        assert_eq!(beast.active_local_profile_id.as_deref(), Some("local-demo-beastx-aim"));
        let snapshot_after_a = service.backend.lock().unwrap().find(DEMO_BEASTX_ID).unwrap().snapshot().unwrap();
        assert_eq!(snapshot_after_a.profiles[(slot - 1) as usize].lighting.color, local_a.lighting.color);
        assert_eq!(snapshot_after_a.profiles[(slot - 1) as usize].polling_rate, local_a.polling_rate);

        // Second local profile reuses workspace slot without creating another backup.
        let backups_before = service.store.list_backups().len();
        service
            .apply_local_profile(DEMO_BEASTX_ID, "local-demo-beastx-office", None, None, "manual")
            .unwrap();
        let snapshot_after_b = service.backend.lock().unwrap().find(DEMO_BEASTX_ID).unwrap().snapshot().unwrap();
        assert_eq!(snapshot_after_b.profiles[(slot - 1) as usize].polling_rate, local_b.polling_rate);
        assert_eq!(service.store.list_backups().len(), backups_before);

        // Restoring returns the exact original profile baseline and clears session.
        assert!(service.restore_software_baseline_if_needed(DEMO_BEASTX_ID).unwrap());
        let snapshot_restored = service.backend.lock().unwrap().find(DEMO_BEASTX_ID).unwrap().snapshot().unwrap();
        let original = crate::mock::MockDevice::from_model(catalog::find_by_key("beast-x").unwrap()).snapshot();
        assert!(snapshot_restored.profiles[(slot - 1) as usize].semantically_equal(&original.profiles[(slot - 1) as usize]));
        let live = service.live_state();
        assert_eq!(live.devices.iter().find(|d| d.id == DEMO_BEASTX_ID).unwrap().active_local_profile_id, None);
        assert!(service.backend.lock().unwrap().find(DEMO_BEASTX_ID).unwrap().software_session.is_none());
        service.shutdown();
    }

    #[test]
    fn one_device_failure_does_not_block_others_and_retries_after_three_seconds() {
        let dir = tempfile::tempdir().unwrap();
        let service = demo_service(dir.path());
        {
            let mut backend = service.backend.lock().unwrap();
            backend
                .find_mut(DEMO_BEASTX_ID)
                .unwrap()
                .mock
                .as_mut()
                .unwrap()
                .set_fail_next_apply(true);
        }
        service.start_background();
        service
            .set_demo_foreground(Some("HuanDemo-Work.exe".into()), None)
            .unwrap();
        // HUAN and YING succeed immediately even though BEAST X's first apply fails.
        assert!(wait_until(Duration::from_secs(3), || {
            let live = service.live_state();
            live.devices.iter().find(|d| d.id == DEMO_HUAN_ID).unwrap().active_profile == 2
                && live.devices.iter().find(|d| d.id == DEMO_YING_ID).unwrap().active_profile == 3
                && device_state(&live, DEMO_BEASTX_ID).state == "error"
        }));
        let failed = service.live_state();
        assert!(device_state(&failed, DEMO_BEASTX_ID).message.contains("失败"));
        assert!(failed.devices.iter().find(|d| d.id == DEMO_BEASTX_ID).unwrap().active_local_profile_id.is_some());
        // Failure is logged for BEAST X only (not for the two successful devices).
        assert!(service.store.activity().iter().any(|e| e.kind == "error" && e.title.contains("花•兽 X")));
        // Automatic retry after the 3s backoff succeeds without touching other devices.
        assert!(wait_until(Duration::from_secs(5), || {
            let live = service.live_state();
            live.devices.iter().find(|d| d.id == DEMO_BEASTX_ID).unwrap().active_local_profile_id.as_deref()
                == Some("local-demo-beastx-office")
                && device_state(&live, DEMO_BEASTX_ID).state == "observing"
        }));
        let recovered = service.live_state();
        assert_eq!(recovered.devices.iter().find(|d| d.id == DEMO_HUAN_ID).unwrap().active_profile, 2);
        assert_eq!(recovered.devices.iter().find(|d| d.id == DEMO_YING_ID).unwrap().active_profile, 3);
        service.shutdown();
    }

    #[test]
    fn scene_scope_default_resolution_and_validation_work_through_service() {
        let dir = tempfile::tempdir().unwrap();
        let service = demo_service(dir.path());
        // Restrict a new scene to YING only, with model/default fallbacks.
        let scene = SceneRule {
            id: "code-scene".into(),
            process_name: "Code.exe".into(),
            window_title_contains: "工作区".into(),
            enabled: true,
            scope: "devices".into(),
            device_ids: vec![DEMO_YING_ID.into()],
            targets: std::collections::BTreeMap::from([(
                "default".into(),
                TargetSpec::Onboard { slot: 2 },
            )]),
            note: "only ying".into(),
            created_at: now_iso(),
        };
        service.upsert_scene(scene.clone()).unwrap();
        // Scope only YING. Even a legacy explicit fallback on BEAST X must not
        // rewrite the original selection outside a matched target app.
        service
            .set_device_fallback(DEMO_BEASTX_ID, TargetSpec::Onboard { slot: 3 })
            .unwrap();
        service.start_background();
        service
            .set_demo_foreground(Some("Code.exe".into()), Some("项目 - 工作区 A".into()))
            .unwrap();
        assert!(wait_until(Duration::from_secs(4), || {
            let live = service.live_state();
            live.devices.iter().find(|d| d.id == DEMO_YING_ID).unwrap().active_profile == 2
        }));
        let live = service.live_state();
        let ying = device_state(&live, DEMO_YING_ID);
        assert_eq!(ying.matched_rule_id.as_deref(), Some("code-scene"));
        let beast = device_state(&live, DEMO_BEASTX_ID);
        assert!(beast.matched_rule_id.is_none());
        assert_eq!(beast.target, Some(TargetSpec::Keep));
        assert_eq!(live.devices.iter().find(|d| d.id == DEMO_BEASTX_ID).unwrap().active_profile, 1);
        // HUAN is not targeted either, so its original profile stays 1.
        assert_eq!(live.devices.iter().find(|d| d.id == DEMO_HUAN_ID).unwrap().active_profile, 1);

        // All-device scene with per-device overrides and model/default resolution.
        let all = SceneRule {
            id: "browser-scene".into(),
            process_name: "Browser.exe".into(),
            window_title_contains: String::new(),
            enabled: true,
            scope: "all".into(),
            device_ids: Vec::new(),
            targets: std::collections::BTreeMap::from([
                (format!("device:{DEMO_HUAN_ID}"), TargetSpec::Onboard { slot: 2 }),
                ("model:ying".into(), TargetSpec::Onboard { slot: 3 }),
                ("default".into(), TargetSpec::Onboard { slot: 1 }),
            ]),
            note: String::new(),
            created_at: now_iso(),
        };
        service.upsert_scene(all).unwrap();
        service
            .set_demo_foreground(Some("Browser.exe".into()), Some("首页".into()))
            .unwrap();
        assert!(wait_until(Duration::from_secs(4), || {
            let live = service.live_state();
            live.devices.iter().find(|d| d.id == DEMO_HUAN_ID).unwrap().active_profile == 2
                && live.devices.iter().find(|d| d.id == DEMO_YING_ID).unwrap().active_profile == 3
                && live.devices.iter().find(|d| d.id == DEMO_BEASTX_ID).unwrap().active_profile == 1
        }));
        // Invalid scene references are rejected before reaching the engine.
        let mut bad = scene;
        bad.id = "bad".into();
        bad.targets.clear();
        bad.targets.insert(
            format!("device:{DEMO_BEASTX_ID}"),
            TargetSpec::Local { profile_id: "not-exist".into() },
        );
        assert!(service.upsert_scene(bad).is_err());
        service.shutdown();
    }

    #[test]
    fn catalog_limits_are_enforced_on_profile_and_local_profile_edits() {
        let dir = tempfile::tempdir().unwrap();
        let service = demo_service(dir.path());
        let mut draft = service
            .live_state()
            .devices
            .iter()
            .find(|d| d.id == DEMO_BEASTX_ID)
            .map(|_| {
                service
                    .backend
                    .lock()
                    .unwrap()
                    .find(DEMO_BEASTX_ID)
                    .unwrap()
                    .snapshot()
                    .unwrap()
                    .profiles[0]
                    .clone()
            })
            .unwrap();
        draft.dpi_stage_count = 6;
        draft.dpi_stages[0].x = 26_500;
        draft.dpi_stages[0].y = 26_500;
        draft.independent_xy = false;
        let err = service
            .apply_profile(draft.clone(), Some(DEMO_BEASTX_ID))
            .unwrap_err();
        assert!(err.contains("26000"));
        // YING accepts 30000 DPI (different model limit).
        draft.dpi_stages[0].x = 29_500;
        draft.dpi_stages[0].y = 29_500;
        let live = service
            .apply_profile(draft, Some(DEMO_YING_ID))
            .unwrap();
        let ying_profile = service
            .backend
            .lock()
            .unwrap()
            .find(DEMO_YING_ID)
            .unwrap()
            .snapshot()
            .unwrap()
            .profiles[0]
            .clone();
        assert_eq!(ying_profile.dpi_stages[0].x, 29_500);
        assert_eq!(live.devices.iter().find(|d| d.id == DEMO_YING_ID).unwrap().active_profile, 1);

        // Local profile store rejects too-high DPI for BEAST X but accepts for YING.
        let mut local = service
            .live_state()
            .local_profiles
            .iter()
            .find(|profile| profile.id == "local-demo-beastx-aim")
            .unwrap()
            .clone();
        local.id = "local-limit-test".into();
        local.settings.dpi_stages[0].x = 28_000;
        local.settings.dpi_stages[0].y = 28_000;
        assert!(service.upsert_local_profile(local.clone()).is_err());
        local.device_id = DEMO_YING_ID.into();
        let saved = service.upsert_local_profile(local).unwrap();
        assert_eq!(saved.device_id, DEMO_YING_ID);
        // Referenced local profile cannot be deleted.
        assert!(service.delete_local_profile(DEMO_BEASTX_ID, "local-demo-beastx-aim").is_err());
        service.delete_local_profile(DEMO_YING_ID, "local-limit-test").unwrap();
        service.shutdown();
    }

    #[test]
    fn export_import_and_backup_restore_work_per_device_in_demo_mode() {
        let dir = tempfile::tempdir().unwrap();
        let service = demo_service(dir.path());
        let mut draft = service
            .backend
            .lock()
            .unwrap()
            .find(DEMO_YING_ID)
            .unwrap()
            .snapshot()
            .unwrap()
            .profiles[0]
            .clone();
        draft.polling_rate = 2000;
        draft.lighting.color = "#FF5CB8".into();
        draft.lighting.validate_and_normalize().unwrap();
        let after = service.apply_profile(draft, Some(DEMO_YING_ID)).unwrap();
        assert_eq!(
            after.devices.iter().find(|d| d.id == DEMO_YING_ID).unwrap().active_profile,
            1
        );
        let backups = service.list_backups();
        assert!(backups.iter().any(|b| b.device_id.as_deref() == Some(DEMO_YING_ID)));
        let backup_id = backups
            .iter()
            .find(|b| b.device_id.as_deref() == Some(DEMO_YING_ID) && b.reason.contains("应用配置前"))
            .unwrap()
            .id
            .clone();
        let restored = service.restore_backup(&backup_id).unwrap();
        assert_eq!(restored.devices.len(), 3);
        let ying_profile = service
            .backend
            .lock()
            .unwrap()
            .find(DEMO_YING_ID)
            .unwrap()
            .snapshot()
            .unwrap()
            .profiles[0]
            .clone();
        assert_eq!(ying_profile.lighting.color, "#00E0C6");
        let export = service.export_config().unwrap();
        assert!(export.json.contains("local-demo-beastx-aim"));
        let scenes = service.import_config_json(&export.json).unwrap();
        assert_eq!(scenes.len(), 3);
        service.shutdown();
    }

    #[test]
    fn v1_hub_file_is_migrated_on_service_open_and_old_rule_stays_bound_to_huan() {
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var("HUAN_HUB_SKIP_AUTOSTART", "1");
        let v1 = serde_json::json!({
            "version": 1,
            "settings": {
                "autoSwitchEnabled": true,
                "debounceMs": 320,
                "fallbackProfile": 2,
                "startOnLogin": false,
                "startMinimized": false,
                "theme": "light",
                "demoMode": false,
                "minimizeToTray": true
            },
            "rules": [{
                "id": "legacy-work",
                "processName": "Work.exe",
                "windowTitleContains": "",
                "profile": 2,
                "enabled": true,
                "note": "legacy",
                "createdAt": now_iso()
            }],
            "profileMeta": ProfileMeta::defaults(),
            "activity": []
        });
        fs::write(dir.path().join("hub.json"), serde_json::to_string_pretty(&v1).unwrap()).unwrap();
        let service = HubService::open(dir.path(), false).unwrap();
        let boot = service.bootstrap();
        assert!(boot.migrated_from_v1);
        assert_eq!(boot.catalog_version, catalog::OFFICIAL_CATALOG_VERSION);
        assert_eq!(boot.devices.len(), 1);
        assert_eq!(boot.devices[0].id, DEFAULT_REAL_DEVICE_ID);
        assert_eq!(boot.scenes.len(), 1);
        assert_eq!(boot.scenes[0].device_ids, vec![DEFAULT_REAL_DEVICE_ID.to_string()]);
        assert_eq!(boot.devices[0].fallback, TargetSpec::Onboard { slot: 2 });
        assert_eq!(boot.settings.debounce_ms, 320);
        // v1 rules projected for the selected device still expose the old profile.
        assert_eq!(boot.rules.len(), 1);
        assert_eq!(boot.rules[0].profile, 2);
        assert!(boot.backups.is_empty());
        service.shutdown();
    }

    #[test]
    fn phase3_rename_dpi_colors_and_reset_are_backed_up_per_device() {
        let dir = tempfile::tempdir().unwrap();
        let service = demo_service(dir.path());
        let renamed = service
            .rename_profile(Some(DEMO_BEASTX_ID), 1, "精准-自定义".into())
            .unwrap();
        assert_eq!(
            renamed.devices.iter().find(|d| d.id == DEMO_BEASTX_ID).unwrap().active_profile,
            1
        );
        let snapshot = service
            .backend
            .lock()
            .unwrap()
            .find(DEMO_BEASTX_ID)
            .unwrap()
            .snapshot()
            .unwrap();
        assert_eq!(snapshot.profiles[0].device_name, "精准-自定义");
        assert_eq!(snapshot.profiles[1].device_name, "配置 2");
        assert!(service
            .list_backups()
            .iter()
            .any(|b| b.device_id.as_deref() == Some(DEMO_BEASTX_ID)
                && b.reason.contains("重命名板载配置")));

        let mut draft = snapshot.profiles[0].clone();
        draft.debounce_ms = 7;
        draft.dpi_stage_colors = vec![
            "#112233".into(), "#445566".into(), "#778899".into(),
            "#AABBCC".into(), "#DDEEFF".into(), "#123456".into(),
        ];
        let applied = service
            .apply_profile(draft.clone(), Some(DEMO_BEASTX_ID))
            .unwrap();
        assert_eq!(applied.devices.iter().find(|d| d.id == DEMO_BEASTX_ID).unwrap().connected, true);
        let snapshot = service
            .backend
            .lock()
            .unwrap()
            .find(DEMO_BEASTX_ID)
            .unwrap()
            .snapshot()
            .unwrap();
        assert_eq!(snapshot.profiles[0].dpi_stage_colors, draft.dpi_stage_colors);
        assert_eq!(snapshot.profiles[0].debounce_ms, 7);
        assert_eq!(snapshot.profiles[0].device_name, "精准-自定义");

        let reset = service
            .reset_profile(Some(DEMO_BEASTX_ID), 1)
            .unwrap();
        assert!(reset.connected);
        let snapshot = service
            .backend
            .lock()
            .unwrap()
            .find(DEMO_BEASTX_ID)
            .unwrap()
            .snapshot()
            .unwrap();
        assert_eq!(snapshot.profiles[0].device_name, "配置 1");
        assert_eq!(snapshot.profiles[0].debounce_ms, 4);
        assert_eq!(snapshot.profiles[0].dpi_stage_count, 2);
        assert_eq!(snapshot.profiles[0].dpi_stage_colors[0], "#FF0000");
        assert_eq!(snapshot.profiles[1].device_name, "配置 2");
        assert!(service
            .list_backups()
            .iter()
            .any(|b| b.reason.contains("恢复板载配置默认值")));
        assert!(service
            .rename_profile(Some(DEMO_BEASTX_ID), 1, "bad\nname".into())
            .is_err());
        assert!(service.reset_profile(Some(DEMO_BEASTX_ID), 4).is_err());
        service.shutdown();
    }

    #[test]
    fn phase3_button_mapping_is_validated_backed_up_and_reset_with_profile() {
        let dir = tempfile::tempdir().unwrap();
        let service = demo_service(dir.path());
        let snapshot = service
            .backend
            .lock()
            .unwrap()
            .find(DEMO_BEASTX_ID)
            .unwrap()
            .snapshot()
            .unwrap();
        assert_eq!(snapshot.profiles[0].buttons.len(), 5);
        let mut draft = snapshot.profiles[0].clone();
        draft.buttons[3].action = ButtonAction::Keyboard { modifiers: 1, key: 0x06 };
        service.apply_profile(draft.clone(), Some(DEMO_BEASTX_ID)).unwrap();
        let snapshot = service
            .backend
            .lock()
            .unwrap()
            .find(DEMO_BEASTX_ID)
            .unwrap()
            .snapshot()
            .unwrap();
        assert_eq!(snapshot.profiles[0].buttons, draft.buttons);
        assert!(service
            .list_backups()
            .iter()
            .any(|b| b.device_id.as_deref() == Some(DEMO_BEASTX_ID)
                && b.reason.contains("应用配置前自动备份")));

        let mut unsafe_draft = draft.clone();
        unsafe_draft.buttons[0].action = ButtonAction::MouseButton { code: 2 };
        assert!(service
            .apply_profile(unsafe_draft, Some(DEMO_BEASTX_ID))
            .unwrap_err()
            .contains("左键"));
        let after_failed = service
            .backend
            .lock()
            .unwrap()
            .find(DEMO_BEASTX_ID)
            .unwrap()
            .snapshot()
            .unwrap();
        assert_eq!(after_failed.profiles[0].buttons, draft.buttons);

        service.reset_profile(Some(DEMO_BEASTX_ID), 1).unwrap();
        let after_reset = service
            .backend
            .lock()
            .unwrap()
            .find(DEMO_BEASTX_ID)
            .unwrap()
            .snapshot()
            .unwrap();
        assert_eq!(after_reset.profiles[0].buttons, crate::models::default_button_mappings());
        service.shutdown();
    }

    #[test]
    fn phase3_macro_write_delete_and_backup_restore_work_in_demo_mode() {
        let dir = tempfile::tempdir().unwrap();
        let service = demo_service(dir.path());
        let steps_a = vec![
            MacroStep::KeyDown { key: 0x06 },
            MacroStep::Delay { ms: 80 },
            MacroStep::KeyUp { key: 0x06 },
        ];
        let slots = service
            .write_macro(Some(DEMO_HUAN_ID), 4, "测试宏A".into(), steps_a.clone())
            .unwrap();
        assert_eq!(slots[3].name, "测试宏A");
        assert_eq!(slots[3].steps, steps_a);
        assert_eq!(slots[3].size, encode_macro_steps(&steps_a).unwrap().len() as u32);
        assert!(slots[3].editable);

        let steps_b = vec![MacroStep::KeyDown { key: 0x04 }, MacroStep::KeyUp { key: 0x04 }];
        service.write_macro(Some(DEMO_HUAN_ID), 4, "测试宏B".into(), steps_b.clone()).unwrap();
        let slots = service.delete_macro(Some(DEMO_HUAN_ID), 4).unwrap();
        assert_eq!(slots[3].size, 0);
        assert!(slots[3].steps.is_empty());
        assert!(service.write_macro(Some(DEMO_HUAN_ID), 5, "x".into(), steps_b.clone()).is_err());
        assert!(service.write_macro(Some(DEMO_HUAN_ID), 4, "".into(), steps_b.clone()).is_err());
        assert!(service.write_macro(Some(DEMO_HUAN_ID), 4, "空宏".into(), vec![]).is_err());

        let macro_backups: Vec<_> = service
            .list_backups()
            .into_iter()
            .filter(|backup| backup.reason.contains("宏"))
            .collect();
        assert!(macro_backups.len() >= 3);
        let backup_a_to_b = macro_backups
            .iter()
            .find_map(|info| {
                service
                    .store
                    .read_backup(&info.id)
                    .ok()
                    .filter(|file| file.macro_backup.as_ref().is_some_and(|m| m.name == "测试宏A"))
                    .map(|_| info.id.clone())
            })
            .unwrap();
        service.restore_backup(&backup_a_to_b).unwrap();
        let restored = service.read_macros(Some(DEMO_HUAN_ID)).unwrap();
        assert_eq!(restored[3].name, "测试宏A");
        assert_eq!(restored[3].steps, steps_a);

        let empty_backup = macro_backups
            .iter()
            .find_map(|info| {
                service
                    .store
                    .read_backup(&info.id)
                    .ok()
                    .filter(|file| file.macro_backup.as_ref().is_some_and(|m| m.payload.is_empty()))
                    .map(|_| info.id.clone())
            })
            .unwrap();
        service.restore_backup(&empty_backup).unwrap();
        let cleared = service.read_macros(Some(DEMO_HUAN_ID)).unwrap();
        assert_eq!(cleared[3].size, 0);
        assert!(cleared[3].name.is_empty());
        service.shutdown();
    }

    #[test]
    fn official_hub_launcher_validates_path_and_only_spawns_configured_executable() {
        let mut settings = AppSettings::default();
        settings.official_hub_path = Some("HUAN-HUB.exe".into());
        assert!(settings.validate().unwrap_err().contains("绝对"));
        settings.official_hub_path = Some(r"D:\Tools\HUAN-HUB\readme.txt".into());
        assert!(settings.validate().unwrap_err().contains(".exe"));
        settings.official_hub_path = Some("   ".into());
        settings.validate().unwrap();
        assert!(settings.official_hub_path.is_none());
        settings.official_hub_path = Some(r"D:\Tools\HUAN-HUB\HUAN-HUB.exe".into());
        settings.validate().unwrap();
        assert_eq!(settings.official_hub_path.as_deref(), Some(r"D:\Tools\HUAN-HUB\HUAN-HUB.exe"));

        let dir = tempfile::tempdir().unwrap();
        let service = demo_service(dir.path());
        assert!(service.launch_official_hub(None).is_err());
        let missing = dir.path().join("HUAN-HUB.exe");
        assert!(service.launch_official_hub(Some(missing.to_string_lossy().into_owned())).unwrap_err().contains("找不到"));
        let fixture = dir.path().join("official-hub-fixture.exe");
        std::fs::copy(r"C:\Windows\System32\where.exe", &fixture).unwrap();
        // Unsaved non-official executable name must be rejected by the allowlist.
        assert!(service.launch_official_hub(Some(fixture.to_string_lossy().into_owned())).unwrap_err().contains("仅允许启动"));
        for bad_unc in [
            r"\\server\share\HUAN-HUB.exe",
            "//server/share/HUAN-HUB.exe",
            r"\/server/share/HUAN-HUB.exe",
            r"/\server\share\HUAN-HUB.exe",
        ] {
            assert!(service.launch_official_hub(Some(bad_unc.into())).unwrap_err().contains("UNC"));
            let mut s = AppSettings::default();
            s.official_hub_path = Some(bad_unc.into());
            assert!(s.validate().unwrap_err().contains("UNC"));
        }
        assert!(crate::models::decode_macro_steps(&[2, 0]).is_err());
        assert!(crate::models::decode_macro_steps(&[32, 0]).is_err());
        assert!(crate::models::decode_macro_steps(&[16, 2]).is_err());
        assert!(crate::models::parse_hex_color("##FF0000").is_err());
        let mut saved_settings = service.store.settings();
        saved_settings.official_hub_path = Some(fixture.to_string_lossy().into_owned());
        service.store.update_settings(saved_settings).unwrap();
        let message = service.launch_official_hub(Some(fixture.to_string_lossy().into_owned())).unwrap();
        assert!(message.contains("已启动官方 HUB"));
        assert!(service
            .live_state()
            .activity
            .iter()
            .any(|event| event.title.contains("已启动官方 HUB")));
        service.shutdown();
    }

    #[test]
    fn receiver_state_is_capability_gated_and_toggle_logged_in_demo_mode() {
        let dir = tempfile::tempdir().unwrap();
        let service = demo_service(dir.path());
        let initial = service.read_receiver_state(Some(DEMO_HUAN_ID)).unwrap();
        assert!(initial.supported);
        assert_eq!(initial.connection, "demo");
        assert_eq!(initial.lcd_enabled, Some(true));
        assert_eq!(initial.parameter_enabled, Some(true));
        assert_eq!(initial.mic_enabled, Some(true));
        let lcd_off = service.set_receiver_state(Some(DEMO_HUAN_ID), "lcd", false).unwrap();
        assert_eq!(lcd_off.lcd_enabled, Some(false));
        assert_eq!(lcd_off.parameter_enabled, Some(true));
        assert_eq!(lcd_off.mic_enabled, Some(true));
        let parameter_off = service.set_receiver_state(Some(DEMO_HUAN_ID), "parameter", false).unwrap();
        assert_eq!(parameter_off.parameter_enabled, Some(false));
        assert_eq!(parameter_off.lcd_enabled, Some(false));
        assert_eq!(parameter_off.mic_enabled, Some(true));
        let mic_off = service.set_receiver_state(Some(DEMO_HUAN_ID), "mic", false).unwrap();
        assert_eq!(mic_off.mic_enabled, Some(false));
        assert!(service.set_receiver_state(Some(DEMO_HUAN_ID), "unknown", true).is_err());
        let ying = service.read_receiver_state(Some(DEMO_YING_ID)).unwrap();
        assert!(!ying.supported);
        assert!(service.set_receiver_state(Some(DEMO_YING_ID), "lcd", true).is_err());
        assert!(service.read_receiver_images(Some(DEMO_HUAN_ID)).unwrap().is_empty());
        assert!(service.read_receiver_images(Some(DEMO_YING_ID)).unwrap().is_empty());
        assert!(service.export_receiver_images(Some(DEMO_HUAN_ID)).unwrap().is_empty());
        service.set_receiver_state(Some(DEMO_HUAN_ID), "lcd", true).unwrap();
        service.set_receiver_state(Some(DEMO_HUAN_ID), "parameter", true).unwrap();
        service.set_receiver_state(Some(DEMO_HUAN_ID), "mic", true).unwrap();
        assert!(service
            .live_state()
            .activity
            .iter()
                .any(|event| event.title.contains("接收器屏幕显示状态") || event.title.contains("接收器参数显示状态") || event.title.contains("接收器麦克风状态")));
        service.shutdown();
    }

    #[test]
    fn lighting_effect_codes_follow_each_models_official_capability_list() {
        let dir = tempfile::tempdir().unwrap();
        let service = demo_service(dir.path());
        let ying_snapshot = service
            .backend
            .lock()
            .unwrap()
            .find(DEMO_YING_ID)
            .unwrap()
            .snapshot()
            .unwrap();
        let mut wave = ying_snapshot.profiles[0].clone();
        wave.lighting.mode = 2;
        wave.lighting.speed = 3;
        service.apply_profile(wave.clone(), Some(DEMO_YING_ID)).unwrap();
        let updated = service
            .backend
            .lock()
            .unwrap()
            .find(DEMO_YING_ID)
            .unwrap()
            .snapshot()
            .unwrap();
        assert_eq!(updated.profiles[0].lighting.mode, 2);
        assert_eq!(updated.profiles[0].lighting.speed, 3);
        assert_eq!(updated.profiles[0].lighting.raw_effect[0], 2);

        let huan = service
            .backend
            .lock()
            .unwrap()
            .find(DEMO_HUAN_ID)
            .unwrap()
            .snapshot()
            .unwrap();
        let mut unsupported = huan.profiles[0].clone();
        unsupported.lighting.mode = 1;
        let error = service
            .apply_profile(unsupported, Some(DEMO_HUAN_ID))
            .unwrap_err();
        assert!(error.contains("不支持灯效模式"), "{error}");
        let mut battery_mode = wave.clone();
        battery_mode.lighting.mode = 6;
        assert!(service
            .apply_profile(battery_mode, Some(DEMO_YING_ID))
            .unwrap_err()
            .contains("不支持灯效模式"));
        service.shutdown();
    }

    #[test]
    fn receiver_sleep_hint_is_distinct_from_a_missing_transport() {
        assert!(super::is_sleep_error(
            "检测到 HUAN 8K 接收器（固件 0.1.1.4），但未检测到已配对的 HUAN 鼠标。请确认鼠标已开机并切换到 2.4GHz，或改用数据线直连"
        ));
        assert!(!super::is_sleep_error(
            "未检测到万灵幻 HUAN 8K 设备（36A7:A864 有线或已配对的 36A7:A863 接收器）"
        ));
    }

    #[test]
    fn v6s_auto_reevaluates_candidates_and_expired_retries() {
        let mut state = super::DeviceLoopState::default();
        assert!(super::v6s_auto_evaluation_due("game|title", "__init__", &state));
        state.view.state = "switched".into();
        assert!(!super::v6s_auto_evaluation_due("game|title", "game|title", &state));
        assert!(super::v6s_auto_evaluation_due("other|title", "game|title", &state));
        state.view.state = "candidate".into();
        assert!(super::v6s_auto_evaluation_due("game|title", "game|title", &state));
        state.view.state = "error".into();
        state.last_failure = Some(("key".into(), std::time::Instant::now()));
        assert!(!super::v6s_auto_evaluation_due("game|title", "game|title", &state));
        state.last_failure = Some((
            "key".into(),
            std::time::Instant::now() - super::AUTO_FAILURE_RETRY - std::time::Duration::from_millis(1),
        ));
        assert!(super::v6s_auto_evaluation_due("game|title", "game|title", &state));
    }

    #[test]
    fn scyrox_cache_matches_role_and_rejects_channel_mismatch() {
        let mut cache = super::ScyroxOverviewCache::default();
        let wired = sample_v6s_overview(crate::scyrox::V6sConnectionRole::WiredMouse, 0, 3);
        cache.commit_authoritative(wired.clone(), "2026-12-25T00:00:00Z".into());

        assert_eq!(cache.updated_at(), Some("2026-12-25T00:00:00Z"));
        assert_eq!(cache.get_matching(None), Some(wired.clone()));
        assert_eq!(cache.get_matching(Some("scyrox-v6s-wired")), Some(wired));
        assert_eq!(cache.get_matching(Some("scyrox-v6s-receiver")), None);
    }

    #[test]
    fn scyrox_cache_generation_blocks_stale_background_read_after_write() {
        let mut cache = super::ScyroxOverviewCache::default();
        let initial = sample_v6s_overview(crate::scyrox::V6sConnectionRole::WiredMouse, 0, 3);
        cache.commit_authoritative(initial.clone(), "t0".into());

        let started_gen = cache.begin_read();
        let newer = sample_v6s_overview(crate::scyrox::V6sConnectionRole::WiredMouse, 0, 6);
        let outcome = crate::scyrox::V6sWriteOutcome {
            success: true,
            changed: true,
            target_verified: true,
            restored_on_failure: None,
            message: "ok".into(),
            overview: Some(newer),
        };
        assert!(cache.record_write_outcome(&outcome, "t1".into()));

        let committed = cache.commit_read(started_gen, Some(initial), "t2".into());
        assert!(!committed);
        assert_eq!(
            cache.get_matching(Some("scyrox-v6s-wired")).unwrap().snapshot.polling_rate_index,
            6
        );
    }

    #[test]
    fn scyrox_cache_invalidates_on_failed_write_without_overview() {
        let mut cache = super::ScyroxOverviewCache::default();
        let initial = sample_v6s_overview(crate::scyrox::V6sConnectionRole::Receiver, 1, 3);
        cache.commit_authoritative(initial, "t0".into());

        let failed_restored_without_overview = crate::scyrox::V6sWriteOutcome {
            success: false,
            changed: false,
            target_verified: false,
            restored_on_failure: Some(true),
            message: "verification failed; restored".into(),
            overview: None,
        };
        assert!(cache.record_write_outcome(&failed_restored_without_overview, "t1".into()));
        assert_eq!(cache.get_matching(None), None);
    }

    #[test]
    fn scyrox_cache_keeps_restored_overview_when_failed_write_returns_it() {
        let mut cache = super::ScyroxOverviewCache::default();
        let restored = sample_v6s_overview(crate::scyrox::V6sConnectionRole::WiredMouse, 2, 4);
        let failed_with_overview = crate::scyrox::V6sWriteOutcome {
            success: false,
            changed: false,
            target_verified: false,
            restored_on_failure: Some(true),
            message: "restored".into(),
            overview: Some(restored.clone()),
        };
        assert!(cache.record_write_outcome(&failed_with_overview, "t1".into()));
        assert_eq!(cache.get_matching(Some("scyrox-v6s-wired")), Some(restored));
    }

    #[test]
    fn scyrox_refresh_preserves_cache_on_transient_error_and_deduplicates_concurrent_reads() {
        let temp = tempfile::tempdir().unwrap();
        let service = HubService::open(temp.path(), false).unwrap();
        let initial = sample_v6s_overview(crate::scyrox::V6sConnectionRole::WiredMouse, 0, 5);
        service.remember_scyrox_overview(Some(&initial));

        let err = service.refresh_scyrox_overview_with(|| Err("timeout".into()));
        assert!(err.is_err());
        assert_eq!(
            service.cached_scyrox_overview(Some("scyrox-v6s-wired")),
            Some(initial)
        );

        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let barrier = Arc::new(std::sync::Barrier::new(2));
        let updated = sample_v6s_overview(crate::scyrox::V6sConnectionRole::WiredMouse, 1, 6);

        let svc1 = Arc::clone(&service);
        let calls1 = Arc::clone(&calls);
        let barrier1 = Arc::clone(&barrier);
        let updated1 = updated.clone();
        let t1 = std::thread::spawn(move || {
            svc1.refresh_scyrox_overview_with(|| {
                calls1.fetch_add(1, Ordering::SeqCst);
                barrier1.wait();
                std::thread::sleep(Duration::from_millis(60));
                Ok(Some(updated1))
            })
        });

        let svc2 = Arc::clone(&service);
        let calls2 = Arc::clone(&calls);
        let barrier2 = Arc::clone(&barrier);
        let t2 = std::thread::spawn(move || {
            barrier2.wait();
            svc2.refresh_scyrox_overview_with(|| {
                calls2.fetch_add(1, Ordering::SeqCst);
                Ok(None)
            })
        });

        let r1 = t1.join().unwrap().unwrap();
        let r2 = t2.join().unwrap().unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(r1, Some(updated.clone()));
        assert_eq!(r2, Some(updated.clone()));
        assert_eq!(
            service.cached_scyrox_overview(Some("scyrox-v6s-wired")),
            Some(updated)
        );
        service.shutdown();
    }

    #[test]
    fn scyrox_presence_tracks_absence_errors_reconnect_and_role_changes() {
        let mut cache = super::ScyroxOverviewCache::default();
        let receiver = sample_v6s_overview(crate::scyrox::V6sConnectionRole::Receiver, 1, 4);
        assert_eq!(cache.presence.availability, super::ScyroxAvailability::Absent);

        assert!(cache.commit_read(0, Some(receiver.clone()), "t1".into()));
        assert_eq!(cache.presence.availability, super::ScyroxAvailability::Online);
        assert_eq!(cache.presence.device_id.as_deref(), Some("scyrox-v6s-receiver"));
        let online_rev = cache.presence.revision;
        assert!(online_rev > 0);

        // A failed read keeps the last trusted settings but marks the device
        // offline exactly once; repeated failures must not churn the revision.
        let read_gen = cache.begin_read();
        assert!(cache.record_read_error(read_gen, "timeout"));
        assert_eq!(cache.presence.availability, super::ScyroxAvailability::Unreachable);
        assert_eq!(cache.presence.device_id.as_deref(), Some("scyrox-v6s-receiver"));
        let unreachable_rev = cache.presence.revision;
        assert!(unreachable_rev > online_rev);
        assert_eq!(cache.get_matching(Some("scyrox-v6s-receiver")), Some(receiver));
        assert!(cache.record_read_error(read_gen, "timeout again"));
        assert_eq!(cache.presence.revision, unreachable_rev);

        // A successful write establishes an authoritative online state. An
        // older read's late error must not roll that back.
        let wired = sample_v6s_overview(crate::scyrox::V6sConnectionRole::WiredMouse, 0, 6);
        cache.commit_authoritative(wired, "t2".into());
        assert_eq!(cache.presence.availability, super::ScyroxAvailability::Online);
        assert_eq!(cache.presence.device_id.as_deref(), Some("scyrox-v6s-wired"));
        let wired_rev = cache.presence.revision;
        assert!(!cache.record_read_error(read_gen, "stale timeout"));
        assert_eq!(cache.presence.availability, super::ScyroxAvailability::Online);
        assert_eq!(cache.presence.revision, wired_rev);

        // A successful enumeration miss is proof of absence and clears cache
        // plus runtime identity. A first-ever failed probe (never online) must
        // not invent an offline device.
        let read_gen = cache.begin_read();
        assert!(cache.commit_read(read_gen, None, "t3".into()));
        assert_eq!(cache.presence.availability, super::ScyroxAvailability::Absent);
        assert!(cache.presence.device_id.is_none());
        assert_eq!(cache.get_matching(None), None);
        let absent_rev = cache.presence.revision;
        let read_gen = cache.begin_read();
        assert!(cache.record_read_error(read_gen, "never enumerated"));
        assert_eq!(cache.presence.availability, super::ScyroxAvailability::Absent);
        assert_eq!(cache.presence.revision, absent_rev);

        let reconnected = sample_v6s_overview(crate::scyrox::V6sConnectionRole::Receiver, 2, 5);
        assert!(cache.commit_read(read_gen, Some(reconnected), "t4".into()));
        assert_eq!(cache.presence.availability, super::ScyroxAvailability::Online);
        assert_eq!(cache.presence.device_id.as_deref(), Some("scyrox-v6s-receiver"));
        assert!(cache.presence.revision > absent_rev);
    }

    #[test]
    fn scyrox_runtime_view_is_removed_when_absent_and_rebuilt_for_a_new_device() {
        let receiver = sample_v6s_overview(crate::scyrox::V6sConnectionRole::Receiver, 1, 4);
        let wired = sample_v6s_overview(crate::scyrox::V6sConnectionRole::WiredMouse, 2, 6);
        let mut runtime = AutoRuntime::default();
        runtime.devices.push(DeviceRuntimeView {
            device_id: "scyrox-v6s-receiver".into(),
            display_name: "赛洛斯 V6S".into(),
            model_key: crate::scyrox::V6S_MODEL_KEY.into(),
            connected: true,
            active_profile: 2,
            state: "switched".into(),
            ..DeviceRuntimeView::default()
        });

        let absent = super::ScyroxPresence::default();
        let none: super::ScyroxReadResult = Ok(None);
        super::apply_scyrox_presence_to_runtime(&mut runtime, &none, &absent);
        assert!(runtime.devices.is_empty());
        assert!(super::v6s_runtime_view_for_presence(
            &absent,
            &DeviceRuntimeView {
                device_id: "scyrox-v6s-receiver".into(),
                connected: true,
                state: "switched".into(),
                ..DeviceRuntimeView::default()
            },
            runtime.devices.first(),
        )
        .is_none());

        // Existing device goes unreachable: remain visible once, offline, with
        // no stale green/online or "switching" badge.
        let unreachable = super::ScyroxPresence {
            availability: super::ScyroxAvailability::Unreachable,
            device_id: Some("scyrox-v6s-receiver".into()),
            revision: 2,
            error: Some("timeout".into()),
        };
        let err: super::ScyroxReadResult = Err("timeout".into());
        super::apply_scyrox_presence_to_runtime(&mut runtime, &err, &unreachable);
        assert_eq!(runtime.devices.len(), 1);
        assert!(!runtime.devices[0].connected);
        assert_eq!(runtime.devices[0].state, "offline");
        let offline_view = super::v6s_runtime_view_for_presence(
            &unreachable,
            &DeviceRuntimeView::default(),
            runtime.devices.first(),
        )
        .unwrap();
        assert!(!offline_view.connected);
        assert_eq!(offline_view.state, "offline");

        // Reconnect while the old runtime entry is still offline adopts the
        // fresh active profile and returns to observing.
        let online_again = super::ScyroxPresence {
            availability: super::ScyroxAvailability::Online,
            device_id: Some("scyrox-v6s-receiver".into()),
            revision: 3,
            error: None,
        };
        let ok: super::ScyroxReadResult = Ok(Some(receiver));
        super::apply_scyrox_presence_to_runtime(&mut runtime, &ok, &online_again);
        assert_eq!(runtime.devices.len(), 1);
        assert!(runtime.devices[0].connected);
        assert_eq!(runtime.devices[0].active_profile, 2);
        assert_eq!(runtime.devices[0].state, "observing");

        // A newly attached wired mouse of the same model replaces the old
        // receiver role; the stale receiver entry must not linger alongside it.
        let online_wired = super::ScyroxPresence {
            availability: super::ScyroxAvailability::Online,
            device_id: Some("scyrox-v6s-wired".into()),
            revision: 4,
            error: None,
        };
        let wired_ok: super::ScyroxReadResult = Ok(Some(wired));
        super::apply_scyrox_presence_to_runtime(&mut runtime, &wired_ok, &online_wired);
        assert_eq!(runtime.devices.len(), 1);
        assert_eq!(runtime.devices[0].device_id, "scyrox-v6s-wired");
        assert_eq!(runtime.devices[0].active_profile, 3);
        assert!(runtime.devices[0].connected);

        // A stale local auto-switch view from the receiver cannot override the
        // newly connected wired channel.
        let chosen = super::v6s_runtime_view_for_presence(
            &online_wired,
            &DeviceRuntimeView {
                device_id: "scyrox-v6s-receiver".into(),
                connected: true,
                state: "switched".into(),
                ..DeviceRuntimeView::default()
            },
            runtime.devices.first(),
        )
        .unwrap();
        assert_eq!(chosen.device_id, "scyrox-v6s-wired");
    }

    #[test]
    fn live_state_drops_absent_v6s_and_falls_back_to_a_connected_huan_device() {
        let temp = tempfile::tempdir().unwrap();
        let service = HubService::open(temp.path(), false).unwrap();
        service
            .store
            .select_external_device("scyrox-v6s-receiver")
            .unwrap();
        let receiver = sample_v6s_overview(crate::scyrox::V6sConnectionRole::Receiver, 1, 4);
        service.remember_scyrox_overview(Some(&receiver));
        service.runtime.lock().unwrap().devices.push(DeviceRuntimeView {
            device_id: "scyrox-v6s-receiver".into(),
            display_name: "赛洛斯 V6S".into(),
            model_key: crate::scyrox::V6S_MODEL_KEY.into(),
            connected: true,
            active_profile: 2,
            state: "switched".into(),
            ..DeviceRuntimeView::default()
        });
        let online = service.live_state();
        assert!(online.devices.iter().any(|device| device.id == "scyrox-v6s-receiver" && device.connected));
        assert_eq!(online.selected_device_id.as_deref(), Some("scyrox-v6s-receiver"));

        let read_gen = service.begin_scyrox_read();
        assert!(service.commit_scyrox_read(read_gen, None));
        let absent = service.live_state();
        assert!(!absent.devices.iter().any(|device| device.id.starts_with("scyrox-v6s-")));
        assert!(!absent.runtime.devices.iter().any(|view| view.device_id.starts_with("scyrox-v6s-")));
        assert!(absent.selected_device_id.as_deref().is_some_and(|id| !id.starts_with("scyrox-v6s-")));
        assert!(absent.devices.iter().any(|device| device.id == absent.selected_device_id.as_deref().unwrap()));
        service.shutdown();
    }

    #[test]
    fn auto_switch_loop_does_not_resurrect_offline_v6s_and_accepts_a_new_role() {
        let temp = tempfile::tempdir().unwrap();
        let service = HubService::open(temp.path(), false).unwrap();
        // No scene targets are needed here. Keeping the foreground precheck
        // empty ensures this test never touches physical HID while still
        // exercising the real 100 ms runtime-publishing worker.
        for scene in service.store.scenes() {
            service.store.delete_scene(&scene.id).unwrap();
        }
        let mut settings = service.store.settings();
        settings.auto_switch_enabled = true;
        service.store.update_settings(settings).unwrap();
        service
            .store
            .select_external_device("scyrox-v6s-receiver")
            .unwrap();

        let receiver = sample_v6s_overview(crate::scyrox::V6sConnectionRole::Receiver, 1, 4);
        service.remember_scyrox_overview(Some(&receiver));
        service.runtime.lock().unwrap().devices.push(DeviceRuntimeView {
            device_id: "scyrox-v6s-receiver".into(),
            display_name: "赛洛斯 V6S".into(),
            model_key: crate::scyrox::V6S_MODEL_KEY.into(),
            connected: true,
            active_profile: 2,
            state: "switched".into(),
            ..DeviceRuntimeView::default()
        });
        let weak = Arc::downgrade(&service);
        let worker = std::thread::spawn(move || super::auto_switch_loop(weak));

        let deadline = Instant::now() + Duration::from_millis(700);
        loop {
            if service
                .runtime
                .lock()
                .unwrap()
                .devices
                .iter()
                .any(|view| view.device_id == "scyrox-v6s-receiver" && view.connected)
            {
                break;
            }
            assert!(Instant::now() < deadline, "worker did not publish receiver");
            std::thread::sleep(Duration::from_millis(20));
        }

        // Confirm removal with the same read result the monitor receives.
        let read_gen = service.begin_scyrox_read();
        assert!(service.commit_scyrox_read(read_gen, None));
        // The UI projection is presence-gated immediately. The internal
        // worker runtime is allowed at most one 100 ms publish to converge,
        // then every later publish must keep V6S absent.
        let converge_deadline = Instant::now() + Duration::from_millis(350);
        loop {
            let live_now = service.live_state();
            assert!(!live_now.devices.iter().any(|device| device.id.starts_with("scyrox-v6s-")));
            assert!(!live_now.runtime.devices.iter().any(|view| view.device_id.starts_with("scyrox-v6s-")));
            let remaining = service.runtime.lock().unwrap().devices.iter().any(|view| view.device_id.starts_with("scyrox-v6s-"));
            if !remaining {
                break;
            }
            assert!(Instant::now() < converge_deadline, "worker did not converge offline removal");
            std::thread::sleep(Duration::from_millis(20));
        }
        let absent_since = Instant::now();
        while absent_since.elapsed() < Duration::from_millis(650) {
            assert!(
                !service
                    .runtime
                    .lock()
                    .unwrap()
                    .devices
                    .iter()
                    .any(|view| view.device_id.starts_with("scyrox-v6s-")),
                "offline V6S was resurrected by the auto-switch worker"
            );
            let live_now = service.live_state();
            assert!(!live_now.devices.iter().any(|device| device.id.starts_with("scyrox-v6s-")));
            std::thread::sleep(Duration::from_millis(20));
        }
        let live = service.live_state();
        assert!(!live.devices.iter().any(|device| device.id.starts_with("scyrox-v6s-")));
        assert_eq!(live.selected_device_id.as_deref(), Some("huan-8k"));

        // Simulate a newly attached wired mouse (new role/identity) and the
        // monitor publishing that authoritative presence.
        let wired = sample_v6s_overview(crate::scyrox::V6sConnectionRole::WiredMouse, 2, 6);
        service.remember_scyrox_overview(Some(&wired));
        let presence = service.scyrox_presence();
        let ok: super::ScyroxReadResult = Ok(Some(wired));
        super::apply_scyrox_presence_to_runtime(
            &mut service.runtime.lock().unwrap(),
            &ok,
            &presence,
        );
        let reconnect_since = Instant::now();
        while reconnect_since.elapsed() < Duration::from_millis(350) {
            let runtime = service.runtime.lock().unwrap().clone();
            let v6s: Vec<_> = runtime
                .devices
                .iter()
                .filter(|view| view.device_id.starts_with("scyrox-v6s-"))
                .collect();
            assert_eq!(v6s.len(), 1, "old receiver and new wired mouse must not coexist");
            assert_eq!(v6s[0].device_id, "scyrox-v6s-wired");
            assert!(v6s[0].connected);
            std::thread::sleep(Duration::from_millis(20));
        }
        let live = service.live_state();
        assert!(live.devices.iter().any(|device| device.id == "scyrox-v6s-wired" && device.connected));
        assert!(!live.devices.iter().any(|device| device.id == "scyrox-v6s-receiver"));

        service.shutdown();
        worker.join().unwrap();
    }

    fn sample_v6s_overview(
        role: crate::scyrox::V6sConnectionRole,
        active_profile_index: u8,
        polling_rate_index: u8,
    ) -> crate::scyrox::V6sReadOnlyOverview {
        let product_id = match role {
            crate::scyrox::V6sConnectionRole::WiredMouse => "395A:000B",
            crate::scyrox::V6sConnectionRole::Receiver => "395A:000C",
        };
        crate::scyrox::V6sReadOnlyOverview {
            role,
            product_id: product_id.into(),
            interface_number: 1,
            firmware_version: Some(crate::scyrox::V6sReceiverVersion { major: 1, minor: 2 }),
            receiver_version: None,
            mouse_version: Some(crate::scyrox::V6sReceiverVersion { major: 1, minor: 2 }),
            mouse_card: crate::scyrox::V6sMouseCard {
                mouse_connected: true,
                battery_percent: Some(88),
                charging: Some(false),
                body_color_index: 3,
                mouse_vid: Some(0x395a),
                mouse_pid: Some(0x000b),
                mouse_version: Some(crate::scyrox::V6sReceiverVersion { major: 1, minor: 2 }),
            },
            snapshot: crate::scyrox::V6sSnapshot {
                active_profile_index,
                active_dpi_level: 1,
                dpi_stage_count: 4,
                dpi_slots: 5,
                dpi: vec![400, 800, 1600, 3200, 6400],
                x: vec![400, 800, 1600, 3200, 6400],
                y: vec![400, 800, 1600, 3200, 6400],
                independent_xy: vec![false; 5],
                polling_rate_index,
                lod_index: 1,
                performance_mode: 1,
                debounce_raw: 2,
                sleep_ms: 60000,
                motion_sync: true,
                angle_raw: 0,
                wheel_flag: false,
                wheel_direction: 0,
                wheel_forward: 0,
                wheel_back: 0,
                ripple_control: None,
                dynamic_dpi: false,
                sampling_mode: false,
                angle_snap: false,
                macros: std::array::from_fn(|i| crate::scyrox::V6sMacro {
                    name: format!("宏 {}", i + 1),
                    created: false,
                    events: Vec::new(),
                }),
                button_mappings: Vec::new(),
                report_types: Vec::new(),
            },
            editable_fields: vec!["pollingRateIndex"],
        }
    }

    trait SanityExt {
        fn deep_sanity_check(&self) -> bool;
        fn profile_meta_matches(&self, name: &str) -> bool;
    }
    impl SanityExt for LiveState {
        fn deep_sanity_check(&self) -> bool {
            self.runtime.devices.len() == self.devices.len()
                && self.runtime.devices.iter().all(|view| {
                    self.devices.iter().any(|d| d.id == view.device_id)
                })
        }
        fn profile_meta_matches(&self, name: &str) -> bool {
            self.devices
                .iter()
                .find(|d| d.id == self.selected_device_id.as_deref().unwrap_or(""))
                .map(|d| d.display_name.contains(name))
                .unwrap_or(false)
        }
    }
}
