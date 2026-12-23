//! Exact-value codecs for Beast X V2 extensions that do not fit the shared
//! profile schema. Wire rules were cross-checked against the public OpenMouse
//! WLMouse implementation (mouse-protocol da38edb, AGPL-3.0-or-later) and its
//! protocol tests. This is an independent Rust implementation of the byte
//! facts; no third-party source is vendored here and no HID I/O is performed.
//!
//! These codecs are deliberately not yet connected to UI write paths. The
//! shared catalog enables only V2's common mouse settings. This module makes
//! the exact extension formats available for the next adapter layer without
//! silently rounding values or coercing malformed device replies.

use std::fmt;
use serde::{Deserialize, Serialize};

/// page1 cmd0x08 writes LOD; the third payload byte selects the mode.
pub const LOD_STANDARD: u8 = 3;
pub const LOD_PRECISE: u8 = 11;
pub const BHOP_READ_GROUP: u8 = 0;
pub const BHOP_READ_COMMAND: u8 = 0xA4;
pub const BHOP_WRITE_COMMAND: u8 = 0x24;
pub const SENSOR_POSITION_READ_GROUP: u8 = 1;
pub const SENSOR_POSITION_READ_COMMAND: u8 = 0x95;
pub const SENSOR_POSITION_WRITE_COMMAND: u8 = 0x15;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LodMode {
    Standard,
    Precise,
}

impl LodMode {
    pub const fn wire_code(self) -> u8 {
        match self {
            Self::Standard => LOD_STANDARD,
            Self::Precise => LOD_PRECISE,
        }
    }

    pub const fn from_wire_code(code: u8) -> Option<Self> {
        match code {
            LOD_STANDARD => Some(Self::Standard),
            LOD_PRECISE => Some(Self::Precise),
            _ => None,
        }
    }
}

/// Encode a lift-off height expressed exactly in tenths of a millimetre.
/// Valid values are 7..=20 (0.7..=2.0 mm). Public V2 distinguishes Standard
/// and Precise mode; the mode itself travels separately from this byte.
pub fn encode_lod_tenths(tenths: u8) -> Result<u8, CodecError> {
    if !(7..=20).contains(&tenths) {
        return Err(CodecError::Range("LOD tenths must be 7..=20"));
    }
    Ok(match tenths {
        7..=9 => tenths | 0x80,
        10 => 1,
        20 => 2,
        value => ((value / 10) << 4) | (value % 10),
    })
}

/// Decode the LOD wire byte to tenths of a millimetre. Zero and reserved
/// encodings are rejected instead of being displayed as a real setting.
pub fn decode_lod_tenths(code: u8) -> Option<u8> {
    match code {
        0x87..=0x89 => Some(code - 0x80),
        1 => Some(10),
        2 => Some(20),
        0x11..=0x19 => Some((code >> 4) * 10 + (code & 0x0F)),
        _ => None,
    }
}

/// Complete group1 0x08 request parameters: `[profile, height, mode]`.
pub fn lod_write_payload(profile: u8, tenths: u8, mode: LodMode) -> Result<[u8; 3], CodecError> {
    if !(1..=3).contains(&profile) {
        return Err(CodecError::Range("profile must be 1..=3"));
    }
    Ok([profile, encode_lod_tenths(tenths)?, mode.wire_code()])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BhopDirection {
    Off,
    Both,
    Up,
    Down,
}

impl BhopDirection {
    pub const fn wire_code(self) -> u8 {
        match self {
            Self::Off => 0,
            Self::Both => 1,
            Self::Up => 2,
            Self::Down => 3,
        }
    }

    pub const fn from_wire_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Off),
            1 => Some(Self::Both),
            2 => Some(Self::Up),
            3 => Some(Self::Down),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BhopSettings {
    pub direction: BhopDirection,
    pub window_ms: u16,
}

/// Encode the four-byte group0 A4/24 value. A request prepends the profile
/// byte, yielding the five wire parameter bytes. The window is big-endian.
pub fn encode_bhop(settings: BhopSettings) -> Result<[u8; 4], CodecError> {
    if settings.window_ms > 750 {
        return Err(CodecError::Range("BHop window must be 0..=750 ms"));
    }
    Ok([
        settings.direction.wire_code(),
        0,
        (settings.window_ms >> 8) as u8,
        settings.window_ms as u8,
    ])
}

/// Decode a full read reply `[profile, direction, reserved, window_hi, window_lo]`.
pub fn decode_bhop(payload: &[u8]) -> Option<BhopSettings> {
    if payload.len() < 5 {
        return None;
    }
    let direction = BhopDirection::from_wire_code(payload[1])?;
    let window_ms = u16::from_be_bytes([payload[3], payload[4]]);
    if window_ms > 750 {
        return None;
    }
    Some(BhopSettings { direction, window_ms })
}

/// Complete group0 0x24 request parameters: `[profile, body...]`.
pub fn bhop_write_payload(profile: u8, settings: BhopSettings) -> Result<[u8; 5], CodecError> {
    if !(1..=3).contains(&profile) {
        return Err(CodecError::Range("profile must be 1..=3"));
    }
    let body = encode_bhop(settings)?;
    Ok([profile, body[0], body[1], body[2], body[3]])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SensorPosition {
    pub x: i8,
    pub y: i8,
}

impl SensorPosition {
    pub fn new(x: i8, y: i8) -> Result<Self, CodecError> {
        if !(-5..=5).contains(&x) || !(-5..=5).contains(&y) {
            return Err(CodecError::Range("sensor position must be in -5..=5"));
        }
        Ok(Self { x, y })
    }
}

/// Group1 0x15 payload is two's-complement `[y, x]`, Y first.
pub fn encode_sensor_position(position: SensorPosition) -> Result<[u8; 2], CodecError> {
    let validated = SensorPosition::new(position.x, position.y)?;
    Ok([validated.y as u8, validated.x as u8])
}

/// Decode a full read reply `[profile, y, x]`; out-of-range values are invalid.
pub fn decode_sensor_position(payload: &[u8]) -> Option<SensorPosition> {
    if payload.len() < 3 {
        return None;
    }
    SensorPosition::new(payload[2] as i8, payload[1] as i8).ok()
}

/// Complete group1 0x15 request parameters: `[profile, y, x]`.
pub fn sensor_position_write_payload(profile: u8, position: SensorPosition) -> Result<[u8; 3], CodecError> {
    if !(1..=3).contains(&profile) {
        return Err(CodecError::Range("profile must be 1..=3"));
    }
    let [y, x] = encode_sensor_position(position)?;
    Ok([profile, y, x])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DynamicDpiPoint {
    /// Integer motion speed on the public 0..=250 scale.
    pub speed: u16,
    /// DPI multiplier scaled by 100: 10..=800 represents 0.10..=8.00.
    pub ratio_hundredths: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DynamicDpiCurve {
    pub enabled: bool,
    pub points: Vec<DynamicDpiPoint>,
}

/// Encode `[enabled, 0, count, speed_hi, speed_lo, ratio_hi, ratio_lo, ...]`.
/// The HID request adds the profile byte at the front. Keeping ratios in
/// hundredths avoids binary floating-point rounding at the protocol boundary.
pub fn encode_dynamic_dpi(curve: &DynamicDpiCurve) -> Result<Vec<u8>, CodecError> {
    if curve.points.is_empty() || curve.points.len() > 12 {
        return Err(CodecError::Range("dynamic DPI requires 1..=12 points"));
    }
    let mut bytes = Vec::with_capacity(3 + curve.points.len() * 4);
    bytes.extend_from_slice(&[u8::from(curve.enabled), 0, curve.points.len() as u8]);
    for point in &curve.points {
        if point.speed > 250 || !(10..=800).contains(&point.ratio_hundredths) {
            return Err(CodecError::Range("dynamic DPI point outside public range"));
        }
        bytes.extend_from_slice(&point.speed.to_be_bytes());
        bytes.extend_from_slice(&point.ratio_hundredths.to_be_bytes());
    }
    Ok(bytes)
}

/// Decode a full reply `[profile, enabled, 0, 0, 0, count, points...]`.
/// The read header is not the write body: public protocol tests explicitly
/// rebuild this five-byte prefix before decoding. Truncated curves are rejected
/// rather than returning a partial editable curve that could overwrite points.
pub fn decode_dynamic_dpi(payload: &[u8]) -> Option<DynamicDpiCurve> {
    if payload.len() < 9 {
        return None;
    }
    let count = payload[5] as usize;
    if !(1..=12).contains(&count) || payload.len() < 6 + count * 4 {
        return None;
    }
    let mut points = Vec::with_capacity(count);
    for index in 0..count {
        let at = 6 + index * 4;
        let speed = u16::from_be_bytes([payload[at], payload[at + 1]]);
        let ratio_hundredths = u16::from_be_bytes([payload[at + 2], payload[at + 3]]);
        if speed > 250 || !(10..=800).contains(&ratio_hundredths) {
            return None;
        }
        points.push(DynamicDpiPoint { speed, ratio_hundredths });
    }
    match payload[1] {
        0 => Some(DynamicDpiCurve { enabled: false, points }),
        1 => Some(DynamicDpiCurve { enabled: true, points }),
        _ => None,
    }
}

/// Complete group1 0x1A request parameters. Unlike the read reply, byte3 after
/// profile is count: `[profile, enabled, 0, count, points...]`.
pub fn dynamic_dpi_write_payload(profile: u8, curve: &DynamicDpiCurve) -> Result<Vec<u8>, CodecError> {
    if !(1..=3).contains(&profile) {
        return Err(CodecError::Range("profile must be 1..=3"));
    }
    let body = encode_dynamic_dpi(curve)?;
    let mut payload = Vec::with_capacity(body.len() + 1);
    payload.push(profile);
    payload.extend_from_slice(&body);
    Ok(payload)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodecError {
    Range(&'static str),
}

/// V2-only extension values attached to a catalog profile. These are never
/// populated or written for other models and survive JSON backups alongside
/// the common settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V2ProfileSettings {
    pub lod_tenths: u8,
    pub lod_mode: LodMode,
    pub bhop: BhopSettings,
    pub sensor_position: SensorPosition,
    pub dynamic_dpi: DynamicDpiCurve,
}

impl Default for V2ProfileSettings {
    fn default() -> Self {
        Self {
            lod_tenths: 10,
            lod_mode: LodMode::Standard,
            bhop: BhopSettings { direction: BhopDirection::Off, window_ms: 0 },
            sensor_position: SensorPosition { x: 0, y: 0 },
            dynamic_dpi: DynamicDpiCurve {
                enabled: false,
                points: vec![DynamicDpiPoint { speed: 0, ratio_hundredths: 100 }],
            },
        }
    }
}

impl V2ProfileSettings {
    pub fn validate(&self) -> Result<(), CodecError> {
        lod_write_payload(1, self.lod_tenths, self.lod_mode)?;
        bhop_write_payload(1, self.bhop)?;
        sensor_position_write_payload(1, self.sensor_position)?;
        dynamic_dpi_write_payload(1, &self.dynamic_dpi)?;
        Ok(())
    }
}

impl fmt::Display for CodecError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Range(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for CodecError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lod_matches_public_wire_encoding_and_round_trips_all_14_heights() {
        let expected = [
            0x87, 0x88, 0x89, 0x01, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x02,
        ];
        for (offset, wire) in expected.into_iter().enumerate() {
            let tenths = 7 + offset as u8;
            assert_eq!(encode_lod_tenths(tenths), Ok(wire));
            assert_eq!(decode_lod_tenths(wire), Some(tenths));
        }
        for invalid in [0, 6, 21, 255] {
            assert_eq!(encode_lod_tenths(invalid), Err(CodecError::Range("LOD tenths must be 7..=20")));
        }
        for reserved in [0, 3, 0x10, 0x1A, 0x86, 0x8A, 0xFF] {
            assert_eq!(decode_lod_tenths(reserved), None);
        }
        assert_eq!(LodMode::Standard.wire_code(), 3);
        assert_eq!(LodMode::Precise.wire_code(), 11);
        assert_eq!(LodMode::from_wire_code(11), Some(LodMode::Precise));
        assert_eq!(LodMode::from_wire_code(0), None);
    }

    #[test]
    fn bhop_directions_and_big_endian_window_are_strict() {
        let settings = BhopSettings { direction: BhopDirection::Both, window_ms: 200 };
        assert_eq!(encode_bhop(settings), Ok([1, 0, 0, 0xC8]));
        let mut reply = vec![1];
        reply.extend_from_slice(&encode_bhop(settings).unwrap());
        assert_eq!(decode_bhop(&reply), Some(settings));
        for (direction, code) in [
            (BhopDirection::Off, 0), (BhopDirection::Both, 1),
            (BhopDirection::Up, 2), (BhopDirection::Down, 3),
        ] {
            assert_eq!(BhopDirection::from_wire_code(code), Some(direction));
            assert_eq!(direction.wire_code(), code);
        }
        assert_eq!(encode_bhop(BhopSettings { direction: BhopDirection::Down, window_ms: 750 }), Ok([3, 0, 0x02, 0xEE]));
        assert!(encode_bhop(BhopSettings { direction: BhopDirection::Up, window_ms: 751 }).is_err());
        assert_eq!(decode_bhop(&[1, 1, 0, 0xC8]), None);
        assert_eq!(decode_bhop(&[1, 4, 0, 0, 1]), None);
        assert_eq!(decode_bhop(&[1, 1, 0, 0x02, 0xEF]), None);
    }

    #[test]
    fn sensor_position_uses_signed_y_then_x_and_rejects_outliers() {
        let position = SensorPosition::new(2, -3).unwrap();
        assert_eq!(encode_sensor_position(position), Ok([0xFD, 0x02]));
        assert_eq!(decode_sensor_position(&[1, 0xFD, 0x02]), Some(position));
        assert_eq!(decode_sensor_position(&[1, 2, 0xFD]), Some(SensorPosition { x: -3, y: 2 }));
        for bad in [(6, 0), (0, 6), (-6, 0), (0, -6)] {
            assert!(SensorPosition::new(bad.0, bad.1).is_err());
        }
        assert_eq!(decode_sensor_position(&[1, 6, 0]), None);
        assert_eq!(decode_sensor_position(&[1, 0]), None);
    }

    #[test]
    fn dynamic_dpi_is_exact_hundredths_and_rejects_truncation() {
        let curve = DynamicDpiCurve {
            enabled: true,
            points: vec![
                DynamicDpiPoint { speed: 0, ratio_hundredths: 100 },
                DynamicDpiPoint { speed: 20, ratio_hundredths: 262 },
                DynamicDpiPoint { speed: 250, ratio_hundredths: 800 },
            ],
        };
        let body = encode_dynamic_dpi(&curve).unwrap();
        assert_eq!(body, vec![1, 0, 3, 0, 0, 0, 100, 0, 20, 1, 6, 0, 250, 3, 32]);
        // Read replies carry [profile, enabled, 0, 0, 0, count, ...points].
        // The write body's third byte is count, whereas reply count is byte 5.
        let mut reply = vec![1, body[0], 0, 0, 0, body[2]];
        reply.extend_from_slice(&body[3..]);
        assert_eq!(decode_dynamic_dpi(&reply), Some(curve.clone()));
        assert_eq!(decode_dynamic_dpi(&reply[..reply.len() - 1]), None);
        assert_eq!(decode_dynamic_dpi(&[1, 1, 0, 2, 0, 0, 0, 0, 0]), None);
        let bad = DynamicDpiCurve { enabled: true, points: vec![DynamicDpiPoint { speed: 251, ratio_hundredths: 100 }] };
        assert!(encode_dynamic_dpi(&bad).is_err());
        let bad_ratio = DynamicDpiCurve { enabled: true, points: vec![DynamicDpiPoint { speed: 1, ratio_hundredths: 801 }] };
        assert!(encode_dynamic_dpi(&bad_ratio).is_err());
        assert!(encode_dynamic_dpi(&DynamicDpiCurve { enabled: false, points: vec![] }).is_err());
    }

    #[test]
    fn complete_hid_payloads_match_public_profile_prefixed_framing() {
        assert_eq!(lod_write_payload(2, 13, LodMode::Precise), Ok([2, 0x13, 11]));
        assert_eq!(
            bhop_write_payload(1, BhopSettings { direction: BhopDirection::Up, window_ms: 200 }),
            Ok([1, 2, 0, 0, 0xC8])
        );
        let position = SensorPosition::new(2, -3).unwrap();
        assert_eq!(sensor_position_write_payload(3, position), Ok([3, 0xFD, 0x02]));
        let curve = DynamicDpiCurve {
            enabled: true,
            points: vec![
                DynamicDpiPoint { speed: 0, ratio_hundredths: 100 },
                DynamicDpiPoint { speed: 20, ratio_hundredths: 262 },
            ],
        };
        assert_eq!(
            dynamic_dpi_write_payload(1, &curve),
            Ok(vec![1, 1, 0, 2, 0, 0, 0, 100, 0, 20, 1, 6])
        );
        for bad in [0, 4, 255] {
            assert!(lod_write_payload(bad, 10, LodMode::Standard).is_err());
            assert!(bhop_write_payload(bad, BhopSettings { direction: BhopDirection::Off, window_ms: 0 }).is_err());
            assert!(sensor_position_write_payload(bad, position).is_err());
            assert!(dynamic_dpi_write_payload(bad, &curve).is_err());
        }
    }

    #[test]
    fn profile_extension_roundtrips_camel_case_json_and_validates_all_values() {
        let settings = V2ProfileSettings {
            lod_tenths: 15,
            lod_mode: LodMode::Precise,
            bhop: BhopSettings { direction: BhopDirection::Down, window_ms: 750 },
            sensor_position: SensorPosition::new(-5, 5).unwrap(),
            dynamic_dpi: DynamicDpiCurve {
                enabled: true,
                points: vec![
                    DynamicDpiPoint { speed: 0, ratio_hundredths: 10 },
                    DynamicDpiPoint { speed: 250, ratio_hundredths: 800 },
                ],
            },
        };
        settings.validate().unwrap();
        let json = serde_json::to_string(&settings).unwrap();
        for key in ["lodTenths", "lodMode", "precise", "windowMs", "sensorPosition", "dynamicDpi", "ratioHundredths"] {
            assert!(json.contains(key), "missing {key} in {json}");
        }
        assert_eq!(serde_json::from_str::<V2ProfileSettings>(&json).unwrap(), settings);
        let mut invalid = settings.clone();
        invalid.lod_tenths = 6;
        assert!(invalid.validate().is_err());
        invalid = settings.clone();
        invalid.bhop.window_ms = 751;
        assert!(invalid.validate().is_err());
        invalid = settings.clone();
        invalid.sensor_position.x = 6;
        assert!(invalid.validate().is_err());
        invalid = settings;
        invalid.dynamic_dpi.points.clear();
        assert!(invalid.validate().is_err());
    }
}
