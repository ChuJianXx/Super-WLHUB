//! Official Wanling mouse catalog (generated from the vendor `env-models.json`).
//! The catalog is the single source of truth for model-level limits and channel PIDs.

use crate::models::ProfileSettings;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

pub const OFFICIAL_CATALOG_VERSION: &str = "official-1.0.43";

fn default_dpi_min() -> u16 {
    50
}

fn default_dpi_step() -> u16 {
    50
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelCapabilities {
    pub profile_count: u8,
    /// Smallest DPI the model accepts. HUAN/WLMouse uses 50; Scyrox V6S
    /// (PAW3955/PAWNext1-class sensor) starts at 100.
    #[serde(default = "default_dpi_min")]
    pub dpi_min: u16,
    pub dpi_max: u16,
    /// DPI step accepted by the model. HUAN/WLMouse uses 50; Scyrox V6S uses 1.
    #[serde(default = "default_dpi_step")]
    pub dpi_step: u16,
    pub dpi_stages: u8,
    pub lod_values: Vec<f32>,
    pub polling_rates_wired: Vec<u16>,
    pub polling_rates_wireless: Vec<u16>,
    /// Mouse lighting target device id used by the vendor LightSet page.
    pub light_device_id: u8,
    /// Lighting effect ids exposed for this model. Phase 1 only uses this to
    /// validate wheel mode availability; the full lighting implementation is
    /// part of the later feature-parity phase.
    pub light_effects: Vec<u8>,
    pub key_sequence_wired: Vec<u8>,
    pub key_sequence_receiver: Vec<u8>,
    pub receiver_key_device_id: u8,
    /// Whether official HID evidence supports reading/writing board profile names.
    pub profile_names: bool,
    /// Whether the model exposes DPI stage LED colors.
    pub dpi_stage_colors: bool,
    /// Official `DPIIndicatorEnable` flag. False means DPI indicator is unavailable.
    pub dpi_indicator: bool,
    /// Official UI exposes button assignment for this model family.
    pub button_remap: bool,
    /// Official UI exposes receiver LCD state / microphone state commands for HUAN family.
    pub receiver_state: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelDescriptor {
    pub key: String,
    pub name_en: String,
    pub name_zh: String,
    pub ui_folder: String,
    pub vendor_id: u16,
    pub pid_wired: u16,
    pub pid_receiver_8k: u16,
    pub vendor_id_wireless_1k: u16,
    pub pid_wireless_1k: u16,
    /// Protocol family key. The official 12 plus public-protocol V2 use "new".
    pub protocol_family: String,
    /// verified / protocol-ready / experimental / read-only
    pub support_level: String,
    pub capabilities: ModelCapabilities,
}

impl ModelDescriptor {
    pub fn display_name(&self) -> String {
        if self.name_zh.eq_ignore_ascii_case(&self.name_en) {
            self.name_en.clone()
        } else {
            format!("{} / {}", self.name_zh, self.name_en)
        }
    }

    pub fn polling_rates_for(&self, channel: &str) -> &[u16] {
        match channel {
            "receiver" | "demo" => &self.capabilities.polling_rates_wireless,
            _ => &self.capabilities.polling_rates_wired,
        }
    }

    pub fn supports_lod(&self, lod_mm: f32) -> bool {
        self.capabilities
            .lod_values
            .iter()
            .any(|value| (value - lod_mm).abs() < 0.005)
    }

    pub fn supports_wheel_mode(&self, mode: u8) -> bool {
        // Mode 0 (off) is accepted on every model; 4/5 must be advertised.
        mode == 0 || self.capabilities.light_effects.contains(&mode)
    }
}

static CATALOG: LazyLock<Vec<ModelDescriptor>> = LazyLock::new(|| {
    include!("catalog_models.inc.rs").into()
});

pub fn all_models() -> &'static [ModelDescriptor] {
    &CATALOG
}

pub fn find_by_key(key: &str) -> Option<&'static ModelDescriptor> {
    CATALOG
        .iter()
        .find(|model| model.key.eq_ignore_ascii_case(key.trim()))
}

/// BEAST v1 family shares the base command protocol; Mini, standard BEAST X
/// and MAX differ chiefly in name and enclosure. Firmware-range capability
/// fields stay per model, while protocol behavior is handled by family.
pub fn is_beast_v1_family(key: &str) -> bool {
    matches!(key, "beast-mini" | "beast-x" | "beast-max")
}

pub fn find_by_wired_pid(pid: u16) -> Option<&'static ModelDescriptor> {
    CATALOG.iter().find(|model| model.pid_wired == pid)
}

/// Whether a wired HID product ID belongs to a catalogued Wanling model.
pub fn is_wired_transport_pid(pid: u16) -> bool {
    find_by_wired_pid(pid).is_some()
}

/// Receiver PIDs are intentionally not used for model selection: HUAN and HUAN M
/// share A863. Callers must use the device PID returned by the mouse handshake.
pub fn find_by_receiver_pid(pid: u16) -> Vec<&'static ModelDescriptor> {
    CATALOG
        .iter()
        .filter(|model| model.pid_receiver_8k == pid)
        .collect()
}

/// Whether a receiver HID product ID belongs to a catalogued Wanling model.
pub fn is_receiver_transport_pid(pid: u16) -> bool {
    CATALOG.iter().any(|model| model.pid_receiver_8k == pid)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportRole {
    Wired,
    Receiver,
}

/// Resolve a physical product together with the mouse identity returned by
/// its report-type-2 handshake. Receiver PIDs can be shared (A863), so the
/// HID product alone is deliberately insufficient for a receiver session.
pub fn resolve_transport_model(product_pid: u16, handshake_device_pid: u16) -> Option<(&'static ModelDescriptor, TransportRole)> {
    let model = find_by_wired_pid(handshake_device_pid)?;
    let role = transport_role(product_pid)?;
    match role {
        TransportRole::Wired if product_pid == model.pid_wired => Some((model, role)),
        TransportRole::Receiver if product_pid == model.pid_receiver_8k => Some((model, role)),
        _ => None,
    }
}

pub fn transport_role(pid: u16) -> Option<TransportRole> {
    if is_wired_transport_pid(pid) {
        Some(TransportRole::Wired)
    } else if is_receiver_transport_pid(pid) {
        Some(TransportRole::Receiver)
    } else {
        None
    }
}

pub fn find_by_1k_pid(vid: u16, pid: u16) -> Vec<&'static ModelDescriptor> {
    CATALOG
        .iter()
        .filter(|model| model.vendor_id_wireless_1k == vid && model.pid_wireless_1k == pid)
        .collect()
}

/// Apply the full generic profile validation first, then enforce the catalog
/// limits for this model and channel. Never clamps silently.
pub fn validate_profile_for_model(
    model: &ModelDescriptor,
    settings: &mut ProfileSettings,
    channel: &str,
) -> Result<(), String> {
    let display = model.display_name();
    let caps = &model.capabilities;
    let dpi_min = caps.dpi_min.max(1);
    let dpi_step = caps.dpi_step.max(1);
    settings.validate_and_normalize_with_dpi(dpi_min, dpi_step)?;
    if settings.beast_x_v2.is_some() && model.key != "beast-x-v2" {
        return Err(format!("{display} 不支持写入 BEAST X V2 专属设置"));
    }
    if settings.dpi_stages.len() > caps.dpi_stages as usize {
        return Err(format!(
            "{display} 最多支持 {} 个 DPI 阶段",
            caps.dpi_stages
        ));
    }
    for (index, stage) in settings.dpi_stages.iter().enumerate() {
        for (axis, value) in [("X", stage.x), ("Y", stage.y)] {
            if value > caps.dpi_max {
                return Err(format!(
                    "{display} 第 {} 阶段 {axis} 轴 DPI {value} 超过型号上限 {}",
                    index + 1,
                    caps.dpi_max
                ));
            }
        }
    }
    if !model.supports_lod(settings.lod_mm) {
        return Err(format!(
            "{display} 不支持 {:.1} mm 静默高度（支持：{}）",
            settings.lod_mm,
            caps.lod_values
                .iter()
                .map(|v| format!("{v:.1}"))
                .collect::<Vec<_>>()
                .join(" / ")
        ));
    }
    let allowed = model.polling_rates_for(channel);
    if !allowed.contains(&settings.polling_rate) {
        return Err(format!(
            "{display} 在 {} 通道不支持 {} Hz 回报率（支持：{}）",
            match channel {
                "wired" => "有线",
                "receiver" => "接收器",
                _ => "演示",
            },
            settings.polling_rate,
            allowed
                .iter()
                .map(|v| v.to_string())
                .collect::<Vec<_>>()
                .join(" / ")
        ));
    }
    if settings.lighting.mode != 0 && !caps.light_effects.contains(&settings.lighting.mode) {
        return Err(format!(
            "{display} 不支持灯效模式 {}（支持：{}）",
            settings.lighting.mode,
            caps.light_effects
                .iter()
                .map(|v| v.to_string())
                .collect::<Vec<_>>()
                .join(" / ")
        ));
    }
    if settings.dpi_indicator && !caps.dpi_indicator {
        return Err(format!("{display} 未提供 DPI 指示灯，已阻止写入该开关"));
    }
    if !settings.buttons.is_empty() && !caps.button_remap {
        return Err(format!("{display} 的官方能力表未开放按键重映射"));
    }
    Ok(())
}

pub fn defaults_validated(model: &ModelDescriptor, id: u8) -> ProfileSettings {
    let mut profile = ProfileSettings::default_for(id);
    // Defaults are deliberately chosen to be valid for every model. The DPI
    // stages max out at 24000 and polling/lod defaults are common to all catalog models.
    profile
        .validate_and_normalize()
        .expect("generic defaults must remain valid");
    validate_profile_for_model(model, &mut profile, "wired")
        .expect("catalog defaults must stay within every official model");
    profile
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_contains_twelve_official_models_and_beast_x_v2() {
        assert_eq!(all_models().len(), 13);
        let mut keys: Vec<&str> = all_models().iter().map(|m| m.key.as_str()).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), 13);
        let mut wired_pids: Vec<u16> = all_models().iter().map(|m| m.pid_wired).collect();
        wired_pids.sort();
        wired_pids.dedup();
        assert_eq!(wired_pids.len(), 13);
        assert_eq!(find_by_wired_pid(0xA864).unwrap().key, "huan");
        assert_eq!(find_by_wired_pid(0xA864).unwrap().support_level, "verified");
        assert_eq!(find_by_receiver_pid(0xA863).len(), 2);
        assert_eq!(find_by_1k_pid(0x373E, 0x0065).len(), 12);
        let v2 = find_by_key("beast-x-v2").unwrap();
        assert_eq!((v2.pid_wired, v2.pid_receiver_8k), (0xA857, 0xA856));
        assert_eq!(find_by_receiver_pid(0xA856).len(), 1);
        assert_eq!(v2.capabilities.dpi_max, 50000);
    }

    #[test]
    fn catalog_captures_official_model_differences() {
        let beast_x = find_by_key("beast-x").unwrap();
        assert_eq!(beast_x.capabilities.dpi_max, 26_000);
        assert_eq!(beast_x.capabilities.lod_values, vec![1.0, 2.0]);
        assert_eq!(beast_x.capabilities.polling_rates_wired, vec![125, 250, 500, 1000]);
        assert_eq!(beast_x.capabilities.polling_rates_wireless.len(), 7);

        let ying = find_by_wired_pid(0xA875).unwrap();
        assert_eq!(ying.key, "ying");
        assert_eq!(ying.capabilities.light_device_id, 0);
        assert_eq!(ying.capabilities.light_effects, vec![1, 2, 4, 5]);
        assert_eq!(ying.capabilities.key_sequence_receiver, vec![0x03, 0x02, 0x01]);
        assert_eq!(ying.capabilities.receiver_key_device_id, 0);

        let sword_x = find_by_wired_pid(0xA879).unwrap();
        assert_eq!(sword_x.capabilities.key_sequence_receiver, vec![0x01, 0x02, 0x03]);
        assert_eq!(sword_x.capabilities.receiver_key_device_id, 1);

        let huan_m = find_by_wired_pid(0xA859).unwrap();
        assert_eq!(huan_m.capabilities.dpi_max, 50_000);
        assert_eq!(huan_m.ui_folder, "WLX_HUANM");
        assert_eq!(huan_m.capabilities.lod_values.len(), 11);
        assert_eq!(huan_m.capabilities.lod_values.first(), Some(&0.7));
        assert_eq!(huan_m.capabilities.lod_values.last(), Some(&1.7));
        assert_eq!(huan_m.capabilities.light_device_id, 2);
        assert!(huan_m.capabilities.receiver_state, "official 1.0.46 HUAN M has ScreenSetEnable=1");
    }

    #[test]
    fn transport_pid_classifies_wired_and_receiver_without_confusing_channels() {
        for model in all_models() {
            assert!(is_wired_transport_pid(model.pid_wired), "{} wired PID", model.key);
            assert!(is_receiver_transport_pid(model.pid_receiver_8k), "{} receiver PID", model.key);
            assert!(!is_receiver_transport_pid(model.pid_wired));
            assert!(!is_wired_transport_pid(model.pid_receiver_8k));
        }
        for unknown in [0, 0xFFFF, 0xA858] {
            assert!(!is_wired_transport_pid(unknown));
            assert!(!is_receiver_transport_pid(unknown));
        }
    }

    #[test]
    fn handshake_identity_resolves_all_models_and_disambiguates_shared_receivers() {
        for model in all_models() {
            let wired = resolve_transport_model(model.pid_wired, model.pid_wired).unwrap();
            assert_eq!((wired.0.key.as_str(), wired.1), (model.key.as_str(), TransportRole::Wired));
            let wireless = resolve_transport_model(model.pid_receiver_8k, model.pid_wired).unwrap();
            assert_eq!((wireless.0.key.as_str(), wireless.1), (model.key.as_str(), TransportRole::Receiver));
        }
        // Same A863 receiver, identity from the paired mouse selects the profile.
        assert_eq!(resolve_transport_model(0xA863, 0xA864).unwrap().0.key, "huan");
        assert_eq!(resolve_transport_model(0xA863, 0xA859).unwrap().0.key, "huan-m");
        // Mismatched channels and unknown identities never fall through to HUAN.
        assert_eq!(resolve_transport_model(0xA863, 0xA863), None);
        assert_eq!(resolve_transport_model(0xA864, 0xA875), None);
        assert_eq!(resolve_transport_model(0xA878, 0xA879).unwrap().0.key, "sword-x");
        assert_eq!(resolve_transport_model(0xA879, 0xA878), None);
        assert_eq!(resolve_transport_model(0xA857, 0xA857).unwrap().0.key, "beast-x-v2");
        assert_eq!(resolve_transport_model(0xA856, 0xA857).unwrap().0.key, "beast-x-v2");
        assert_eq!(resolve_transport_model(0xA856, 0xA856), None);
    }

    #[test]
    fn every_model_accepts_catalog_defaults_and_rejects_bad_limits() {
        for model in all_models() {
            let mut profile = defaults_validated(model, 1);
            assert!(validate_profile_for_model(model, &mut profile, "wired").is_ok());
        }
        let beast_x = find_by_key("beast-x").unwrap();
        let mut profile = defaults_validated(beast_x, 1);
        profile.dpi_stages[0].x = 26_050;
        profile.dpi_stages[0].y = 26_050;
        let err = validate_profile_for_model(beast_x, &mut profile, "wired").unwrap_err();
        assert!(err.contains("26000"));

        let mut profile = defaults_validated(beast_x, 1);
        profile.polling_rate = 8000;
        assert!(validate_profile_for_model(beast_x, &mut profile, "wired")
            .unwrap_err()
            .contains("不支持 8000 Hz"));
        assert!(validate_profile_for_model(beast_x, &mut profile, "receiver").is_ok());

        let mut profile = defaults_validated(beast_x, 1);
        profile.lod_mm = 0.7;
        assert!(validate_profile_for_model(beast_x, &mut profile, "wired")
            .unwrap_err()
            .contains("0.7 mm"));
    }

    #[test]
    fn v2_50000_dpi_passes_real_model_validation_while_other_models_keep_their_caps() {
        let v2 = find_by_key("beast-x-v2").unwrap();
        let mut profile = defaults_validated(v2, 1);
        profile.dpi_stages[0].x = 50_000;
        profile.dpi_stages[0].y = 50_000;
        assert_eq!(validate_profile_for_model(v2, &mut profile, "wired"), Ok(()));
        assert_eq!(profile.active_dpi_x, 50_000);

        let mut beyond = profile.clone();
        beyond.dpi_stages[0].x = 50_050;
        beyond.dpi_stages[0].y = 50_050;
        assert!(beyond.validate_and_normalize().is_err());

        let beast_x = find_by_key("beast-x").unwrap();
        let mut other = profile;
        let error = validate_profile_for_model(beast_x, &mut other, "wired").unwrap_err();
        assert!(error.contains("超过型号上限 26000"), "{error}");
    }

    #[test]
    fn dpi_step_validation_follows_model_capabilities() {
        let huan = find_by_key("huan").unwrap();
        let mut profile = defaults_validated(huan, 1);
        profile.dpi_stages[0].x = 49_999;
        profile.dpi_stages[0].y = 49_999;
        let error = validate_profile_for_model(huan, &mut profile, "wired").unwrap_err();
        assert!(error.contains("步进"), "{error}");

        // Scyrox V6S (PAWNext1-class sensor) advertises 100..=50000 in 1 DPI steps.
        let v6s = crate::scyrox::v6s_model_capabilities();
        assert_eq!((v6s.dpi_min, v6s.dpi_max, v6s.dpi_step), (100, 50_000, 1));
        assert!(profile.validate_and_normalize_with_dpi(v6s.dpi_min, v6s.dpi_step).is_ok());

        let mut below = defaults_validated(huan, 1);
        below.dpi_stages[0].x = 99;
        below.dpi_stages[0].y = 99;
        let error = below.validate_and_normalize_with_dpi(v6s.dpi_min, v6s.dpi_step).unwrap_err();
        assert!(error.contains("100"), "{error}");
    }

    #[test]
    fn v2_extension_settings_are_rejected_for_other_catalog_models() {
        let huan = find_by_key("huan").unwrap();
        let mut profile = defaults_validated(huan, 1);
        profile.beast_x_v2 = Some(crate::beast_x_v2::V2ProfileSettings::default());
        let error = validate_profile_for_model(huan, &mut profile, "wired").unwrap_err();
        assert!(error.contains("不支持写入 BEAST X V2 专属设置"), "{error}");
        let v2 = find_by_key("beast-x-v2").unwrap();
        let mut profile = defaults_validated(v2, 1);
        profile.beast_x_v2 = Some(crate::beast_x_v2::V2ProfileSettings::default());
        assert_eq!(validate_profile_for_model(v2, &mut profile, "wired"), Ok(()));
    }
}
