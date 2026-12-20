use crate::device::wheel_from_raw;
use crate::models::{
    now_iso, DeviceSnapshot, DpiStage, ProfileSettings, WheelLighting, PROFILE_COUNT,
};
use crate::catalog::{self, ModelDescriptor};

/// Offline virtual HUAN 8K used for demos, UI verification and rule testing.
pub struct MockDevice {
    snapshot: DeviceSnapshot,
    fail_next_apply: bool,
    model_key: String,
}

impl MockDevice {
    pub fn new() -> Self {
        Self::from_model(catalog::find_by_key("huan").expect("official HUAN model"))
    }

    pub fn from_model(model: &ModelDescriptor) -> Self {
        let profiles = vec![
            demo_profile(1, &[800, 1600], 2, 4000, 2, "#00E0C6", 4),
            demo_profile(2, &[800, 1600, 2400], 2, 1000, 4, "#5B8CFF", 4),
            demo_profile(3, &[800, 1600, 3200], 2, 500, 6, "#FF8A65", 5),
        ]
        .into_iter()
        .map(|mut profile| {
            catalog::validate_profile_for_model(model, &mut profile, "demo")
                .expect("built-in demo profiles must satisfy every catalog model");
            profile
        })
        .collect();
        let model_label = if model.key == "huan" {
            "HUAN 8K · 演示设备".to_string()
        } else {
            format!("{} · 演示设备", model.display_name())
        };
        let firmware: String = if model.key == "huan" {
            "0.1.1.4-demo".into()
        } else {
            "0.2.0-demo".into()
        };
        Self {
            snapshot: DeviceSnapshot {
                model: model_label,
                connection: "demo".into(),
                connection_label: "本地演示设备".into(),
                vendor_id: model.vendor_id,
                product_id: model.pid_receiver_8k,
                device_pid: model.pid_wired,
                firmware: firmware.clone(),
                receiver_firmware: Some(firmware),
                receiver_available: true,
                battery_percent: Some(86),
                charging: false,
                active_profile: 1,
                profile_count: model.capabilities.profile_count,
                profiles,
                connected: true,
                demo: true,
                read_at: now_iso(),
                warnings: Vec::new(),
            },
            fail_next_apply: false,
            model_key: model.key.clone(),
        }
    }

    pub fn set_fail_next_apply(&mut self, fail: bool) {
        self.fail_next_apply = fail;
    }

    pub fn replace_snapshot(&mut self, mut snapshot: DeviceSnapshot) -> Result<(), String> {
        if snapshot.profiles.len() != PROFILE_COUNT as usize {
            return Err("演示设备快照缺少完整配置".into());
        }
        for profile in &mut snapshot.profiles {
            profile.validate_and_normalize()?;
        }
        snapshot.demo = true;
        snapshot.connected = true;
        snapshot.read_at = now_iso();
        self.snapshot = snapshot;
        Ok(())
    }

    pub fn snapshot(&self) -> DeviceSnapshot {
        let mut snapshot = self.snapshot.clone();
        snapshot.read_at = now_iso();
        snapshot
    }

    pub fn switch(&mut self, profile: u8) -> Result<(), String> {
        if !(1..=PROFILE_COUNT).contains(&profile) {
            return Err("配置槽位必须在 1..=3 之间".into());
        }
        self.snapshot.active_profile = profile;
        self.snapshot.read_at = now_iso();
        Ok(())
    }

    pub fn apply(&mut self, mut draft: ProfileSettings) -> Result<(), String> {
        if self.fail_next_apply {
            self.fail_next_apply = false;
            return Err("演示设备已按测试要求注入一次写入失败".into());
        }
        draft.validate_and_normalize()?;
        let slot = self
            .snapshot
            .profiles
            .iter_mut()
            .find(|profile| profile.id == draft.id)
            .ok_or_else(|| "找不到目标配置槽位".to_string())?;
        // Keep the virtual device's original label; the UI overlays local aliases.
        draft.device_name = slot.device_name.clone();
        *slot = draft;
        self.snapshot.read_at = now_iso();
        Ok(())
    }

    pub fn rename_profile(&mut self, profile: u8, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 24 {
            return Err("板载配置名称必须为 1–24 个字符".into());
        }
        if name.chars().any(|ch| ch == '\0' || ch.is_control()) {
            return Err("板载配置名称不能包含控制字符".into());
        }
        let slot = self
            .snapshot
            .profiles
            .iter_mut()
            .find(|item| item.id == profile)
            .ok_or_else(|| "找不到目标配置槽位".to_string())?;
        slot.device_name = name.to_string();
        self.snapshot.read_at = now_iso();
        Ok(())
    }

    pub fn reset_profile(&mut self, profile: u8) -> Result<(), String> {
        if !(1..=PROFILE_COUNT).contains(&profile) {
            return Err("配置槽位必须在 1..=3 之间".into());
        }
        let model = catalog::find_by_key(&self.model_key)
            .ok_or_else(|| "演示设备型号不在官方目录中".to_string())?;
        let mut defaults = catalog::defaults_validated(model, profile);
        // Keep demo firmware's persisted-name style aligned with its other
        // profiles; the test models use local "配置 N" labels.
        defaults.device_name = format!("配置 {profile}");
        let slot = self
            .snapshot
            .profiles
            .iter_mut()
            .find(|item| item.id == profile)
            .ok_or_else(|| "找不到目标配置槽位".to_string())?;
        *slot = defaults;
        self.snapshot.read_at = now_iso();
        Ok(())
    }
}

impl Default for MockDevice {
    fn default() -> Self {
        Self::new()
    }
}

fn demo_profile(
    id: u8,
    dpi: &[u16],
    active_stage: u8,
    polling_rate: u16,
    debounce_ms: u8,
    color: &str,
    effect_mode: u8,
) -> ProfileSettings {
    let mut profile = ProfileSettings::default_for(id);
    let mut stages: Vec<DpiStage> = dpi.iter().map(|v| DpiStage { x: *v, y: *v }).collect();
    while stages.len() < 6 {
        let previous = stages.last().map(|s| s.x).unwrap_or(800);
        let next = (previous.saturating_mul(2)).min(30_000);
        stages.push(DpiStage { x: next, y: next });
    }
    profile.dpi_stage_count = dpi.len() as u8;
    profile.dpi_stages = stages;
    profile.active_dpi_stage = active_stage;
    let active = &profile.dpi_stages[(active_stage - 1) as usize];
    profile.active_dpi_x = active.x;
    profile.active_dpi_y = active.y;
    profile.polling_rate = polling_rate;
    profile.debounce_ms = debounce_ms;
    profile.lod_mm = 1.0;
    profile.sleep_seconds = 300;
    profile.motion_sync = true;
    profile.button_combine = true;
    profile.hyper_mode = id == 1;
    profile.tracking_mode = id == 1;
    profile.angle_snap = false;
    profile.ripple_control = false;
    profile.independent_xy = false;
    profile.lighting = WheelLighting {
        mode: effect_mode,
        color: color.into(),
        brightness: 230,
        speed: 4,
        raw_effect: vec![effect_mode, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    };
    profile.lighting.validate_and_normalize().unwrap();
    let _ = wheel_from_raw;
    profile
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_and_apply_are_reflected_in_snapshot() {
        let mut mock = MockDevice::new();
        mock.switch(2).unwrap();
        assert_eq!(mock.snapshot().active_profile, 2);
        assert!(mock.switch(4).is_err());
        let mut draft = mock.snapshot().profiles[1].clone();
        draft.polling_rate = 4000;
        draft.dpi_stage_count = 3;
        draft.active_dpi_stage = 1;
        draft.lighting.color = "#112233".into();
        mock.apply(draft.clone()).unwrap();
        let after = mock.snapshot();
        assert_eq!(after.profiles[1].polling_rate, 4000);
        assert_eq!(after.profiles[1].lighting.color, "#112233");
        assert_eq!(after.profiles[1].dpi_stage_count, 3);
    }

    #[test]
    fn rejects_invalid_draft_without_mutating() {
        let mut mock = MockDevice::new();
        let mut draft = mock.snapshot().profiles[0].clone();
        draft.polling_rate = 333;
        assert!(mock.apply(draft).is_err());
        assert_eq!(mock.snapshot().profiles[0].polling_rate, 4000);
    }

    #[test]
    fn rename_and_reset_profile_are_reflected_in_snapshot() {
        let mut mock = MockDevice::from_model(catalog::find_by_key("beast-x").unwrap());
        mock.rename_profile(2, "办公低延迟").unwrap();
        assert_eq!(mock.snapshot().profiles[1].device_name, "办公低延迟");
        assert!(mock.rename_profile(2, "").is_err());
        assert!(mock.rename_profile(2, &"x".repeat(25)).is_err());
        let mut draft = mock.snapshot().profiles[1].clone();
        draft.debounce_ms = 9;
        draft.dpi_stage_colors[0] = "#112233".into();
        mock.apply(draft).unwrap();
        assert_eq!(mock.snapshot().profiles[1].dpi_stage_colors[0], "#112233");
        mock.reset_profile(2).unwrap();
        let reset = mock.snapshot().profiles[1].clone();
        assert_eq!(reset.device_name, "配置 2");
        assert_eq!(reset.debounce_ms, 4);
        assert_eq!(reset.dpi_stage_colors[0], "#FF0000");
        assert_eq!(reset.dpi_stage_count, 2);
        assert!(mock.reset_profile(4).is_err());
    }
}
