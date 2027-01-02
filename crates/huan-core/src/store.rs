use crate::catalog;
use crate::models::{
    now_iso, ActivityEvent, AppRule, AppSettings, BackupFile, BackupInfo, DeviceRecord,
    DeviceSnapshot, ExportResult, HubConfig, LocalProfile, ProfileMeta, SceneRule,
    SoftwareSession, TargetSpec, PROFILE_COUNT,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use thiserror::Error;
use time::format_description::FormatItem;
use time::macros::format_description;
use time::OffsetDateTime;

const ACTIVITY_LIMIT: usize = 200;
const BACKUPS_PER_DEVICE: usize = 3;
const MACRO_BACKUPS_PER_DEVICE: usize = 40;
const CONFIG_VERSION: u32 = 2;
const LEGACY_CONFIG_VERSION: u32 = 1;
const RULE_LIMIT: usize = 200;
const LOCAL_PROFILE_LIMIT_PER_DEVICE: usize = 50;
pub const DEFAULT_REAL_DEVICE_ID: &str = "huan-8k";
pub const DEMO_HUAN_ID: &str = "demo-huan";
pub const DEMO_YING_ID: &str = "demo-ying";
pub const DEMO_BEASTX_ID: &str = "demo-beastx";
static BACKUP_ID_SEQ: AtomicU64 = AtomicU64::new(0);
static TMP_FILE_SEQ: AtomicU64 = AtomicU64::new(0);
const BACKUP_TIME_FORMAT: &[FormatItem<'static>] =
    format_description!("[year][month][day]-[hour][minute][second]");

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("读写本地数据失败：{0}")]
    Io(#[from] std::io::Error),
    #[error("本地配置 JSON 解析失败：{0}")]
    Json(#[from] serde_json::Error),
    #[error("不支持的本地配置版本：{found}（当前最高支持 {supported}）")]
    UnsupportedVersion { found: u32, supported: u32 },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedState {
    version: u32,
    settings: AppSettings,
    #[serde(default)]
    devices: Vec<DeviceRecord>,
    #[serde(default)]
    selected_device_id: Option<String>,
    #[serde(default)]
    scenes: Vec<SceneRule>,
    #[serde(default)]
    device_meta: BTreeMap<String, Vec<ProfileMeta>>,
    #[serde(default)]
    local_profiles: Vec<LocalProfile>,
    #[serde(default)]
    software_sessions: BTreeMap<String, SoftwareSession>,
    /// Original onboard slot to restore after leaving an automatic override.
    /// Runtime-only state is persisted so a HUB restart during a target app
    /// cannot strand the device on the temporary configuration.
    #[serde(default)]
    auto_origins: BTreeMap<String, u8>,
    /// User-selected per-device default configuration used when no scene
    /// matches. Keyed by stable device id so external providers (Oyrein, V6S)
    /// can use the same persistence path as HUAN records.
    #[serde(default)]
    device_defaults: BTreeMap<String, TargetSpec>,
    #[serde(default)]
    activity: Vec<ActivityEvent>,
    #[serde(default)]
    migrated_from_v1: bool,
}

impl Default for PersistedState {
    fn default() -> Self {
        let mut state = Self {
            version: CONFIG_VERSION,
            settings: AppSettings::default(),
            devices: Vec::new(),
            selected_device_id: None,
            scenes: Vec::new(),
            device_meta: BTreeMap::new(),
            local_profiles: Vec::new(),
            software_sessions: BTreeMap::new(),
            auto_origins: BTreeMap::new(),
            device_defaults: BTreeMap::new(),
            activity: Vec::new(),
            migrated_from_v1: false,
        };
        ensure_mode_seed(&mut state, false);
        state
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedStateV1 {
    #[serde(default)]
    settings: AppSettings,
    #[serde(default)]
    rules: Vec<AppRule>,
    #[serde(default)]
    profile_meta: Vec<ProfileMeta>,
    #[serde(default)]
    activity: Vec<ActivityEvent>,
}

#[derive(Deserialize)]
struct VersionProbe {
    #[serde(default)]
    version: u32,
}

pub struct Store {
    root: PathBuf,
    inner: Mutex<PersistedState>,
}

impl Store {
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let root = root.into();
        fs::create_dir_all(root.join("backups"))?;
        fs::create_dir_all(root.join("exports"))?;
        let state_path = root.join("hub.json");
        let mut migrated = false;
        let mut state = if state_path.exists() {
            match fs::read_to_string(&state_path) {
                Ok(text) => {
                    let clean = text.strip_prefix('\u{feff}').unwrap_or(&text);
                    let version = serde_json::from_str::<VersionProbe>(clean)
                        .map(|probe| probe.version)
                        .unwrap_or(0);
                    if version > CONFIG_VERSION {
                        return Err(StoreError::UnsupportedVersion {
                            found: version,
                            supported: CONFIG_VERSION,
                        });
                    } else if version == LEGACY_CONFIG_VERSION {
                        match serde_json::from_str::<PersistedStateV1>(clean) {
                            Ok(old) => {
                                // Keep the exact v1 file before writing schema v2.
                                let backup_name = format!(
                                    "hub.v1-backup-{}.json",
                                    OffsetDateTime::now_utc().unix_timestamp()
                                );
                                fs::write(root.join(&backup_name), clean.as_bytes())?;
                                migrated = true;
                                migrate_v1(old)
                            }
                            Err(_) => Self::preserve_corrupt(&root, &state_path)?,
                        }
                    } else if version == CONFIG_VERSION || version == 0 {
                        match serde_json::from_str::<PersistedState>(clean) {
                            Ok(mut parsed) => {
                                parsed.version = CONFIG_VERSION;
                                migrated = parsed.migrated_from_v1;
                                parsed
                            }
                            Err(_) => Self::preserve_corrupt(&root, &state_path)?,
                        }
                    } else {
                        Self::preserve_corrupt(&root, &state_path)?
                    }
                }
                Err(err) if err.kind() == std::io::ErrorKind::InvalidData => {
                    Self::preserve_corrupt(&root, &state_path)?
                }
                Err(err) => return Err(StoreError::Io(err)),
            }
        } else {
            PersistedState::default()
        };
        state.version = CONFIG_VERSION;
        state.migrated_from_v1 = migrated;
        let demo_mode = state.settings.demo_mode;
        ensure_mode_seed(&mut state, demo_mode);
        let store = Self {
            root,
            inner: Mutex::new(state),
        };
        store.save_locked(&store.inner.lock().unwrap())?;
        store.prune_backups();
        Ok(store)
    }

    fn preserve_corrupt(root: &Path, state_path: &Path) -> Result<PersistedState, StoreError> {
        let seq = BACKUP_ID_SEQ.fetch_add(1, Ordering::Relaxed);
        let backup_name = format!(
            "hub.corrupt-{}-{seq}.json",
            OffsetDateTime::now_utc().unix_timestamp()
        );
        rename_with_windows_retry(state_path, &root.join(backup_name))?;
        Ok(PersistedState::default())
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.root.join("backups")
    }

    fn save_locked(&self, state: &PersistedState) -> Result<(), StoreError> {
        let path = self.root.join("hub.json");
        atomic_write_json(&path, state)
    }

    fn mutate<T>(
        &self,
        action: impl FnOnce(&mut PersistedState) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| "本地数据锁异常".to_string())?;
        let result = action(&mut guard)?;
        self.save_locked(&guard).map_err(|err| err.to_string())?;
        Ok(result)
    }

    pub fn settings(&self) -> AppSettings {
        self.inner.lock().unwrap().settings.clone()
    }

    pub fn migrated_from_v1(&self) -> bool {
        self.inner.lock().unwrap().migrated_from_v1
    }

    pub fn update_settings(&self, settings: AppSettings) -> Result<AppSettings, String> {
        self.mutate(|state| {
            let mut next = settings;
            next.validate()?;
            state.settings = next.clone();
            Ok(next)
        })
    }

    pub fn set_settings_quiet(&self, settings: AppSettings) {
        if let Ok(mut state) = self.inner.lock() {
            state.settings = settings;
            let _ = self.save_locked(&state);
        }
    }

    pub fn all_devices(&self) -> Vec<DeviceRecord> {
        self.inner.lock().unwrap().devices.clone()
    }

    pub fn active_devices(&self, demo_mode: bool) -> Vec<DeviceRecord> {
        self.inner
            .lock()
            .unwrap()
            .devices
            .iter()
            .filter(|device| device.demo == demo_mode)
            .cloned()
            .collect()
    }

    pub fn selected_device_id(&self) -> Option<String> {
        self.inner.lock().unwrap().selected_device_id.clone()
    }

    /// Persist selection of a device owned by a registered external provider.
    /// Provider membership is validated by HubService before this is called.
    pub fn select_external_device(&self, id: &str) -> Result<(), String> {
        self.mutate(|state| {
            if state.settings.demo_mode {
                return Err("演示模式不能选择外接真实设备".into());
            }
            state.selected_device_id = Some(id.to_string());
            Ok(())
        })
    }

    pub fn select_device(&self, id: &str) -> Result<DeviceRecord, String> {
        self.mutate(|state| {
            let record = state
                .devices
                .iter()
                .find(|device| device.id == id)
                .cloned()
                .ok_or_else(|| "找不到指定设备".to_string())?;
            if record.demo != state.settings.demo_mode {
                return Err("不能选择当前运行模式下不可用的设备".into());
            }
            state.selected_device_id = Some(id.to_string());
            Ok(record)
        })
    }

    pub fn update_device_fallback(
        &self,
        device_id: &str,
        target: TargetSpec,
    ) -> Result<DeviceRecord, String> {
        target.validate()?;
        self.mutate(|state| {
            if let TargetSpec::Local { profile_id } = &target {
                if !state
                    .local_profiles
                    .iter()
                    .any(|profile| profile.device_id == device_id && profile.id == *profile_id)
                {
                    return Err("未命中目标引用的本地配置不属于该设备".into());
                }
            }
            let device = state
                .devices
                .iter_mut()
                .find(|device| device.id == device_id)
                .ok_or_else(|| "找不到指定设备".to_string())?;
            device.fallback = target;
            Ok(device.clone())
        })
    }

    pub fn device_default_targets(&self) -> BTreeMap<String, TargetSpec> {
        self.inner.lock().unwrap().device_defaults.clone()
    }

    pub fn device_default_target(&self, device_id: &str) -> TargetSpec {
        self.inner
            .lock()
            .unwrap()
            .device_defaults
            .get(device_id)
            .cloned()
            .unwrap_or(TargetSpec::Keep)
    }

    /// Persist the user-facing default configuration for one device. Keep
    /// clears the explicit default; only board profiles are valid here.
    pub fn set_device_default_target(
        &self,
        device_id: &str,
        target: TargetSpec,
    ) -> Result<TargetSpec, String> {
        if matches!(target, TargetSpec::Local { .. }) {
            return Err("默认配置仅支持板载配置".into());
        }
        target.validate()?;
        self.mutate(|state| {
            let profile_slots = if let Some(provider) = crate::providers::provider_for_device_id(device_id) {
                if provider.kind() == crate::providers::ProviderKind::Huan {
                    let device = state
                        .devices
                        .iter()
                        .find(|device| device.id == device_id)
                        .ok_or_else(|| "找不到指定设备".to_string())?;
                    let model = crate::catalog::find_by_key(&device.model_key)
                        .ok_or_else(|| "设备型号不在官方目录中".to_string())?;
                    model.capabilities.profile_count
                } else {
                    provider.profile_slots()
                }
            } else {
                return Err("找不到指定设备".into());
            };
            match &target {
                TargetSpec::Onboard { slot } => {
                    if !(1..=profile_slots).contains(slot) {
                        return Err(format!(
                            "该设备仅支持板载配置 1..={profile_slots}"
                        ));
                    }
                    state.device_defaults.insert(device_id.to_string(), target.clone());
                }
                TargetSpec::Keep => {
                    state.device_defaults.remove(device_id);
                }
                TargetSpec::Local { .. } => unreachable!("rejected above"),
            }
            Ok(())
        })?;
        Ok(target)
    }

    pub fn ensure_mode_seed(&self, demo_mode: bool) -> Result<(), String> {
        self.mutate(|state| {
            ensure_mode_seed(state, demo_mode);
            Ok(())
        })
    }

    pub fn device_meta(&self, device_id: &str) -> Vec<ProfileMeta> {
        let state = self.inner.lock().unwrap();
        state
            .device_meta
            .get(device_id)
            .cloned()
            .unwrap_or_else(ProfileMeta::defaults)
    }

    pub fn profile_meta(&self) -> Vec<ProfileMeta> {
        let selected = self.inner.lock().unwrap().selected_device_id.clone();
        selected
            .map(|id| self.device_meta(&id))
            .unwrap_or_else(ProfileMeta::defaults)
    }

    pub fn update_device_meta(
        &self,
        device_id: &str,
        mut metas: Vec<ProfileMeta>,
    ) -> Result<Vec<ProfileMeta>, String> {
        normalize_meta(&mut metas);
        self.mutate(|state| {
            if !state.devices.iter().any(|device| device.id == device_id) {
                return Err("找不到指定设备".into());
            }
            state
                .device_meta
                .insert(device_id.to_string(), metas.clone());
            Ok(metas)
        })
    }

    pub fn update_profile_meta(&self, metas: Vec<ProfileMeta>) -> Result<Vec<ProfileMeta>, String> {
        let selected = self
            .selected_device_id()
            .ok_or_else(|| "尚未选择设备".to_string())?;
        self.update_device_meta(&selected, metas)
    }

    pub fn scenes(&self) -> Vec<SceneRule> {
        self.inner.lock().unwrap().scenes.clone()
    }

    pub fn upsert_scene(&self, mut scene: SceneRule) -> Result<Vec<SceneRule>, String> {
        scene.validate()?;
        self.mutate(|state| {
            validate_scene_references(state, &scene)?;
            if let Some(position) = state.scenes.iter().position(|existing| existing.id == scene.id)
            {
                state.scenes[position] = scene.clone();
            } else {
                if state.scenes.len() >= RULE_LIMIT {
                    return Err(format!("场景规则数量上限为 {RULE_LIMIT} 条"));
                }
                state.scenes.push(scene.clone());
            }
            Ok(state.scenes.clone())
        })
    }

    pub fn delete_scene(&self, id: &str) -> Result<Vec<SceneRule>, String> {
        self.mutate(|state| {
            state.scenes.retain(|scene| scene.id != id);
            Ok(state.scenes.clone())
        })
    }

    pub fn reorder_scenes(&self, ids: &[String]) -> Result<Vec<SceneRule>, String> {
        self.mutate(|state| {
            if ids.len() != state.scenes.len() {
                return Err("场景顺序数量与现有规则不一致".into());
            }
            let mut reordered = Vec::with_capacity(state.scenes.len());
            for id in ids {
                let scene = state
                    .scenes
                    .iter()
                    .find(|scene| &scene.id == id)
                    .ok_or_else(|| "场景列表中包含未知 ID".to_string())?;
                if reordered.iter().any(|existing: &SceneRule| &existing.id == id) {
                    return Err("场景顺序中存在重复 ID".into());
                }
                reordered.push(scene.clone());
            }
            state.scenes = reordered;
            Ok(state.scenes.clone())
        })
    }

    pub fn local_profiles(&self) -> Vec<LocalProfile> {
        self.inner.lock().unwrap().local_profiles.clone()
    }

    pub fn local_profiles_for_device(&self, device_id: &str) -> Vec<LocalProfile> {
        self.inner
            .lock()
            .unwrap()
            .local_profiles
            .iter()
            .filter(|profile| profile.device_id == device_id)
            .cloned()
            .collect()
    }

    pub fn get_local_profile(&self, device_id: &str, id: &str) -> Option<LocalProfile> {
        self.inner
            .lock()
            .unwrap()
            .local_profiles
            .iter()
            .find(|profile| profile.device_id == device_id && profile.id == id)
            .cloned()
    }

    pub fn upsert_local_profile(&self, mut profile: LocalProfile) -> Result<LocalProfile, String> {
        profile.validate()?;
        self.mutate(|state| {
            let device = state
                .devices
                .iter()
                .find(|device| device.id == profile.device_id)
                .cloned()
                .ok_or_else(|| "本地配置必须属于已登记的设备".to_string())?;
            let model = catalog::find_by_key(&device.model_key)
                .ok_or_else(|| "设备型号不在官方目录中".to_string())?;
            let channel = if device.demo {
                "demo"
            } else {
                device.preferred_channel.as_deref().unwrap_or("wired")
            };
            catalog::validate_profile_for_model(model, &mut profile.settings, channel)?;
            if let Some(existing) = state
                .local_profiles
                .iter_mut()
                .find(|existing| existing.id == profile.id)
            {
                if existing.device_id != profile.device_id {
                    return Err("本地配置 ID 已被其他设备占用".into());
                }
                profile.created_at = existing.created_at.clone();
                *existing = profile.clone();
            } else {
                let count = state
                    .local_profiles
                    .iter()
                    .filter(|item| item.device_id == profile.device_id)
                    .count();
                if count >= LOCAL_PROFILE_LIMIT_PER_DEVICE {
                    return Err(format!(
                        "每台设备最多保存 {LOCAL_PROFILE_LIMIT_PER_DEVICE} 个本地配置"
                    ));
                }
                state.local_profiles.push(profile.clone());
            }
            Ok(profile)
        })
    }

    pub fn delete_local_profile(&self, device_id: &str, id: &str) -> Result<(), String> {
        self.mutate(|state| {
            let referenced = state.scenes.iter().any(|scene| {
                scene.targets.iter().any(|(key, target)| {
                    key.strip_prefix("device:")
                        .is_some_and(|owner| owner == device_id)
                        && matches!(target, TargetSpec::Local { profile_id } if profile_id == id)
                })
            });
            if referenced {
                return Err("该本地配置仍被场景规则引用，请先调整规则目标".into());
            }
            let referenced_by_fallback = state.devices.iter().any(|device| {
                device.id == device_id
                    && matches!(&device.fallback, TargetSpec::Local { profile_id } if profile_id == id)
            });
            if referenced_by_fallback {
                return Err("该本地配置仍被设备默认回退目标引用，请先调整回退目标".into());
            }
            let referenced_by_session = state
                .software_sessions
                .values()
                .any(|session| session.device_id == device_id && session.profile_id == id);
            if referenced_by_session {
                return Err("该本地配置正在当前软件会话中使用，请先退出或恢复设备".into());
            }
            let before = state.local_profiles.len();
            state
                .local_profiles
                .retain(|profile| !(profile.device_id == device_id && profile.id == id));
            if before == state.local_profiles.len() {
                return Err("找不到指定的本地配置".into());
            }
            Ok(())
        })
    }

    pub fn software_session(&self, device_id: &str) -> Option<SoftwareSession> {
        self.inner
            .lock()
            .unwrap()
            .software_sessions
            .get(device_id)
            .cloned()
    }

    pub fn set_software_session(&self, session: SoftwareSession) -> Result<(), String> {
        self.mutate(|state| {
            state
                .software_sessions
                .insert(session.device_id.clone(), session);
            Ok(())
        })
    }

    pub fn clear_software_session(&self, device_id: &str) -> Result<(), String> {
        self.mutate(|state| {
            state.software_sessions.remove(device_id);
            Ok(())
        })
    }

    pub fn auto_origin(&self, device_id: &str) -> Option<u8> {
        self.inner.lock().unwrap().auto_origins.get(device_id).copied()
    }

    pub fn set_auto_origin(&self, device_id: &str, origin: Option<u8>) -> Result<(), String> {
        self.mutate(|state| {
            if let Some(slot) = origin {
                if !(1..=crate::models::GENERIC_ONBOARD_TARGET_LIMIT).contains(&slot) {
                    return Err(format!("自动恢复原配置槽位必须在 1..={} 之间", crate::models::GENERIC_ONBOARD_TARGET_LIMIT));
                }
                state.auto_origins.insert(device_id.to_string(), slot);
            } else {
                state.auto_origins.remove(device_id);
            }
            Ok(())
        })
    }

    /// v1 compatibility: project onboard scenes for the selected device.
    pub fn rules(&self) -> Vec<AppRule> {
        let state = self.inner.lock().unwrap();
        let Some(selected) = state
            .devices
            .iter()
            .find(|device| Some(&device.id) == state.selected_device_id.as_ref())
        else {
            return Vec::new();
        };
        state
            .scenes
            .iter()
            .filter(|scene| scene.applies_to(selected))
            .filter_map(|scene| match scene.resolve_target(selected) {
                TargetSpec::Onboard { slot } => Some(AppRule {
                    id: scene.id.clone(),
                    process_name: scene.process_name.clone(),
                    window_title_contains: scene.window_title_contains.clone(),
                    profile: slot,
                    enabled: scene.enabled,
                    note: scene.note.clone(),
                    created_at: scene.created_at.clone(),
                }),
                _ => None,
            })
            .collect()
    }

    pub fn upsert_rule(&self, mut rule: AppRule) -> Result<Vec<AppRule>, String> {
        rule.validate()?;
        let selected = self
            .selected_device_id()
            .ok_or_else(|| "尚未选择设备".to_string())?;
        let existing = self.scenes().into_iter().find(|scene| scene.id == rule.id);
        let targets = BTreeMap::from([(
            format!("device:{selected}"),
            TargetSpec::Onboard { slot: rule.profile },
        )]);
        let scene = SceneRule {
            id: rule.id.clone(),
            process_name: rule.process_name.clone(),
            window_title_contains: rule.window_title_contains.clone(),
            enabled: rule.enabled,
            scope: "devices".into(),
            device_ids: vec![selected],
            targets,
            note: rule.note.clone(),
            created_at: existing.map(|s| s.created_at).unwrap_or(rule.created_at),
        };
        self.upsert_scene(scene)?;
        Ok(self.rules())
    }

    pub fn delete_rule(&self, id: &str) -> Result<Vec<AppRule>, String> {
        self.delete_scene(id)?;
        Ok(self.rules())
    }

    pub fn reorder_rules(&self, ids: &[String]) -> Result<Vec<AppRule>, String> {
        let scenes = self.scenes();
        let mut reordered: Vec<String> = ids.to_vec();
        for scene in scenes {
            if !ids.contains(&scene.id) {
                reordered.push(scene.id);
            }
        }
        self.reorder_scenes(&reordered)?;
        Ok(self.rules())
    }

    pub fn seed_demo_rules_if_empty(&self) -> Result<Vec<AppRule>, String> {
        self.ensure_mode_seed(true)?;
        Ok(self.rules())
    }

    pub fn add_activity(&self, event: ActivityEvent) {
        if let Ok(mut state) = self.inner.lock() {
            state.activity.insert(0, event);
            state.activity.truncate(ACTIVITY_LIMIT);
            let _ = self.save_locked(&state);
        }
    }

    pub fn activity(&self) -> Vec<ActivityEvent> {
        self.inner.lock().unwrap().activity.clone()
    }

    pub fn clear_activity(&self) -> Result<(), String> {
        self.mutate(|state| {
            state.activity.clear();
            Ok(())
        })
    }

    /// One-time upgrade recovery for data written before automatic overrides
    /// tracked their restore point. Activity is newest-first. Only an unbroken
    /// chain of legacy automatic onboard switches is inferred; a later manual
    /// choice or a successful restore means no recovery is needed.
    pub fn infer_legacy_auto_origin(&self, device_id: &str) -> Option<u8> {
        let state = self.inner.lock().unwrap();
        let display = state
            .devices
            .iter()
            .find(|device| device.id == device_id)?
            .display_name
            .clone();
        let mut automatic_chain = false;
        let mut candidate = None;
        for event in &state.activity {
            if !event.title.contains(&display) {
                continue;
            }
            if event.title.starts_with("退出目标应用 · ")
                || (event.source == "auto" && event.title.starts_with("已恢复 "))
            {
                return None;
            }
            if event.title.starts_with("手动切换 · ") {
                return if automatic_chain { event.profile } else { None };
            }
            if event.title.starts_with("自动切换 · ") && event.profile.is_some() {
                automatic_chain = true;
                // A device-connect event between two automatic switches only
                // observed an intermediate target, not the original selection.
                candidate = None;
                continue;
            }
            if automatic_chain && event.kind == "device" {
                if let Some(profile) = event.profile {
                    candidate = Some(profile);
                }
            }
        }
        candidate
    }

    pub fn create_backup(
        &self,
        snapshot: &DeviceSnapshot,
        reason: &str,
    ) -> Result<BackupInfo, String> {
        self.create_backup_for(None, snapshot, reason)
    }

    pub fn create_backup_for(
        &self,
        device_id: Option<&str>,
        snapshot: &DeviceSnapshot,
        reason: &str,
    ) -> Result<BackupInfo, String> {
        let id = next_backup_id();
        let file = BackupFile {
            version: CONFIG_VERSION,
            id: id.clone(),
            created_at: now_iso(),
            reason: reason.to_string(),
            snapshot: snapshot.clone(),
            device_id: device_id.map(|v| v.to_string()),
            macro_backup: None,
        };
        let path = self.backups_dir().join(format!("{id}.json"));
        atomic_write_json(&path, &file).map_err(|err| err.to_string())?;
        self.prune_backups();
        let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        Ok(BackupInfo {
            id,
            created_at: file.created_at,
            reason: file.reason,
            firmware: snapshot.firmware.clone(),
            connection: snapshot.connection_label.clone(),
            active_profile: snapshot.active_profile,
            size_bytes: size,
            device_id: file.device_id,
        })
    }

    /// Backup of one macro slot before a macro mutation. The usual full
    /// three-profile device snapshot is stored alongside the raw macro slot.
    pub fn create_macro_backup(
        &self,
        device_id: &str,
        snapshot: &DeviceSnapshot,
        reason: &str,
        slot: u8,
        old_name: &str,
        old_payload: &[u8],
    ) -> Result<BackupInfo, String> {
        let id = next_backup_id();
        let file = BackupFile {
            version: CONFIG_VERSION,
            id: id.clone(),
            created_at: now_iso(),
            reason: reason.to_string(),
            snapshot: snapshot.clone(),
            device_id: Some(device_id.to_string()),
            macro_backup: Some(crate::models::MacroSlotBackup {
                device_id: device_id.to_string(),
                slot,
                name: old_name.to_string(),
                payload: old_payload.to_vec(),
            }),
        };
        let path = self.backups_dir().join(format!("{id}.json"));
        atomic_write_json(&path, &file).map_err(|err| err.to_string())?;
        self.prune_backups();
        let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        Ok(BackupInfo {
            id,
            created_at: file.created_at,
            reason: file.reason,
            firmware: snapshot.firmware.clone(),
            connection: snapshot.connection_label.clone(),
            active_profile: snapshot.active_profile,
            size_bytes: size,
            device_id: file.device_id,
        })
    }

    /// One overwrite-in-place baseline for the latest connection of a device.
    /// It still counts toward that device's three retained backups.
    pub fn save_connection_backup(
        &self,
        device_id: &str,
        snapshot: &DeviceSnapshot,
    ) -> Result<BackupInfo, String> {
        let safe_id: String = device_id
            .chars()
            .map(|ch| if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' { ch } else { '-' })
            .collect();
        let id = format!("backup-connection-{safe_id}");
        let file = BackupFile {
            version: CONFIG_VERSION,
            id: id.clone(),
            created_at: now_iso(),
            reason: "连接时自动备份".into(),
            snapshot: snapshot.clone(),
            device_id: Some(device_id.to_string()),
            macro_backup: None,
        };
        let path = self.backups_dir().join(format!("{id}.json"));
        atomic_write_json(&path, &file).map_err(|err| err.to_string())?;
        self.prune_backups();
        let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        Ok(BackupInfo {
            id,
            created_at: file.created_at,
            reason: file.reason,
            firmware: snapshot.firmware.clone(),
            connection: snapshot.connection_label.clone(),
            active_profile: snapshot.active_profile,
            size_bytes: size,
            device_id: file.device_id,
        })
    }

    fn prune_backups(&self) {
        let Ok(entries) = fs::read_dir(self.backups_dir()) else { return; };
        let mut groups: BTreeMap<String, Vec<(String, PathBuf)>> = BTreeMap::new();
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else { continue; };
            if !(name.starts_with("backup-") && name.ends_with(".json")) { continue; }
            let Some(file) = fs::read_to_string(&path).ok().and_then(|text| serde_json::from_str::<BackupFile>(&text).ok()) else { continue; };
            let owner = file.device_id.unwrap_or_else(|| "__global__".into());
            let key = if file.macro_backup.is_some() {
                format!("macro:{owner}")
            } else {
                format!("device:{owner}")
            };
            groups.entry(key).or_default().push((file.created_at, path));
        }
        for (group, mut files) in groups {
            files.sort_by(|a, b| b.0.cmp(&a.0));
            let limit = if group.starts_with("macro:") {
                MACRO_BACKUPS_PER_DEVICE
            } else {
                BACKUPS_PER_DEVICE
            };
            for (_, path) in files.iter().skip(limit) {
                let _ = fs::remove_file(path);
            }
        }
    }

    pub fn list_backups(&self) -> Vec<BackupInfo> {
        let Ok(entries) = fs::read_dir(self.backups_dir()) else {
            return Vec::new();
        };
        let mut items: Vec<BackupInfo> = entries
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let name = path.file_name().and_then(|name| name.to_str())?;
                if !(name.starts_with("backup-") && name.ends_with(".json")) {
                    return None;
                }
                let text = fs::read_to_string(&path).ok()?;
                let file: BackupFile = serde_json::from_str(&text).ok()?;
                let size_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                Some(BackupInfo {
                    id: file.id,
                    created_at: file.created_at,
                    reason: file.reason,
                    firmware: file.snapshot.firmware,
                    connection: file.snapshot.connection_label,
                    active_profile: file.snapshot.active_profile,
                    size_bytes,
                    device_id: file.device_id,
                })
            })
            .collect();
        items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        items
    }

    pub fn read_backup(&self, id: &str) -> Result<BackupFile, String> {
        if !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err("备份 ID 非法".into());
        }
        let path = self.backups_dir().join(format!("{id}.json"));
        let text = fs::read_to_string(path).map_err(|_| "找不到指定的备份文件".to_string())?;
        let file: BackupFile =
            serde_json::from_str(&text).map_err(|err| format!("备份内容损坏：{err}"))?;
        if file.version != CONFIG_VERSION && file.version != LEGACY_CONFIG_VERSION {
            return Err(format!("不支持的备份版本：{}", file.version));
        }
        if file.snapshot.profiles.len() != PROFILE_COUNT as usize {
            return Err("备份文件缺少完整的三档配置".into());
        }
        Ok(file)
    }

    pub fn export_config(&self, app_version: &str) -> Result<ExportResult, String> {
        let state = self.inner.lock().map_err(|_| "本地数据锁异常".to_string())?;
        let config = HubConfig {
            version: CONFIG_VERSION,
            exported_at: now_iso(),
            app_version: app_version.to_string(),
            settings: state.settings.clone(),
            rules: Vec::new(),
            profile_meta: Vec::new(),
            devices: state.devices.clone(),
            selected_device_id: state.selected_device_id.clone(),
            scenes: state.scenes.clone(),
            local_profiles: state.local_profiles.clone(),
            device_meta: state.device_meta.clone(),
        };
        let json = serde_json::to_string_pretty(&config).map_err(|err| err.to_string())?;
        let stamp = OffsetDateTime::now_utc()
            .format(BACKUP_TIME_FORMAT)
            .unwrap_or_else(|_| "export".into());
        let file_name = format!("huan-hub-config-{stamp}.json");
        let path = self.root.join("exports").join(&file_name);
        fs::write(&path, &json).map_err(|err| err.to_string())?;
        Ok(ExportResult {
            path: path.to_string_lossy().into_owned(),
            file_name,
            json,
        })
    }

    pub fn import_config_json(&self, json: &str) -> Result<HubConfig, String> {
        let clean = json.strip_prefix('\u{feff}').unwrap_or(json);
        let probe: VersionProbe =
            serde_json::from_str(clean).map_err(|err| format!("配置 JSON 解析失败：{err}"))?;
        let mut config = match probe.version {
            CONFIG_VERSION => {
                serde_json::from_str::<HubConfig>(clean)
                    .map_err(|err| format!("配置 JSON 解析失败：{err}"))?
            }
            LEGACY_CONFIG_VERSION => {
                let old: PersistedStateV1 =
                    serde_json::from_str(clean).map_err(|err| format!("配置 JSON 解析失败：{err}"))?;
                let migrated = migrate_v1(old);
                HubConfig {
                    version: CONFIG_VERSION,
                    exported_at: now_iso(),
                    app_version: String::new(),
                    settings: migrated.settings,
                    rules: Vec::new(),
                    profile_meta: Vec::new(),
                    devices: migrated.devices,
                    selected_device_id: migrated.selected_device_id,
                    scenes: migrated.scenes,
                    local_profiles: migrated.local_profiles,
                    device_meta: migrated.device_meta,
                }
            }
            other => return Err(format!("不支持的配置版本：{other}")),
        };
        config.settings.validate()?;
        if config.devices.is_empty() {
            return Err("配置文件缺少设备列表".into());
        }
        let mut seen_devices = HashSet::new();
        for device in &mut config.devices {
            device.validate()?;
            if !seen_devices.insert(device.id.clone()) {
                return Err(format!("配置中存在重复的设备 ID：{}", device.id));
            }
        }
        if config.scenes.len() > RULE_LIMIT {
            return Err(format!("场景规则数量超过上限 {RULE_LIMIT}"));
        }
        let mut seen_scenes = HashSet::new();
        for scene in &mut config.scenes {
            scene.validate()?;
            if !seen_scenes.insert(scene.id.clone()) {
                return Err(format!("配置中存在重复的场景 ID：{}", scene.id));
            }
        }
        let mut seen_profiles = HashSet::new();
        let mut profiles_per_device: BTreeMap<String, usize> = BTreeMap::new();
        for profile in &mut config.local_profiles {
            profile.validate()?;
            if !seen_profiles.insert((profile.device_id.clone(), profile.id.clone())) {
                return Err(format!("配置中存在重复的本地配置 ID：{}", profile.id));
            }
            let count = profiles_per_device.entry(profile.device_id.clone()).or_insert(0);
            *count += 1;
            if *count > LOCAL_PROFILE_LIMIT_PER_DEVICE {
                return Err(format!(
                    "设备 {} 的本地配置数量超过上限 {LOCAL_PROFILE_LIMIT_PER_DEVICE}",
                    profile.device_id
                ));
            }
            let device = config
                .devices
                .iter()
                .find(|device| device.id == profile.device_id)
                .ok_or_else(|| format!("本地配置 {} 引用了不存在的设备", profile.id))?;
            let model = catalog::find_by_key(&device.model_key)
                .ok_or_else(|| format!("未知设备型号：{}", device.model_key))?;
            let channel = if device.demo {
                "demo"
            } else {
                device.preferred_channel.as_deref().unwrap_or("wired")
            };
            catalog::validate_profile_for_model(model, &mut profile.settings, channel)?;
        }
        for device in &config.devices {
            if let TargetSpec::Local { profile_id } = &device.fallback {
                if !seen_profiles.contains(&(device.id.clone(), profile_id.clone())) {
                    return Err(format!(
                        "设备 {} 的默认回退目标引用了不存在或跨设备的本地配置 {}",
                        device.id, profile_id
                    ));
                }
            }
        }
        if let Some(selected) = &config.selected_device_id {
            if !seen_devices.contains(selected) {
                return Err("selectedDeviceId 引用了不存在的设备".into());
            }
        }
        for device in &config.devices {
            let metas = config
                .device_meta
                .entry(device.id.clone())
                .or_insert_with(ProfileMeta::defaults);
            normalize_meta(metas);
        }
        let mut state = PersistedState {
            version: CONFIG_VERSION,
            settings: config.settings.clone(),
            devices: config.devices.clone(),
            selected_device_id: config.selected_device_id.clone(),
            scenes: config.scenes.clone(),
            device_meta: config.device_meta.clone(),
            local_profiles: config.local_profiles.clone(),
            software_sessions: BTreeMap::new(),
            auto_origins: BTreeMap::new(),
            device_defaults: BTreeMap::new(),
            activity: Vec::new(),
            migrated_from_v1: false,
        };
        if state
            .devices
            .iter()
            .filter(|device| device.demo == state.settings.demo_mode)
            .count()
            == 0
        {
            return Err("配置文件缺少当前运行模式（真实/演示）可用的设备".into());
        }
        let demo_mode = state.settings.demo_mode;
        ensure_mode_seed(&mut state, demo_mode);
        for scene in &state.scenes {
            validate_scene_references(&state, scene)?;
        }
        let active = state
            .devices
            .iter()
            .filter(|device| device.demo == state.settings.demo_mode)
            .map(|device| device.id.clone())
            .collect::<HashSet<_>>();
        let external_real_selected = !demo_mode && state.selected_device_id.as_deref().is_some_and(|id| {
            crate::providers::provider_for_device_id(id).is_some_and(|p| p.kind() != crate::providers::ProviderKind::Huan)
        });
        if !external_real_selected && !state
            .selected_device_id
            .as_ref()
            .is_some_and(|id| active.contains(id))
        {
            state.selected_device_id = active.into_iter().next();
        }
        self.mutate(|current| {
            *current = state;
            Ok(())
        })?;
        Ok(config)
    }
}

fn migrate_v1(old: PersistedStateV1) -> PersistedState {
    let primary = if old.settings.demo_mode {
        DEMO_HUAN_ID
    } else {
        DEFAULT_REAL_DEVICE_ID
    };
    let mut state = PersistedState {
        version: CONFIG_VERSION,
        settings: old.settings.clone(),
        devices: vec![default_real_device()],
        selected_device_id: Some(primary.to_string()),
        scenes: Vec::new(),
        device_meta: BTreeMap::new(),
        local_profiles: Vec::new(),
        software_sessions: BTreeMap::new(),
        auto_origins: BTreeMap::new(),
        device_defaults: BTreeMap::new(),
        activity: old.activity,
        migrated_from_v1: true,
    };
    let mut metas = old.profile_meta;
    normalize_meta(&mut metas);
    state.device_meta.insert(primary.to_string(), metas);
    for old_rule in old.rules {
        let scene = SceneRule {
            id: old_rule.id.clone(),
            process_name: old_rule.process_name.clone(),
            window_title_contains: old_rule.window_title_contains.clone(),
            enabled: old_rule.enabled,
            scope: "devices".into(),
            device_ids: vec![primary.to_string()],
            targets: BTreeMap::from([(
                format!("device:{primary}"),
                TargetSpec::Onboard {
                    slot: old_rule.profile,
                },
            )]),
            note: old_rule.note.clone(),
            created_at: old_rule.created_at.clone(),
        };
        // Old files came from validated v1 state; keep only well-formed entries.
        let mut checked = scene.clone();
        if checked.validate().is_ok() {
            state.scenes.push(scene);
        }
    }
    let demo_mode = state.settings.demo_mode;
    ensure_mode_seed(&mut state, demo_mode);
    if let Some(target_device) = state.devices.iter_mut().find(|device| device.id == primary) {
        target_device.fallback = old
            .settings
            .fallback_profile
            .map(|slot| TargetSpec::Onboard { slot })
            .unwrap_or(TargetSpec::Keep);
    }
    state
}

fn next_backup_id() -> String {
    let nanos = OffsetDateTime::now_utc().unix_timestamp_nanos();
    let seq = BACKUP_ID_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("backup-{nanos}-{seq}")
}

fn default_real_device() -> DeviceRecord {
    DeviceRecord {
        id: DEFAULT_REAL_DEVICE_ID.into(),
        model_key: "huan".into(),
        display_name: "万灵幻 HUAN 8K".into(),
        demo: false,
        fallback: TargetSpec::Keep,
        preferred_channel: Some("wired".into()),
        created_at: now_iso(),
    }
}

fn demo_device_records() -> Vec<DeviceRecord> {
    vec![
        DeviceRecord {
            id: DEMO_HUAN_ID.into(),
            model_key: "huan".into(),
            display_name: "幻 HUAN 8K".into(),
            demo: true,
            fallback: TargetSpec::Keep,
            preferred_channel: Some("demo".into()),
            created_at: now_iso(),
        },
        DeviceRecord {
            id: DEMO_YING_ID.into(),
            model_key: "ying".into(),
            display_name: "影 YING".into(),
            demo: true,
            fallback: TargetSpec::Keep,
            preferred_channel: Some("demo".into()),
            created_at: now_iso(),
        },
        DeviceRecord {
            id: DEMO_BEASTX_ID.into(),
            model_key: "beast-x".into(),
            display_name: "花•兽 X".into(),
            demo: true,
            fallback: TargetSpec::Keep,
            preferred_channel: Some("demo".into()),
            created_at: now_iso(),
        },
    ]
}

fn ensure_mode_seed(state: &mut PersistedState, demo_mode: bool) {
    if demo_mode {
        for record in demo_device_records() {
            if !state.devices.iter().any(|device| device.id == record.id) {
                state.devices.push(record);
            }
        }
        for id in [DEMO_HUAN_ID, DEMO_YING_ID, DEMO_BEASTX_ID] {
            state
                .device_meta
                .entry(id.to_string())
                .or_insert_with(ProfileMeta::defaults);
        }
        if state.scenes.is_empty() {
            state.scenes = demo_scenes();
        }
        seed_demo_local_profiles(state);
    } else if !state.devices.iter().any(|device| device.id == DEFAULT_REAL_DEVICE_ID) {
        state.devices.insert(0, default_real_device());
    }
    if !demo_mode || state.devices.iter().any(|device| device.id == DEFAULT_REAL_DEVICE_ID) {
        state
            .device_meta
            .entry(DEFAULT_REAL_DEVICE_ID.to_string())
            .or_insert_with(ProfileMeta::defaults);
    }
    let mode_has_selected = state
        .selected_device_id
        .as_ref()
        .and_then(|id| state.devices.iter().find(|device| &device.id == id))
        .is_some_and(|device| device.demo == demo_mode);
    let external_real_selected = !demo_mode && state.selected_device_id.as_deref().is_some_and(|id| {
        crate::providers::provider_for_device_id(id).is_some_and(|p| p.kind() != crate::providers::ProviderKind::Huan)
    });
    if !mode_has_selected && !external_real_selected {
        state.selected_device_id = state
            .devices
            .iter()
            .find(|device| device.demo == demo_mode)
            .map(|device| device.id.clone());
    }
}

fn demo_scenes() -> Vec<SceneRule> {
    let now = now_iso();
    vec![
        SceneRule {
            id: "demo-game".into(),
            process_name: "HuanDemo-Game.exe".into(),
            window_title_contains: String::new(),
            enabled: true,
            scope: "all".into(),
            device_ids: Vec::new(),
            targets: BTreeMap::from([
                (
                    format!("device:{DEMO_HUAN_ID}"),
                    TargetSpec::Onboard { slot: 1 },
                ),
                (
                    format!("device:{DEMO_YING_ID}"),
                    TargetSpec::Onboard { slot: 3 },
                ),
                (
                    format!("device:{DEMO_BEASTX_ID}"),
                    TargetSpec::Local {
                        profile_id: "local-demo-beastx-aim".into(),
                    },
                ),
                ("default".into(), TargetSpec::Keep),
            ]),
            note: "演示：幻切板载 1、影切板载 3、花•兽 X 应用本地“精准瞄准”".into(),
            created_at: now.clone(),
        },
        SceneRule {
            id: "demo-work".into(),
            process_name: "HuanDemo-Work.exe".into(),
            window_title_contains: String::new(),
            enabled: true,
            scope: "all".into(),
            device_ids: Vec::new(),
            targets: BTreeMap::from([
                (
                    format!("device:{DEMO_HUAN_ID}"),
                    TargetSpec::Onboard { slot: 2 },
                ),
                (
                    format!("device:{DEMO_YING_ID}"),
                    TargetSpec::Onboard { slot: 3 },
                ),
                (
                    format!("device:{DEMO_BEASTX_ID}"),
                    TargetSpec::Local {
                        profile_id: "local-demo-beastx-office".into(),
                    },
                ),
                ("default".into(), TargetSpec::Keep),
            ]),
            note: "演示：幻→配置 2、影→配置 3；花•兽 X 应用本地“办公低延迟”".into(),
            created_at: now.clone(),
        },
        SceneRule {
            id: "demo-music".into(),
            process_name: "HuanDemo-Music.exe".into(),
            window_title_contains: String::new(),
            enabled: true,
            scope: "all".into(),
            device_ids: Vec::new(),
            targets: BTreeMap::from([
                (
                    format!("device:{DEMO_HUAN_ID}"),
                    TargetSpec::Onboard { slot: 3 },
                ),
                (
                    format!("device:{DEMO_YING_ID}"),
                    TargetSpec::Local {
                        profile_id: "local-demo-ying-movie".into(),
                    },
                ),
                (
                    format!("device:{DEMO_BEASTX_ID}"),
                    TargetSpec::Onboard { slot: 3 },
                ),
                ("default".into(), TargetSpec::Keep),
            ]),
            note: "演示：影应用本地“影音柔光”，其余设备使用各自板载配置".into(),
            created_at: now,
        },
    ]
}

fn demo_local(
    device_id: &str,
    model_key: &str,
    id: &str,
    name: &str,
    dpi: u16,
    polling_rate: u16,
    debounce_ms: u8,
    color: &str,
) -> LocalProfile {
    let model = catalog::find_by_key(model_key).expect("demo model exists");
    let mut settings = catalog::defaults_validated(model, 1);
    settings.dpi_stage_count = 2;
    settings.dpi_stages[0].x = dpi;
    settings.dpi_stages[0].y = dpi;
    settings.dpi_stages[1].x = (dpi * 2).min(model.capabilities.dpi_max);
    settings.dpi_stages[1].y = settings.dpi_stages[1].x;
    settings.active_dpi_stage = 1;
    settings.active_dpi_x = dpi;
    settings.active_dpi_y = dpi;
    settings.polling_rate = polling_rate;
    settings.debounce_ms = debounce_ms;
    settings.lighting.mode = 4;
    settings.lighting.color = color.into();
    settings.lighting.speed = 6;
    settings.lighting.validate_and_normalize().unwrap();
    catalog::validate_profile_for_model(model, &mut settings, "demo").unwrap();
    LocalProfile {
        id: id.into(),
        device_id: device_id.into(),
        name: name.into(),
        settings,
        created_at: now_iso(),
        updated_at: now_iso(),
    }
}

fn seed_demo_local_profiles(state: &mut PersistedState) {
    let seeds = [
        demo_local(
            DEMO_HUAN_ID,
            "huan",
            "local-demo-huan-focus",
            "专注 1600",
            1600,
            2000,
            2,
            "#00E0C6",
        ),
        demo_local(
            DEMO_YING_ID,
            "ying",
            "local-demo-ying-movie",
            "影音柔光",
            1600,
            1000,
            6,
            "#FF8A65",
        ),
        demo_local(
            DEMO_BEASTX_ID,
            "beast-x",
            "local-demo-beastx-aim",
            "精准瞄准",
            1600,
            1000,
            2,
            "#FF3B30",
        ),
        demo_local(
            DEMO_BEASTX_ID,
            "beast-x",
            "local-demo-beastx-office",
            "办公低延迟",
            1000,
            500,
            5,
            "#5B8CFF",
        ),
    ];
    for seed in seeds {
        if !state.local_profiles.iter().any(|profile| profile.id == seed.id) {
            state.local_profiles.push(seed);
        }
    }
}

fn validate_scene_references(state: &PersistedState, scene: &SceneRule) -> Result<(), String> {
    let known_device = |device_id: &str| {
        state.devices.iter().any(|device| device.id == device_id)
            || crate::providers::is_registered_external_device_id(device_id)
    };
    for device_id in &scene.device_ids {
        if !known_device(device_id) {
            return Err(format!("场景引用了不存在的设备：{device_id}"));
        }
    }
    for (key, target) in &scene.targets {
        if let Some(device_id) = key.strip_prefix("device:") {
            if !known_device(device_id) {
                return Err(format!("场景目标引用了不存在的设备：{device_id}"));
            }
            if let TargetSpec::Local { profile_id } = target {
                if !state
                    .local_profiles
                    .iter()
                    .any(|profile| profile.device_id == device_id && profile.id == *profile_id)
                {
                    return Err(format!(
                        "场景目标引用的本地配置 {profile_id} 不属于设备 {device_id}"
                    ));
                }
            }
            if device_id == crate::oyrein::OYREIN_DEVICE_ID {
                if matches!(target, TargetSpec::Local { .. }) {
                    return Err("由刃设备不支持本地软件配置目标".into());
                }
                if let TargetSpec::Onboard { slot } = target {
                    if !(1..=crate::oyrein::OYREIN_PROFILE_COUNT).contains(slot) {
                        return Err("由刃场景目标仅支持板载配置 1..3".into());
                    }
                }
            }
        } else if key == "model:" || key.starts_with("model:") || key == "default" {
            let default_applies_oyrein = scene.scope == "all"
                || (scene.scope == "devices"
                    && scene.device_ids.iter().any(|id| id == crate::oyrein::OYREIN_DEVICE_ID));
            let key_is_oyrein = key.as_str() == format!("model:{}", crate::oyrein::OYREIN_MODEL_KEY).as_str()
                || (key == "default" && default_applies_oyrein);
            if key_is_oyrein {
                if matches!(target, TargetSpec::Local { .. }) {
                    return Err("由刃设备不支持本地软件配置目标".into());
                }
                if let TargetSpec::Onboard { slot } = target {
                    if !(1..=crate::oyrein::OYREIN_PROFILE_COUNT).contains(slot) {
                        return Err("由刃场景目标仅支持板载配置 1..3".into());
                    }
                }
            } else if matches!(target, TargetSpec::Local { .. }) {
                return Err("default 或型号级目标不能直接引用设备专属的本地配置".into());
            }
        }
    }
    Ok(())
}

fn normalize_meta(metas: &mut Vec<ProfileMeta>) {
    let defaults = ProfileMeta::defaults();
    if metas.len() != PROFILE_COUNT as usize {
        *metas = defaults;
        return;
    }
    metas.sort_by_key(|meta| meta.slot);
    for (index, meta) in metas.iter_mut().enumerate() {
        meta.slot = index as u8 + 1;
        meta.alias = meta.alias.trim().chars().take(24).collect();
        meta.note = meta.note.trim().chars().take(160).collect();
        if meta.alias.is_empty() {
            meta.alias = format!("配置 {}", index + 1);
        }
        if crate::models::parse_hex_color(&meta.color).is_err() {
            meta.color = defaults[index].color.clone();
        }
        if meta.icon.is_empty() || meta.icon.len() > 32 {
            meta.icon = defaults[index].icon.clone();
        }
    }
}

fn atomic_write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), StoreError> {
    let text = serde_json::to_string_pretty(value)?;
    let pid = std::process::id();
    let seq = TMP_FILE_SEQ.fetch_add(1, Ordering::Relaxed);
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("state.json");
    let tmp = parent.join(format!("{file_name}.tmp.{pid}.{seq}"));
    {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        if let Err(err) = file
            .write_all(text.as_bytes())
            .and_then(|()| file.sync_all())
        {
            drop(file);
            let _ = fs::remove_file(&tmp);
            return Err(err.into());
        }
    }
    if let Err(err) = rename_with_windows_retry(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err.into());
    }
    Ok(())
}

fn rename_with_windows_retry(from: &Path, to: &Path) -> std::io::Result<()> {
    for attempt in 0..8u64 {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(err)
                if cfg!(windows)
                    && matches!(err.raw_os_error(), Some(5) | Some(32) | Some(33) | Some(183) | Some(1224))
                    && attempt < 7 =>
            {
                std::thread::sleep(std::time::Duration::from_millis(10 * (attempt + 1)));
            }
            Err(err) => return Err(err),
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::DeviceSnapshot;

    fn sample_rule(id: &str, process: &str, profile: u8) -> AppRule {
        AppRule {
            id: id.into(),
            process_name: process.into(),
            window_title_contains: String::new(),
            profile,
            enabled: true,
            note: String::new(),
            created_at: now_iso(),
        }
    }

    fn sample_scene(id: &str, process: &str, target: TargetSpec) -> SceneRule {
        SceneRule {
            id: id.into(),
            process_name: process.into(),
            window_title_contains: String::new(),
            enabled: true,
            scope: "all".into(),
            device_ids: Vec::new(),
            targets: BTreeMap::from([
                (format!("device:{DEMO_HUAN_ID}"), target.clone()),
                ("default".into(), TargetSpec::Keep),
            ]),
            note: String::new(),
            created_at: now_iso(),
        }
    }

    fn sample_snapshot() -> DeviceSnapshot {
        DeviceSnapshot {
            model: "HUAN 8K".into(),
            connection: "wired".into(),
            connection_label: "USB 有线直连".into(),
            vendor_id: 0x36A7,
            product_id: 0xA864,
            device_pid: 0xA864,
            firmware: "0.1.1.4".into(),
            receiver_firmware: None,
            receiver_available: false,
            battery_percent: None,
            charging: false,
            active_profile: 1,
            profile_count: 3,
            profiles: (1..=3)
                .map(crate::models::ProfileSettings::default_for)
                .collect(),
            connected: true,
            demo: false,
            read_at: now_iso(),
            warnings: vec![],
        }
    }

    #[test]
    fn rejects_future_config_version_without_wiping_hub_json() {
        let dir = tempfile::tempdir().unwrap();
        let hub_path = dir.path().join("hub.json");
        let future_json = r#"{"version": 99, "settings": {}}"#;
        fs::write(&hub_path, future_json).unwrap();
        assert!(matches!(
            Store::open(dir.path()),
            Err(StoreError::UnsupportedVersion {
                found: 99,
                supported: CONFIG_VERSION
            })
        ));
        assert_eq!(fs::read_to_string(&hub_path).unwrap(), future_json);
        assert!(!fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy().contains("corrupt")));
    }

    #[test]
    fn protects_local_profile_referenced_by_fallback_and_software_session() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        store.ensure_mode_seed(true).unwrap();

        let mut profile = store
            .get_local_profile(DEMO_BEASTX_ID, "local-demo-beastx-aim")
            .unwrap();
        profile.id = "local-fb-sess".into();
        profile.name = "回退与会话保护".into();
        store.upsert_local_profile(profile).unwrap();

        store
            .update_device_fallback(
                DEMO_BEASTX_ID,
                TargetSpec::Local {
                    profile_id: "local-fb-sess".into(),
                },
            )
            .unwrap();
        assert!(store
            .delete_local_profile(DEMO_BEASTX_ID, "local-fb-sess")
            .is_err());

        store
            .update_device_fallback(DEMO_BEASTX_ID, TargetSpec::Keep)
            .unwrap();
        store
            .set_software_session(SoftwareSession {
                device_id: DEMO_BEASTX_ID.into(),
                profile_id: "local-fb-sess".into(),
                workspace_slot: 1,
                baseline: sample_snapshot(),
                started_at: now_iso(),
            })
            .unwrap();
        assert!(store
            .delete_local_profile(DEMO_BEASTX_ID, "local-fb-sess")
            .is_err());

        store.clear_software_session(DEMO_BEASTX_ID).unwrap();
        store
            .delete_local_profile(DEMO_BEASTX_ID, "local-fb-sess")
            .unwrap();
    }

    #[test]
    fn migrate_v1_demo_assigns_fallback_to_primary_and_list_backups_filters_strays() {
        let dir = tempfile::tempdir().unwrap();
        let mut settings = AppSettings::default();
        settings.demo_mode = true;
        settings.fallback_profile = Some(3);
        let v1 = serde_json::json!({
            "version": 1,
            "settings": settings,
            "rules": [],
            "profileMeta": ProfileMeta::defaults(),
            "activity": [],
        });
        fs::write(
            dir.path().join("hub.json"),
            serde_json::to_string_pretty(&v1).unwrap(),
        )
        .unwrap();
        let store = Store::open(dir.path()).unwrap();
        let devices = store.all_devices();
        let demo_huan = devices.iter().find(|d| d.id == DEMO_HUAN_ID).unwrap();
        let real_huan = devices
            .iter()
            .find(|d| d.id == DEFAULT_REAL_DEVICE_ID)
            .unwrap();
        assert_eq!(demo_huan.fallback, TargetSpec::Onboard { slot: 3 });
        assert_eq!(real_huan.fallback, TargetSpec::Keep);

        let snap = sample_snapshot();
        let b1 = store.create_backup_for(Some("huan-8k"), &snap, "a").unwrap();
        let b2 = store.create_backup_for(Some("huan-8k"), &snap, "b").unwrap();
        assert_ne!(b1.id, b2.id);
        let valid_json = fs::read_to_string(store.backups_dir().join(format!("{}.json", b1.id))).unwrap();
        fs::write(store.backups_dir().join(format!("{}.json.tmp.123", b1.id)), &valid_json).unwrap();
        fs::write(store.backups_dir().join(format!("{}.json.bak.123", b1.id)), &valid_json).unwrap();
        fs::write(store.backups_dir().join("stray.json"), &valid_json).unwrap();
        assert_eq!(store.list_backups().len(), 2);
    }

    #[test]
    fn persists_settings_scenes_and_reordering() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        assert!(store.ensure_mode_seed(true).is_ok());
        assert_eq!(store.active_devices(true).len(), 3);
        assert_eq!(store.scenes().len(), 3);
        assert!(store.local_profiles_for_device(DEMO_BEASTX_ID).len() >= 2);

        let mut scenes = store.scenes();
        scenes[0].id = "a".into();
        scenes[1].id = "b".into();
        store.upsert_scene(scenes[0].clone()).unwrap();
        store.upsert_scene(scenes[1].clone()).unwrap();
        // The demo seed originally owns demo-* ids; upserts append new ids.
        let saved = store.upsert_scene(sample_scene("c", "code.exe", TargetSpec::Onboard { slot: 2 })).unwrap();
        assert!(saved.iter().any(|scene| scene.id == "c"));
        let ids: Vec<String> = saved.iter().map(|s| s.id.clone()).rev().collect();
        let reordered = store.reorder_scenes(&ids).unwrap();
        assert_eq!(reordered[0].id, *ids.first().unwrap());

        let mut settings = store.settings();
        settings.debounce_ms = 1200;
        store.update_settings(settings.clone()).unwrap();
        let reopened = Store::open(dir.path()).unwrap();
        assert_eq!(reopened.settings().debounce_ms, 1200);
        assert_eq!(reopened.scenes().len(), saved.len());
        assert_eq!(reopened.local_profiles().len(), store.local_profiles().len());
    }

    #[test]
    fn validates_scene_references_and_legacy_rule_limits() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        assert!(store.ensure_mode_seed(true).is_ok());
        let mut bad_device = sample_scene("bad1", "game.exe", TargetSpec::Onboard { slot: 2 });
        bad_device.targets.insert("device:missing".into(), TargetSpec::Onboard { slot: 1 });
        assert!(store.upsert_scene(bad_device).is_err());

        let mut bad_local = sample_scene(
            "bad2",
            "game.exe",
            TargetSpec::Local { profile_id: "nope".into() },
        );
        assert!(store.upsert_scene(bad_local.clone()).is_err());
        bad_local.targets.remove("device:demo-huan");
        bad_local
            .targets
            .insert("default".into(), TargetSpec::Local { profile_id: "nope".into() });
        assert!(store.upsert_scene(bad_local).is_err());

        assert!(store.upsert_scene(sample_scene("bad3", "C:\\game.exe", TargetSpec::Keep)).is_err());
        assert!(store
            .upsert_scene(sample_scene("bad4", "game.exe", TargetSpec::Onboard { slot: 5 }))
            .is_err());
        // Shared scenes can target slot 4 of a four-slot non-WLMouse device.
        // WLMouse execution still enforces the model's 1..=3 capability.
        assert!(store
            .upsert_scene(sample_scene("v6s-slot4", "game.exe", TargetSpec::Onboard { slot: 4 }))
            .is_ok());
        // V6S devices are runtime-enumerated provider records, not entries in
        // the persisted Huan catalog. A scene may still target their stable ID.
        let mut external = sample_scene("v6s-external", "game.exe", TargetSpec::Onboard { slot: 4 });
        external.scope = "devices".into();
        external.device_ids = vec!["scyrox-v6s-receiver".into()];
        external
            .targets
            .insert("device:scyrox-v6s-receiver".into(), TargetSpec::Onboard { slot: 3 });
        assert!(store.upsert_scene(external.clone()).is_ok());
        let mut unknown = external;
        unknown.id = "v6s-external-bad".into();
        unknown.device_ids = vec!["scyrox-v6s-unknown".into()];
        unknown.targets.remove("device:scyrox-v6s-receiver");
        unknown
            .targets
            .insert("device:scyrox-v6s-unknown".into(), TargetSpec::Onboard { slot: 3 });
        assert!(store.upsert_scene(unknown).is_err());
        let mut settings = AppSettings::default();
        settings.debounce_ms = 5000;
        assert!(store.update_settings(settings).is_err());
    }

    #[test]
    fn oyrein_scene_validation_is_enforced_on_persistence_and_reload() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        store.ensure_mode_seed(true).unwrap();
        let seeded = store.scenes().len();
        let mut valid = sample_scene("oyrein-valid", "game.exe", TargetSpec::Onboard { slot: 3 });
        valid.scope = "devices".into();
        valid.device_ids = vec![crate::oyrein::OYREIN_DEVICE_ID.into()];
        valid.targets = BTreeMap::from([
            ("device:oyrein-pong-zero".into(), TargetSpec::Onboard { slot: 3 }),
            ("default".into(), TargetSpec::Onboard { slot: 2 }),
        ]);
        store.upsert_scene(valid.clone()).unwrap();
        assert_eq!(store.scenes().len(), seeded + 1);
        let saved = store.scenes().into_iter().find(|scene| scene.id == "oyrein-valid").unwrap();
        assert_eq!(saved.targets["device:oyrein-pong-zero"], TargetSpec::Onboard { slot: 3 });
        let reopened = Store::open(dir.path()).unwrap();
        assert_eq!(reopened.scenes(), store.scenes());

        for key in ["device:oyrein-pong-zero", "model:oyrein-pong-zero", "default"] {
            for bad in [TargetSpec::Onboard { slot: 4 }, TargetSpec::Local { profile_id: "local-1".into() }] {
                let mut invalid = valid.clone();
                invalid.id = format!("oyrein-bad-{key}-{bad:?}");
                invalid.targets.insert(key.into(), bad);
                assert!(store.upsert_scene(invalid).is_err(), "{key}");
            }
        }
        // A global default is consumed by Oyrein too, regardless of which
        // device the user was viewing when it was authored.
        let mut global_bad = sample_scene("global-bad", "other.exe", TargetSpec::Onboard { slot: 1 });
        global_bad.targets.insert("default".into(), TargetSpec::Onboard { slot: 4 });
        assert!(store.upsert_scene(global_bad).is_err());
        let mut global_ok = sample_scene("global-ok", "other.exe", TargetSpec::Onboard { slot: 1 });
        global_ok.targets.insert("default".into(), TargetSpec::Onboard { slot: 3 });
        assert!(store.upsert_scene(global_ok).is_ok());
        assert_eq!(store.scenes().len(), seeded + 2, "rejected drafts must not replace the valid persisted scene");
    }

    #[test]
    fn local_profile_crud_is_model_validated_and_reference_protected() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        store.ensure_mode_seed(true).unwrap();
        let mut profile = store.get_local_profile(DEMO_BEASTX_ID, "local-demo-beastx-aim").unwrap();
        profile.id = "local-new".into();
        profile.name = "新配置".into();
        profile.settings.dpi_stages[0].x = 26_050;
        profile.settings.dpi_stages[0].y = 26_050;
        assert!(store.upsert_local_profile(profile.clone()).is_err());
        profile.settings.dpi_stages[0].x = 3200;
        profile.settings.dpi_stages[0].y = 3200;
        store.upsert_local_profile(profile.clone()).unwrap();
        assert_eq!(store.local_profiles_for_device(DEMO_BEASTX_ID).iter().filter(|p| p.id == "local-new").count(), 1);
        assert!(store.delete_local_profile(DEMO_BEASTX_ID, "local-demo-beastx-aim").is_err());
        store.delete_local_profile(DEMO_BEASTX_ID, "local-new").unwrap();
    }

    #[test]
    fn config_export_import_round_trip_preserves_v2_data() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let mut settings = store.settings();
        settings.demo_mode = true;
        store.update_settings(settings).unwrap();
        store.ensure_mode_seed(true).unwrap();
        let export = store.export_config("0.2.0").unwrap();
        let parsed: HubConfig = serde_json::from_str(&export.json).unwrap();
        assert_eq!(parsed.version, 2);
        assert_eq!(parsed.devices.len(), 4);
        assert_eq!(parsed.scenes.len(), 3);
        assert!(export.json.contains("local-demo-beastx-aim"));

        let other_dir = tempfile::tempdir().unwrap();
        let other = Store::open(other_dir.path()).unwrap();
        other.import_config_json(&export.json).unwrap();
        assert_eq!(other.scenes().len(), 3);
        assert_eq!(other.active_devices(true).len(), 3);
        assert_eq!(other.local_profiles().len(), store.local_profiles().len());
        assert_eq!(other.selected_device_id(), Some(DEMO_HUAN_ID.into()));
    }

    #[test]
    fn rejects_invalid_import_and_traversal_backup_ids() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        assert!(store.import_config_json("not json").is_err());
        assert!(store.import_config_json(r#"{"version":99}"#).is_err());
        assert!(store.read_backup("..\\hub").is_err());
    }

    #[test]
    fn accepts_utf8_bom_written_by_windows_editors() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let mut settings = store.settings();
        settings.debounce_ms = 777;
        store.update_settings(settings.clone()).unwrap();
        let text = fs::read_to_string(dir.path().join("hub.json")).unwrap();
        fs::write(dir.path().join("hub.json"), format!("\u{feff}{text}")).unwrap();
        let reopened = Store::open(dir.path()).unwrap();
        assert_eq!(reopened.settings().debounce_ms, 777);
        assert!(!fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy().contains("corrupt")));
        assert!(reopened
            .import_config_json(&format!("\u{feff}{}", store.export_config("test").unwrap().json))
            .is_ok());
    }

    #[test]
    fn creates_and_reads_device_backup_with_device_id() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let snapshot = sample_snapshot();
        let info = store.create_backup_for(Some("huan-8k"), &snapshot, "test").unwrap();
        let backups = store.list_backups();
        assert_eq!(backups.len(), 1);
        assert_eq!(backups[0].device_id.as_deref(), Some("huan-8k"));
        let file = store.read_backup(&info.id).unwrap();
        assert_eq!(file.snapshot, snapshot);
        assert_eq!(file.device_id.as_deref(), Some("huan-8k"));
    }

    #[test]
    fn retains_three_backups_per_device_and_overwrites_connection_baseline() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let snapshot = sample_snapshot();
        for _ in 0..6 {
            store.create_backup_for(Some("device-a"), &snapshot, "edit").unwrap();
        }
        for _ in 0..4 {
            store.create_backup_for(Some("device-b"), &snapshot, "edit").unwrap();
        }
        let all = store.list_backups();
        assert_eq!(all.iter().filter(|b| b.device_id.as_deref() == Some("device-a")).count(), 3);
        assert_eq!(all.iter().filter(|b| b.device_id.as_deref() == Some("device-b")).count(), 3);
        let first = store.save_connection_backup("device-a", &snapshot).unwrap();
        let second = store.save_connection_backup("device-a", &snapshot).unwrap();
        assert_eq!(first.id, second.id);
        let all = store.list_backups();
        assert_eq!(all.iter().filter(|b| b.id == second.id).count(), 1);
        assert_eq!(all.iter().filter(|b| b.device_id.as_deref() == Some("device-a")).count(), 3);
        // Macro undo history is kept separately and is not consumed by config rotation.
        for _ in 0..5 {
            store.create_macro_backup("device-a", &snapshot, "macro", 1, "old", &[1, 2, 3]).unwrap();
        }
        let all = store.list_backups();
        assert_eq!(all.iter().filter(|b| b.id != first.id && b.device_id.as_deref() == Some("device-a")).count(), 7);
    }

    #[test]
    fn migrates_v1_hub_json_scenes_meta_and_fallback_with_backup() {
        let dir = tempfile::tempdir().unwrap();
        let old = PersistedStateV1 {
            settings: {
                let mut s = AppSettings::default();
                s.fallback_profile = Some(2);
                s.debounce_ms = 420;
                s
            },
            rules: vec![sample_rule("old-work", "Work.exe", 2)],
            profile_meta: ProfileMeta::defaults(),
            activity: vec![ActivityEvent::new(
                "device",
                "旧记录",
                "v1",
                Some(1),
                None,
                "system",
            )],
        };
        let json = serde_json::json!({
            "version": 1,
            "settings": old.settings,
            "rules": old.rules,
            "profileMeta": old.profile_meta,
            "activity": old.activity,
        });
        fs::write(dir.path().join("hub.json"), serde_json::to_string_pretty(&json).unwrap()).unwrap();
        let store = Store::open(dir.path()).unwrap();
        assert!(store.migrated_from_v1());
        assert_eq!(store.selected_device_id().as_deref(), Some(DEFAULT_REAL_DEVICE_ID));
        assert_eq!(store.active_devices(false).len(), 1);
        assert_eq!(store.scenes().len(), 1);
        let scene = &store.scenes()[0];
        assert_eq!(scene.scope, "devices");
        assert_eq!(scene.device_ids, vec![DEFAULT_REAL_DEVICE_ID.to_string()]);
        assert_eq!(
            scene.targets.get(&format!("device:{DEFAULT_REAL_DEVICE_ID}")),
            Some(&TargetSpec::Onboard { slot: 2 })
        );
        let real = &store.active_devices(false)[0];
        assert_eq!(real.fallback, TargetSpec::Onboard { slot: 2 });
        assert_eq!(store.activity().len(), 1);
        assert!(fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy().starts_with("hub.v1-backup-")));
        let raw: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(dir.path().join("hub.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(raw["version"], 2);
        // Reopening the v2 file is stable and does not migrate twice.
        let reopened = Store::open(dir.path()).unwrap();
        assert!(reopened.migrated_from_v1());
        assert_eq!(reopened.scenes().len(), 1);
    }

    #[test]
    fn imports_legacy_v1_export_and_binds_rules_to_huan() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let mut legacy = serde_json::json!({
            "version": 1,
            "exportedAt": now_iso(),
            "appVersion": "0.1.0",
            "settings": AppSettings::default(),
            "rules": [sample_rule("r1", "Game.exe", 3)],
            "profileMeta": ProfileMeta::defaults(),
        });
        legacy["settings"]["demoMode"] = serde_json::json!(false);
        store.import_config_json(&legacy.to_string()).unwrap();
        assert_eq!(store.scenes().len(), 1);
        assert_eq!(store.scenes()[0].device_ids, vec![DEFAULT_REAL_DEVICE_ID.to_string()]);
        assert_eq!(
            store.scenes()[0].targets.get(&format!("device:{DEFAULT_REAL_DEVICE_ID}")),
            Some(&TargetSpec::Onboard { slot: 3 })
        );
    }

    #[test]
    fn software_session_persists_and_clears() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let snapshot = sample_snapshot();
        let session = SoftwareSession {
            device_id: DEFAULT_REAL_DEVICE_ID.into(),
            profile_id: "local-real-1".into(),
            workspace_slot: 1,
            baseline: snapshot,
            started_at: now_iso(),
        };
        store.set_software_session(session.clone()).unwrap();
        let reopened = Store::open(dir.path()).unwrap();
        assert_eq!(reopened.software_session(DEFAULT_REAL_DEVICE_ID), Some(session));
        reopened.clear_software_session(DEFAULT_REAL_DEVICE_ID).unwrap();
        assert!(reopened.software_session(DEFAULT_REAL_DEVICE_ID).is_none());
    }

    #[test]
    fn recovers_legacy_auto_origin_from_activity_and_persists_restore_point() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let display = store.active_devices(false)[0].display_name.clone();
        let event = |kind: &str, title: String, profile: Option<u8>, source: &str| {
            ActivityEvent::new(kind, title, "upgrade fixture", profile, None, source)
        };
        // Oldest first; add_activity inserts each at the front.
        store.add_activity(event("manual", format!("手动切换 · {display} → 配置 1"), Some(1), "manual"));
        store.add_activity(event("auto-switch", format!("自动切换 · {display} → 配置 2"), Some(2), "auto"));
        store.add_activity(event("device", format!("已连接{display}"), Some(2), "system"));
        store.add_activity(event("auto-switch", format!("自动切换 · {display} → 配置 3"), Some(3), "auto"));
        assert_eq!(store.infer_legacy_auto_origin(DEFAULT_REAL_DEVICE_ID), Some(1));
        // A successful modern restore is newer than the legacy chain and must
        // prevent the inference from resurrecting an already-finished session.
        store.add_activity(event("auto-switch", format!("退出目标应用 · {display} → 恢复原配置 1"), Some(1), "auto"));
        assert_eq!(store.infer_legacy_auto_origin(DEFAULT_REAL_DEVICE_ID), None);

        store.set_auto_origin(DEFAULT_REAL_DEVICE_ID, Some(2)).unwrap();
        let reopened = Store::open(dir.path()).unwrap();
        assert_eq!(reopened.auto_origin(DEFAULT_REAL_DEVICE_ID), Some(2));
        reopened.set_auto_origin(DEFAULT_REAL_DEVICE_ID, None).unwrap();
        assert_eq!(Store::open(dir.path()).unwrap().auto_origin(DEFAULT_REAL_DEVICE_ID), None);
    }
}
