//! Wire format used by the HUAN vendor HID class.
//!
//! Every logical request is carried in a 64-byte, unnumbered feature report.
//! The helper functions in this module are pure so both the real transport and
//! the offline simulator exercise exactly the same framing code.

use thiserror::Error;

pub const REPORT_LEN: usize = 64;
pub const STATUS_OK: u8 = 0xA1;
pub const STATUS_BUSY: u8 = 0xA0;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ProtocolError {
    #[error("响应长度不足（{0} 字节）")]
    TooShort(usize),
    #[error("响应状态不是成功：0x{0:02X}")]
    BadStatus(u8),
    #[error("响应类型不匹配：0x{0:02X}")]
    BadReportType(u8),
    #[error("响应命令不匹配：期望组 {group} 命令 0x{cmd:02X}，实际组 {actual_group} 命令 0x{actual_cmd:02X}")]
    CommandMismatch {
        group: u8,
        cmd: u8,
        actual_group: u8,
        actual_cmd: u8,
    },
    #[error("响应声明的数据长度异常：{0}")]
    BadLength(usize),
    #[error("响应数据不足：声明 {declared} 字节，实际可用 {available} 字节")]
    PayloadTooShort { declared: usize, available: usize },
    #[error("请求数据过长：{0} 字节，上限为 58 字节")]
    RequestTooLong(usize),
    #[error("设备通信失败：{0}")]
    Transport(String),
    #[error("设备返回忙状态，重试后仍未完成")]
    Busy,
    #[error("设备返回不可用状态（该接口或命令当前不支持）")]
    Unavailable,
    #[error("响应与请求不匹配：{0}")]
    UnexpectedResponse(String),
}

/// Build the 64-byte payload (without the leading HID report ID).
pub fn build_request(group: u8, cmd: u8, data: &[u8]) -> Result<[u8; REPORT_LEN], ProtocolError> {
    if data.len() > REPORT_LEN - 6 {
        return Err(ProtocolError::RequestTooLong(data.len()));
    }
    let mut packet = [0u8; REPORT_LEN];
    packet[0] = 0;
    packet[1] = 0;
    packet[2] = 2;
    packet[3] = data.len() as u8;
    packet[4] = group;
    packet[5] = cmd;
    packet[6..6 + data.len()].copy_from_slice(data);
    Ok(packet)
}

/// Strip a possible report-ID zero prefix and return the canonical 64 bytes.
pub fn canonical_response(raw: &[u8]) -> Result<&[u8], ProtocolError> {
    canonical_response_mode(raw, false)
}

fn canonical_response_mode(raw: &[u8], accept_v2_ok: bool) -> Result<&[u8], ProtocolError> {
    if raw.len() < REPORT_LEN {
        return Err(ProtocolError::TooShort(raw.len()));
    }
    let is_status = |byte: u8| (0xA0..=0xA4).contains(&byte) || (accept_v2_ok && byte == 0x02);
    let start = if is_status(raw[0]) {
        0
    } else if raw.len() >= REPORT_LEN + 1 && raw[0] == 0 && is_status(raw[1]) {
        1
    } else if raw.len() >= REPORT_LEN + 2 && raw[0] == 0 && raw[1] == 0 && is_status(raw[2]) {
        2
    } else {
        return Err(ProtocolError::BadStatus(raw[0]));
    };
    if raw.len() < start + REPORT_LEN {
        return Err(ProtocolError::TooShort(raw.len()));
    }
    Ok(&raw[start..start + REPORT_LEN])
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub group: u8,
    pub cmd: u8,
    pub declared_len: usize,
    pub data: Vec<u8>,
}

/// Parse one canonical response and check command/group/length consistency.
pub fn parse_response(
    raw: &[u8],
    expected_group: u8,
    expected_cmd: u8,
) -> Result<Response, ProtocolError> {
    parse_response_mode(raw, expected_group, expected_cmd, false)
}

/// Beast X V2 public production client and official web replies accept `0x02`
/// in addition to `0xA1` as successful status. Keep this opt-in for V2 only:
/// HUAN's verified receiver-image state machine and all existing models retain
/// the strict `0xA1`-only parser.
pub fn parse_response_beast_x_v2(
    raw: &[u8],
    expected_group: u8,
    expected_cmd: u8,
) -> Result<Response, ProtocolError> {
    parse_response_mode(raw, expected_group, expected_cmd, true)
}

fn parse_response_mode(
    raw: &[u8],
    expected_group: u8,
    expected_cmd: u8,
    accept_v2_ok: bool,
) -> Result<Response, ProtocolError> {
    let r = canonical_response_mode(raw, accept_v2_ok)?;
    if r[0] == STATUS_BUSY {
        return Err(ProtocolError::Busy);
    }
    if r[0] == 0xA2 || r[0] == 0xA4 {
        return Err(ProtocolError::Busy);
    }
    if r[0] == 0xA3 {
        return Err(ProtocolError::Unavailable);
    }
    if r[0] != STATUS_OK && !(accept_v2_ok && r[0] == 0x02) {
        return Err(ProtocolError::BadStatus(r[0]));
    }
    if r[2] != 0 && r[2] != 2 {
        return Err(ProtocolError::BadReportType(r[2]));
    }
    let declared = r[3] as usize;
    if r[4] != expected_group || r[5] != expected_cmd {
        return Err(ProtocolError::CommandMismatch {
            group: expected_group,
            cmd: expected_cmd,
            actual_group: r[4],
            actual_cmd: r[5],
        });
    }
    if declared > REPORT_LEN - 6 {
        return Err(ProtocolError::BadLength(declared));
    }
    Ok(Response {
        group: r[4],
        cmd: r[5],
        declared_len: declared,
        data: r[6..6 + declared].to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(group: u8, cmd: u8, data: &[u8]) -> Vec<u8> {
        let mut out = vec![0u8; REPORT_LEN];
        out[0] = STATUS_OK;
        out[2] = 2;
        out[3] = data.len() as u8;
        out[4] = group;
        out[5] = cmd;
        out[6..6 + data.len()].copy_from_slice(data);
        out
    }

    #[test]
    fn request_matches_documented_envelope() {
        let pkt = build_request(0, 0x85, &[]).unwrap();
        assert_eq!(&pkt[..6], &[0, 0, 2, 0, 0, 0x85]);
        assert!(pkt[6..].iter().all(|b| *b == 0));
    }

    #[test]
    fn request_carries_data() {
        let pkt = build_request(2, 0x00, &[2, 0, 4, 0, 6, 255, 0, 0]).unwrap();
        assert_eq!(pkt[3], 8);
        assert_eq!(pkt[4], 2);
        assert_eq!(pkt[5], 0);
        assert_eq!(&pkt[6..14], &[2, 0, 4, 0, 6, 255, 0, 0]);
    }

    #[test]
    fn rejects_oversized_request() {
        assert_eq!(
            build_request(0, 0, &[0u8; 59]),
            Err(ProtocolError::RequestTooLong(59))
        );
    }

    #[test]
    fn parses_report_with_and_without_id_prefix() {
        let canonical = response(0, 0x85, &[2]);
        let parsed = parse_response(&canonical, 0, 0x85).unwrap();
        assert_eq!(parsed.data, vec![2]);
        let mut with_id = vec![0];
        with_id.extend_from_slice(&canonical);
        assert_eq!(parse_response(&with_id, 0, 0x85).unwrap().data, vec![2]);
        let mut double_zero = vec![0, 0];
        double_zero.extend_from_slice(&canonical);
        assert_eq!(
            parse_response(&double_zero, 0, 0x85).unwrap().data,
            vec![2]
        );
    }

    #[test]
    fn reports_busy_separately() {
        let mut busy = response(0, 5, &[]);
        busy[0] = STATUS_BUSY;
        assert_eq!(parse_response(&busy, 0, 5), Err(ProtocolError::Busy));
        let mut forwarding = response(0, 5, &[]);
        forwarding[0] = 0xA4;
        assert_eq!(parse_response(&forwarding, 0, 5), Err(ProtocolError::Busy));
    }

    #[test]
    fn reports_unavailable_separately() {
        let mut unavailable = response(1, 0x83, &[]);
        unavailable[0] = 0xA3;
        assert_eq!(
            parse_response(&unavailable, 1, 0x83),
            Err(ProtocolError::Unavailable)
        );
    }

    #[test]
    fn accepts_receiver_report_type_zero() {
        let mut raw = response(0, 0x81, &[0, 1, 1, 4, 0xA8, 0x63]);
        raw[2] = 0;
        assert_eq!(parse_response(&raw, 0, 0x81).unwrap().data.len(), 6);
    }

    #[test]
    fn rejects_mismatched_command() {
        let wrong = response(1, 0x80, &[0]);
        assert!(matches!(
            parse_response(&wrong, 1, 0x81),
            Err(ProtocolError::CommandMismatch { .. })
        ));
    }

    #[test]
    fn v2_success_status_is_opt_in_and_does_not_weaken_strict_models() {
        let mut reply = response(1, 0x9A, &[1, 1, 0, 0, 0, 1, 0, 0, 0, 100]);
        reply[0] = 0x02;
        assert_eq!(parse_response(&reply, 1, 0x9A), Err(ProtocolError::BadStatus(0x02)));
        assert_eq!(parse_response_beast_x_v2(&reply, 1, 0x9A).unwrap().data.len(), 10);
        let mut prefixed = vec![0];
        prefixed.extend_from_slice(&reply);
        assert_eq!(parse_response_beast_x_v2(&prefixed, 1, 0x9A).unwrap().data.len(), 10);
        let mut unavailable = reply.clone();
        unavailable[0] = 0xA3;
        assert_eq!(parse_response_beast_x_v2(&unavailable, 1, 0x9A), Err(ProtocolError::Unavailable));
        let mut mismatched = reply;
        mismatched[5] = 0x95;
        assert!(matches!(parse_response_beast_x_v2(&mismatched, 1, 0x9A), Err(ProtocolError::CommandMismatch { .. })));
    }
}
