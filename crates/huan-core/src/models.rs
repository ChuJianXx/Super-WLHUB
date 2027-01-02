use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use time::OffsetDateTime;

use crate::catalog::ModelCapabilities;

pub const PROFILE_COUNT: u8 = 3;
/// Maximum onboard slot accepted by the provider-neutral rule model.
/// WLMouse still enforces its own 3-slot capability at execution time;
/// Scyrox V6S uses all four slots.
pub const GENERIC_ONBOARD_TARGET_LIMIT: u8 = 4;
pub const MAX_DPI_STAGES: usize = 6;
pub const STANDARD_BUTTON_CODES: [u8; 5] = [1, 2, 3, 4, 5];

/// Official button action union (vendor enum `q1e`), stored as a tagged union
/// so unknown firmware actions survive read/modify/write round trips.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ButtonAction {
    Disabled,
    MouseButton { code: u8 },
    Keyboard { modifiers: u8, key: u8 },
    Consumer { usage: u16 },
    Dpi { function: u8, stage: Option<u16> },
    Profile { direction: u8 },
    PollingRate { direction: u8 },
    Lod { direction: u8 },
    Macro { mode: u8, slot: u16, repeats: u8 },
    Unknown { type_code: u8, payload: Vec<u8> },
}

impl ButtonAction {
    pub fn from_wire(type_code: u8, payload: &[u8]) -> Self {
        match type_code {
            0 => ButtonAction::Disabled,
            1 if payload.len() == 1 => ButtonAction::MouseButton { code: payload[0] },
            4 if payload.len() >= 2 => ButtonAction::Keyboard { modifiers: payload[0], key: payload[1] },
            5 if payload.len() >= 2 => {
                ButtonAction::Consumer { usage: u16::from_be_bytes([payload[0], payload[1]]) }
            }
            7 if !payload.is_empty() => ButtonAction::Dpi {
                function: payload[0],
                stage: if payload[0] == 5 && payload.len() >= 3 {
                    Some(u16::from_be_bytes([payload[1], payload[2]]))
                } else {
                    None
                },
            },
            8 if !payload.is_empty() => ButtonAction::Profile { direction: payload[0] },
            13 if !payload.is_empty() => ButtonAction::PollingRate { direction: payload[0] },
            14 if !payload.is_empty() => ButtonAction::Lod { direction: payload[0] },
            16..=18 if payload.len() >= 2 => ButtonAction::Macro {
                mode: type_code - 15,
                slot: u16::from_be_bytes([payload[0], payload[1]]),
                repeats: if type_code == 16 { *payload.get(2).unwrap_or(&1) } else { 1 },
            },
            _ => ButtonAction::Unknown { type_code, payload: payload.to_vec() },
        }
    }

    pub fn validate_and_normalize(&mut self) -> Result<(), String> {
        match self {
            ButtonAction::Disabled => {}
            ButtonAction::MouseButton { code } => {
                if !matches!(*code, 1..=8 | 16..=21 | 28..=31 | 33..=36 | 48..=50) {
                    return Err(format!("不支持的鼠标按键代码：{code}"));
                }
            }
            ButtonAction::Keyboard { modifiers, key } => {
                if *key == 0 {
                    return Err("键盘按键映射缺少 HID 键码".into());
                }
                let _ = modifiers;
            }
            ButtonAction::Consumer { usage } => {
                if *usage == 0 {
                    return Err("多媒体按键映射缺少用途码".into());
                }
            }
            ButtonAction::Dpi { function, stage } => {
                if !matches!(*function, 1 | 2 | 5 | 6 | 7) {
                    return Err(format!("不支持的 DPI 按键功能：{function}"));
                }
                if *function == 5 {
                    match stage {
                        Some(value) if (1..=MAX_DPI_STAGES as u16).contains(value) => {}
                        _ => return Err("DPI 锁定阶段必须在 1..=6 之间".into()),
                    }
                } else {
                    *stage = None;
                }
            }
            ButtonAction::Profile { direction }
            | ButtonAction::PollingRate { direction }
            | ButtonAction::Lod { direction } => {
                if !(1..=4).contains(direction) {
                    return Err("方向功能必须在 1..=4 之间".into());
                }
            }
            ButtonAction::Macro { mode, slot, repeats } => {
                if !(1..=3).contains(mode) {
                    return Err("宏绑定模式必须在 1..=3 之间".into());
                }
                if !(1..=4).contains(slot) {
                    return Err("宏槽位必须在 1..=4 之间".into());
                }
                if *mode == 1 {
                    if *repeats == 0 {
                        return Err("宏执行次数必须在 1..=255 之间".into());
                    }
                } else {
                    *repeats = 1;
                }
            }
            ButtonAction::Unknown { type_code, payload } => {
                if *type_code == 0xFF {
                    return Err("未知动作不能使用保留类型 0xFF".into());
                }
                if payload.len() > 32 {
                    return Err("未知动作负载超过 32 字节，拒绝写入".into());
                }
            }
        }
        Ok(())
    }

    pub fn to_wire(&self) -> Result<(u8, Vec<u8>), String> {
        let mut action = self.clone();
        action.validate_and_normalize()?;
        let wire = match action {
            ButtonAction::Disabled => (0, vec![]),
            ButtonAction::MouseButton { code } => (1, vec![code]),
            ButtonAction::Keyboard { modifiers, key } => (4, vec![modifiers, key]),
            ButtonAction::Consumer { usage } => (5, usage.to_be_bytes().to_vec()),
            ButtonAction::Dpi { function, stage } => {
                let mut payload = vec![function];
                if function == 5 {
                    payload.extend_from_slice(&stage.unwrap_or(1).to_be_bytes());
                }
                (7, payload)
            }
            ButtonAction::Profile { direction } => (8, vec![direction]),
            ButtonAction::PollingRate { direction } => (13, vec![direction]),
            ButtonAction::Lod { direction } => (14, vec![direction]),
            ButtonAction::Macro { mode, slot, repeats } => {
                let mut payload = slot.to_be_bytes().to_vec();
                if mode == 1 { payload.push(repeats); }
                (15 + mode, payload)
            }
            ButtonAction::Unknown { type_code, payload } => (type_code, payload),
        };
        Ok(wire)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ButtonMapping {
    pub button_code: u8,
    pub action: ButtonAction,
}

impl ButtonMapping {
    /// Decode the 15-byte official GetButton/GetButtonByDeviceID response data.
    pub fn from_wire_response(button_code: u8, data: &[u8]) -> Result<Self, String> {
        if data.len() < 5 {
            return Err("按键映射响应过短".into());
        }
        if data[1] != button_code {
            return Err(format!("按键映射响应槽位不匹配：请求 {button_code}，响应 {}", data[1]));
        }
        if data[3] == 0xFF {
            return Err(format!("固件不支持按键槽位 {button_code}"));
        }
        let payload_len = data[4] as usize;
        if payload_len > data.len() - 5 {
            return Err(format!("按键映射负载长度异常：声明 {payload_len}，实际 {}", data.len() - 5));
        }
        Ok(ButtonMapping {
            button_code,
            action: ButtonAction::from_wire(data[3], &data[5..5 + payload_len]),
        })
    }

    /// Encode the official SetButton request data (without group/cmd header).
    pub fn to_wire_request(&self, profile: u8) -> Result<(u8, Vec<u8>), String> {
        if !STANDARD_BUTTON_CODES.contains(&self.button_code) {
            return Err(format!("不支持的物理按键槽位：{}", self.button_code));
        }
        let (type_code, payload) = self.action.to_wire()?;
        if payload.len() > 50 {
            return Err("按键动作负载超过 50 字节上限".into());
        }
        let mut data = vec![profile, self.button_code, 0, type_code, payload.len() as u8];
        data.extend_from_slice(&payload);
        Ok((type_code, data))
    }
}

pub fn default_button_mappings() -> Vec<ButtonMapping> {
    STANDARD_BUTTON_CODES
        .into_iter()
        .map(|code| ButtonMapping { button_code: code, action: ButtonAction::MouseButton { code } })
        .collect()
}

pub const MACRO_SLOT_COUNT: u8 = 4;
pub const MAX_MACRO_PAYLOAD: usize = 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReceiverState {
    pub supported: bool,
    pub connection: String,
    pub lcd_enabled: Option<bool>,
    /// Official HUB 1.0.46 `LCDParameterState`: g5:0x8A read / g5:0x0A write.
    pub parameter_enabled: Option<bool>,
    pub mic_enabled: Option<bool>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReceiverImageInfo {
    pub index: u8,
    pub size: u32,
    pub width: u16,
    pub height: u16,
    pub kind: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReceiverImagePreview {
    pub index: u8,
    pub size: u32,
    pub width: u16,
    pub height: u16,
    pub kind: u8,
    pub mime: String,
    pub data_url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiverImageSelection {
    /// Keep an image already stored in the receiver (raw bytes read on-device).
    pub keep_index: Option<u8>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub mime: String,
    #[serde(default)]
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiverImageApplyResult {
    pub count: usize,
    pub total_bytes: usize,
    pub backup_dir: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReceiverImageExport {
    pub index: u8,
    pub size: u32,
    pub width: u16,
    pub height: u16,
    pub kind: u8,
    pub path: String,
    #[serde(default)]
    pub png_path: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReceiverImageWriteResult {
    pub index: u8,
    pub size: u32,
    pub width: u16,
    pub height: u16,
    pub backup_path: String,
    pub readback_verified: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MacroMouseButton {
    Left,
    Right,
    Middle,
    Backward,
    Forward,
}

impl MacroMouseButton {
    /// Official recorder/reader mouse-button bitmask values.
    pub fn bit(self) -> u8 {
        match self {
            MacroMouseButton::Left => 1,
            MacroMouseButton::Right => 2,
            MacroMouseButton::Middle => 4,
            MacroMouseButton::Backward => 8,
            MacroMouseButton::Forward => 16,
        }
    }

    pub fn from_bit(bit: u8) -> Option<Self> {
        match bit {
            1 => Some(MacroMouseButton::Left),
            2 => Some(MacroMouseButton::Right),
            4 => Some(MacroMouseButton::Middle),
            8 => Some(MacroMouseButton::Backward),
            16 => Some(MacroMouseButton::Forward),
            _ => None,
        }
    }
}

/// High-level macro events supported by the first macro editor. Raw event
/// bytes use the official opcodes 2/3 (key down/up) and 32..35 (delays).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum MacroStep {
    KeyDown { key: u8 },
    KeyUp { key: u8 },
    /// Official opcode 9 (0x09): left/right Ctrl, Shift, Alt or GUI down mask.
    ModifierDown { modifier: u8 },
    /// Official opcode 10 (0x0A): modifier up mask.
    ModifierUp { modifier: u8 },
    Delay { ms: u32 },
    ScrollUp,
    ScrollDown,
    MouseDown { button: MacroMouseButton },
    MouseUp { button: MacroMouseButton },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MacroSlot {
    pub slot: u8,
    pub name: String,
    pub size: u32,
    pub steps: Vec<MacroStep>,
    pub raw: Vec<u8>,
    pub editable: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MacroSlotBackup {
    pub device_id: String,
    pub slot: u8,
    pub name: String,
    pub payload: Vec<u8>,
}

pub fn encode_macro_steps(steps: &[MacroStep]) -> Result<Vec<u8>, String> {
    if steps.is_empty() {
        return Err("宏至少需要一个事件（按键或延时）".into());
    }
    if steps.len() > 128 {
        return Err("宏事件数量最多 128 条".into());
    }
    let mut out = Vec::new();
    let mut mouse_mask = 0u8;
    for step in steps {
        match step {
            MacroStep::KeyDown { key } | MacroStep::KeyUp { key } => {
                if *key == 0 {
                    return Err("宏键盘事件缺少 HID 键码".into());
                }
                out.push(if matches!(step, MacroStep::KeyDown { .. }) { 2 } else { 3 });
                out.push(*key);
            }
            MacroStep::ModifierDown { modifier } | MacroStep::ModifierUp { modifier } => {
                if !matches!(modifier, 1 | 2 | 4 | 8 | 16 | 32 | 64 | 128) {
                    return Err(format!("宏修饰键必须为单个官方掩码位：0x{modifier:02X}"));
                }
                out.push(if matches!(step, MacroStep::ModifierDown { .. }) { 9 } else { 10 });
                out.push(*modifier);
            }
            MacroStep::Delay { ms } => {
                let ms = *ms;
                if !(1..=60_000).contains(&ms) {
                    return Err("宏延时必须在 1..=60000 ms 之间".into());
                }
                if ms <= 0xFF {
                    out.extend_from_slice(&[32, ms as u8]);
                } else if ms <= 0xFFFF {
                    out.extend_from_slice(&[33, (ms >> 8) as u8, ms as u8]);
                } else {
                    out.extend_from_slice(&[34, (ms >> 16) as u8, (ms >> 8) as u8, ms as u8]);
                }
            }
            MacroStep::ScrollUp => out.extend_from_slice(&[16, 1]),
            MacroStep::ScrollDown => out.extend_from_slice(&[16, 0]),
            MacroStep::MouseDown { button } => {
                let bit = button.bit();
                if mouse_mask & bit != 0 {
                    return Err("宏中同一鼠标按键在未松开前不能再次按下".into());
                }
                mouse_mask |= bit;
                // Official opcode 1 carries the cumulative held-button mask.
                out.extend_from_slice(&[1, mouse_mask]);
            }
            MacroStep::MouseUp { button } => {
                let bit = button.bit();
                if mouse_mask & bit == 0 {
                    return Err("宏中鼠标按键未按下就出现松开事件".into());
                }
                mouse_mask &= !bit;
                out.extend_from_slice(&[1, mouse_mask]);
            }
        }
    }
    if mouse_mask != 0 {
        return Err("宏结束时仍有未松开的鼠标按键，请补全松开事件".into());
    }
    if out.len() > MAX_MACRO_PAYLOAD {
        return Err(format!("宏数据 {} 字节，超过上限 {MAX_MACRO_PAYLOAD} 字节", out.len()));
    }
    Ok(out)
}

pub fn decode_macro_steps(raw: &[u8]) -> Result<Vec<MacroStep>, String> {
    let mut steps = Vec::new();
    let mut index = 0usize;
    let mut mouse_mask = 0u8;
    while index < raw.len() {
        let opcode = raw[index];
        let step = match opcode {
            2 | 3 => {
                if index + 1 >= raw.len() {
                    return Err("宏按键事件被截断".into());
                }
                let key = raw[index + 1];
                index += 2;
                if key == 0 {
                    return Err("宏键盘事件缺少 HID 键码".into());
                }
                if opcode == 2 { MacroStep::KeyDown { key } } else { MacroStep::KeyUp { key } }
            }
            9 | 10 => {
                if index + 1 >= raw.len() {
                    return Err("宏修饰键事件被截断".into());
                }
                let modifier = raw[index + 1];
                index += 2;
                if !matches!(modifier, 1 | 2 | 4 | 8 | 16 | 32 | 64 | 128) {
                    return Err(format!("宏修饰键事件掩码不是单个官方位：0x{modifier:02X}"));
                }
                if opcode == 9 { MacroStep::ModifierDown { modifier } } else { MacroStep::ModifierUp { modifier } }
            }
            32 => {
                if index + 1 >= raw.len() { return Err("宏 1 字节延时被截断".into()); }
                let ms = raw[index + 1] as u32;
                index += 2;
                if ms == 0 {
                    return Err("宏延时必须大于 0 ms".into());
                }
                MacroStep::Delay { ms }
            }
            33 => {
                if index + 2 >= raw.len() { return Err("宏 2 字节延时被截断".into()); }
                let ms = u16::from_be_bytes([raw[index + 1], raw[index + 2]]) as u32;
                index += 3;
                if ms == 0 {
                    return Err("宏延时必须大于 0 ms".into());
                }
                MacroStep::Delay { ms }
            }
            34 => {
                if index + 3 >= raw.len() { return Err("宏 3 字节延时被截断".into()); }
                let ms = ((raw[index + 1] as u32) << 16) | ((raw[index + 2] as u32) << 8) | raw[index + 3] as u32;
                index += 4;
                if ms == 0 {
                    return Err("宏延时必须大于 0 ms".into());
                }
                MacroStep::Delay { ms }
            }
            16 => {
                if index + 1 >= raw.len() { return Err("宏滚轮事件被截断".into()); }
                let up = raw[index + 1];
                index += 2;
                match up {
                    1 => MacroStep::ScrollUp,
                    0 => MacroStep::ScrollDown,
                    other => return Err(format!("宏滚轮事件包含无效方向值：0x{other:02X}")),
                }
            }
            1 => {
                if index + 1 >= raw.len() { return Err("宏鼠标按键事件被截断".into()); }
                let encoded = raw[index + 1];
                index += 2;
                if encoded & !0x1F != 0 {
                    return Err("宏鼠标事件包含未知的累积掩码位".into());
                }
                let pressed = encoded & !mouse_mask;
                let released = mouse_mask & !encoded;
                if pressed.count_ones() + released.count_ones() != 1 {
                    return Err("宏鼠标事件同时改变多个按键，本版本无法安全拆分".into());
                }
                if pressed != 0 {
                    let button = MacroMouseButton::from_bit(pressed)
                        .ok_or_else(|| "宏鼠标按下事件包含未知按键位".to_string())?;
                    mouse_mask = encoded;
                    MacroStep::MouseDown { button }
                } else if released != 0 {
                    let button = MacroMouseButton::from_bit(released)
                        .ok_or_else(|| "宏鼠标松开事件包含未知按键位".to_string())?;
                    mouse_mask = encoded;
                    MacroStep::MouseUp { button }
                } else {
                    return Err("宏鼠标事件状态未发生变化".into());
                }
            }
            other => return Err(format!("宏包含本版本尚未支持的原始事件操作码：0x{other:02X}")),
        };
        steps.push(step);
    }
    if mouse_mask != 0 {
        return Err("宏结束时仍有未松开的鼠标按键".into());
    }
    Ok(steps)
}
pub const DPI_MIN: u16 = 50;
pub const DPI_MAX: u16 = 30_000;
/// Highest catalog DPI ceiling accepted by generic normalization. Per-model
/// validation below applies the actual limit (30000 for most models, 50000
/// for Beast X V2); DPI_MAX remains the default UI default/slider ceiling.
pub const DPI_PROTOCOL_MAX: u16 = 50_000;
pub const SLEEP_DISABLED: u16 = 0xFFFF;
pub const POLLING_RATES: [u16; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];
pub const LOD_VALUES: [f32; 3] = [0.7, 1.0, 2.0];
/// Superset of protocol-valid LOD values across all catalog models (including
/// HUAN M's 0.7..1.7 mm 0.1 mm steps); per-model validation enforces exact support.
pub const LOD_PROTOCOL_VALUES: [f32; 12] = [
    0.7, 0.8, 0.9, 1.0, 1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 1.7, 2.0,
];
pub const AUTO_RUNTIME_IDLE_MESSAGE: &str = "正在初始化前台应用监听";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DpiStage {
    pub x: u16,
    pub y: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WheelLighting {
    /// 0 = off, 4 = steady, 5 = breathing.
    pub mode: u8,
    /// Uppercase #RRGGBB.
    pub color: String,
    /// Raw brightness, 0..255.
    pub brightness: u8,
    /// Breathing speed, 0..6.
    pub speed: u8,
    /// Complete 24-byte wheel payload (mode, flag, speed, 21-byte palette).
    #[serde(default)]
    pub raw_effect: Vec<u8>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSettings {
    pub id: u8,
    /// Name reported by the device when available; the UI overlays a local alias.
    #[serde(default)]
    pub device_name: String,
    pub dpi_stage_count: u8,
    /// Always six entries; only the first `dpi_stage_count` are active.
    pub dpi_stages: Vec<DpiStage>,
    pub active_dpi_stage: u8,
    pub active_dpi_x: u16,
    pub active_dpi_y: u16,
    #[serde(default)]
    pub independent_xy: bool,
    #[serde(default)]
    pub special_dpi_active: bool,
    pub polling_rate: u16,
    pub lod_mm: f32,
    pub debounce_ms: u8,
    /// Seconds; 65535 or 0 means sleep timer disabled.
    pub sleep_seconds: u16,
    pub angle_tune_deg: i8,
    pub angle_snap: bool,
    pub motion_sync: bool,
    pub button_combine: bool,
    pub hyper_mode: bool,
    pub ripple_control: bool,
    pub tracking_mode: bool,
    /// Board DPI stage LED colors, six `#RRGGBB` entries. Missing values in
    /// older data are filled with the official default palette.
    #[serde(default = "default_dpi_stage_colors")]
    pub dpi_stage_colors: Vec<String>,
    /// DPI indicator LED enable. Only writable on models advertising support.
    #[serde(default)]
    pub dpi_indicator: bool,
    /// Physical button actions for this onboard profile. Empty means the backup
    /// or local profile predates button support and must not rewrite buttons.
    #[serde(default)]
    pub buttons: Vec<ButtonMapping>,
    pub lighting: WheelLighting,
    /// Exact V2-only settings. None means unknown/not applicable and must not
    /// cause extension commands to be sent to other models.
    #[serde(default, rename = "beastXv2")]
    pub beast_x_v2: Option<crate::beast_x_v2::V2ProfileSettings>,
}

impl ProfileSettings {
    pub fn default_for(id: u8) -> Self {
        let stages = default_dpi_stages();
        Self {
            id,
            device_name: format!("配置 {id}"),
            dpi_stage_count: 2,
            active_dpi_x: stages[0].x,
            active_dpi_y: stages[0].y,
            dpi_stages: stages,
            active_dpi_stage: 1,
            independent_xy: false,
            special_dpi_active: false,
            polling_rate: 1000,
            lod_mm: 1.0,
            debounce_ms: 4,
            sleep_seconds: 300,
            angle_tune_deg: 0,
            angle_snap: false,
            motion_sync: true,
            button_combine: true,
            hyper_mode: true,
            ripple_control: false,
            tracking_mode: true,
            dpi_stage_colors: default_dpi_stage_colors(),
            dpi_indicator: false,
            buttons: default_button_mappings(),
            lighting: WheelLighting {
                mode: 4,
                color: "#FFFFFF".into(),
                brightness: 255,
                speed: 6,
                raw_effect: default_wheel_effect(),
            },
            beast_x_v2: None,
        }
    }

    /// Validate bounds and normalize derived fields before writing to hardware.
    pub fn validate_and_normalize(&mut self) -> Result<(), String> {
        self.validate_and_normalize_with_dpi(DPI_MIN, 50)
    }

    /// Model-aware variant: the catalog supplies each model's real DPI floor
    /// and step (HUAN 50/50; Scyrox V6S PAWNext1-class sensor 100/1).
    pub fn validate_and_normalize_with_dpi(&mut self, dpi_min: u16, dpi_step: u16) -> Result<(), String> {
        let dpi_min = dpi_min.max(1);
        let dpi_step = dpi_step.max(1);
        if !(1..=PROFILE_COUNT).contains(&self.id) {
            return Err(format!("配置槽位必须在 1..=3 之间，收到 {}", self.id));
        }
        if self.dpi_stages.len() != MAX_DPI_STAGES {
            return Err(format!(
                "DPI 阶段必须保留 6 个槽位，收到 {} 个",
                self.dpi_stages.len()
            ));
        }
        if !(1..=MAX_DPI_STAGES as u8).contains(&self.dpi_stage_count) {
            return Err("启用的 DPI 阶段数必须在 1..=6 之间".into());
        }
        if !self.independent_xy {
            for stage in &mut self.dpi_stages {
                stage.y = stage.x;
            }
        }
        for (index, stage) in self.dpi_stages.iter().enumerate() {
            for (axis, value) in [("X", stage.x), ("Y", stage.y)] {
                if !(dpi_min..=DPI_PROTOCOL_MAX).contains(&value) || (value - dpi_min) % dpi_step != 0 {
                    return Err(format!(
                        "第 {} 阶段 {axis} 轴 DPI 须按 {dpi_step} 步进且在 {dpi_min}..=50000 之间，收到 {value}",
                        index + 1
                    ));
                }
            }
        }
        if !(1..=self.dpi_stage_count).contains(&self.active_dpi_stage) {
            return Err("当前 DPI 阶段必须落在已启用的阶段内".into());
        }
        let stage = &self.dpi_stages[(self.active_dpi_stage - 1) as usize];
        self.active_dpi_x = stage.x;
        self.active_dpi_y = stage.y;
        if !POLLING_RATES.contains(&self.polling_rate) {
            return Err(format!("不支持的回报率：{} Hz", self.polling_rate));
        }
        if !LOD_PROTOCOL_VALUES
            .iter()
            .any(|v| (v - self.lod_mm).abs() < 0.005)
        {
            return Err(format!("不支持的静默高度：{} mm", self.lod_mm));
        }
        if self.debounce_ms > 15 {
            return Err("按键消抖必须在 0..=15 ms 之间".into());
        }
        if self.sleep_seconds != SLEEP_DISABLED && self.sleep_seconds > 1800 {
            return Err("休眠时间必须在 0..=1800 秒之间，或设为关闭".into());
        }
        if !(-30..=30).contains(&self.angle_tune_deg) {
            return Err("角度调整必须在 -30°..=30° 之间".into());
        }
        if self.dpi_stage_colors.len() != MAX_DPI_STAGES {
            return Err(format!(
                "DPI 阶段指示灯色必须为 {MAX_DPI_STAGES} 个颜色，收到 {} 个",
                self.dpi_stage_colors.len()
            ));
        }
        for color in &mut self.dpi_stage_colors {
            let rgb = parse_hex_color(color)?;
            *color = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
        }
        if !self.buttons.is_empty() {
            self.buttons.sort_by_key(|mapping| mapping.button_code);
            let codes: Vec<u8> = self.buttons.iter().map(|mapping| mapping.button_code).collect();
            if codes != STANDARD_BUTTON_CODES {
                return Err(format!(
                    "按键映射必须完整覆盖物理按键槽位 1..=5 且不重复，收到 {codes:?}"
                ));
            }
            for mapping in &mut self.buttons {
                mapping.action.validate_and_normalize()?;
            }
            if !self.buttons.iter().any(|mapping| {
                mapping.action == ButtonAction::MouseButton { code: 1 }
            }) {
                return Err("至少保留一个左键，已阻止写入该按键方案".into());
            }
        }

        self.lighting.validate_and_normalize()?;
        if let Some(v2) = &self.beast_x_v2 {
            v2.validate().map_err(|err| format!("BEAST X V2 专属设置无效：{err}"))?;
        }
        Ok(())
    }

    pub fn active_dpi(&self) -> DpiStage {
        DpiStage {
            x: self.active_dpi_x,
            y: self.active_dpi_y,
        }
    }

    /// Compare only values persisted on the device, ignoring UI-only fields.
    pub fn semantically_equal(&self, other: &Self) -> bool {
        self.id == other.id
            && self.dpi_stage_count == other.dpi_stage_count
            && self.active_dpi_stages_equal(other)
            && self.active_dpi_stage == other.active_dpi_stage
            && self.independent_xy == other.independent_xy
            && self.polling_rate == other.polling_rate
            && (self.lod_mm - other.lod_mm).abs() < 0.005
            && self.debounce_ms == other.debounce_ms
            && self.sleep_seconds == other.sleep_seconds
            && self.angle_tune_deg == other.angle_tune_deg
            && self.angle_snap == other.angle_snap
            && self.motion_sync == other.motion_sync
            && self.button_combine == other.button_combine
            && self.hyper_mode == other.hyper_mode
            && self.ripple_control == other.ripple_control
            && self.tracking_mode == other.tracking_mode
            && self.dpi_stage_colors == other.dpi_stage_colors
            && self.dpi_indicator == other.dpi_indicator
            && self.buttons == other.buttons
            && self.lighting == other.lighting
            && self.beast_x_v2 == other.beast_x_v2
    }

    /// Inactive DPI slots are not returned by the device, so they carry no
    /// persistence guarantee. Compare only slots covered by `dpi_stage_count`.
    pub fn active_dpi_stages_equal(&self, other: &Self) -> bool {
        if self.dpi_stage_count != other.dpi_stage_count
            || self.dpi_stages.len() < self.dpi_stage_count as usize
            || other.dpi_stages.len() < other.dpi_stage_count as usize
        {
            return false;
        }
        let count = self.dpi_stage_count as usize;
        self.dpi_stages[..count] == other.dpi_stages[..count]
    }
}

impl WheelLighting {
    pub fn validate_and_normalize(&mut self) -> Result<(), String> {
        if ![0, 1, 2, 4, 5, 6].contains(&self.mode) {
            return Err(format!(
                "灯效模式 0x{:02X} 不在官方目录声明的效果码范围内",
                self.mode
            ));
        }
        let rgb = parse_hex_color(&self.color)?;
        self.color = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
        if self.mode == 5 && self.speed == 0 {
            self.speed = 6;
        }
        if self.speed > 6 {
            return Err("滚轮灯效速度必须在 0..=6 之间".into());
        }
        if self.raw_effect.len() != 24 {
            return Err(format!(
                "滚轮灯效原始负载必须为 24 字节，收到 {} 字节",
                self.raw_effect.len()
            ));
        }
        if self.raw_effect[1] != 0 {
            return Err("检测到未验证的灯效标志位，已阻止写入以保护设备".into());
        }
        self.raw_effect[0] = self.mode;
        self.raw_effect[2] = self.speed;
        self.raw_effect[3..6].copy_from_slice(&rgb);
        Ok(())
    }
}

pub fn parse_hex_color(value: &str) -> Result<[u8; 3], String> {
    let trimmed = value.trim();
    let text = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if text.len() != 6 || !text.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("颜色必须为 #RRGGBB，收到 {value}"));
    }
    let r = u8::from_str_radix(&text[0..2], 16).map_err(|_| "颜色格式错误")?;
    let g = u8::from_str_radix(&text[2..4], 16).map_err(|_| "颜色格式错误")?;
    let b = u8::from_str_radix(&text[4..6], 16).map_err(|_| "颜色格式错误")?;
    Ok([r, g, b])
}

fn default_dpi_stages() -> Vec<DpiStage> {
    let values = [800, 1600, 3200, 6400, 12000, 24000];
    values
        .into_iter()
        .map(|v| DpiStage { x: v, y: v })
        .collect()
}

pub fn default_dpi_stage_colors() -> Vec<String> {
    ["#FF0000", "#0000FF", "#00FF00", "#FFFF00", "#00FFFF", "#FF00FF"]
        .into_iter()
        .map(str::to_string)
        .collect()
}

fn default_wheel_effect() -> Vec<u8> {
    let mut raw = vec![0u8; 24];
    raw[0] = 4;
    raw[1] = 0;
    raw[2] = 6;
    raw[3..6].copy_from_slice(&[255, 255, 255]);
    raw
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceSnapshot {
    pub model: String,
    /// "wired" or "receiver".
    pub connection: String,
    pub connection_label: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub device_pid: u16,
    pub firmware: String,
    #[serde(default)]
    pub receiver_firmware: Option<String>,
    #[serde(default)]
    pub receiver_available: bool,
    #[serde(default)]
    pub battery_percent: Option<u8>,
    #[serde(default)]
    pub charging: bool,
    pub active_profile: u8,
    pub profile_count: u8,
    pub profiles: Vec<ProfileSettings>,
    #[serde(default)]
    pub connected: bool,
    #[serde(default)]
    pub demo: bool,
    pub read_at: String,
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppRule {
    pub id: String,
    /// Executable file name, e.g. "VALORANT-Win64-Shipping.exe".
    pub process_name: String,
    /// Optional case-insensitive substring matched against the top-level window title.
    #[serde(default)]
    pub window_title_contains: String,
    /// Onboard profile 1..=3.
    pub profile: u8,
    pub enabled: bool,
    #[serde(default)]
    pub note: String,
    #[serde(default = "now_iso")]
    pub created_at: String,
}

impl AppRule {
    pub fn validate(&mut self) -> Result<(), String> {
        self.process_name = self.process_name.trim().to_string();
        self.window_title_contains = self.window_title_contains.trim().to_string();
        self.note = self.note.trim().to_string();
        if self.process_name.is_empty() || self.process_name.chars().count() > 260 {
            return Err("请填写有效的可执行文件名（1–260 个字符）".into());
        }
        if self.process_name.contains(['\\', '/', '\0']) {
            return Err("可执行文件名只填写文件名部分，例如 game.exe".into());
        }
        if self.window_title_contains.chars().count() > 200 {
            return Err("窗口标题关键词不能超过 200 个字符".into());
        }
        if self.id.trim().is_empty() {
            self.id = new_id("rule");
        }
        if !(1..=PROFILE_COUNT).contains(&self.profile) {
            return Err("规则目标配置必须在 1..=3 之间".into());
        }
        Ok(())
    }
}

/// v2 automatic-switch target for one logical device inside a scene rule.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TargetSpec {
    Onboard { slot: u8 },
    Local {
        #[serde(rename = "profileId")]
        profile_id: String,
    },
    Keep,
}

impl Default for TargetSpec {
    fn default() -> Self {
        Self::Keep
    }
}

impl TargetSpec {
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::Onboard { slot } if !(1..=GENERIC_ONBOARD_TARGET_LIMIT).contains(slot) => {
                Err("目标配置槽位必须在 1..=4 之间".into())
            }
            Self::Local { profile_id } if profile_id.trim().is_empty() => {
                Err("本地软件配置目标缺少 profileId".into())
            }
            Self::Local { profile_id } if profile_id.len() > 80 => {
                Err("本地软件配置 ID 过长".into())
            }
            _ => Ok(()),
        }
    }

    pub fn is_keep(&self) -> bool {
        matches!(self, Self::Keep)
    }
}

/// A logical device known to the local hub. A physical mouse may later be
/// represented by one record with multiple channel bindings.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceRecord {
    pub id: String,
    /// Stable model key from `catalog::all_models()`.
    pub model_key: String,
    pub display_name: String,
    #[serde(default)]
    pub demo: bool,
    /// Legacy v1 per-device target kept for data compatibility. Automatic
    /// switching uses the explicit persisted default configuration instead.
    #[serde(default)]
    pub fallback: TargetSpec,
    #[serde(default)]
    pub preferred_channel: Option<String>,
    #[serde(default = "now_iso")]
    pub created_at: String,
}

impl DeviceRecord {
    pub fn validate(&mut self) -> Result<(), String> {
        if self.id.trim().is_empty()
            || self.id.len() > 80
            || !self
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err("设备 ID 非法".into());
        }
        let model = crate::catalog::find_by_key(&self.model_key)
            .ok_or_else(|| format!("未知万灵型号：{}", self.model_key))?;
        self.model_key = model.key.clone();
        self.display_name = self.display_name.trim().chars().take(40).collect();
        if self.display_name.is_empty() {
            return Err("设备显示名称不能为空".into());
        }
        self.fallback.validate()?;
        Ok(())
    }
}

/// A scene rule replaces the v1 single-profile AppRule. The same foreground
/// application can select a different target for every logical device.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SceneRule {
    pub id: String,
    pub process_name: String,
    #[serde(default)]
    pub window_title_contains: String,
    pub enabled: bool,
    /// "all" applies to every device (now and future); "devices" restricts to
    /// the explicit `device_ids` list.
    #[serde(default = "default_scene_scope")]
    pub scope: String,
    #[serde(default)]
    pub device_ids: Vec<String>,
    /// Keys: "device:<id>", "model:<model_key>", "default".
    #[serde(default)]
    pub targets: BTreeMap<String, TargetSpec>,
    #[serde(default)]
    pub note: String,
    #[serde(default = "now_iso")]
    pub created_at: String,
}

fn default_scene_scope() -> String {
    "all".into()
}

impl SceneRule {
    pub fn validate(&mut self) -> Result<(), String> {
        self.process_name = self.process_name.trim().to_string();
        self.window_title_contains = self.window_title_contains.trim().to_string();
        self.note = self.note.trim().to_string();
        if self.process_name.is_empty() || self.process_name.chars().count() > 260 {
            return Err("请填写有效的可执行文件名（1–260 个字符）".into());
        }
        if self.process_name.contains(['\\', '/', '\0']) {
            return Err("可执行文件名只填写文件名部分，例如 game.exe".into());
        }
        if self.window_title_contains.chars().count() > 200 {
            return Err("窗口标题关键词不能超过 200 个字符".into());
        }
        if self.note.chars().count() > 240 {
            return Err("规则备注不能超过 240 个字符".into());
        }
        if self.id.trim().is_empty() {
            self.id = new_id("scene");
        }
        if self.scope != "all" && self.scope != "devices" {
            return Err("场景作用域必须是 all 或 devices".into());
        }
        if self.scope == "devices" && self.device_ids.is_empty() {
            return Err("仅指定设备的场景至少选择一台设备".into());
        }
        self.device_ids.sort();
        self.device_ids.dedup();
        for key in self.targets.keys() {
            let valid = key == "default"
                || key.strip_prefix("device:").is_some_and(|v| !v.trim().is_empty())
                || key
                    .strip_prefix("model:")
                    .is_some_and(|v| {
                        crate::catalog::find_by_key(v).is_some()
                            || v == crate::scyrox::V6S_MODEL_KEY
                            || v == crate::oyrein::OYREIN_MODEL_KEY
                    });
            if !valid {
                return Err(format!("场景目标键无效：{key}"));
            }
        }
        for (key, target) in &self.targets {
            target.validate()?;
            let default_applies_oyrein = self.scope == "all"
                || (self.scope == "devices"
                    && self.device_ids.iter().any(|id| id == crate::oyrein::OYREIN_DEVICE_ID));
            let identity_is_oyrein = key.as_str() == format!("device:{}", crate::oyrein::OYREIN_DEVICE_ID).as_str()
                || key.as_str() == format!("model:{}", crate::oyrein::OYREIN_MODEL_KEY).as_str()
                || (key == "default" && default_applies_oyrein);
            if !identity_is_oyrein {
                continue;
            }
            if let TargetSpec::Local { .. } = target {
                return Err("由刃场景目标不支持软件本地配置".into());
            }
            if let TargetSpec::Onboard { slot } = target {
                if !(1..=crate::oyrein::OYREIN_PROFILE_COUNT).contains(slot) {
                    return Err("由刃场景目标仅支持板载配置 1..3".into());
                }
            }
        }
        Ok(())
    }

    pub fn applies_to(&self, device: &DeviceRecord) -> bool {
        self.applies_to_identity(&device.id)
    }

    /// Provider-neutral scope check used by non-WLMouse devices as well.
    pub fn applies_to_identity(&self, device_id: &str) -> bool {
        self.enabled
            && (self.scope == "all" || self.device_ids.iter().any(|id| id == device_id))
    }

    pub fn matches_app(&self, app: &ForegroundApp) -> bool {
        if app.process_name.trim().is_empty() {
            return false;
        }
        if !self
            .process_name
            .trim()
            .eq_ignore_ascii_case(app.process_name.trim())
        {
            return false;
        }
        let keyword = self.window_title_contains.trim().to_lowercase();
        keyword.is_empty() || app.window_title.to_lowercase().contains(&keyword)
    }

    pub fn resolve_target(&self, device: &DeviceRecord) -> TargetSpec {
        self.resolve_target_for_identity(&device.id, &device.model_key)
    }

    /// Resolve a scene target without requiring a WLMouse catalog record.
    /// Explicit device ID takes priority, then model key, then default.
    pub fn resolve_target_for_identity(&self, device_id: &str, model_key: &str) -> TargetSpec {
        self.targets
            .get(&format!("device:{device_id}"))
            .or_else(|| self.targets.get(&format!("model:{model_key}")))
            .or_else(|| self.targets.get("default"))
            .cloned()
            .unwrap_or(TargetSpec::Keep)
    }
}

/// A local software profile is a complete settings snapshot that can be applied
/// to a device without requiring an additional onboard slot.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LocalProfile {
    pub id: String,
    pub device_id: String,
    pub name: String,
    pub settings: ProfileSettings,
    #[serde(default = "now_iso")]
    pub created_at: String,
    #[serde(default = "now_iso")]
    pub updated_at: String,
}

impl LocalProfile {
    pub fn validate(&mut self) -> Result<(), String> {
        self.name = self.name.trim().chars().take(32).collect();
        if self.name.is_empty() {
            return Err("本地配置名称不能为空".into());
        }
        if self.id.trim().is_empty() {
            self.id = new_id("local");
        }
        if self.id.len() > 80
            || !self
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err("本地配置 ID 非法".into());
        }
        self.updated_at = now_iso();
        Ok(())
    }
}

/// Persistent snapshot of a real device taken before the first local software
/// profile is applied. Leaving local-profile mode restores this baseline.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SoftwareSession {
    pub device_id: String,
    pub profile_id: String,
    pub workspace_slot: u8,
    pub baseline: DeviceSnapshot,
    pub started_at: String,
}

/// Per-device summary sent to the UI (connection state, capabilities, fallback).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub id: String,
    pub model_key: String,
    pub model_name: String,
    pub model_name_en: String,
    pub display_name: String,
    pub demo: bool,
    pub support_level: String,
    pub ui_folder: String,
    pub capabilities: ModelCapabilities,
    pub connected: bool,
    #[serde(default)]
    pub sleeping: bool,
    pub connection_label: String,
    pub firmware: String,
    #[serde(default)]
    pub battery_percent: Option<u8>,
    #[serde(default)]
    pub charging: bool,
    pub active_profile: u8,
    pub profile_count: u8,
    pub fallback: TargetSpec,
    /// User-selected default configuration used when no scene matches.
    #[serde(default)]
    pub default_target: TargetSpec,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub active_local_profile_id: Option<String>,
}

/// Per-device result of the latest automation evaluation.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceRuntimeView {
    pub device_id: String,
    pub display_name: String,
    pub model_key: String,
    /// disabled, observing, candidate, switched, restored, manual_hold, error, offline.
    pub state: String,
    pub message: String,
    pub matched_rule_id: Option<String>,
    pub target: Option<TargetSpec>,
    pub target_label: String,
    pub active_profile: u8,
    pub active_local_profile_id: Option<String>,
    pub candidate_since: Option<String>,
    pub suppressed_process: Option<String>,
    pub last_switch: Option<LastSwitch>,
    pub connected: bool,
    pub error: Option<String>,
}

impl Default for DeviceRuntimeView {
    fn default() -> Self {
        Self {
            device_id: String::new(),
            display_name: String::new(),
            model_key: String::new(),
            state: "observing".into(),
            message: String::new(),
            matched_rule_id: None,
            target: None,
            target_label: "保持当前".into(),
            active_profile: 1,
            active_local_profile_id: None,
            candidate_since: None,
            suppressed_process: None,
            last_switch: None,
            connected: false,
            error: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileMeta {
    pub slot: u8,
    pub alias: String,
    /// Accent color used for the profile tab and rule chips.
    pub color: String,
    /// Icon key chosen by the UI.
    pub icon: String,
    #[serde(default)]
    pub note: String,
}

impl Default for ProfileMeta {
    fn default() -> Self {
        Self {
            slot: 1,
            alias: String::new(),
            color: "#2AC8A5".into(),
            icon: "gamepad".into(),
            note: String::new(),
        }
    }
}

impl ProfileMeta {
    pub fn defaults() -> Vec<Self> {
        vec![
            Self {
                slot: 1,
                alias: "配置 1".into(),
                color: "#2AC8A5".into(),
                icon: "gamepad".into(),
                note: "日常与竞技".into(),
            },
            Self {
                slot: 2,
                alias: "配置 2".into(),
                color: "#5B8CFF".into(),
                icon: "briefcase".into(),
                note: "办公与创作".into(),
            },
            Self {
                slot: 3,
                alias: "配置 3".into(),
                color: "#F08A5D".into(),
                icon: "music".into(),
                note: "影音与休闲".into(),
            },
        ]
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub auto_switch_enabled: bool,
    /// Stabilization delay before a foreground change is committed (0..=3000 ms).
    pub debounce_ms: u64,
    /// Legacy v1 fallback kept for migration compatibility.
    pub fallback_profile: Option<u8>,
    pub start_on_login: bool,
    pub start_minimized: bool,
    /// "light" or "dark".
    pub theme: String,
    /// Enables the virtual HUAN device so every flow can be exercised offline.
    pub demo_mode: bool,
    pub minimize_to_tray: bool,
    /// Optional absolute path to the official HUB executable used as the
    /// firmware/driver update entry. This app never writes firmware itself.
    #[serde(default)]
    pub official_hub_path: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            auto_switch_enabled: true,
            debounce_ms: 150,
            fallback_profile: None,
            start_on_login: false,
            start_minimized: false,
            theme: "light".into(),
            demo_mode: false,
            minimize_to_tray: true,
            official_hub_path: None,
        }
    }
}

pub fn is_disallowed_network_or_device_path(trimmed: &str) -> bool {
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2
        && matches!(bytes[0], b'\\' | b'/')
        && matches!(bytes[1], b'\\' | b'/')
    {
        return true;
    }
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        match std::path::Path::new(trimmed).components().next() {
            Some(Component::Prefix(prefix)) => !matches!(prefix.kind(), Prefix::Disk(_)),
            _ => false,
        }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

impl AppSettings {
    pub fn validate(&mut self) -> Result<(), String> {
        if self.debounce_ms > 3000 {
            return Err("切换防抖必须在 0..=3000 ms 之间".into());
        }
        if let Some(profile) = self.fallback_profile {
            if !(1..=PROFILE_COUNT).contains(&profile) {
                return Err("默认配置必须在 1..=3 之间".into());
            }
        }
        if !["light", "dark"].contains(&self.theme.as_str()) {
            self.theme = "light".into();
        }
        if let Some(path) = &mut self.official_hub_path {
            let trimmed = path.trim().to_string();
            if trimmed.is_empty() {
                self.official_hub_path = None;
            } else {
                if trimmed.chars().count() > 512 {
                    return Err("官方 HUB 路径过长（最多 512 字符）".into());
                }
                if is_disallowed_network_or_device_path(&trimmed) {
                    return Err("官方 HUB 路径不支持网络共享或 UNC 路径".into());
                }
                let p = std::path::Path::new(&trimmed);
                if !p.is_absolute()
                    || p.extension().and_then(|ext| ext.to_str()).map(|ext| ext.eq_ignore_ascii_case("exe")) != Some(true)
                {
                    return Err("官方 HUB 路径必须是绝对 .exe 文件路径".into());
                }
                *path = trimmed;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ActivityEvent {
    pub id: String,
    pub timestamp: String,
    /// auto-switch, manual, rule, device, settings, error, system.
    pub kind: String,
    pub title: String,
    pub detail: String,
    #[serde(default)]
    pub profile: Option<u8>,
    #[serde(default)]
    pub process: Option<String>,
    /// auto, manual, system.
    pub source: String,
}

impl ActivityEvent {
    pub fn new(
        kind: &str,
        title: impl Into<String>,
        detail: impl Into<String>,
        profile: Option<u8>,
        process: Option<String>,
        source: &str,
    ) -> Self {
        Self {
            id: new_id("evt"),
            timestamp: now_iso(),
            kind: kind.into(),
            title: title.into(),
            detail: detail.into(),
            profile,
            process,
            source: source.into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct ForegroundApp {
    pub process_name: String,
    pub executable_path: String,
    pub window_title: String,
    pub pid: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LastSwitch {
    pub timestamp: String,
    pub process_name: String,
    pub profile: u8,
    pub rule_id: Option<String>,
    pub source: String,
    pub success: bool,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AutoRuntime {
    /// idle, disabled, observing, candidate, switched, restored, no_device, manual_hold, error.
    pub state: String,
    pub message: String,
    pub current_app: Option<ForegroundApp>,
    pub matched_rule_id: Option<String>,
    pub target_profile: Option<u8>,
    pub candidate_since: Option<String>,
    pub last_switch: Option<LastSwitch>,
    pub suppressed_process: Option<String>,
    pub device_connected: bool,
    pub demo_mode: bool,
    /// Per-logical-device automation state (v2). The fields above mirror the
    /// currently selected device for compatibility with v1 pages and tests.
    #[serde(default)]
    pub devices: Vec<DeviceRuntimeView>,
}

impl Default for AutoRuntime {
    fn default() -> Self {
        Self {
            state: "idle".into(),
            message: "正在初始化前台应用监听".into(),
            current_app: None,
            matched_rule_id: None,
            target_profile: None,
            candidate_since: None,
            last_switch: None,
            suppressed_process: None,
            device_connected: false,
            demo_mode: false,
            devices: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveState {
    pub device: Option<DeviceSnapshot>,
    pub runtime: AutoRuntime,
    pub activity: Vec<ActivityEvent>,
    pub settings: AppSettings,
    pub connected: bool,
    pub device_error: Option<String>,
    #[serde(default)]
    pub devices: Vec<DeviceInfo>,
    #[serde(default)]
    pub selected_device_id: Option<String>,
    #[serde(default)]
    pub scenes: Vec<SceneRule>,
    #[serde(default)]
    pub local_profiles: Vec<LocalProfile>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapState {
    pub app_version: String,
    pub data_dir: String,
    pub device: Option<DeviceSnapshot>,
    pub runtime: AutoRuntime,
    pub activity: Vec<ActivityEvent>,
    pub rules: Vec<AppRule>,
    pub profile_meta: Vec<ProfileMeta>,
    pub settings: AppSettings,
    pub backups: Vec<BackupInfo>,
    pub connected: bool,
    pub device_error: Option<String>,
    pub platform: String,
    pub huan_supported: bool,
    #[serde(default)]
    pub devices: Vec<DeviceInfo>,
    #[serde(default)]
    pub selected_device_id: Option<String>,
    #[serde(default)]
    pub scenes: Vec<SceneRule>,
    #[serde(default)]
    pub local_profiles: Vec<LocalProfile>,
    #[serde(default)]
    pub migrated_from_v1: bool,
    #[serde(default)]
    pub catalog_version: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub id: String,
    pub created_at: String,
    pub reason: String,
    pub firmware: String,
    pub connection: String,
    pub active_profile: u8,
    pub size_bytes: u64,
    #[serde(default)]
    pub device_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupFile {
    pub version: u32,
    pub id: String,
    pub created_at: String,
    pub reason: String,
    pub snapshot: DeviceSnapshot,
    #[serde(default)]
    pub device_id: Option<String>,
    /// Set only for macro backups; ordinary profile backups leave it None.
    #[serde(default)]
    pub macro_backup: Option<MacroSlotBackup>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HubConfig {
    pub version: u32,
    pub exported_at: String,
    pub app_version: String,
    pub settings: AppSettings,
    #[serde(default)]
    pub rules: Vec<AppRule>,
    #[serde(default)]
    pub profile_meta: Vec<ProfileMeta>,
    #[serde(default)]
    pub devices: Vec<DeviceRecord>,
    #[serde(default)]
    pub selected_device_id: Option<String>,
    #[serde(default)]
    pub scenes: Vec<SceneRule>,
    #[serde(default)]
    pub local_profiles: Vec<LocalProfile>,
    #[serde(default)]
    pub device_meta: BTreeMap<String, Vec<ProfileMeta>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub path: String,
    pub file_name: String,
    pub json: String,
}

pub fn now_iso() -> String {
    OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into())
}

fn new_id(prefix: &str) -> String {
    static NEXT_ID_SEQ: AtomicU64 = AtomicU64::new(0);
    let nanos = OffsetDateTime::now_utc().unix_timestamp_nanos();
    let seq = NEXT_ID_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{nanos:x}-{seq:x}")
}

#[cfg(test)]
mod macro_modifier_tests {
    use super::*;

    #[test]
    fn official_opcode_9_and_10_round_trip_all_modifier_bits() {
        for modifier in [1u8, 2, 4, 8, 16, 32, 64, 128] {
            let steps = vec![MacroStep::ModifierDown { modifier }, MacroStep::ModifierUp { modifier }];
            let encoded = encode_macro_steps(&steps).unwrap();
            assert_eq!(encoded, vec![9, modifier, 10, modifier]);
            assert_eq!(decode_macro_steps(&encoded).unwrap(), steps);
        }
        for invalid in [0u8, 3, 0x80 | 1, 255] {
            assert!(encode_macro_steps(&[MacroStep::ModifierDown { modifier: invalid }]).is_err());
            assert!(decode_macro_steps(&[9, invalid]).is_err());
        }
        assert!(decode_macro_steps(&[9]).is_err());
        assert!(decode_macro_steps(&[10]).is_err());
    }
}

#[cfg(test)]
mod v2_profile_persistence_tests {
    use super::*;
    use crate::beast_x_v2::{BhopDirection, V2ProfileSettings};

    #[test]
    fn legacy_profile_without_v2_field_deserializes_and_keeps_absent_extension() {
        let legacy = ProfileSettings::default_for(2);
        let mut value = serde_json::to_value(&legacy).unwrap();
        assert!(value.get("beastXv2").is_some_and(|field| field.is_null()));
        value.as_object_mut().unwrap().remove("beastXv2");
        let restored: ProfileSettings = serde_json::from_value(value).unwrap();
        assert!(restored.beast_x_v2.is_none());
        assert!(legacy.semantically_equal(&restored));
    }

    #[test]
    fn v2_extension_survives_json_roundtrip_and_participates_in_semantic_diff() {
        let common = ProfileSettings::default_for(1);
        let mut extended = common.clone();
        extended.beast_x_v2 = Some(V2ProfileSettings::default());
        assert!(!common.semantically_equal(&extended));
        assert_ne!(common.beast_x_v2, extended.beast_x_v2);
        let json = serde_json::to_string(&extended).unwrap();
        assert!(json.contains("\"beastXv2\":{"));
        let decoded: ProfileSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, extended);
        assert!(decoded.semantically_equal(&extended));

        let mut bhop_changed = extended.clone();
        bhop_changed.beast_x_v2.as_mut().unwrap().bhop.direction = BhopDirection::Down;
        assert!(!bhop_changed.semantically_equal(&extended));
        let mut curve_changed = extended.clone();
        curve_changed.beast_x_v2.as_mut().unwrap().dynamic_dpi.points[0].ratio_hundredths = 101;
        assert!(!curve_changed.semantically_equal(&extended));
        assert!(extended.validate_and_normalize().is_ok());
        curve_changed.beast_x_v2.as_mut().unwrap().dynamic_dpi.points[0].ratio_hundredths = 801;
        assert!(curve_changed.validate_and_normalize().is_err());
    }
}

#[cfg(test)]
mod oyrein_target_policy_tests {
    use super::*;

    fn scene(scope: &str, ids: &[&str], targets: &[(&str, TargetSpec)]) -> SceneRule {
        SceneRule {
            id: "oyrein-policy".into(),
            process_name: "game.exe".into(),
            window_title_contains: String::new(),
            enabled: true,
            scope: scope.into(),
            device_ids: ids.iter().map(|id| (*id).to_string()).collect(),
            targets: targets.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect(),
            note: String::new(),
            created_at: now_iso(),
        }
    }

    fn rejects(mut value: SceneRule) -> bool {
        value.validate().is_err()
    }

    #[test]
    fn oyrein_accepts_only_onboard_one_to_three_and_keep_for_each_identity() {
        let device = "device:oyrein-pong-zero";
        let model = "model:oyrein-pong-zero";
        for slot in 1..=3 {
            assert!(scene("devices", &["oyrein-pong-zero"], &[(device, TargetSpec::Onboard { slot })]).validate().is_ok());
            assert!(scene("all", &[], &[(model, TargetSpec::Onboard { slot })]).validate().is_ok());
            assert!(scene("all", &[], &[("default", TargetSpec::Onboard { slot })]).validate().is_ok());
        }
        for key in [device, model, "default"] {
            assert!(scene("all", &[], &[(key, TargetSpec::Keep)]).validate().is_ok());
            assert!(rejects(scene("all", &[], &[(key, TargetSpec::Local { profile_id: "local-1".into() })])), "{key}");
            assert!(rejects(scene("all", &[], &[(key, TargetSpec::Onboard { slot: 4 })])), "{key}");
            assert!(rejects(scene("all", &[], &[(key, TargetSpec::Onboard { slot: 0 })])), "{key}");
        }
        assert!(rejects(scene("devices", &["oyrein-pong-zero"], &[("default", TargetSpec::Onboard { slot: 4 })])));
        assert!(rejects(scene("devices", &["oyrein-pong-zero", "demo-huan"], &[("default", TargetSpec::Onboard { slot: 4 })])));
    }

    #[test]
    fn shared_default_check_does_not_restrict_explicit_non_oyrein_targets() {
        // An Oyrein-scoped scene can still carry explicit Huan/V6S targets.
        let mut mixed = scene("devices", &["oyrein-pong-zero"], &[
            ("device:oyrein-pong-zero", TargetSpec::Onboard { slot: 3 }),
            ("device:scyrox-v6s-receiver", TargetSpec::Onboard { slot: 4 }),
            ("model:huan", TargetSpec::Onboard { slot: 4 }),
        ]);
        assert!(mixed.validate().is_ok(), "{:?}", mixed.validate());
        // The "all devices" default is shared with Oyrein and therefore may
        // not target slot 4 or a software profile. This is a deliberate
        // compatibility constraint on a new global fallback.
        assert!(rejects(scene("all", &[], &[("default", TargetSpec::Onboard { slot: 4 })])));
        // A Huan-only device scope does not reach Oyrein.
        assert!(scene("devices", &["demo-huan"], &[("default", TargetSpec::Onboard { slot: 4 })]).validate().is_ok());
        assert!(scene("all", &[], &[("model:scyrox-v6s", TargetSpec::Onboard { slot: 4 })]).validate().is_ok());
        assert!(scene("all", &[], &[("model:huan", TargetSpec::Onboard { slot: 4 })]).validate().is_ok());
    }
}
