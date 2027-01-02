//! Scyrox V6S modern-channel (`395A`) protocol.
//!
//! The wire format and field mapping are derived from the publicly served
//! S-center 2.5 compatible client at `v1.0.58`, then checked against the
//! owner's V6S receiver. This module is independent of the WLMouse/HUAN
//! transport. Its hardware entry points deliberately expose only read-only
//! snapshot queries and a small allowlist of reversible scalar settings.

use hidapi::{HidApi, HidDevice};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use std::sync::{Mutex, MutexGuard};

pub const SCYROX_VID: u16 = 0x395a;
/// Stable provider/model namespace used by shared scenes when targeting V6S.
pub const V6S_MODEL_KEY: &str = "scyrox-v6s";

/// Conservative shared-catalog capability projection for V6S. Only functions
/// with protocol/hardware evidence are advertised; WLMouse-only lighting,
/// button remapping and receiver-LCD capabilities remain disabled.
pub fn v6s_model_capabilities() -> crate::catalog::ModelCapabilities {
    crate::catalog::ModelCapabilities {
        profile_count: 4,
        dpi_min: V6S_DPI_MIN,
        dpi_max: V6S_DPI_MAX,
        dpi_step: V6S_DPI_STEP,
        dpi_stages: 5,
        lod_values: vec![0.7, 0.8, 0.9, 1.0, 1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 1.7],
        polling_rates_wired: vec![125, 250, 500, 1000, 2000, 4000, 8000],
        // Both wired and receiver scalar writes are hardware-qualified.
        polling_rates_wireless: vec![125, 250, 500, 1000, 2000, 4000, 8000],
        light_device_id: 0,
        light_effects: Vec::new(),
        key_sequence_wired: Vec::new(),
        key_sequence_receiver: Vec::new(),
        receiver_key_device_id: 0,
        profile_names: false,
        dpi_stage_colors: false,
        dpi_indicator: false,
        button_remap: false,
        receiver_state: false,
    }
}

/// Project one verified V6S overview into the exact shared DeviceInfo type
/// consumed by WLHUB. This is provider data only: it grants no WLMouse write
/// route and performs no I/O.
pub fn v6s_device_info(overview: &V6sReadOnlyOverview) -> crate::models::DeviceInfo {
    let wired = matches!(overview.role, V6sConnectionRole::WiredMouse);
    crate::models::DeviceInfo {
        id: if wired { "scyrox-v6s-wired" } else { "scyrox-v6s-receiver" }.into(),
        model_key: V6S_MODEL_KEY.into(),
        model_name: "赛洛斯 V6S".into(),
        model_name_en: "Scyrox V6S".into(),
        display_name: "赛洛斯 V6S".into(),
        demo: false,
        support_level: "verified".into(),
        ui_folder: "scyrox-v6s".into(),
        capabilities: v6s_model_capabilities(),
        connected: true,
        sleeping: false,
        connection_label: if wired { "USB 有线直连" } else { "2.4GHz 无线接收器" }.into(),
        firmware: overview.firmware_version
            .map(|version| format!("{}.{}", version.major, version.minor))
            .unwrap_or_else(|| "未提供".into()),
        battery_percent: overview.mouse_card.battery_percent,
        charging: overview.mouse_card.charging.unwrap_or(false),
        active_profile: overview.snapshot.active_profile_index + 1,
        profile_count: 4,
        fallback: crate::models::TargetSpec::Keep,
        default_target: crate::models::TargetSpec::Keep,
        error: None,
        active_local_profile_id: None,
    }
}

/// Shared-list projection using the latest trusted overview for firmware and
/// battery metadata. Runtime identity/liveness/profile remain authoritative;
/// without a cached overview the detailed fields stay unknown.
pub fn v6s_device_info_from_runtime(
    view: &crate::models::DeviceRuntimeView,
    overview: Option<&V6sReadOnlyOverview>,
) -> crate::models::DeviceInfo {
    let wired = view.device_id == "scyrox-v6s-wired";
    crate::models::DeviceInfo {
        id: view.device_id.clone(),
        model_key: V6S_MODEL_KEY.into(), model_name: "赛洛斯 V6S".into(), model_name_en: "Scyrox V6S".into(),
        display_name: "赛洛斯 V6S".into(), demo: false, support_level: "verified".into(), ui_folder: "scyrox-v6s".into(),
        capabilities: v6s_model_capabilities(), connected: view.connected,
        sleeping: false, connection_label: if wired { "USB 有线直连" } else { "2.4GHz 无线接收器" }.into(),
        firmware: overview
            .and_then(|overview| overview.firmware_version)
            .map(|version| format!("{}.{}", version.major, version.minor))
            .unwrap_or_else(|| "—".into()),
        battery_percent: overview.and_then(|overview| overview.mouse_card.battery_percent),
        charging: overview
            .and_then(|overview| overview.mouse_card.charging)
            .unwrap_or(false),
        active_profile: view.active_profile.clamp(1, 4), profile_count: 4,
        fallback: crate::models::TargetSpec::Keep, default_target: crate::models::TargetSpec::Keep, error: view.error.clone(), active_local_profile_id: None,
    }
}
pub const V6S_WIRED_PID: u16 = 0x000b;
pub const V6S_RECEIVER_PID: u16 = 0x000c;
pub const V6S_CONFIG_USAGE_PAGE: u16 = 0xff00;
pub const V6S_CONFIG_USAGE: u16 = 0x0002;
pub const V6S_REPORT_ID: u8 = 8;
pub const V6S_REPORT_LEN: usize = 64;
pub const V6S_DPI_SLOTS: usize = 5;
/// PAWNext1/PAW3955-class sensor DPI table rules confirmed against S-Center
/// 2.5 `protocol.js` (`dpiPacket`, 100..=50000) and hardware readback.
pub const V6S_DPI_MIN: u16 = 100;
pub const V6S_DPI_MAX: u16 = 50_000;
pub const V6S_DPI_STEP: u16 = 1;

pub type Report = [u8; V6S_REPORT_LEN];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum V6sError {
    Transport(String),
    Timeout(String),
    DeviceRejected(u8),
    InvalidFrame(String),
    InvalidSnapshot(String),
    InvalidValue(String),
}

impl std::fmt::Display for V6sError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Transport(message) => write!(f, "HID transport error: {message}"),
            Self::Timeout(message) => write!(f, "device reply timeout: {message}"),
            Self::DeviceRejected(status) => write!(f, "device rejected request, status=0x{status:02X}"),
            Self::InvalidFrame(message) => write!(f, "invalid report: {message}"),
            Self::InvalidSnapshot(message) => write!(f, "invalid configuration stream: {message}"),
            Self::InvalidValue(message) => write!(f, "invalid setting value: {message}"),
        }
    }
}

impl std::error::Error for V6sError {}

pub fn report_checksum(frame: &Report) -> u8 {
    frame[..63]
        .iter()
        .fold(0u8, |sum, byte| sum.wrapping_add(*byte))
}

pub fn encode_report(kind: u8, index: u8, payload: &[u8]) -> Result<Report, V6sError> {
    encode_report_raw(kind, index, payload.len() as u8, payload)
}

fn encode_report_raw(kind: u8, index: u8, declared_len: u8, payload: &[u8]) -> Result<Report, V6sError> {
    if payload.len() > 58 {
        return Err(V6sError::InvalidFrame(format!(
            "payload has {} bytes, capacity is 58",
            payload.len()
        )));
    }
    let mut frame = [0u8; V6S_REPORT_LEN];
    frame[0] = V6S_REPORT_ID;
    frame[1] = kind;
    frame[2] = index;
    frame[3] = declared_len;
    frame[4..4 + payload.len()].copy_from_slice(payload);
    frame[63] = report_checksum(&frame);
    Ok(frame)
}

pub fn validate_report(bytes: &[u8]) -> Result<Report, V6sError> {
    if bytes.len() != V6S_REPORT_LEN {
        return Err(V6sError::InvalidFrame(format!(
            "expected 64 bytes including report ID, got {}",
            bytes.len()
        )));
    }
    let frame: Report = bytes
        .try_into()
        .map_err(|_| V6sError::InvalidFrame("report conversion failed".into()))?;
    if frame[0] != V6S_REPORT_ID {
        return Err(V6sError::InvalidFrame(format!(
            "expected report ID 8, got {}",
            frame[0]
        )));
    }
    if frame[63] != report_checksum(&frame) {
        return Err(V6sError::InvalidFrame(format!(
            "checksum mismatch: declared=0x{:02X}, computed=0x{:02X}",
            frame[63],
            report_checksum(&frame)
        )));
    }
    let declared = frame[3] as usize;
    if declared > 58 {
        return Err(V6sError::InvalidFrame(format!(
            "declared payload length {declared} exceeds 58"
        )));
    }
    Ok(frame)
}

pub fn encode_u16_le(value: u16) -> [u8; 2] {
    value.to_le_bytes()
}

pub fn encode_u32_le(value: u32) -> [u8; 4] {
    value.to_le_bytes()
}

fn le_u16(frame: &Report, offset: usize) -> u16 {
    u16::from_le_bytes([frame[offset], frame[offset + 1]])
}

fn le_u32(frame: &Report, offset: usize) -> u32 {
    u32::from_le_bytes([
        frame[offset],
        frame[offset + 1],
        frame[offset + 2],
        frame[offset + 3],
    ])
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum V6sButtonAction {
    Mouse { action: u8 },
    Keyboard { modifiers: u8, hid_key: u8 },
    Consumer { usage: u16 },
    Macro { mode: u8, count: u8, slot: u8 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct V6sButtonMapping { pub key: u8, #[serde(flatten)] pub action: V6sButtonAction }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V6sMacroEvent {
    pub code: u8,
    pub state: u8,
    pub delay: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct V6sMacro {
    pub name: String,
    pub created: bool,
    pub events: Vec<V6sMacroEvent>,
}

    fn default_macros() -> [V6sMacro; 4] {
    std::array::from_fn(|index| V6sMacro {
        name: format!("宏 {}", index + 1),
        created: false,
        events: Vec::new(),
    })
}

/// Read-only settings snapshot decoded from the V6S notification stream.
///
/// `dpi` is the effective direct table while `x`/`y` are the driver's cached
/// per-axis table. When `independent_xy` is false, do not present the cached
/// X/Y values as the active DPI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct V6sSnapshot {
    /// Active general-purpose configuration slot, zero-based (`0..=3`).
    pub active_profile_index: u8,
    pub active_dpi_level: u8,
    pub dpi_stage_count: u8,
    pub dpi_slots: u8,
    pub dpi: Vec<u16>,
    pub x: Vec<u16>,
    pub y: Vec<u16>,
    pub independent_xy: Vec<bool>,
    pub polling_rate_index: u8,
    pub lod_index: u8,
    pub performance_mode: u8,
    pub debounce_raw: u8,
    pub sleep_ms: u32,
    pub motion_sync: bool,
    pub angle_raw: i8,
    pub wheel_flag: bool,
    pub wheel_direction: u8,
    pub wheel_forward: u16,
    pub wheel_back: u16,
    pub ripple_control: Option<bool>,
    pub dynamic_dpi: bool,
    pub sampling_mode: bool,
    pub angle_snap: bool,
    /// Four macro positions belonging to the currently active profile slot.
    pub macros: [V6sMacro; 4],
    /// Explicit remaps reported by the active onboard profile. Missing keys use
    /// their hardware defaults; left click is never remapped by this driver.
    pub button_mappings: Vec<V6sButtonMapping>,
    pub report_types: Vec<u8>,
}

fn default_snapshot() -> V6sSnapshot {
    let values = [400u16, 800, 1600, 3200, 6400];
    V6sSnapshot {
        active_profile_index: 0,
        active_dpi_level: 1,
        dpi_stage_count: 5,
        dpi_slots: V6S_DPI_SLOTS as u8,
        dpi: values.to_vec(),
        x: values.to_vec(),
        y: values.to_vec(),
        independent_xy: vec![false; V6S_DPI_SLOTS],
        polling_rate_index: 3,
        lod_index: 1,
        performance_mode: 0,
        debounce_raw: 0,
        sleep_ms: 60_000,
        motion_sync: false,
        angle_raw: 0,
        wheel_flag: false,
        wheel_direction: 0,
        wheel_forward: 0,
        wheel_back: 0,
        ripple_control: None,
        dynamic_dpi: false,
        sampling_mode: false,
        angle_snap: false,
        macros: default_macros(),
        button_mappings: Vec::new(),
        report_types: Vec::new(),
    }
}

/// Decode and validate one complete configuration stream.
///
/// No device I/O here: the same function is used by the probe and offline
/// tests. Every frame must be checksum-valid, have status zero, start with a
/// nonempty type-1 profile packet and finish with a zero-length type-1 packet.
pub fn decode_snapshot_stream(reports: &[Report]) -> Result<V6sSnapshot, V6sError> {
    let mut snapshot = default_snapshot();
    let mut seen_first = false;
    let mut seen_end = false;
    for raw in reports {
        let frame = validate_report(raw)?;
        if frame[62] != 0 {
            return Err(V6sError::DeviceRejected(frame[62]));
        }
        let kind = frame[1];
        let len = frame[3] as usize;
        snapshot.report_types.push(kind);
        match kind {
            0x01 if len > 0 => {
                if len < 35 {
                    return Err(V6sError::InvalidSnapshot(format!(
                        "profile packet is only {len} bytes"
                    )));
                }
                let count = frame[7];
                if !(1..=V6S_DPI_SLOTS as u8).contains(&count) {
                    return Err(V6sError::InvalidSnapshot(format!(
                        "unsupported V6S DPI stage count {count}"
                    )));
                }
                if frame[4] > 3 {
                    return Err(V6sError::InvalidSnapshot(format!(
                        "active profile slot {} outside 0..=3",
                        frame[4]
                    )));
                }
                snapshot.active_profile_index = frame[4];
                snapshot.active_dpi_level = frame[6];
                snapshot.dpi_stage_count = count;
                snapshot.dpi_slots = V6S_DPI_SLOTS as u8;
                for index in 0..V6S_DPI_SLOTS {
                    snapshot.dpi[index] = le_u16(&frame, 8 + index * 2);
                }
                snapshot.polling_rate_index = frame[18];
                snapshot.lod_index = frame[23];
                snapshot.performance_mode = frame[24];
                snapshot.debounce_raw = frame[25];
                snapshot.sleep_ms = le_u32(&frame, 27);
                snapshot.motion_sync = frame[31] != 0;
                snapshot.angle_raw = frame[32] as i8;
                snapshot.wheel_flag = frame[33] != 0;
                snapshot.wheel_direction = frame[34];
                snapshot.wheel_forward = le_u16(&frame, 35);
                snapshot.wheel_back = le_u16(&frame, 37);
                // Five-slot V6S profiles may append the ripple flag at byte
                // 39 (payload offset 35, requiring len >= 36). Legacy 35-byte
                // packets end at byte 38 so byte 39 is outside the payload.
                snapshot.ripple_control = if len >= 36 && frame[39] <= 1 {
                    Some(frame[39] == 1)
                } else {
                    None
                };
                seen_first = true;
            }
            0x01 if len == 0 => {
                if !seen_first {
                    return Err(V6sError::InvalidSnapshot(
                        "terminator arrived before the profile packet".into(),
                    ));
                }
                seen_end = true;
                break;
            }
            0x01 => {
                return Err(V6sError::InvalidSnapshot(format!(
                    "unexpected type-1 payload length {len}"
                )))
            }
            0x0b => {
                if len < 6 || !(1..=5).contains(&frame[5]) || frame[4] >= frame[5] {
                    return Err(V6sError::InvalidSnapshot(
                        "invalid DPI capacity notification".into(),
                    ));
                }
                snapshot.active_dpi_level = frame[4];
                snapshot.dpi_stage_count = frame[5];
                for index in 0..V6S_DPI_SLOTS {
                    snapshot.dpi[index] = le_u16(&frame, 6 + index * 2);
                }
            }
            0x23 => {
                if len > V6S_DPI_SLOTS {
                    return Err(V6sError::InvalidSnapshot(format!(
                        "type-0x23 lists {len} stages for a five-slot device"
                    )));
                }
                for index in 0..len {
                    snapshot.x[index] = le_u16(&frame, 5 + index * 4);
                    snapshot.y[index] = le_u16(&frame, 7 + index * 4);
                }
            }
            0x25 => {
                if len > V6S_DPI_SLOTS {
                    return Err(V6sError::InvalidSnapshot(
                        "independent-XY list exceeds five slots".into(),
                    ));
                }
                for index in 0..len {
                    snapshot.independent_xy[index] = frame[4 + index] != 0;
                }
            }
            0x24 => snapshot.dynamic_dpi = frame[4] != 0,
            0x27 => snapshot.sampling_mode = frame[4] != 0,
            0x28 => snapshot.angle_snap = frame[4] != 0,
            0x3c => {
                snapshot.ripple_control = Some(match frame[4] {
                    0 => false,
                    1 => true,
                    value => {
                        return Err(V6sError::InvalidSnapshot(format!(
                            "ripple control value {value} is not boolean"
                        )))
                    }
                })
            }
            0x19 => {
                if len >= 1 && (6..=9).contains(&frame[4]) {
                    let slot = usize::from(frame[4] - 6);
                    // S-center declares the name byte count (excluding the
                    // slot byte) in frame[3]. Earlier WLHUB experiments
                    // declared name+1 and the device echoed that length too,
                    // leaving a zero terminator inside the slice; trim it so
                    // both the captured third-party format and old replies
                    // decode to the same name.
                    let name_bytes = &frame[5..5 + len.min(56)];
                    let end = name_bytes.iter().position(|byte| *byte == 0).unwrap_or(name_bytes.len());
                    let (decoded, _, _) = encoding_rs::GBK.decode(&name_bytes[..end]);
                    snapshot.macros[slot].created = !decoded.is_empty();
                    snapshot.macros[slot].name = decoded.into_owned();
                }
            }
            26..=29 => {
                let slot = usize::from(kind - 26);
                if len > 14 {
                    return Err(V6sError::InvalidSnapshot(format!(
                        "macro slot {slot} chunk declares {len} events, max is 14"
                    )));
                }
                for index in 0..len {
                    let offset = 4 + index * 4;
                    snapshot.macros[slot].events.push(V6sMacroEvent {
                        code: frame[offset],
                        state: frame[offset + 1],
                        delay: u16::from_be_bytes([frame[offset + 2], frame[offset + 3]]),
                    });
                }
                if len > 0 {
                    snapshot.macros[slot].created = true;
                }
            }
            6..=9 => {
                let stride = match kind { 9 => 2, 8 => 4, _ => 3 };
                if len > 6 { return Err(V6sError::InvalidSnapshot("button mapping entry count exceeds six".into())); }
                for index in 0..len {
                    let at = 4 + usize::from(index) * stride;
                    let (key, action) = match kind {
                        6 => (frame[at], V6sButtonAction::Keyboard { modifiers: frame[at + 1], hid_key: frame[at + 2] }),
                        7 => (frame[at], V6sButtonAction::Consumer { usage: u16::from_le_bytes([frame[at + 1], frame[at + 2]]) }),
                        8 => (frame[at + 2], V6sButtonAction::Macro { mode: frame[at], count: frame[at + 1], slot: frame[at + 3] }),
                        _ => (frame[at], V6sButtonAction::Mouse { action: frame[at + 1] }),
                    };
                    if key > 5 { return Err(V6sError::InvalidSnapshot(format!("button mapping key {key} outside 0..=5"))); }
                    if matches!(action, V6sButtonAction::Macro { ref slot, .. } if *slot > 3) {
                        return Err(V6sError::InvalidSnapshot("button mapping references macro outside 0..=3".into()));
                    }
                    snapshot.button_mappings.push(V6sButtonMapping { key, action });
                }
            }
            // Sensor curve and combination-key extensions stay outside V6S v1.
            _ => {}
        }
    }
    if !seen_first {
        return Err(V6sError::InvalidSnapshot(
            "stream contains no profile packet".into(),
        ));
    }
    if !seen_end {
        return Err(V6sError::InvalidSnapshot(
            "stream contains no terminating type-1 zero-length packet".into(),
        ));
    }
    if snapshot.angle_raw < -30 || snapshot.angle_raw > 30 {
        return Err(V6sError::InvalidSnapshot(format!(
            "angle value {} outside -30..=30",
            snapshot.angle_raw
        )));
    }
    for (slot, macro_slot) in snapshot.macros.iter().enumerate() {
        if macro_slot.events.len() > 64 {
            return Err(V6sError::InvalidSnapshot(format!(
                "macro slot {slot} has {} events, max is 64",
                macro_slot.events.len()
            )));
        }
        if macro_slot
            .events
            .iter()
            .any(|event| ![0, 1, 0xa0, 0xa1, 0xb0, 0xb1].contains(&event.state))
        {
            return Err(V6sError::InvalidSnapshot(format!(
                "macro slot {slot} contains an unsupported event state"
            )));
        }
    }
    for macro_slot in &mut snapshot.macros {
        // Some firmware revisions send an empty name record after the event
        // chunks, so an empty name must not erase the fact that events exist.
        macro_slot.created = !macro_slot.events.is_empty();
    }
    Ok(snapshot)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "field", content = "value", rename_all = "camelCase")]
pub enum V6sScalarSetting {
    PollingRateIndex(u8),
    LodIndex(u8),
    PerformanceMode(u8),
    #[serde(rename = "debounceRaw")]
    Debounce(u8),
    SleepMs(u32),
    MotionSync(bool),
    AngleDegrees(i8),
    DynamicDpi(bool),
    SamplingMode(bool),
    AngleSnap(bool),
}

impl V6sScalarSetting {
    /// Settings that have completed an actual reversible hardware test and
    /// independent readback. The editable product UI is gated by this list.
    pub fn ui_enabled(self) -> bool {
        self.verified_on(V6S_WIRED_PID)
    }

    /// Hardware qualification is per transport role. The complete reversible
    /// scalar matrix has passed independently on both the wired mouse and the
    /// wireless receiver, so both roles expose the same qualified fields.
    pub fn verified_on(self, pid: u16) -> bool {
        match pid {
            V6S_WIRED_PID | V6S_RECEIVER_PID => true,
            _ => false,
        }
    }

    pub fn matches_snapshot(self, snapshot: &V6sSnapshot) -> bool {
        match self {
            Self::PollingRateIndex(value) => snapshot.polling_rate_index == value,
            Self::LodIndex(value) => snapshot.lod_index == value,
            Self::PerformanceMode(value) => snapshot.performance_mode == value,
            Self::Debounce(value) => snapshot.debounce_raw == value,
            Self::SleepMs(value) => snapshot.sleep_ms == value,
            Self::MotionSync(value) => snapshot.motion_sync == value,
            Self::AngleDegrees(value) => snapshot.angle_raw == value,
            Self::DynamicDpi(value) => snapshot.dynamic_dpi == value,
            Self::SamplingMode(value) => snapshot.sampling_mode == value,
            Self::AngleSnap(value) => snapshot.angle_snap == value,
        }
    }

    pub fn with_current_value(self, snapshot: &V6sSnapshot) -> Self {
        match self {
            Self::PollingRateIndex(_) => Self::PollingRateIndex(snapshot.polling_rate_index),
            Self::LodIndex(_) => Self::LodIndex(snapshot.lod_index),
            Self::PerformanceMode(_) => Self::PerformanceMode(snapshot.performance_mode),
            Self::Debounce(_) => Self::Debounce(snapshot.debounce_raw),
            Self::SleepMs(_) => Self::SleepMs(snapshot.sleep_ms),
            Self::MotionSync(_) => Self::MotionSync(snapshot.motion_sync),
            Self::AngleDegrees(_) => Self::AngleDegrees(snapshot.angle_raw),
            Self::DynamicDpi(_) => Self::DynamicDpi(snapshot.dynamic_dpi),
            Self::SamplingMode(_) => Self::SamplingMode(snapshot.sampling_mode),
            Self::AngleSnap(_) => Self::AngleSnap(snapshot.angle_snap),
        }
    }

    pub fn apply_to(self, snapshot: &mut V6sSnapshot) {
        match self {
            Self::PollingRateIndex(value) => snapshot.polling_rate_index = value,
            Self::LodIndex(value) => snapshot.lod_index = value,
            Self::PerformanceMode(value) => snapshot.performance_mode = value,
            Self::Debounce(value) => snapshot.debounce_raw = value,
            Self::SleepMs(value) => snapshot.sleep_ms = value,
            Self::MotionSync(value) => snapshot.motion_sync = value,
            Self::AngleDegrees(value) => snapshot.angle_raw = value,
            Self::DynamicDpi(value) => snapshot.dynamic_dpi = value,
            Self::SamplingMode(value) => snapshot.sampling_mode = value,
            Self::AngleSnap(value) => snapshot.angle_snap = value,
        }
    }

    pub fn field_name(self) -> &'static str {
        match self {
            Self::PollingRateIndex(_) => "pollingRateIndex",
            Self::LodIndex(_) => "lodIndex",
            Self::PerformanceMode(_) => "performanceMode",
            Self::Debounce(_) => "debounceRaw",
            Self::SleepMs(_) => "sleepMs",
            Self::MotionSync(_) => "motionSync",
            Self::AngleDegrees(_) => "angleDegrees",
            Self::DynamicDpi(_) => "dynamicDpi",
            Self::SamplingMode(_) => "samplingMode",
            Self::AngleSnap(_) => "angleSnap",
        }
    }

    /// Encode one reversible scalar setting. No macro, key-mapping, pairing,
    /// firmware, or receiver-image commands are exposed here.
    pub fn encode(self) -> Result<Report, V6sError> {
        match self {
            Self::PollingRateIndex(value) if value <= 6 => encode_report(12, 0, &[value]),
            // V6S encodes LOD as raw index 0..=10 for 0.7..=1.7 mm in
            // 0.1 mm steps (official S-center: 0.7 + lod / 10).
            Self::LodIndex(value) if value <= 10 => encode_report(17, 0, &[value]),
            // Raw firmware states 0/1/2. Official S-center treats any
            // nonzero value as competitive mode enabled and writes 0 or 1.
            Self::PerformanceMode(value) if value <= 2 => encode_report(18, 0, &[value]),
            Self::Debounce(value) if value <= 30 => encode_report(19, 0, &[value, 0]),
            Self::SleepMs(value) if (1_000..=86_400_000).contains(&value) => {
                encode_report(21, 0, &encode_u32_le(value))
            }
            Self::MotionSync(value) => encode_report(22, 0, &[u8::from(value)]),
            Self::AngleDegrees(value) if (-30..=30).contains(&value) => {
                encode_report(23, 0, &[value as u8])
            }
            Self::DynamicDpi(value) => encode_report(36, 0, &[u8::from(value)]),
            Self::SamplingMode(value) => encode_report(39, 0, &[u8::from(value)]),
            Self::AngleSnap(value) => encode_report(40, 0, &[u8::from(value)]),
            other => Err(V6sError::InvalidValue(format!("{other:?}"))),
        }
    }

    pub fn command_type(self) -> u8 {
        match self {
            Self::PollingRateIndex(_) => 12,
            Self::LodIndex(_) => 17,
            Self::PerformanceMode(_) => 18,
            Self::Debounce(_) => 19,
            Self::SleepMs(_) => 21,
            Self::MotionSync(_) => 22,
            Self::AngleDegrees(_) => 23,
            Self::DynamicDpi(_) => 36,
            Self::SamplingMode(_) => 39,
            Self::AngleSnap(_) => 40,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct V6sReceiverVersion {
    pub major: u16,
    pub minor: u16,
}

impl std::fmt::Display for V6sReceiverVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

fn parse_major_version(frame: &Report) -> Result<u16, V6sError> {
    let frame = validate_report(frame)?;
    if frame[1] != 0x18 || frame[62] != 0 || frame[2] != 0 {
        return Err(V6sError::InvalidSnapshot("invalid receiver major version reply".into()));
    }
    let value = le_u16(&frame, 4);
    if frame[3] == 0 && value == 0 {
        return Err(V6sError::InvalidSnapshot("empty receiver major version reply".into()));
    }
    Ok(value)
}

fn parse_minor_version(frame: &Report) -> Result<u16, V6sError> {
    let frame = validate_report(frame)?;
    if frame[1] != 0x21 || frame[62] != 0 || !(frame[2] == 0 || frame[2] == 2) {
        return Err(V6sError::InvalidSnapshot("invalid receiver minor version reply".into()));
    }
    // Current CH564 replies put high/low at bytes 3/4; legacy replies use LE
    // at 4/5. The compatible client selects the first only for index 2 and a
    // non-zero high byte.
    let value = if frame[2] == 2 && frame[3] != 0 {
        u16::from(frame[3]) << 8 | u16::from(frame[4])
    } else {
        le_u16(&frame, 4)
    };
    if frame[2] == 0 && frame[3] == 0 && value == 0 {
        return Err(V6sError::InvalidSnapshot("empty receiver minor version reply".into()));
    }
    Ok(value)
}

pub fn parse_receiver_version(major_reply: &Report, minor_reply: &Report) -> Result<V6sReceiverVersion, V6sError> {
    Ok(V6sReceiverVersion {
        major: parse_major_version(major_reply)?,
        minor: parse_minor_version(minor_reply)?,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct V6sMouseCard {
    pub mouse_connected: bool,
    pub battery_percent: Option<u8>,
    pub charging: Option<bool>,
    pub body_color_index: u8,
    pub mouse_vid: Option<u16>,
    pub mouse_pid: Option<u16>,
    pub mouse_version: Option<V6sReceiverVersion>,
}

pub fn parse_mouse_card(frame: &Report) -> Result<V6sMouseCard, V6sError> {
    let frame = validate_report(frame)?;
    if frame[1] != 0x2e || frame[62] != 0 {
        return Err(V6sError::InvalidSnapshot("invalid mouse card reply".into()));
    }
    let major = le_u16(&frame, 7);
    let minor = le_u16(&frame, 9);
    Ok(V6sMouseCard {
        mouse_connected: frame[6] == 1,
        battery_percent: (frame[4] <= 100).then_some(frame[4]),
        charging: match frame[5] {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        },
        body_color_index: frame[11],
        mouse_vid: (le_u16(&frame, 12) != 0).then(|| le_u16(&frame, 12)),
        mouse_pid: (le_u16(&frame, 14) != 0).then(|| le_u16(&frame, 14)),
        mouse_version: (major != 0 || minor != 0).then_some(V6sReceiverVersion { major, minor }),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum V6sConnectionRole {
    WiredMouse,
    Receiver,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct V6sReadOnlyOverview {
    pub role: V6sConnectionRole,
    pub product_id: String,
    pub interface_number: i32,
    /// Unified role-appropriate firmware version for lightweight display.
    pub firmware_version: Option<V6sReceiverVersion>,
    /// Receiver USB firmware, read with 0x18/0x21 on the receiver endpoint.
    /// This is deliberately absent for a directly attached wired mouse.
    pub receiver_version: Option<V6sReceiverVersion>,
    /// Mouse firmware advertised by the mouse card reply.
    pub mouse_version: Option<V6sReceiverVersion>,
    pub mouse_card: V6sMouseCard,
    pub snapshot: V6sSnapshot,
    pub editable_fields: Vec<&'static str>,
}

/// Minimal V6S HID transport. Only this file talks to the Scyrox interface.
pub struct V6sLink {
    device: HidDevice,
    pub product_id: u16,
    pub interface_number: i32,
}

impl V6sLink {
    /// Open the vendor configuration collection. If both wired and wireless
    /// are attached, the caller must explicitly select one PID.
    pub fn open(pid_filter: Option<u16>) -> Result<Self, V6sError> {
        let api = HidApi::new().map_err(|error| V6sError::Transport(error.to_string()))?;
        let mut candidates: Vec<_> = api
            .device_list()
            .filter(|info| {
                info.vendor_id() == SCYROX_VID
                    && matches!(info.product_id(), V6S_WIRED_PID | V6S_RECEIVER_PID)
                    && pid_filter.is_none_or(|pid| info.product_id() == pid)
                    && info.usage_page() == V6S_CONFIG_USAGE_PAGE
                    && info.usage() == V6S_CONFIG_USAGE
            })
            .collect();
        if pid_filter.is_none() && candidates.len() > 1 {
            // A directly attached wired mouse is the least ambiguous source.
            // Wireless remains selectable explicitly and is the only target
            // accepted by the reversible lab.
            candidates.retain(|info| info.product_id() == V6S_WIRED_PID);
        }
        if candidates.len() != 1 {
            return Err(V6sError::Transport(format!(
                "expected one V6S configuration interface, found {}",
                candidates.len()
            )));
        }
        let info = candidates[0];
        let device = info
            .open_device(&api)
            .map_err(|error| V6sError::Transport(error.to_string()))?;
        Ok(Self {
            device,
            product_id: info.product_id(),
            interface_number: info.interface_number(),
        })
    }

    fn read_frame(&self, deadline: Instant) -> Result<Option<Report>, V6sError> {
        let mut buf = [0u8; V6S_REPORT_LEN + 1];
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(None);
            }
            let wait = remaining.as_millis().clamp(1, 500) as i32;
            let read = self
                .device
                .read_timeout(&mut buf, wait)
                .map_err(|error| V6sError::Transport(error.to_string()))?;
            if read == 0 {
                continue;
            }
            if read == V6S_REPORT_LEN {
                if let Ok(frame) = validate_report(&buf[..read]) {
                    return Ok(Some(frame));
                }
            } else if read == V6S_REPORT_LEN + 1 && buf[0] == V6S_REPORT_ID {
                if let Ok(frame) = validate_report(&buf[1..read]) {
                    return Ok(Some(frame));
                }
            }
        }
    }

    fn send_and_collect(&self, request: &Report, expected_type: u8, timeout: Duration) -> Result<Vec<Report>, V6sError> {
        self.device
            .write(request)
            .map_err(|error| V6sError::Transport(error.to_string()))?;
        let deadline = Instant::now() + timeout;
        loop {
            let Some(frame) = self.read_frame(deadline)? else {
                return Err(V6sError::Timeout(format!(
                    "no type-0x{expected_type:02X} reply within {}ms",
                    timeout.as_millis()
                )));
            };
            if frame[1] != expected_type {
                continue;
            }
            if frame[62] != 0 {
                return Err(V6sError::DeviceRejected(frame[62]));
            }
            return Ok(vec![frame]);
        }
    }

    pub fn sync(&self) -> Result<(V6sSnapshot, Vec<Report>), V6sError> {
        let request = encode_report(0x01, 0, &[])?;
        self.device
            .write(&request)
            .map_err(|error| V6sError::Transport(error.to_string()))?;
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut reports = Vec::new();
        loop {
            let Some(frame) = self.read_frame(deadline)? else {
                return Err(V6sError::Timeout(format!(
                    "configuration stream stopped after {} reports",
                    reports.len()
                )));
            };
            if frame[62] != 0 {
                return Err(V6sError::DeviceRejected(frame[62]));
            }
            let terminal = frame[1] == 0x01 && frame[3] == 0;
            reports.push(frame);
            if terminal {
                break;
            }
            if reports.len() >= 256 {
                return Err(V6sError::InvalidFrame("configuration stream exceeded 256 reports".into()));
            }
        }
        let snapshot = decode_snapshot_stream(&reports)?;
        Ok((snapshot, reports))
    }

    pub fn read_receiver_version(&self) -> Result<V6sReceiverVersion, V6sError> {
        let major = self
            .send_and_collect(&encode_report(0x18, 0, &[])?, 0x18, Duration::from_secs(3))?
            .remove(0);
        let minor = self
            .send_and_collect(&encode_report(0x21, 0, &[])?, 0x21, Duration::from_secs(3))?
            .remove(0);
        parse_receiver_version(&major, &minor)
    }

    pub fn read_mouse_card(&self) -> Result<V6sMouseCard, V6sError> {
        let reply = self
            .send_and_collect(&encode_report(0x2e, 0, &[])?, 0x2e, Duration::from_secs(3))?
            .remove(0);
        parse_mouse_card(&reply)
    }

    /// Send only one allowlisted scalar setting and wait for its own reply.
    /// Callers must sync before and after and restore the original value.
    pub fn write_scalar(&self, setting: V6sScalarSetting) -> Result<Report, V6sError> {
        let request = setting.encode()?;
        let replies = self.send_and_collect(&request, setting.command_type(), Duration::from_secs(3))?;
        Ok(replies[0])
    }

    /// type9 mouse-action remap; declared protocol length is one entry even
    /// though two payload bytes follow the header.
    pub fn write_mouse_mapping(&self, key: u8, action: u8) -> Result<Report, V6sError> {
        if !(1..=5).contains(&key) || action > 12 {
            return Err(V6sError::InvalidValue("mouse remap requires key 1..=5 and action 0..=12".into()));
        }
        let request = encode_report_raw(9, 0, 1, &[key, action])?;
        Ok(self.send_and_collect(&request, 9, Duration::from_secs(3))?.remove(0))
    }
    pub fn write_button_action(&self, key: u8, action: &V6sButtonAction) -> Result<Report, V6sError> {
        if !(1..=5).contains(&key) { return Err(V6sError::InvalidValue("remappable key must be 1..=5".into())); }
        let (kind, payload) = match action {
            V6sButtonAction::Mouse { action } if *action <= 12 => (9, vec![key, *action]),
            V6sButtonAction::Keyboard { modifiers, hid_key } if *modifiers <= 15 && *hid_key > 0 => (6, vec![key, *modifiers, *hid_key]),
            V6sButtonAction::Consumer { usage } => (7, vec![key, (*usage & 255) as u8, (*usage >> 8) as u8]),
            V6sButtonAction::Macro { mode, count, slot } if (1..=4).contains(mode) && *count >= 1 && *slot <= 3 => (8, vec![*mode, *count, key, *slot]),
            _ => return Err(V6sError::InvalidValue("unsupported button action encoding".into())),
        };
        let request = encode_report_raw(kind, 0, 1, &payload)?;
        Ok(self.send_and_collect(&request, kind, Duration::from_secs(3))?.remove(0))
    }
    pub fn write_dpi_table(&self, snapshot: &V6sSnapshot) -> Result<Report, V6sError> {
        if snapshot.dpi.len() != V6S_DPI_SLOTS { return Err(V6sError::InvalidValue("five DPI entries required".into())); }
        if snapshot.dpi_stage_count == 0
            || usize::from(snapshot.dpi_stage_count) > V6S_DPI_SLOTS
            || snapshot.active_dpi_level >= snapshot.dpi_stage_count
        {
            return Err(V6sError::InvalidValue("invalid DPI stage count or active level".into()));
        }
        let mut payload = vec![snapshot.active_dpi_level, snapshot.dpi_stage_count];
        for value in &snapshot.dpi { payload.extend_from_slice(&value.to_le_bytes()); }
        let request = encode_report_raw(10, 0, payload.len() as u8, &payload)?;
        Ok(self.send_and_collect(&request, 10, Duration::from_secs(3))?.remove(0))
    }

    /// Encode one macro definition without performing I/O. The same pure
    /// encoder feeds the hardware writer and the direct-capture frame tests.
    pub fn encode_macro_definition(
        slot: usize,
        name: &str,
        events: &[V6sMacroEvent],
    ) -> Result<Vec<Report>, V6sError> {
        if slot > 3 || events.is_empty() || events.len() > 64 {
            return Err(V6sError::InvalidValue("macro slot 0..=3 with 1..=64 events required".into()));
        }
        if events.iter().any(|event| ![0, 1, 0xa0, 0xa1, 0xb0, 0xb1].contains(&event.state)) {
            return Err(V6sError::InvalidValue("unsupported macro event state".into()));
        }
        if name.contains('\0') {
            return Err(V6sError::InvalidValue("macro name must not contain NUL bytes".into()));
        }
        let (encoded_name, _, had_errors) = encoding_rs::GBK.encode(name);
        if had_errors || encoded_name.len() > 56 || encoded_name.contains(&0) {
            return Err(V6sError::InvalidValue("macro name must encode to at most 56 GBK bytes".into()));
        }
        let mut payload = Vec::with_capacity(1 + encoded_name.len());
        payload.push(slot as u8 + 6);
        payload.extend_from_slice(&encoded_name);
        // Third-party S-center declares only the GBK name byte count here,
        // not the total payload length: type25, index0, len=name.len().
        let mut requests = vec![encode_report_raw(25, 0, encoded_name.len() as u8, &payload)?];
        let chunk_count = events.len().div_ceil(14);
        for (chunk_index, chunk) in events.chunks(14).enumerate() {
            let mut data = Vec::with_capacity(chunk.len() * 4);
            for event in chunk {
                data.extend_from_slice(&[event.code, event.state]);
                data.extend_from_slice(&event.delay.to_be_bytes());
            }
            let kind = 26 + slot as u8;
            let chunk_sequence = (chunk_count - 1 - chunk_index) as u8;
            requests.push(encode_report_raw(kind, chunk_sequence, chunk.len() as u8, &data)?);
        }
        Ok(requests)
    }

    /// Low-level hardware research primitive for one macro position in the
    /// currently selected profile. Product writes must use a backed-up,
    /// independently read-back transaction instead of calling this directly.
    pub fn write_macro_definition(
        &self,
        slot: usize,
        name: &str,
        events: &[V6sMacroEvent],
    ) -> Result<Vec<Report>, V6sError> {
        let requests = Self::encode_macro_definition(slot, name, events)?;
        let mut replies = Vec::with_capacity(requests.len());
        for request in requests {
            replies.push(
                self.send_and_collect(&request, request[1], Duration::from_secs(3))?
                    .remove(0),
            );
        }
        Ok(replies)
    }

    /// Delete one macro definition in the active profile (compatible driver's
    /// type-8 mode 4 action). This may also clear key bindings to that macro,
    /// which is why product integration must snapshot mappings before use.
    pub fn delete_macro_definition(&self, slot: usize) -> Result<Report, V6sError> {
        if slot > 3 {
            return Err(V6sError::InvalidValue("macro slot outside 0..=3".into()));
        }
        let request = encode_report_raw(8, 0, 1, &[4, 1, 255, slot as u8])?;
        Ok(self.send_and_collect(&request, 8, Duration::from_secs(3))?.remove(0))
    }

    /// Select one of the four general-purpose onboard profile slots. This does
    /// not change the stored values; read back with `sync` to obtain that
    /// slot's settings and its four macro positions.
    pub fn select_profile(&self, slot: u8) -> Result<Report, V6sError> {
        if slot > 3 {
            return Err(V6sError::InvalidValue(format!("profile slot {slot} outside 0..=3")));
        }
        let request = encode_report(30, 0, &[slot])?;
        let reply = self
            .send_and_collect(&request, 30, Duration::from_secs(3))?
            .remove(0);
        if reply[3] < 1 || reply[4] != slot {
            return Err(V6sError::InvalidSnapshot(format!(
                "profile selection acknowledgement did not confirm slot {slot}"
            )));
        }
        Ok(reply)
    }

    /// Read-only overview appropriate for the actual enumerated role. A wired
    /// mouse has no receiver firmware slot; its version comes from the mouse
    /// card reply, while receiver firmware is queried only on PID 000C.
    pub fn read_overview(&self) -> Result<V6sReadOnlyOverview, V6sError> {
        let (snapshot, _) = self.sync()?;
        let mouse_card = self.read_mouse_card()?;
        match self.product_id {
            V6S_WIRED_PID => {
                let mouse_version = mouse_card.mouse_version;
                Ok(V6sReadOnlyOverview {
                    role: V6sConnectionRole::WiredMouse,
                    product_id: format!("395A:{:04X}", self.product_id),
                    interface_number: self.interface_number,
                    firmware_version: mouse_version,
                    receiver_version: None,
                    mouse_version,
                    mouse_card,
                    snapshot,
                    editable_fields: vec![
                        "pollingRateIndex",
                        "motionSync",
                        "lodIndex",
                        "performanceMode",
                        "debounceRaw",
                        "sleepMs",
                        "angleDegrees",
                        "dynamicDpi",
                        "samplingMode",
                        "angleSnap",
                    ],
                })
            }
            V6S_RECEIVER_PID => {
                let receiver_version = self.read_receiver_version()?;
                Ok(V6sReadOnlyOverview {
                    role: V6sConnectionRole::Receiver,
                    product_id: format!("395A:{:04X}", self.product_id),
                    interface_number: self.interface_number,
                    firmware_version: Some(receiver_version),
                    receiver_version: Some(receiver_version),
                    mouse_version: mouse_card.mouse_version,
                    mouse_card,
                    snapshot,
                    editable_fields: vec![
                        "pollingRateIndex",
                        "motionSync",
                        "lodIndex",
                        "performanceMode",
                        "debounceRaw",
                        "sleepMs",
                        "angleDegrees",
                        "dynamicDpi",
                        "samplingMode",
                        "angleSnap",
                    ],
                })
            }
            other => Err(V6sError::InvalidSnapshot(format!(
                "unsupported V6S configuration PID 0x{other:04X}"
            ))),
        }
    }
}

/// Read-only product integration entry point. Returns `None` when no V6S
/// configuration collection is attached; never sends a write report.
pub fn read_v6s_overview(pid_filter: Option<u16>) -> Result<Option<V6sReadOnlyOverview>, V6sError> {
    let _guard = lock_v6s_hid();
    let api = HidApi::new().map_err(|error| V6sError::Transport(error.to_string()))?;
    let present = api.device_list().any(|info| {
        info.vendor_id() == SCYROX_VID
            && matches!(info.product_id(), V6S_WIRED_PID | V6S_RECEIVER_PID)
            && pid_filter.is_none_or(|pid| info.product_id() == pid)
            && info.usage_page() == V6S_CONFIG_USAGE_PAGE
            && info.usage() == V6S_CONFIG_USAGE
    });
    if !present {
        return Ok(None);
    }
    let link = V6sLink::open(pid_filter)?;
    link.read_overview().map(Some)
}

static V6S_HID_IO: Mutex<()> = Mutex::new(());

fn lock_v6s_hid() -> MutexGuard<'static, ()> {
    V6S_HID_IO.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn normalized_snapshot(snapshot: &V6sSnapshot) -> V6sSnapshot {
    let mut normalized = snapshot.clone();
    // Unsolicited notification ordering is diagnostic metadata, not settings.
    normalized.report_types.clear();
    // Mapping notifications are keyed by physical button; firmware may append
    // an updated key at the end or return entries in physical order.
    normalized.button_mappings.sort_by_key(|entry| entry.key);
    normalized
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct V6sWriteOutcome {
    pub success: bool,
    pub changed: bool,
    pub target_verified: bool,
    /// Present only when the requested update failed. `true` means an
    /// independent full sync confirmed the original snapshot was restored.
    pub restored_on_failure: Option<bool>,
    pub message: String,
    pub overview: Option<V6sReadOnlyOverview>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct V6sProfileBank {
    /// Physically active onboard slot when the bank was read; restored at end.
    pub active_profile_index: u8,
    /// Four independently stored general-purpose profiles, in device order.
    pub slots: Vec<V6sSnapshot>,
}

fn outcome_overview(link: &V6sLink, baseline: &V6sReadOnlyOverview, snapshot: V6sSnapshot) -> V6sReadOnlyOverview {
    let mut overview = baseline.clone();
    overview.snapshot = snapshot;
    if let Ok(card) = link.read_mouse_card() {
        overview.mouse_version = card.mouse_version;
        overview.mouse_card = card;
        if overview.role == V6sConnectionRole::WiredMouse {
            overview.firmware_version = overview.mouse_version;
        }
    }
    overview
}

/// Apply one explicitly allowlisted V6S scalar to a selected physical role.
///
/// UI availability is checked by the command boundary (`ui_enabled`). The
/// lower-level function is also used by the hardware matrix to qualify new
/// settings. A successful result means the target echoed status zero, a fresh
/// full sync observed exactly the requested settings change, and no unrelated
/// field changed. A failed verification always attempts to write and confirm
/// the original value.
pub fn apply_v6s_scalar(pid: u16, setting: V6sScalarSetting) -> Result<V6sWriteOutcome, V6sError> {
    if !matches!(pid, V6S_WIRED_PID | V6S_RECEIVER_PID) {
        return Err(V6sError::InvalidValue(format!("unsupported V6S PID 0x{pid:04X}")));
    }
    // Validate before opening or writing anything.
    setting.encode()?;
    let _guard = lock_v6s_hid();
    let link = V6sLink::open(Some(pid))?;
    let baseline = link.read_overview()?;
    let original = setting.with_current_value(&baseline.snapshot);
    if setting.matches_snapshot(&baseline.snapshot) {
        return Ok(V6sWriteOutcome {
            success: true,
            changed: false,
            target_verified: true,
            restored_on_failure: None,
            message: format!("{} already matches requested value; no write sent", setting.field_name()),
            overview: Some(baseline),
        });
    }

    let mut expected = baseline.snapshot.clone();
    setting.apply_to(&mut expected);
    let expected = normalized_snapshot(&expected);
    let mut reason: Option<String> = None;
    let mut after_snapshot: Option<V6sSnapshot> = None;
    match link.write_scalar(setting) {
        Ok(_) => {
            std::thread::sleep(Duration::from_millis(250));
            match link.sync() {
                Ok((snapshot, _)) => {
                    if normalized_snapshot(&snapshot) == expected {
                        after_snapshot = Some(snapshot);
                    } else {
                        reason = Some(format!(
                            "{} readback did not match the single-field change",
                            setting.field_name()
                        ));
                    }
                }
                Err(error) => reason = Some(format!("post-write sync failed: {error}")),
            }
        }
        Err(error) => reason = Some(format!("write failed: {error}")),
    }
    if let (Some(snapshot), None) = (after_snapshot, reason.clone()) {
        return Ok(V6sWriteOutcome {
            success: true,
            changed: true,
            target_verified: true,
            restored_on_failure: None,
            message: format!("{} updated and verified by independent readback", setting.field_name()),
            overview: Some(outcome_overview(&link, &baseline, snapshot)),
        });
    }

    // A write was attempted, so restore the original setting even when the
    // acknowledgement or first verification failed.
    std::thread::sleep(Duration::from_millis(150));
    let restore_check = link.write_scalar(original).and_then(|_| {
        std::thread::sleep(Duration::from_millis(250));
        link.sync().map(|(snapshot, _)| {
            normalized_snapshot(&snapshot) == normalized_snapshot(&baseline.snapshot)
        })
    });
    let (restored, restore_detail) = match restore_check {
        Ok(true) => (true, String::new()),
        Ok(false) => (false, "; recovery readback still differs from baseline".to_string()),
        Err(error) => (false, format!("; recovery write/read failed: {error}")),
    };
    let detail = reason.unwrap_or_else(|| "verification failed".into());
    Ok(V6sWriteOutcome {
        success: false,
        changed: false,
        target_verified: false,
        restored_on_failure: Some(restored),
        message: format!("{} update failed: {detail}{restore_detail}", setting.field_name()),
        overview: None,
    })
}

/// Transactional mouse-button remap for the currently active V6S profile.
/// Only mouse-action originals are eligible for this first write scope. The
/// target and restore are both judged by a fresh complete configuration sync.
pub fn apply_v6s_mouse_mapping(pid: u16, key: u8, action: u8) -> Result<V6sWriteOutcome, V6sError> {
    if !matches!(pid, V6S_WIRED_PID | V6S_RECEIVER_PID) { return Err(V6sError::InvalidValue("unsupported V6S PID".into())); }
    if !(1..=5).contains(&key) || action > 12 { return Err(V6sError::InvalidValue("mouse remap requires key 1..=5 and action 0..=12".into())); }
    let _guard = lock_v6s_hid();
    let link = V6sLink::open(Some(pid))?;
    let baseline = link.read_overview()?;
    let old_entry = baseline.snapshot.button_mappings.iter().find(|entry| entry.key == key);
    let original = match old_entry.map(|entry| entry.action.clone()) {
        Some(V6sButtonAction::Mouse { action }) => action,
        Some(_) => return Err(V6sError::InvalidValue("this mapping is keyboard/media/macro; mouse-only transaction declines it".into())),
        None => return Err(V6sError::InvalidValue("no explicit mouse mapping for requested key".into())),
    };
    if original == action { return Ok(V6sWriteOutcome { success: true, changed: false, target_verified: true, restored_on_failure: None, message: "mouse action already matches; no write sent".into(), overview: Some(baseline) }); }
    let mut expected = baseline.snapshot.clone();
    for entry in &mut expected.button_mappings { if entry.key == key { entry.action = V6sButtonAction::Mouse { action }; } }
    let mut verified = None;
    let mut reason = None;
    match link.write_mouse_mapping(key, action) {
        Ok(_) => { std::thread::sleep(Duration::from_millis(250)); match link.sync() {
            Ok((snapshot, _)) if normalized_snapshot(&snapshot) == normalized_snapshot(&expected) => verified = Some(snapshot),
            Ok(_) => reason = Some("readback differs from single mouse binding change".into()),
            Err(error) => reason = Some(format!("post-write sync failed: {error}")),
        }},
        Err(error) => reason = Some(format!("write failed: {error}")),
    }
    if let Some(snapshot) = verified { return Ok(V6sWriteOutcome { success: true, changed: true, target_verified: true, restored_on_failure: None, message: format!("button {key} remapped to mouse action {action} and verified"), overview: Some(outcome_overview(&link, &baseline, snapshot)) }); }
    std::thread::sleep(Duration::from_millis(150));
    let restore = link.write_mouse_mapping(key, original).and_then(|_| { std::thread::sleep(Duration::from_millis(250)); link.sync().map(|(snapshot, _)| normalized_snapshot(&snapshot) == normalized_snapshot(&baseline.snapshot)) });
    let (restored, detail) = match restore { Ok(true) => (true, String::new()), Ok(false) => (false, "; restore readback differs".into()), Err(error) => (false, format!("; restore failed: {error}")) };
    Ok(V6sWriteOutcome { success: false, changed: false, target_verified: false, restored_on_failure: Some(restored), message: format!("mouse remap failed: {}{detail}", reason.unwrap_or_default()), overview: None })
}

/// Mouse remap with whole-snapshot readback and original-action recovery.
/// A macro-bound key can be replaced by a mouse action; a failed verification
/// restores the captured macro binding through its type-8 frame. Other target
/// action types remain restricted to hardware-qualified mouse actions.
pub fn apply_v6s_button_action(pid: u16, key: u8, target: V6sButtonAction) -> Result<V6sWriteOutcome, V6sError> {
    if !matches!(pid, V6S_WIRED_PID | V6S_RECEIVER_PID) || !(1..=5).contains(&key) { return Err(V6sError::InvalidValue("supported PID and key 1..=5 required".into())); }
    if !matches!(target, V6sButtonAction::Mouse { .. } | V6sButtonAction::Keyboard { .. } | V6sButtonAction::Consumer { .. }) { return Err(V6sError::InvalidValue("unsupported target button action".into())); }
    if !matches!(target, V6sButtonAction::Mouse { .. }) {
        return Err(V6sError::InvalidValue("keyboard/media remap did not persist in V6S 21.21 wired qualification; only verified mouse actions are writable".into()));
    }
    let _guard = lock_v6s_hid();
    let link = V6sLink::open(Some(pid))?;
    let baseline = link.read_overview()?;
    let original = match baseline.snapshot.button_mappings.iter().find(|m| m.key == key).map(|m| m.action.clone()) {
        Some(V6sButtonAction::Consumer{usage:0}) | None => return Err(V6sError::InvalidValue("original binding cannot be safely restored by this transaction".into())),
        Some(action) => action,
    };
    if original == target { return Ok(V6sWriteOutcome { success: true, changed: false, target_verified: true, restored_on_failure: None, message: "button action already matches; no write sent".into(), overview: Some(baseline) }); }
    let mut expected = baseline.snapshot.clone();
    for entry in &mut expected.button_mappings { if entry.key == key { entry.action = target.clone(); } }
    let mut verified = None;
    let mut reason = None;
    match link.write_button_action(key, &target) {
        Ok(_) => { std::thread::sleep(Duration::from_millis(250)); match link.sync() {
            Ok((snapshot, _)) if normalized_snapshot(&snapshot) == normalized_snapshot(&expected) => verified = Some(snapshot),
            Ok(_) => reason = Some("readback differs from single button action change".into()),
            Err(error) => reason = Some(format!("post-write sync failed: {error}")),
        }},
        Err(error) => reason = Some(format!("write failed: {error}")),
    }
    if let Some(snapshot) = verified { return Ok(V6sWriteOutcome { success: true, changed: true, target_verified: true, restored_on_failure: None, message: format!("button {key} remapped and verified"), overview: Some(outcome_overview(&link, &baseline, snapshot)) }); }
    std::thread::sleep(Duration::from_millis(150));
    let restore = link.write_button_action(key, &original).and_then(|_| { std::thread::sleep(Duration::from_millis(250)); link.sync().map(|(snapshot, _)| normalized_snapshot(&snapshot) == normalized_snapshot(&baseline.snapshot)) });
    let (restored, detail) = match restore { Ok(true) => (true, String::new()), Ok(false) => (false, "; restore readback differs".into()), Err(error) => (false, format!("; restore failed: {error}")) };
    Ok(V6sWriteOutcome { success: false, changed: false, target_verified: false, restored_on_failure: Some(restored), message: format!("button remap failed: {}{detail}", reason.unwrap_or_default()), overview: None })
}

/// Bind an existing macro to one physical mouse button with the third-party
/// S-center execution mode/count tuple. Both the target and rollback are
/// confirmed by a fresh full snapshot; referenced macro contents are never
/// modified by this transaction.
pub fn apply_v6s_macro_binding(pid: u16, key: u8, slot: u8, mode: u8, count: u8) -> Result<V6sWriteOutcome, V6sError> {
    if !matches!(pid, V6S_WIRED_PID | V6S_RECEIVER_PID)
        || !(1..=5).contains(&key)
        || slot > 3
        || !(1..=4).contains(&mode)
        || count == 0
    {
        return Err(V6sError::InvalidValue(
            "macro binding requires a supported PID, key 1..=5, slot 0..=3, mode 1..=4 and count 1..=255".into(),
        ));
    }
    let _guard = lock_v6s_hid();
    let link = V6sLink::open(Some(pid))?;
    let baseline = link.read_overview()?;
    let slot_index = usize::from(slot);
    if baseline.snapshot.macros[slot_index].events.is_empty() {
        return Err(V6sError::InvalidValue(
            "target macro is empty; record and save it before binding".into(),
        ));
    }
    let original = match baseline.snapshot.button_mappings.iter().find(|entry| entry.key == key).map(|entry| entry.action.clone()) {
        Some(V6sButtonAction::Consumer { usage: 0 }) | None => {
            return Err(V6sError::InvalidValue(
                "original binding cannot be safely restored by this transaction".into(),
            ))
        }
        Some(action) => action,
    };
    let target = V6sButtonAction::Macro { mode, count, slot };
    if original == target {
        return Ok(V6sWriteOutcome {
            success: true, changed: false, target_verified: true, restored_on_failure: None,
            message: "macro binding already matches; no write sent".into(),
            overview: Some(baseline),
        });
    }
    let mut expected = baseline.snapshot.clone();
    for entry in &mut expected.button_mappings {
        if entry.key == key { entry.action = target.clone(); }
    }
    let mut verified = None;
    let mut reason = None;
    match link.write_button_action(key, &target) {
        Ok(_) => {
            std::thread::sleep(Duration::from_millis(250));
            match link.sync() {
                Ok((snapshot, _)) if normalized_snapshot(&snapshot) == normalized_snapshot(&expected) => verified = Some(snapshot),
                Ok(_) => reason = Some("readback differs from single macro binding change".into()),
                Err(error) => reason = Some(format!("post-bind sync failed: {error}")),
            }
        }
        Err(error) => reason = Some(format!("macro bind write failed: {error}")),
    }
    if let Some(snapshot) = verified {
        return Ok(V6sWriteOutcome {
            success: true, changed: true, target_verified: true, restored_on_failure: None,
            message: format!("macro {slot} bound to button {key} mode {mode} count {count} and verified"),
            overview: Some(outcome_overview(&link, &baseline, snapshot)),
        });
    }
    std::thread::sleep(Duration::from_millis(150));
    let restore = link.write_button_action(key, &original).and_then(|_| {
        std::thread::sleep(Duration::from_millis(250));
        link.sync().map(|(snapshot, _)| normalized_snapshot(&snapshot) == normalized_snapshot(&baseline.snapshot))
    });
    let (restored, detail) = match restore {
        Ok(true) => (true, String::new()),
        Ok(false) => (false, "; restore readback differs".into()),
        Err(error) => (false, format!("; restore failed: {error}")),
    };
    Ok(V6sWriteOutcome {
        success: false, changed: false, target_verified: false, restored_on_failure: Some(restored),
        message: format!("macro binding failed: {}{detail}", reason.unwrap_or_default()),
        overview: None,
    })
}

/// Edit one enabled DPI stage through the type10 full-table command. Disabled
/// entries are preserved from the live snapshot and never presented as active.
pub fn apply_v6s_dpi_stage(pid: u16, index: usize, value: u16) -> Result<V6sWriteOutcome, V6sError> {
    if !matches!(pid,V6S_WIRED_PID|V6S_RECEIVER_PID)
        || !(V6S_DPI_MIN..=V6S_DPI_MAX).contains(&value)
        || (value - V6S_DPI_MIN) % V6S_DPI_STEP != 0
    {
        return Err(V6sError::InvalidValue(format!(
            "DPI must be {V6S_DPI_MIN}..={V6S_DPI_MAX} in {V6S_DPI_STEP} steps"
        )));
    }
    let _guard=lock_v6s_hid(); let link=V6sLink::open(Some(pid))?; let baseline=link.read_overview()?;
    if index >= V6S_DPI_SLOTS { return Err(V6sError::InvalidValue("V6S DPI stage must be 1..=5".into())); }
    if baseline.snapshot.dpi[index]==value { return Ok(V6sWriteOutcome{success:true,changed:false,target_verified:true,restored_on_failure:None,message:"DPI stage already matches; no write sent".into(),overview:Some(baseline)}); }
    let mut expected=baseline.snapshot.clone(); expected.dpi[index]=value;
    let mut verified=None; let mut reason=None;
    match link.write_dpi_table(&expected) { Ok(_)=>{std::thread::sleep(Duration::from_millis(300));match link.sync(){Ok((snapshot,_)) if normalized_snapshot(&snapshot)==normalized_snapshot(&expected)=>verified=Some(snapshot),Ok(_)=>reason=Some("DPI readback differs from single-stage change".into()),Err(e)=>reason=Some(format!("post-write sync failed: {e}"))}},Err(e)=>reason=Some(format!("DPI write failed: {e}")) }
    if let Some(snapshot)=verified{return Ok(V6sWriteOutcome{success:true,changed:true,target_verified:true,restored_on_failure:None,message:format!("DPI stage {} updated and verified",index+1),overview:Some(outcome_overview(&link,&baseline,snapshot))})}
    std::thread::sleep(Duration::from_millis(150));
    let restore=link.write_dpi_table(&baseline.snapshot).and_then(|_|{std::thread::sleep(Duration::from_millis(300));link.sync().map(|(snapshot,_)|normalized_snapshot(&snapshot)==normalized_snapshot(&baseline.snapshot))});
    let (restored,detail)=match restore{Ok(true)=>(true,String::new()),Ok(false)=>(false,"; DPI restore readback differs".into()),Err(e)=>(false,format!("; DPI restore failed: {e}"))};
    Ok(V6sWriteOutcome{success:false,changed:false,target_verified:false,restored_on_failure:Some(restored),message:format!("DPI update failed: {}{detail}",reason.unwrap_or_default()),overview:None})
}

/// Select an already enabled DPI stage without rewriting any stage value.
pub fn select_v6s_dpi_stage(pid: u16, level: u8) -> Result<V6sWriteOutcome, V6sError> {
    if !matches!(pid,V6S_WIRED_PID|V6S_RECEIVER_PID) { return Err(V6sError::InvalidValue("unsupported V6S PID".into())); }
    let _guard=lock_v6s_hid(); let link=V6sLink::open(Some(pid))?; let baseline=link.read_overview()?;
    if usize::from(level) >= V6S_DPI_SLOTS { return Err(V6sError::InvalidValue("V6S DPI level must be 1..=5".into())); }
    if baseline.snapshot.active_dpi_level==level { return Ok(V6sWriteOutcome{success:true,changed:false,target_verified:true,restored_on_failure:None,message:"DPI level already active; no write sent".into(),overview:Some(baseline)}); }
    let mut expected=baseline.snapshot.clone(); expected.active_dpi_level=level;
    expected.dpi_stage_count=baseline.snapshot.dpi_stage_count.max(level+1);
    let mut verified=None; let mut reason=None;
    match link.write_dpi_table(&expected) { Ok(_)=>{std::thread::sleep(Duration::from_millis(300));match link.sync(){Ok((snapshot,_)) if normalized_snapshot(&snapshot)==normalized_snapshot(&expected)=>verified=Some(snapshot),Ok(_)=>reason=Some("DPI level readback differs from requested level".into()),Err(e)=>reason=Some(format!("post-select sync failed: {e}"))}},Err(e)=>reason=Some(format!("DPI select write failed: {e}")) }
    if let Some(snapshot)=verified{return Ok(V6sWriteOutcome{success:true,changed:true,target_verified:true,restored_on_failure:None,message:format!("DPI level {} selected and verified",level+1),overview:Some(outcome_overview(&link,&baseline,snapshot))})}
    std::thread::sleep(Duration::from_millis(150));
    let restore=link.write_dpi_table(&baseline.snapshot).and_then(|_|{std::thread::sleep(Duration::from_millis(300));link.sync().map(|(snapshot,_)|normalized_snapshot(&snapshot)==normalized_snapshot(&baseline.snapshot))});
    let (restored,detail)=match restore{Ok(true)=>(true,String::new()),Ok(false)=>(false,"; DPI level restore readback differs".into()),Err(e)=>(false,format!("; DPI level restore failed: {e}"))};
    Ok(V6sWriteOutcome{success:false,changed:false,target_verified:false,restored_on_failure:Some(restored),message:format!("DPI level selection failed: {}{detail}",reason.unwrap_or_default()),overview:None})
}

/// Choose how many of the five stored DPI stages are enabled, like WLMouse's
/// stage-count selector. Shrinking clamps the active level into the new range.
pub fn set_v6s_dpi_stage_count(pid: u16, count: u8) -> Result<V6sWriteOutcome, V6sError> {
    if !matches!(pid,V6S_WIRED_PID|V6S_RECEIVER_PID) || !(1..=V6S_DPI_SLOTS as u8).contains(&count) { return Err(V6sError::InvalidValue("V6S enabled DPI stage count must be 1..=5".into())); }
    let _guard=lock_v6s_hid(); let link=V6sLink::open(Some(pid))?; let baseline=link.read_overview()?;
    if baseline.snapshot.dpi_stage_count==count && baseline.snapshot.active_dpi_level<count { return Ok(V6sWriteOutcome{success:true,changed:false,target_verified:true,restored_on_failure:None,message:"DPI stage count already matches; no write sent".into(),overview:Some(baseline)}); }
    let mut expected=baseline.snapshot.clone(); expected.dpi_stage_count=count; expected.active_dpi_level=expected.active_dpi_level.min(count-1);
    let mut verified=None; let mut reason=None;
    match link.write_dpi_table(&expected){Ok(_)=>{std::thread::sleep(Duration::from_millis(300));match link.sync(){Ok((snapshot,_)) if normalized_snapshot(&snapshot)==normalized_snapshot(&expected)=>verified=Some(snapshot),Ok(_)=>reason=Some("DPI count readback differs from requested enabled range".into()),Err(e)=>reason=Some(format!("post-count sync failed: {e}"))}},Err(e)=>reason=Some(format!("DPI count write failed: {e}"))}
    if let Some(snapshot)=verified{return Ok(V6sWriteOutcome{success:true,changed:true,target_verified:true,restored_on_failure:None,message:format!("Enabled DPI stages set to {count} and verified"),overview:Some(outcome_overview(&link,&baseline,snapshot))})}
    std::thread::sleep(Duration::from_millis(150));
    let restore=link.write_dpi_table(&baseline.snapshot).and_then(|_|{std::thread::sleep(Duration::from_millis(300));link.sync().map(|(snapshot,_)|normalized_snapshot(&snapshot)==normalized_snapshot(&baseline.snapshot))});
    let (restored,detail)=match restore{Ok(true)=>(true,String::new()),Ok(false)=>(false,"; DPI count restore readback differs".into()),Err(e)=>(false,format!("; DPI count restore failed: {e}"))};
    Ok(V6sWriteOutcome{success:false,changed:false,target_verified:false,restored_on_failure:Some(restored),message:format!("DPI count update failed: {}{detail}",reason.unwrap_or_default()),overview:None})
}

/// Product-level V6S onboard profile switch, shaped for the same caller path
/// as WLMouse switching. Selection is confirmed by a fresh full sync rather
/// than trusting the acknowledgement alone. Failed selection attempts restore
/// and independently verify the original active slot and snapshot.
pub fn switch_v6s_profile(pid: u16, target_slot: u8) -> Result<V6sWriteOutcome, V6sError> {
    if !matches!(pid, V6S_WIRED_PID | V6S_RECEIVER_PID) {
        return Err(V6sError::InvalidValue(format!("unsupported V6S PID 0x{pid:04X}")));
    }
    if target_slot > 3 {
        return Err(V6sError::InvalidValue(format!("profile slot {target_slot} outside 0..=3")));
    }
    let _guard = lock_v6s_hid();
    let link = V6sLink::open(Some(pid))?;
    let baseline = link.read_overview()?;
    let original_slot = baseline.snapshot.active_profile_index;
    if original_slot == target_slot {
        return Ok(V6sWriteOutcome {
            success: true, changed: false, target_verified: true, restored_on_failure: None,
            message: format!("profile slot {target_slot} already active; no switch sent"),
            overview: Some(baseline),
        });
    }
    let mut reason: Option<String> = None;
    let mut selected_snapshot: Option<V6sSnapshot> = None;
    match link.select_profile(target_slot) {
        Ok(_) => {
            std::thread::sleep(Duration::from_millis(180));
            match link.sync() {
                Ok((snapshot, _)) if snapshot.active_profile_index == target_slot => selected_snapshot = Some(snapshot),
                Ok((snapshot, _)) => reason = Some(format!("readback reports profile {} after selecting {target_slot}", snapshot.active_profile_index)),
                Err(error) => reason = Some(format!("post-switch sync failed: {error}")),
            }
        }
        Err(error) => reason = Some(format!("selection command failed: {error}")),
    }
    if let (Some(snapshot), None) = (selected_snapshot, reason.clone()) {
        return Ok(V6sWriteOutcome {
            success: true, changed: true, target_verified: true, restored_on_failure: None,
            message: format!("profile slot {target_slot} switched and confirmed by independent readback"),
            overview: Some(outcome_overview(&link, &baseline, snapshot)),
        });
    }
    std::thread::sleep(Duration::from_millis(120));
    let restore = link.select_profile(original_slot).and_then(|_| {
        std::thread::sleep(Duration::from_millis(180));
        link.sync().map(|(snapshot, _)| normalized_snapshot(&snapshot) == normalized_snapshot(&baseline.snapshot))
    });
    let (restored, detail) = match restore {
        Ok(true) => (true, String::new()),
        Ok(false) => (false, "; restored selection did not reproduce the original snapshot".to_string()),
        Err(error) => (false, format!("; restoring slot {original_slot} failed: {error}")),
    };
    Ok(V6sWriteOutcome {
        success: false, changed: false, target_verified: false,
        restored_on_failure: Some(restored),
        message: format!("profile switch to {target_slot} failed: {}{detail}", reason.unwrap_or_default()),
        overview: None,
    })
}

/// Read all four onboard profile slots for provider-neutral state/caching.
///
/// The device is returned to the original active slot before returning, and a
/// fresh sync must reproduce the original snapshot. No stored settings,
/// macros, mappings or firmware are written; only the active slot changes.
pub fn read_v6s_profile_bank(pid: u16) -> Result<V6sProfileBank, V6sError> {
    if !matches!(pid, V6S_WIRED_PID | V6S_RECEIVER_PID) {
        return Err(V6sError::InvalidValue(format!("unsupported V6S PID 0x{pid:04X}")));
    }
    let _guard = lock_v6s_hid();
    let link = V6sLink::open(Some(pid))?;
    let (baseline, _) = link.sync()?;
    let original = baseline.active_profile_index;
    let mut slots = vec![default_snapshot(); 4];
    slots[usize::from(original)] = baseline.clone();
    let mut read_error: Option<V6sError> = None;
    for slot in 0u8..4 {
        if slot == original { continue; }
        let attempt = link.select_profile(slot).and_then(|_| {
            std::thread::sleep(Duration::from_millis(180));
            let (snapshot, _) = link.sync()?;
            if snapshot.active_profile_index != slot {
                return Err(V6sError::InvalidSnapshot(format!(
                    "profile bank requested {slot}, readback reports {}",
                    snapshot.active_profile_index
                )));
            }
            Ok(snapshot)
        });
        match attempt {
            Ok(snapshot) => slots[usize::from(slot)] = snapshot,
            Err(error) => { read_error = Some(error); break; }
        }
    }
    // Restore unconditionally after any role selection.
    std::thread::sleep(Duration::from_millis(120));
    let restore = link.select_profile(original).and_then(|_| {
        std::thread::sleep(Duration::from_millis(180));
        let (snapshot, _) = link.sync()?;
        if normalized_snapshot(&snapshot) == normalized_snapshot(&baseline) {
            Ok(())
        } else {
            Err(V6sError::InvalidSnapshot("restored active profile differs from original snapshot".into()))
        }
    });
    if let Some(error) = read_error {
        return Err(V6sError::InvalidSnapshot(format!("{error}; original profile restore: {}", restore.map_or_else(|cause| format!("failed: {cause}"), |_| "verified".into()))));
    }
    restore?;
    Ok(V6sProfileBank { active_profile_index: original, slots })
}

/// Create a macro in an empty macro position of the active profile and verify
/// the whole slot. Existing nonempty macros use the overwrite transaction.
pub fn create_v6s_macro(pid: u16, slot: usize, name: &str, events: &[V6sMacroEvent]) -> Result<V6sWriteOutcome, V6sError> {
    if !matches!(pid, V6S_WIRED_PID | V6S_RECEIVER_PID) || slot > 3 || events.is_empty() || events.len() > 64 {
        return Err(V6sError::InvalidValue("macro create requires supported PID, slot 0..=3 and 1..=64 events".into()));
    }
    if events.iter().any(|event| ![0, 1, 0xa0, 0xa1, 0xb0, 0xb1].contains(&event.state)) {
        return Err(V6sError::InvalidValue("unsupported macro event state".into()));
    }
    if name.contains('\0') { return Err(V6sError::InvalidValue("macro name must not contain NUL bytes".into())); }
    let (encoded, _, had_errors) = encoding_rs::GBK.encode(name);
    if had_errors || encoded.len() > 56 || encoded.contains(&0) { return Err(V6sError::InvalidValue("macro name must be at most 56 GBK bytes".into())); }
    let _guard = lock_v6s_hid();
    let link = V6sLink::open(Some(pid))?;
    let baseline = link.read_overview()?;
    if !baseline.snapshot.macros[slot].events.is_empty() {
        return Err(V6sError::InvalidValue("target macro is not empty; overwrite/delete binding transaction required".into()));
    }
    let mut expected = baseline.snapshot.clone();
    expected.macros[slot] = V6sMacro { name: name.into(), created: true, events: events.to_vec() };
    let mut verified = None;
    let mut reason = None;
    match link.write_macro_definition(slot, name, events) {
        Ok(_) => {
            std::thread::sleep(Duration::from_millis(300));
            match link.sync() {
                Ok((snapshot, _)) if normalized_snapshot(&snapshot) == normalized_snapshot(&expected) => verified = Some(snapshot),
                Ok(_) => reason = Some("macro readback differs from requested definition".into()),
                Err(error) => reason = Some(format!("post-create sync failed: {error}")),
            }
        }
        Err(error) => reason = Some(format!("macro write failed: {error}")),
    }
    if let Some(snapshot) = verified {
        return Ok(V6sWriteOutcome { success: true, changed: true, target_verified: true, restored_on_failure: None,
            message: format!("macro {slot} created and verified"), overview: Some(outcome_overview(&link, &baseline, snapshot)) });
    }
    std::thread::sleep(Duration::from_millis(150));
    let cleanup = link.delete_macro_definition(slot).and_then(|_| {
        std::thread::sleep(Duration::from_millis(300));
        link.sync().map(|(snapshot, _)| normalized_snapshot(&snapshot) == normalized_snapshot(&baseline.snapshot))
    });
    let (restored, detail) = match cleanup { Ok(true) => (true, String::new()), Ok(false) => (false, "; cleanup readback differs".into()), Err(error) => (false, format!("; cleanup failed: {error}")) };
    Ok(V6sWriteOutcome { success: false, changed: false, target_verified: false, restored_on_failure: Some(restored),
        message: format!("macro create failed: {}{detail}", reason.unwrap_or_default()), overview: None })
}

/// Delete a nonempty macro and verify the firmware's cleared macro/reference
/// state. Failure recovery restores the original definition and every
/// reported button binding as one transaction.
pub fn delete_v6s_macro(pid: u16, slot: usize) -> Result<V6sWriteOutcome, V6sError> {
    if !matches!(pid, V6S_WIRED_PID | V6S_RECEIVER_PID) || slot > 3 { return Err(V6sError::InvalidValue("supported PID and slot 0..=3 required".into())); }
    let _guard = lock_v6s_hid();
    let link = V6sLink::open(Some(pid))?;
    let baseline = link.read_overview()?;
    let original = baseline.snapshot.macros[slot].clone();
    let affected_bindings: Vec<_> = baseline.snapshot.button_mappings.iter().filter(|entry| matches!(&entry.action, V6sButtonAction::Macro { slot: target, .. } if usize::from(*target) == slot)).cloned().collect();
    if original.events.is_empty() { return Ok(V6sWriteOutcome { success: true, changed: false, target_verified: true, restored_on_failure: None, message: "macro already empty; no write sent".into(), overview: Some(baseline) }); }
    if affected_bindings.iter().any(|entry| entry.key == 0) { return Err(V6sError::InvalidValue("cannot automatically restore left-button macro reference on failure".into())); }
    let mut expected = baseline.snapshot.clone();
    expected.macros[slot] = V6sMacro { name: format!("宏 {}", slot + 1), created: false, events: Vec::new() };
    for entry in &mut expected.button_mappings {
        if matches!(&entry.action, V6sButtonAction::Macro { slot: target, .. } if usize::from(*target) == slot) {
            // Firmware materializes the hardware mouse default after clearing
            // a macro reference (key N -> mouse action N).
            entry.action = V6sButtonAction::Mouse { action: entry.key };
        }
    }
    let mut verified = None;
    let mut reason = None;
    match link.delete_macro_definition(slot) {
        Ok(_) => { std::thread::sleep(Duration::from_millis(550)); match link.sync() {
            Ok((snapshot, _)) if normalized_snapshot(&snapshot) == normalized_snapshot(&expected) => verified = Some(snapshot),
            Ok(_) => reason = Some("delete readback differs from expected macro and default bindings".into()),
            Err(error) => reason = Some(format!("post-delete sync failed: {error}")),
        }},
        Err(error) => reason = Some(format!("delete failed: {error}")),
    }
    if let Some(snapshot) = verified { return Ok(V6sWriteOutcome { success: true, changed: true, target_verified: true, restored_on_failure: None, message: format!("macro {slot} deleted and verified"), overview: Some(outcome_overview(&link, &baseline, snapshot)) }); }
    std::thread::sleep(Duration::from_millis(150));
    let (orig_gbk, _, orig_gbk_err) = encoding_rs::GBK.encode(&original.name);
    let rollback_name = if orig_gbk_err || orig_gbk.len() > 56 {
        format!("宏 {}", slot + 1)
    } else {
        original.name.clone()
    };
    let restore = link.write_macro_definition(slot, &rollback_name, &original.events).and_then(|_| {
        for binding in &affected_bindings {
            link.write_button_action(binding.key, &binding.action)?;
            std::thread::sleep(Duration::from_millis(120));
        }
        std::thread::sleep(Duration::from_millis(300));
        let mut rollback_expected = baseline.snapshot.clone();
        rollback_expected.macros[slot].name = rollback_name.clone();
        link.sync().map(|(snapshot, _)| normalized_snapshot(&snapshot) == normalized_snapshot(&rollback_expected))
    });
    let (restored, detail) = match restore { Ok(true) => (true, String::new()), Ok(false) => (false, "; restore readback differs".into()), Err(error) => (false, format!("; restore failed: {error}")) };
    Ok(V6sWriteOutcome { success: false, changed: false, target_verified: false, restored_on_failure: Some(restored), message: format!("macro delete failed: {}{detail}", reason.unwrap_or_default()), overview: None })
}

/// Replace a nonempty macro while preserving every button that references its
/// position. Old macro and bindings are restored as one recovery path.
pub fn replace_v6s_macro(pid: u16, slot: usize, name: &str, events: &[V6sMacroEvent]) -> Result<V6sWriteOutcome, V6sError> {
    if !matches!(pid, V6S_WIRED_PID | V6S_RECEIVER_PID) || slot > 3 || events.is_empty() || events.len() > 64 { return Err(V6sError::InvalidValue("supported PID, slot 0..=3 and 1..=64 events required".into())); }
    if events.iter().any(|e| ![0,1,0xa0,0xa1,0xb0,0xb1].contains(&e.state)) { return Err(V6sError::InvalidValue("invalid macro event".into())); }
    if name.contains('\0') { return Err(V6sError::InvalidValue("macro name must not contain NUL bytes".into())); }
    let (encoded,_,had_errors)=encoding_rs::GBK.encode(name); if had_errors || encoded.len()>56 || encoded.contains(&0) { return Err(V6sError::InvalidValue("macro name max 56 GBK bytes".into())); }
    let _guard=lock_v6s_hid(); let link=V6sLink::open(Some(pid))?; let baseline=link.read_overview()?;
    let original=baseline.snapshot.macros[slot].clone();
    let refs:Vec<_>=baseline.snapshot.button_mappings.iter().filter(|m| matches!(&m.action,V6sButtonAction::Macro{slot:t,..} if usize::from(*t)==slot)).cloned().collect();
    if original.events.is_empty() { return Err(V6sError::InvalidValue("target macro is empty; use create transaction".into())); }
    if refs.iter().any(|m| m.key == 0) { return Err(V6sError::InvalidValue("cannot automatically rebind left-button macro reference".into())); }
    if original.name==name && original.events==events { return Ok(V6sWriteOutcome{success:true,changed:false,target_verified:true,restored_on_failure:None,message:"macro already matches requested definition; no write sent".into(),overview:Some(baseline)}); }
    let mut expected=baseline.snapshot.clone(); expected.macros[slot]=V6sMacro{name:name.into(),created:true,events:events.to_vec()};
    let rebind=|| -> Result<(),V6sError>{ for m in &refs { link.write_button_action(m.key,&m.action)?; std::thread::sleep(Duration::from_millis(120)); } Ok(()) };
    let replace_result=(||->Result<Option<V6sSnapshot>,V6sError>{ link.delete_macro_definition(slot)?; std::thread::sleep(Duration::from_millis(400)); link.write_macro_definition(slot,name,events)?; rebind()?; std::thread::sleep(Duration::from_millis(350)); let (snapshot,_)=link.sync()?; if normalized_snapshot(&snapshot)==normalized_snapshot(&expected) { Ok(Some(snapshot)) } else { Ok(None) } })();
    if let Ok(Some(snapshot)) = replace_result {
        return Ok(V6sWriteOutcome{success:true,changed:true,target_verified:true,restored_on_failure:None,message:format!("macro {slot} replaced and bindings preserved"),overview:Some(outcome_overview(&link,&baseline,snapshot))});
    }
    let (orig_gbk, _, orig_gbk_err) = encoding_rs::GBK.encode(&original.name);
    let rollback_name = if orig_gbk_err || orig_gbk.len() > 56 { format!("宏 {}", slot + 1) } else { original.name.clone() };
    let mut rollback_expected = baseline.snapshot.clone();
    rollback_expected.macros[slot].name = rollback_name.clone();
    let recovery=(||->Result<bool,V6sError>{ let _=link.delete_macro_definition(slot); std::thread::sleep(Duration::from_millis(350)); link.write_macro_definition(slot,&rollback_name,&original.events)?; rebind()?; std::thread::sleep(Duration::from_millis(350)); Ok(normalized_snapshot(&link.sync()?.0)==normalized_snapshot(&rollback_expected)) })();
    Ok(V6sWriteOutcome{success:false,changed:false,target_verified:false,restored_on_failure:Some(recovery.unwrap_or(false)),message:format!("macro replace failed: {}",replace_result.err().map(|e|e.to_string()).unwrap_or_else(||"readback differs".into())),overview:None})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(hex: &str) -> Report {
        let bytes: Vec<u8> = hex.split_whitespace().map(|part| u8::from_str_radix(part, 16).unwrap()).collect();
        validate_report(&bytes).unwrap()
    }

    #[test]
    fn v6s_capabilities_advertise_pawnext1_dpi_range_and_one_step() {
        let caps = v6s_model_capabilities();
        assert_eq!(caps.dpi_min, 100);
        assert_eq!(caps.dpi_max, 50_000);
        assert_eq!(caps.dpi_step, 1);
        assert_eq!(caps.dpi_stages, 5);
        // HUAN/WLMouse models keep their 50-step behaviour.
        let huan = crate::catalog::find_by_key("huan").unwrap();
        assert_eq!((huan.capabilities.dpi_min, huan.capabilities.dpi_step), (50, 50));
    }

    #[test]
    fn dpi_write_frame_matches_official_scenter_2_5_dpi_packet() {
        // Byte-for-byte output of S-Center 2.5 protocol.js `dpiPacket()` for
        // level=1, count=2, dpi=[500,1100,100,3200,6400] on the live V6S.
        let payload = [1u8, 2, 0xF4, 0x01, 0x4C, 0x04, 0x64, 0x00, 0x80, 0x0C, 0x19, 0x00];
        let request = encode_report(10, 0, &payload).unwrap();
        assert_eq!(&request[..16], &[
            0x08, 0x0A, 0x00, 0x0C, 0x01, 0x02, 0xF4, 0x01,
            0x4C, 0x04, 0x64, 0x00, 0x80, 0x0C, 0x19, 0x00,
        ]);
        assert_eq!(request[63], 0x6F);
    }

    #[test]
    fn dpi_stage_validation_enforces_100_to_50000_with_step_one() {
        for invalid in [0u16, 99, 50_001, u16::MAX] {
            let error = apply_v6s_dpi_stage(V6S_RECEIVER_PID, 0, invalid).unwrap_err();
            assert!(matches!(error, V6sError::InvalidValue(_)), "unexpected error for {invalid}: {error}");
        }
        // Values across the whole range (including non-50 multiples) pass the
        // pure range/step gate before any hardware access is attempted.
        for valid in [100u16, 101, 49999, 50_000] {
            assert!((V6S_DPI_MIN..=V6S_DPI_MAX).contains(&valid));
            assert_eq!((valid - V6S_DPI_MIN) % V6S_DPI_STEP, 0);
        }
    }

    #[test]
    fn read_only_sync_request_matches_live_hardware_frame() {
        let request = encode_report(0x01, 0, &[]).unwrap();
        assert_eq!(request[0..4], [0x08, 0x01, 0x00, 0x00]);
        assert_eq!(request[63], 0x09);
        assert!(request[4..63].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn rejects_bad_report_id_length_and_checksum() {
        let valid = encode_report(0x18, 0, &[]).unwrap();
        let mut bad = valid;
        bad[0] = 7;
        assert!(matches!(validate_report(&bad), Err(V6sError::InvalidFrame(_))));
        let mut bad = valid;
        bad[63] ^= 1;
        assert!(matches!(validate_report(&bad), Err(V6sError::InvalidFrame(_))));
        assert!(matches!(validate_report(&valid[..63]), Err(V6sError::InvalidFrame(_))));
    }

    #[test]
    fn decodes_owner_hardware_snapshot_reports() {
        // Raw reports observed from receiver 395A:000C, firmware 21.21.
        let reports = vec![
            fixture("08 01 00 23 01 01 01 02 F4 01 4C 04 40 06 80 0C 00 19 04 00 64 15 00 01 01 04 00 60 EA 00 00 01 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 2F"),
            encode_report(0x24, 0, &[0]).unwrap(),
            {
                // Unlike most replies, type 0x23 puts its entry count in the
                // length byte: two entries occupy nine payload bytes.
                let mut frame = encode_report(0x23, 0, &[1, 0x90, 0x01, 0x90, 0x01, 0x20, 0x03, 0x20, 0x03]).unwrap();
                frame[3] = 2;
                frame[63] = report_checksum(&frame);
                frame
            },
            encode_report(0x25, 0, &[0, 0, 0, 0, 0]).unwrap(),
            encode_report(0x27, 0, &[0]).unwrap(),
            encode_report(0x28, 0, &[0]).unwrap(),
            encode_report(0x01, 0, &[]).unwrap(),
        ];
        let snapshot = decode_snapshot_stream(&reports).unwrap();
        assert_eq!(snapshot.active_profile_index, 1);
        assert!(snapshot.macros.iter().all(|slot| !slot.created && slot.events.is_empty()));
        assert_eq!(snapshot.dpi_stage_count, 2);
        assert_eq!(snapshot.dpi, [500, 1100, 1600, 3200, 6400]);
        assert_eq!(snapshot.x[0..2], [400, 800]);
        assert_eq!(snapshot.y[0..2], [400, 800]);
        assert!(snapshot.independent_xy.iter().all(|value| !value));
        assert_eq!(snapshot.polling_rate_index, 4);
        assert_eq!(snapshot.lod_index, 1);
        assert_eq!(snapshot.performance_mode, 1);
        assert_eq!(snapshot.debounce_raw, 4);
        assert_eq!(snapshot.sleep_ms, 60_000);
        assert!(snapshot.motion_sync);
        assert_eq!(snapshot.angle_raw, 0);
        assert_eq!(snapshot.ripple_control, None);
        assert!(!snapshot.dynamic_dpi && !snapshot.sampling_mode && !snapshot.angle_snap);
        // 36-byte profile frame with explicit ripple_control payload byte at offset 39.
        let mut extended = reports.clone();
        extended[0][3] = 36;
        extended[0][39] = 1;
        extended[0][63] = report_checksum(&extended[0]);
        assert_eq!(decode_snapshot_stream(&extended).unwrap().ripple_control, Some(true));
    }

    #[test]
    fn decodes_live_receiver_and_mouse_identity_replies() {
        let mut major = encode_report(0x18, 0, &[]).unwrap(); major[4] = 0x15; major[63] = report_checksum(&major);
        let mut minor = encode_report(0x21, 2, &[]).unwrap(); minor[4] = 0x15; minor[63] = report_checksum(&minor);
        assert_eq!(parse_receiver_version(&major, &minor).unwrap(), V6sReceiverVersion { major: 21, minor: 21 });
        let card = fixture("08 2E 00 00 64 00 01 15 00 15 00 08 5A 39 0B 00 41 33 43 31 32 33 29 4B FF 75 EC A5 31 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 62");
        assert_eq!(parse_mouse_card(&card).unwrap(), V6sMouseCard { mouse_connected: true, battery_percent: Some(100), charging: Some(false), body_color_index: 8, mouse_vid: Some(0x395a), mouse_pid: Some(0x000b), mouse_version: Some(V6sReceiverVersion { major: 21, minor: 21 }) });
    }

    #[test]
    fn third_party_capture_encoder_vectors_match_modifier_mouse_name_and_chunks() {
        // Direct S-center 1.0.58 WebHID capture from receiver 395A:000C:
        // Ctrl down, A down/up, Ctrl up, then an inserted left click pair.
        let events = vec![
            V6sMacroEvent { code: 1, state: 0xa1, delay: 66 },
            V6sMacroEvent { code: 4, state: 1, delay: 100 },
            V6sMacroEvent { code: 4, state: 0, delay: 59 },
            V6sMacroEvent { code: 1, state: 0xa0, delay: 0 },
            V6sMacroEvent { code: 0, state: 0xb1, delay: 10 },
            V6sMacroEvent { code: 0, state: 0xb0, delay: 10 },
        ];
        let requests = V6sLink::encode_macro_definition(0, "抓包宏", &events).unwrap();
        assert_eq!(requests, vec![
            fixture("08 19 00 06 06 D7 A5 B0 FC BA EA 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 F9"),
            fixture("08 1A 00 06 01 A1 00 42 04 01 00 64 04 00 00 3B 01 A0 00 00 00 B1 00 0A 00 B0 00 0A 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 CA"),
        ]);

        let first_profile = fixture("08 01 00 23 01 01 01 02 F4 01 4C 04 40 06 80 0C 00 19 04 00 64 15 00 01 01 04 00 60 EA 00 00 01 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 2F");
        let decoded = decode_snapshot_stream(&[first_profile, requests[0], requests[1], encode_report(1, 0, &[]).unwrap()]).unwrap();
        assert_eq!(decoded.macros[0].name, "抓包宏");
        assert_eq!(decoded.macros[0].events, events);
        assert!(decoded.macros[0].created);
        // A previously emitted WLHUB name reply declared name+1 and echoed a
        // zero terminator; decoding must stay compatible with that form too.
        let legacy_name = encode_report_raw(25, 0, 7, &[6, 0xD7, 0xA5, 0xB0, 0xFC, 0xBA, 0xEA, 0]).unwrap();
        let legacy = decode_snapshot_stream(&[first_profile, legacy_name, encode_report(1, 0, &[]).unwrap()]).unwrap();
        assert_eq!(legacy.macros[0].name, "抓包宏");

        // Eight recorded A taps (16 down/up events) observed as two chunks:
        // the first chunk carries descending index 1 and the tail index 0.
        let delays = [25, 46, 23, 48, 27, 39, 25, 42, 33, 38, 25, 38, 25, 42, 29, 0];
        let many: Vec<_> = delays.iter().enumerate().map(|(index, delay)| V6sMacroEvent {
            code: 4,
            state: if index % 2 == 0 { 1 } else { 0 },
            delay: *delay,
        }).collect();
        let requests = V6sLink::encode_macro_definition(0, "宏 1", &many).unwrap();
        assert_eq!(requests.len(), 3);
        assert_eq!(requests[0], fixture("08 19 00 04 06 BA EA 20 31 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 20"));
        assert_eq!(requests[1], fixture("08 1A 01 0E 04 01 00 19 04 00 00 2E 04 01 00 17 04 00 00 30 04 01 00 1B 04 00 00 27 04 01 00 19 04 00 00 2A 04 01 00 21 04 00 00 26 04 01 00 19 04 00 00 26 04 01 00 19 04 00 00 2A 00 00 00 4C"));
        assert_eq!(requests[2], fixture("08 1A 00 02 04 01 00 1D 04 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 4A"));
    }

    #[test]
    fn third_party_capture_vectors_match_binding_delete_and_decoder() {
        // type8: bind key1 to macro slot0, mode4, count3.
        assert_eq!(
            encode_report_raw(8, 0, 1, &[4, 3, 1, 0]).unwrap(),
            fixture("08 08 00 01 04 03 01 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 19"),
        );
        // type8: third-party delete action [4, 1, 0xff, slot0].
        assert_eq!(
            encode_report_raw(8, 0, 1, &[4, 1, 255, 0]).unwrap(),
            fixture("08 08 00 01 04 01 FF 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 15"),
        );
        let first_profile = fixture("08 01 00 23 01 01 01 02 F4 01 4C 04 40 06 80 0C 00 19 04 00 64 15 00 01 01 04 00 60 EA 00 00 01 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 2F");
        let mouse_without_key1 = fixture("08 09 00 05 00 00 02 02 03 03 04 04 05 05 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 32");
        let macro_key1 = fixture("08 08 00 01 04 03 01 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 19");
        let snapshot = decode_snapshot_stream(&[first_profile, mouse_without_key1, macro_key1, encode_report(1, 0, &[]).unwrap()]).unwrap();
        assert_eq!(snapshot.button_mappings.len(), 6);
        assert_eq!(
            snapshot.button_mappings.iter().find(|entry| entry.key == 1).map(|entry| entry.action.clone()),
            Some(V6sButtonAction::Macro { mode: 4, count: 3, slot: 0 }),
        );
    }

    #[test]
    fn scalar_write_encoding_is_allowlisted_and_checksummed() {
        let rate = V6sScalarSetting::PollingRateIndex(3).encode().unwrap();
        assert_eq!(&rate[0..5], &[0x08, 12, 0, 1, 3]);
        assert_eq!(rate[63], report_checksum(&rate));
        let sleep = V6sScalarSetting::SleepMs(60_000).encode().unwrap();
        assert_eq!(&sleep[0..8], &[0x08, 21, 0, 4, 0x60, 0xEA, 0, 0]);
        assert!(V6sScalarSetting::PollingRateIndex(7).encode().is_err());
        assert!(V6sScalarSetting::AngleDegrees(31).encode().is_err());
        assert!(V6sScalarSetting::SleepMs(500).encode().is_err());
        for index in 0..=10u8 {
            let lod = V6sScalarSetting::LodIndex(index).encode().unwrap();
            assert_eq!(&lod[0..5], &[0x08, 17, 0, 1, index]);
        }
        assert!(V6sScalarSetting::LodIndex(11).encode().is_err());
        assert_eq!(
            v6s_model_capabilities().lod_values,
            vec![0.7, 0.8, 0.9, 1.0, 1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 1.7]
        );
        assert_eq!(v6s_model_capabilities().dpi_max, 50000);
    }

    #[test]
    fn frontend_setting_shape_deserializes_and_matches_snapshot() {
        let debounce: V6sScalarSetting =
            serde_json::from_value(serde_json::json!({"field":"debounceRaw","value":8})).unwrap();
        assert_eq!(debounce, V6sScalarSetting::Debounce(8));
        assert_eq!(debounce.field_name(), "debounceRaw");
        let setting: V6sScalarSetting =
            serde_json::from_value(serde_json::json!({"field":"pollingRateIndex","value":4})).unwrap();
        assert_eq!(setting, V6sScalarSetting::PollingRateIndex(4));
        let mut snapshot = default_snapshot();
        assert!(!setting.matches_snapshot(&snapshot));
        let original = setting.with_current_value(&snapshot);
        setting.apply_to(&mut snapshot);
        assert!(setting.matches_snapshot(&snapshot));
        let motion: V6sScalarSetting =
            serde_json::from_value(serde_json::json!({"field":"motionSync","value":false})).unwrap();
        assert_eq!(motion, V6sScalarSetting::MotionSync(false));
        assert_eq!(setting.with_current_value(&snapshot), V6sScalarSetting::PollingRateIndex(4));
        assert_eq!(original, V6sScalarSetting::PollingRateIndex(3));
        assert!(V6sScalarSetting::PollingRateIndex(3).verified_on(V6S_WIRED_PID));
        assert!(V6sScalarSetting::PollingRateIndex(3).verified_on(V6S_RECEIVER_PID));
        assert!(V6sScalarSetting::MotionSync(true).verified_on(V6S_RECEIVER_PID));
        assert!(V6sScalarSetting::LodIndex(2).verified_on(V6S_RECEIVER_PID));
        assert!(V6sScalarSetting::SleepMs(30_000).verified_on(V6S_RECEIVER_PID));
        assert!(V6sScalarSetting::AngleSnap(true).verified_on(V6S_RECEIVER_PID));
        assert!(V6sScalarSetting::MotionSync(true).verified_on(V6S_WIRED_PID));
        assert!(!V6sScalarSetting::MotionSync(true).verified_on(0xFFFF));
    }

    #[test]
    fn rejects_truncated_or_device_rejected_streams() {
        let first = fixture("08 01 00 23 01 01 01 02 F4 01 4C 04 40 06 80 0C 00 19 04 00 64 15 00 01 01 04 00 60 EA 00 00 01 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 2F");
        assert!(matches!(decode_snapshot_stream(&[first]), Err(V6sError::InvalidSnapshot(_))));
        let mut bad = first;
        bad[62] = 1;
        bad[63] = report_checksum(&bad);
        assert_eq!(decode_snapshot_stream(&[bad]), Err(V6sError::DeviceRejected(1)));
    }
}
