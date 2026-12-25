//! Read-only framing for the Beast X V2 receiver's separate 512-byte Feature
//! channel. Byte rules are independently implemented from the public OpenMouse
//! WLMouse client (da38edb), with channel existence cross-checked against local
//! nRF54LM20 firmware. This module does not open HID, upload images, erase flash,
//! or modify screen settings; no UI calls it yet.

use std::fmt;
use serde::{Deserialize, Serialize};

pub const REPORT_LEN: usize = 512;
pub const HEADER_LEN: usize = 6;
pub const PAGE_SCREEN: u8 = 0x05;
pub const WIDTH: u16 = 320;
pub const HEIGHT: u16 = 170;
pub const MAX_SLOTS: u8 = 6;
pub const MAX_BYTES: usize = 13 * 1024 * 1024;
pub const READ_CHUNK_512: usize = 496;
pub const READ_CHUNK_64_FALLBACK: usize = 51;
pub const MAX_REPORTED_IMAGES: u8 = 8;

pub const GET_ENABLED: u8 = 0x86;
pub const GET_DEFAULT_SCREEN: u8 = 0x8A;
pub const GET_DOUBLE_TAP: u8 = 0x8C;
pub const GET_IMAGE_COUNT: u8 = 0x07;
pub const READ_IMAGE_CHUNK: u8 = 0x88;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenReply {
    pub command: u8,
    pub declared_len: u8,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenFrameError {
    ArgsTooLong,
    TooShort(usize),
    NoMatchingResponse,
    Unsupported,
    NotReady(u8),
    CommandMismatch { expected: u8, actual: u8 },
    PageMismatch(u8),
    DeclaredTooLong { declared: usize, available: usize },
}

impl fmt::Display for ScreenFrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for ScreenFrameError {}

/// Build the logical 512-byte feature payload without the host's leading report
/// ID byte. Target is receiver 0, page is screen 5. `declared` is the request's
/// expected return length, not necessarily args.len() (e.g. 0xFF stream marker).
pub fn build_screen_request(command: u8, declared: u8, args: &[u8]) -> Result<[u8; REPORT_LEN], ScreenFrameError> {
    if args.len() > REPORT_LEN - HEADER_LEN {
        return Err(ScreenFrameError::ArgsTooLong);
    }
    let mut packet = [0u8; REPORT_LEN];
    packet[0] = 0x00;
    packet[2] = 0x00;
    packet[3] = declared;
    packet[4] = PAGE_SCREEN;
    packet[5] = command;
    packet[HEADER_LEN..HEADER_LEN + args.len()].copy_from_slice(args);
    Ok(packet)
}

/// Strict command-matched reply parser. A raw capture may carry zero, one or
/// two leading host/report-ID bytes. Both public success bytes A1 and 02 are
/// accepted; A2 is unsupported and A0/A3 remain not-ready. Unknown/mismatched
/// frames never become empty successful data.
pub fn parse_screen_response(raw: &[u8], expected_command: u8) -> Result<ScreenReply, ScreenFrameError> {
    if raw.len() < REPORT_LEN {
        return Err(ScreenFrameError::TooShort(raw.len()));
    }
    let mut not_ready = None;
    for offset in 0..=2usize {
        if raw.len() < offset + REPORT_LEN {
            break;
        }
        if raw[..offset].iter().any(|&b| b != 0) {
            break;
        }
        let frame = &raw[offset..offset + REPORT_LEN];
        let status = frame[0];
        if !matches!(status, 0xA0 | 0xA1 | 0xA2 | 0xA3 | 0x02) {
            continue;
        }
        if frame[4] != PAGE_SCREEN {
            if status == 0xA1 || status == 0x02 {
                return Err(ScreenFrameError::PageMismatch(frame[4]));
            }
            continue;
        }
        if frame[5] != expected_command {
            if status == 0xA1 || status == 0x02 {
                return Err(ScreenFrameError::CommandMismatch { expected: expected_command, actual: frame[5] });
            }
            continue;
        }
        match status {
            0xA2 => return Err(ScreenFrameError::Unsupported),
            0xA0 | 0xA3 => { not_ready = Some(status); continue; }
            0xA1 | 0x02 => {
                let declared = frame[3];
                let available = frame.len() - HEADER_LEN;
                let count = if declared == 0xFF { available } else { declared as usize };
                if count > available {
                    return Err(ScreenFrameError::DeclaredTooLong { declared: count, available });
                }
                return Ok(ScreenReply {
                    command: expected_command,
                    declared_len: declared,
                    data: frame[HEADER_LEN..HEADER_LEN + count].to_vec(),
                });
            }
            _ => {}
        }
    }
    if let Some(status) = not_ready {
        return Err(ScreenFrameError::NotReady(status));
    }
    if (0..=2usize).any(|offset| {
        raw.len() >= offset + REPORT_LEN
            && raw[..offset].iter().all(|&b| b == 0)
            && raw[offset] == 0xA3
    }) {
        return Err(ScreenFrameError::NotReady(0xA3));
    }
    Err(ScreenFrameError::NoMatchingResponse)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DefaultScreen {
    MouseStats,
    UsbMonitor,
    Media,
}

impl DefaultScreen {
    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            1 => Some(Self::MouseStats),
            2 => Some(Self::UsbMonitor),
            3 => Some(Self::Media),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenStatus {
    pub enabled: bool,
    pub default_screen: DefaultScreen,
    pub double_tap_enabled: bool,
    pub width: u16,
    pub height: u16,
    pub has_512_channel: bool,
}

pub fn decode_enabled(reply: &ScreenReply) -> Option<bool> {
    if reply.command != GET_ENABLED { return None; }
    reply.data.first().map(|value| *value != 0)
}

pub fn decode_default_screen(reply: &ScreenReply) -> Option<DefaultScreen> {
    if reply.command != GET_DEFAULT_SCREEN { return None; }
    reply.data.first().copied().and_then(DefaultScreen::from_code)
}

pub fn decode_double_tap(reply: &ScreenReply) -> Option<bool> {
    if reply.command != GET_DOUBLE_TAP { return None; }
    match reply.data.first().copied()? {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StoredImageFormat {
    Rgb565,
    Png,
    Jpeg,
    Gif,
}

impl StoredImageFormat {
    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            1 => Some(Self::Rgb565),
            2 => Some(Self::Png),
            3 => Some(Self::Jpeg),
            4 => Some(Self::Gif),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredImageHeader {
    pub size: u32,
    pub width: u16,
    pub height: u16,
    pub format: StoredImageFormat,
}

/// `07` reply data[1] is the stored-image count. Public client treats 0 and
/// 0xFF as empty and caps defensive iteration at 8; unknown formats/shapes are
/// rejected here instead of guessed.
pub fn decode_image_count(reply: &ScreenReply) -> Option<u8> {
    if reply.command != GET_IMAGE_COUNT { return None; }
    let raw = *reply.data.get(1)?;
    if raw == 0 || raw == 0xFF {
        Some(0)
    } else {
        Some(raw.min(MAX_REPORTED_IMAGES))
    }
}

/// Decode the metadata returned by `88` with `[0, slot]`: big-endian total
/// byte size, width, height and one known stock image format. Only the
/// published 320x170 screen and nonempty size within the aggregate budget are
/// accepted as this module is for the stock V2 receiver inventory.
pub fn decode_image_header(reply: &ScreenReply) -> Option<StoredImageHeader> {
    if reply.command != READ_IMAGE_CHUNK || reply.data.len() < 11 { return None; }
    let size = u32::from_be_bytes([reply.data[2], reply.data[3], reply.data[4], reply.data[5]]);
    let width = u16::from_be_bytes([reply.data[6], reply.data[7]]);
    let height = u16::from_be_bytes([reply.data[8], reply.data[9]]);
    let format = StoredImageFormat::from_code(reply.data[10])?;
    if size == 0 || size as usize > MAX_BYTES || width != WIDTH || height != HEIGHT {
        return None;
    }
    Some(StoredImageHeader { size, width, height, format })
}

/// Validate the file length and chunk geometry before any read is attempted.
pub fn chunk_count_for_size(size: u32, channel_512: bool) -> Option<usize> {
    if size == 0 || size as usize > MAX_BYTES { return None; }
    let chunk = if channel_512 { READ_CHUNK_512 } else { READ_CHUNK_64_FALLBACK };
    Some((size as usize).div_ceil(chunk))
}

/// Extract `len` payload bytes after the six-byte chunk reply prefix. This is
/// pure response handling; it does not issue the command or write flash.
pub fn extract_chunk_payload(reply: &ScreenReply, len: usize) -> Option<Vec<u8>> {
    let ceiling = if reply.declared_len == 0xFF { READ_CHUNK_512 } else { READ_CHUNK_64_FALLBACK };
    if reply.command != READ_IMAGE_CHUNK || len == 0 || len > ceiling || reply.data.len() < 6 + len {
        return None;
    }
    Some(reply.data[6..6 + len].to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply_frame(command: u8, data: &[u8]) -> [u8; REPORT_LEN] {
        let mut raw = [0u8; REPORT_LEN];
        raw[0] = 0xA1;
        raw[2] = 2;
        raw[3] = data.len() as u8;
        raw[4] = PAGE_SCREEN;
        raw[5] = command;
        raw[6..6 + data.len()].copy_from_slice(data);
        raw
    }

    #[test]
    fn requests_have_exact_512_channel_header_and_bounds() {
        let packet = build_screen_request(GET_ENABLED, 1, &[]).unwrap();
        assert_eq!(&packet[..6], &[0, 0, 0, 1, 5, GET_ENABLED]);
        assert!(packet[6..].iter().all(|byte| *byte == 0));
        let count = build_screen_request(GET_IMAGE_COUNT, 1, &[2]).unwrap();
        assert_eq!(&count[..7], &[0, 0, 0, 1, 5, GET_IMAGE_COUNT, 2]);
        let chunk = build_screen_request(READ_IMAGE_CHUNK, 0xFF, &[1, 1, 0, 0, 0, 0]).unwrap();
        assert_eq!(&chunk[..12], &[0, 0, 0, 0xFF, 5, READ_IMAGE_CHUNK, 1, 1, 0, 0, 0, 0]);
        assert_eq!(build_screen_request(GET_ENABLED, 1, &[0; 507]), Err(ScreenFrameError::ArgsTooLong));
    }

    #[test]
    fn accepts_public_success_statuses_and_zero_id_prefixes_without_confusing_commands() {
        let mut frame = reply_frame(GET_ENABLED, &[1]);
        assert_eq!(decode_enabled(&parse_screen_response(&frame, GET_ENABLED).unwrap()), Some(true));
        frame[0] = 0x02;
        let parsed = parse_screen_response(&frame, GET_ENABLED).unwrap();
        assert_eq!(parsed.declared_len, 1);
        assert_eq!(decode_enabled(&parsed), Some(true));
        let prefixed = [0u8].into_iter().chain(frame).collect::<Vec<_>>();
        assert_eq!(decode_enabled(&parse_screen_response(&prefixed, GET_ENABLED).unwrap()), Some(true));
        frame[0] = 0xA1;
        assert!(matches!(parse_screen_response(&frame, GET_DEFAULT_SCREEN), Err(ScreenFrameError::CommandMismatch { .. })));
        frame[5] = GET_DEFAULT_SCREEN;
        frame[6] = 9;
        assert_eq!(decode_default_screen(&parse_screen_response(&frame, GET_DEFAULT_SCREEN).unwrap()), None);
    }

    #[test]
    fn strict_status_enums_and_error_distinguishing_are_preserved() {
        let state = reply_frame(GET_ENABLED, &[0]);
        assert_eq!(decode_enabled(&parse_screen_response(&state, GET_ENABLED).unwrap()), Some(false));
        for (code, expected) in [(1, DefaultScreen::MouseStats), (2, DefaultScreen::UsbMonitor), (3, DefaultScreen::Media)] {
            let reply = parse_screen_response(&reply_frame(GET_DEFAULT_SCREEN, &[code]), GET_DEFAULT_SCREEN).unwrap();
            assert_eq!(decode_default_screen(&reply), Some(expected));
        }
        let invalid_screen = parse_screen_response(&reply_frame(GET_DEFAULT_SCREEN, &[9]), GET_DEFAULT_SCREEN).unwrap();
        assert_eq!(decode_default_screen(&invalid_screen), None);
        assert_eq!(decode_double_tap(&parse_screen_response(&reply_frame(GET_DOUBLE_TAP, &[1]), GET_DOUBLE_TAP).unwrap()), Some(true));
        assert_eq!(decode_double_tap(&parse_screen_response(&reply_frame(GET_DOUBLE_TAP, &[2]), GET_DOUBLE_TAP).unwrap()), None);
        let mut bad = reply_frame(GET_ENABLED, &[1]);
        bad[0] = 0xA2;
        assert_eq!(parse_screen_response(&bad, GET_ENABLED), Err(ScreenFrameError::Unsupported));
        bad[0] = 0xA3;
        assert_eq!(parse_screen_response(&bad, GET_ENABLED), Err(ScreenFrameError::NotReady(0xA3)));
        bad[0] = 0xA0;
        assert_eq!(parse_screen_response(&bad, GET_ENABLED), Err(ScreenFrameError::NotReady(0xA0)));
        let mut short = reply_frame(GET_ENABLED, &[]); // declared 0: valid empty data
        assert_eq!(parse_screen_response(&short, GET_ENABLED).unwrap().data.len(), 0);
        short[3] = 10;
        assert_eq!(parse_screen_response(&short, GET_ENABLED).unwrap().data.len(), 10);
        assert!(matches!(parse_screen_response(&[0u8; 20], GET_ENABLED), Err(ScreenFrameError::TooShort(20))));
    }

    #[test]
    fn stream_sized_reads_use_full_512_payload_and_slot_cap_is_documented() {
        let mut raw = [0u8; REPORT_LEN];
        raw[0] = 0xA1;
        raw[3] = 0xFF;
        raw[4] = PAGE_SCREEN;
        raw[5] = READ_IMAGE_CHUNK;
        for (index, byte) in raw[6..].iter_mut().enumerate() { *byte = (index % 251) as u8; }
        let parsed = parse_screen_response(&raw, READ_IMAGE_CHUNK).unwrap();
        assert_eq!(parsed.declared_len, 0xFF);
        assert_eq!(parsed.data.len(), 506);
        assert_eq!(MAX_SLOTS, 6);
        assert_eq!((WIDTH, HEIGHT, MAX_BYTES), (320, 170, 13_631_488));
        assert_eq!((READ_CHUNK_512, READ_CHUNK_64_FALLBACK), (496, 51));
        assert!(DefaultScreen::from_code(0).is_none());
        assert!(DefaultScreen::from_code(4).is_none());
    }

    #[test]
    fn inventory_count_and_headers_are_strict() {
        let count = parse_screen_response(&reply_frame(GET_IMAGE_COUNT, &[0, 3]), GET_IMAGE_COUNT).unwrap();
        assert_eq!(decode_image_count(&count), Some(3));
        let empty = parse_screen_response(&reply_frame(GET_IMAGE_COUNT, &[0, 0xFF]), GET_IMAGE_COUNT).unwrap();
        assert_eq!(decode_image_count(&empty), Some(0));
        let capped = parse_screen_response(&reply_frame(GET_IMAGE_COUNT, &[0, 20]), GET_IMAGE_COUNT).unwrap();
        assert_eq!(decode_image_count(&capped), Some(8));
        assert_eq!(decode_image_count(&ScreenReply { command: GET_ENABLED, declared_len: 2, data: vec![0, 3] }), None);

        let header = |size: u32, width: u16, height: u16, format: u8| {
            let mut data = vec![0u8; 11];
            data[2..6].copy_from_slice(&size.to_be_bytes());
            data[6..8].copy_from_slice(&width.to_be_bytes());
            data[8..10].copy_from_slice(&height.to_be_bytes());
            data[10] = format;
            parse_screen_response(&reply_frame(READ_IMAGE_CHUNK, &data), READ_IMAGE_CHUNK).unwrap()
        };
        for (code, expected) in [(1, StoredImageFormat::Rgb565), (2, StoredImageFormat::Png), (3, StoredImageFormat::Jpeg), (4, StoredImageFormat::Gif)] {
            let decoded = decode_image_header(&header(1_000, 320, 170, code)).unwrap();
            assert_eq!(decoded, StoredImageHeader { size: 1_000, width: 320, height: 170, format: expected });
        }
        assert!(decode_image_header(&header(0, 320, 170, 3)).is_none());
        assert!(decode_image_header(&header((MAX_BYTES + 1) as u32, 320, 170, 3)).is_none());
        assert!(decode_image_header(&header(1_000, 319, 170, 3)).is_none());
        assert!(decode_image_header(&header(1_000, 320, 170, 9)).is_none());
    }

    #[test]
    fn chunk_geometry_and_payload_are_bounded_without_upload_logic() {
        assert_eq!(chunk_count_for_size(1, true), Some(1));
        assert_eq!(chunk_count_for_size(496, true), Some(1));
        assert_eq!(chunk_count_for_size(497, true), Some(2));
        assert_eq!(chunk_count_for_size(MAX_BYTES as u32, true), Some((MAX_BYTES as usize).div_ceil(496)));
        assert_eq!(chunk_count_for_size(0, true), None);
        assert_eq!(chunk_count_for_size((MAX_BYTES + 1) as u32, false), None);
        let mut data = vec![0u8; 6 + 496];
        data[0..6].copy_from_slice(&[0xA1, 0, 0, 0xFF, 5, READ_IMAGE_CHUNK]);
        data[6..].fill(0x5A);
        let reply = ScreenReply { command: READ_IMAGE_CHUNK, declared_len: 0xFF, data };
        assert_eq!(extract_chunk_payload(&reply, 496).unwrap().len(), 496);
        assert_eq!(extract_chunk_payload(&reply, 496).unwrap()[0], 0x5A);
        assert!(extract_chunk_payload(&reply, 0).is_none());
        assert!(extract_chunk_payload(&reply, 497).is_none());
        let truncated = ScreenReply { command: READ_IMAGE_CHUNK, declared_len: 0xFF, data: vec![0; 10] };
        assert!(extract_chunk_payload(&truncated, 10).is_none());
    }
}
