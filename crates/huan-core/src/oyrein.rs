//! SuperOyrein / Oyrein PONG ZERO adapter.
//!
//! The desktop process is the only owner of the configuration HID interface.
//! The pinned browser frontend talks to this module through a narrow raw-report
//! bridge; automatic switching uses the typed profile primitives below.

use hidapi::HidApi;
#[cfg(not(windows))]
use hidapi::HidDevice;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::thread::sleep;
use std::time::Duration;

pub const OYREIN_MODEL_KEY: &str = "oyrein-pong-zero";
pub const OYREIN_DEVICE_ID: &str = "oyrein-pong-zero";
pub const OYREIN_VENDOR_ID: u16 = 0x373E;
pub const OYREIN_MOUSE_PID: u16 = 0x0085;
pub const OYREIN_RECEIVER_PID: u16 = 0x0086;
pub const OYREIN_REPORT_LEN: usize = 64;
pub const OYREIN_PROFILE_COUNT: u8 = 3;
/// Bound each HID transfer, including the Windows kernel wait. The pinned
/// frontend owns the outer exchange deadline and polls this primitive.
pub const OYREIN_RECEIVE_TIMEOUT_MS: u32 = 120;
pub const OYREIN_SEND_TIMEOUT_MS: u32 = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OyreinEndpoint {
    Mouse,
    Receiver,
}

impl OyreinEndpoint {
    pub fn pid(self) -> u16 {
        match self {
            Self::Mouse => OYREIN_MOUSE_PID,
            Self::Receiver => OYREIN_RECEIVER_PID,
        }
    }
    pub fn wired(self) -> bool {
        matches!(self, Self::Mouse)
    }
    pub fn label(self) -> &'static str {
        if self.wired() {
            "USB 有线直连"
        } else {
            "2.4GHz 无线接收器"
        }
    }
    pub fn target(self) -> u8 {
        match self {
            Self::Mouse => 0,
            Self::Receiver => 2,
        }
    }
    pub fn from_pid(pid: u16) -> Option<Self> {
        match pid {
            OYREIN_MOUSE_PID => Some(Self::Mouse),
            OYREIN_RECEIVER_PID => Some(Self::Receiver),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OyreinInterface {
    /// Opaque window-safe identifier; never accepted as an arbitrary path.
    pub id: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub endpoint: OyreinEndpoint,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OyreinError {
    Unsupported,
    Rejected,
    NotLinked,
    Timeout(&'static str),
    Unconfirmed(&'static str),
    Invalid(&'static str),
    Transport(String),
    InvalidValue(String),
    Busy,
}

impl fmt::Display for OyreinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported => write!(f, "设备固件不支持此操作"),
            Self::Rejected => write!(f, "设备拒绝了该操作"),
            Self::NotLinked => write!(f, "接收器尚未绑定由刃鼠标"),
            Self::Timeout(what) => write!(f, "未收到匹配的 PONG ZERO 应答：{what}"),
            Self::Unconfirmed(what) => write!(f, "切换指令已发送一次，但未确认生效：{what}"),
            Self::Invalid(what) => write!(f, "无效的 PONG ZERO 报文：{what}"),
            Self::Transport(what) => write!(f, "PONG ZERO HID 通信失败：{what}"),
            Self::InvalidValue(what) => write!(f, "{what}"),
            Self::Busy => write!(f, "由刃页面正在通信，请稍后重试"),
        }
    }
}

impl std::error::Error for OyreinError {}

/// A 64-byte report excluding the leading zero report-ID byte used by hidapi.
pub type OyreinReport = [u8; OYREIN_REPORT_LEN];

/// Packet layout shared by the site bundle and the reference CLI:
/// [0, 0, target, declared_length, group, command, payload...].
pub fn packet(
    target: u8,
    length: u8,
    group: u8,
    command: u8,
    payload: &[u8],
) -> Result<OyreinReport, OyreinError> {
    if target > 2 || length > 58 || payload.len() > 58 {
        return Err(OyreinError::Invalid("请求头或负载长度超出 64 字节特征报告"));
    }
    let mut out = [0u8; OYREIN_REPORT_LEN];
    out[2] = target;
    out[3] = length;
    out[4] = group;
    out[5] = command;
    out[6..6 + payload.len()].copy_from_slice(payload);
    Ok(out)
}

pub fn profile_read_request() -> Result<OyreinReport, OyreinError> {
    profile_read_request_for(OyreinEndpoint::Mouse)
}

pub fn profile_read_request_for(endpoint: OyreinEndpoint) -> Result<OyreinReport, OyreinError> {
    packet(endpoint.target(), 1, 0, 0x85, &[])
}

pub fn profile_switch_request(slot: u8) -> Result<OyreinReport, OyreinError> {
    profile_switch_request_for(OyreinEndpoint::Mouse, slot)
}

pub fn profile_switch_request_for(
    endpoint: OyreinEndpoint,
    slot: u8,
) -> Result<OyreinReport, OyreinError> {
    if !(1..=OYREIN_PROFILE_COUNT).contains(&slot) {
        return Err(OyreinError::InvalidValue("由刃仅支持板载配置 1..3".into()));
    }
    packet(endpoint.target(), 1, 0, 0x05, &[slot])
}

pub fn product_version_request() -> Result<OyreinReport, OyreinError> {
    product_version_request_for(OyreinEndpoint::Mouse)
}

pub fn product_version_request_for(_endpoint: OyreinEndpoint) -> Result<OyreinReport, OyreinError> {
    // The local endpoint always answers its own production version on target
    // 0 (the pinned frontend's `jl(..., target===endpoint ? 0 : 2)`).
    // Sending target 2 asks the receiver to relay the *linked mouse's*
    // version (6-byte payload, PID 0x0085), which is a different value and
    // must not be compared with the receiver's own identity.
    packet(0, 16, 0, 0x81, &[])
}

/// Response interpretation for the automatic profile path. It mirrors the
/// pinned site's pending/stale/reject rules instead of accepting any report
/// whose bytes happen to arrive after a write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProfileReply {
    Pending,
    Stale,
    Active(u8),
}

pub fn read_profile_reply(
    request: &OyreinReport,
    reply: &OyreinReport,
) -> Result<ProfileReply, OyreinError> {
    let status = reply[0];
    if status == 0 || status == 0xA0 {
        return Ok(ProfileReply::Pending);
    }
    if status == 0xA4 {
        return Err(OyreinError::NotLinked);
    }
    if status == 0xA3 {
        return Err(OyreinError::Unsupported);
    }
    if status == 0xA2 {
        return Err(OyreinError::Rejected);
    }
    if status != 0xA1 && status != 0x02 {
        return Err(OyreinError::Invalid("未知应答状态"));
    }
    if reply[1] != 0 || reply[3] > 58 {
        return Err(OyreinError::Invalid("应答长度字段错误"));
    }
    if reply[2] != request[2] || reply[4] != request[4] || reply[5] != request[5] {
        return Ok(ProfileReply::Stale);
    }
    if reply[3] != 1 {
        return Err(OyreinError::Invalid("活动配置应答长度不是 1"));
    }
    let slot = reply[6];
    if !(1..=OYREIN_PROFILE_COUNT).contains(&slot) {
        return Err(OyreinError::Invalid("活动配置超出 1..3"));
    }
    Ok(ProfileReply::Active(slot))
}

pub fn switch_profile_reply(
    request: &OyreinReport,
    reply: &OyreinReport,
) -> Result<ProfileReply, OyreinError> {
    let status = reply[0];
    if status == 0 || status == 0xA0 {
        return Ok(ProfileReply::Pending);
    }
    if status == 0xA4 {
        return Err(OyreinError::NotLinked);
    }
    if status == 0xA3 {
        return Err(OyreinError::Unsupported);
    }
    if status == 0xA2 {
        return Err(OyreinError::Rejected);
    }
    if status != 0xA1 && status != 0x02 {
        return Err(OyreinError::Invalid("未知切换应答状态"));
    }
    if reply[1] != 0 || reply[3] > 58 {
        return Err(OyreinError::Invalid("切换应答长度字段错误"));
    }
    // The pinned frontend's `Ql` accepts either matching echo of the write
    // (status A1, same target/group/cmd, 1-byte requested slot) or the
    // special readback-style acknowledgment through 0x85. Real PONG ZERO
    // hardware was observed answering a SET with repeated A1/0x05 echoes;
    // requiring only 0x85 made a single successful write look timed-out.
    let len_one = reply[3] == 1;
    let expected = request.get(6).copied();
    let echoed_write = len_one
        && reply[2] == request[2]
        && reply[4] == 0
        && reply[5] == 0x05
        && expected == Some(reply[6]);
    let special_ack = len_one
        && reply[2] == request[2]
        && reply[4] == 0
        && reply[5] == 0x85
        && expected == Some(reply[6]);
    let acknowledged = request[4] == 0 && request[5] == 0x05 && (echoed_write || special_ack);
    if !acknowledged {
        return Ok(ProfileReply::Stale);
    }
    let slot = reply[6];
    if !(1..=OYREIN_PROFILE_COUNT).contains(&slot) {
        return Err(OyreinError::Invalid("切换确认超出 1..3"));
    }
    Ok(ProfileReply::Active(slot))
}

pub trait FeatureIo {
    fn send_report(&mut self, frame: &OyreinReport) -> Result<(), OyreinError>;
    fn read_report(&mut self) -> Result<OyreinReport, OyreinError>;
}

pub struct OyreinHid {
    #[cfg(windows)]
    handle: windows_sys::Win32::Foundation::HANDLE,
    #[cfg(windows)]
    event: windows_sys::Win32::Foundation::HANDLE,
    #[cfg(not(windows))]
    device: HidDevice,
    pub interface: OyreinInterface,
}

// The service owns one session and serializes all transfers. Windows handles
// have no thread affinity, but their raw pointer type is not auto-Send.
#[cfg(windows)]
unsafe impl Send for OyreinHid {}

#[cfg(windows)]
impl Drop for OyreinHid {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::CloseHandle;
        unsafe {
            if !self.handle.is_null() {
                CloseHandle(self.handle);
            }
            if !self.event.is_null() {
                CloseHandle(self.event);
            }
        }
    }
}

fn interface_identifier(info: &hidapi::DeviceInfo) -> String {
    let path = info.path().to_string_lossy();
    let mut encoded = String::with_capacity(path.len() * 2);
    for byte in path.as_bytes() {
        use std::fmt::Write;
        let _ = write!(&mut encoded, "{byte:02x}");
    }
    format!(
        "{:04x}:{:04x}:{encoded}",
        info.vendor_id(),
        info.product_id()
    )
}

fn endpoint_of_pid(pid: u16) -> Option<OyreinEndpoint> {
    match pid {
        OYREIN_MOUSE_PID => Some(OyreinEndpoint::Mouse),
        OYREIN_RECEIVER_PID => Some(OyreinEndpoint::Receiver),
        _ => None,
    }
}

/// Enumerate only the single feature collection (report 0, 64 bytes).
/// Keyboard/mouse input collections and other composite interfaces are never
/// returned, so the window cannot open or write them through the bridge.
pub fn list_interfaces() -> Result<Vec<OyreinInterface>, OyreinError> {
    let api = HidApi::new().map_err(|e| OyreinError::Transport(e.to_string()))?;
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for info in api.device_list() {
        if info.vendor_id() != OYREIN_VENDOR_ID || info.usage_page() != 0xFFFF || info.usage() != 0
        {
            continue;
        }
        let Some(endpoint) = endpoint_of_pid(info.product_id()) else {
            continue;
        };
        let id = interface_identifier(&info);
        if seen.insert(id.clone()) {
            out.push(OyreinInterface {
                id,
                vendor_id: OYREIN_VENDOR_ID,
                product_id: info.product_id(),
                endpoint,
            });
        }
    }
    out.sort_by_key(|item| (item.endpoint != OyreinEndpoint::Mouse, item.id.clone()));
    Ok(out)
}

pub fn open_interface(id: &str) -> Result<OyreinHid, OyreinError> {
    let api = HidApi::new().map_err(|e| OyreinError::Transport(e.to_string()))?;
    let info = api
        .device_list()
        .find(|info| {
            info.vendor_id() == OYREIN_VENDOR_ID
                && info.usage_page() == 0xFFFF
                && info.usage() == 0
                && endpoint_of_pid(info.product_id()).is_some()
                && interface_identifier(info) == id
        })
        .ok_or_else(|| OyreinError::Transport("接口已不存在或身份不匹配".into()))?;
    let endpoint =
        endpoint_of_pid(info.product_id()).ok_or(OyreinError::Invalid("未知由刃 PID"))?;
    #[cfg(windows)]
    let (handle, event) = {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Storage::FileSystem::{
            CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
        };
        use windows_sys::Win32::System::Threading::CreateEventW;
        let path = std::ffi::OsStr::new(info.path().to_string_lossy().as_ref())
            .encode_wide()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>();
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            return Err(OyreinError::Transport(
                "无法打开由刃配置接口（可能被占用）".into(),
            ));
        }
        let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        if event.is_null() {
            unsafe { windows_sys::Win32::Foundation::CloseHandle(handle) };
            return Err(OyreinError::Transport("无法创建由刃有界 I/O 事件".into()));
        }
        (handle, event)
    };
    #[cfg(not(windows))]
    let device = info
        .open_device(&api)
        .map_err(|e| OyreinError::Transport(e.to_string()))?;
    Ok(OyreinHid {
        #[cfg(windows)]
        handle,
        #[cfg(windows)]
        event,
        #[cfg(not(windows))]
        device,
        interface: OyreinInterface {
            id: id.to_string(),
            vendor_id: info.vendor_id(),
            product_id: info.product_id(),
            endpoint,
        },
    })
}

impl OyreinHid {
    #[cfg(windows)]
    fn overlapped_io(
        &self,
        ioctl: u32,
        buf: &mut [u8],
        timeout_ms: u32,
    ) -> Result<usize, OyreinError> {
        use std::mem::zeroed;
        use windows_sys::Win32::Foundation::{
            GetLastError, ERROR_IO_PENDING, ERROR_OPERATION_ABORTED, ERROR_TIMEOUT,
        };
        use windows_sys::Win32::System::Threading::ResetEvent;
        use windows_sys::Win32::System::IO::{
            CancelIoEx, DeviceIoControl, GetOverlappedResultEx, OVERLAPPED,
        };

        if buf.is_empty() || buf.len() > u32::MAX as usize {
            return Err(OyreinError::Invalid("HID I/O 缓冲区长度无效"));
        }
        unsafe { ResetEvent(self.event) };
        let mut raw: Box<OVERLAPPED> = Box::new(unsafe { zeroed() });
        raw.hEvent = self.event;
        let overlap = Box::into_raw(raw);
        let mut transferred: u32 = 0;
        let ok = unsafe {
            DeviceIoControl(
                self.handle,
                ioctl,
                buf.as_ptr().cast(),
                buf.len() as u32,
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
                &mut transferred,
                overlap,
            )
        };
        if ok != 0 {
            unsafe { drop(Box::from_raw(overlap)) };
            return Ok(transferred as usize);
        }
        let initial = unsafe { GetLastError() };
        if initial != ERROR_IO_PENDING {
            unsafe { drop(Box::from_raw(overlap)) };
            return Err(OyreinError::Transport(format!(
                "DeviceIoControl failed: {initial}"
            )));
        }
        let ok =
            unsafe { GetOverlappedResultEx(self.handle, overlap, &mut transferred, timeout_ms, 0) };
        if ok != 0 {
            unsafe { drop(Box::from_raw(overlap)) };
            return Ok(transferred as usize);
        }
        let failure = unsafe { GetLastError() };
        unsafe { CancelIoEx(self.handle, overlap) };
        let drained =
            unsafe { GetOverlappedResultEx(self.handle, overlap, &mut transferred, 1500, 0) };
        if drained != 0 || unsafe { GetLastError() } == ERROR_OPERATION_ABORTED {
            unsafe { drop(Box::from_raw(overlap)) };
        }
        // If the driver does not complete cancellation in the bounded drain
        // window, deliberately leak OVERLAPPED rather than let the kernel
        // write into released stack/heap memory after the call returned.
        // GetOverlappedResultEx reports WaitForSingleObject's WAIT_TIMEOUT
        // (258) on some Windows versions and ERROR_TIMEOUT (1460) on others.
        // Both mean our bounded read expired; neither is a transport failure.
        if failure == 258 || failure == ERROR_TIMEOUT || failure == ERROR_OPERATION_ABORTED {
            Err(OyreinError::Timeout("HID 特征报告接收超时"))
        } else {
            Err(OyreinError::Transport(format!(
                "GetOverlappedResultEx failed: {failure}"
            )))
        }
    }

    pub fn send_raw(&mut self, report: &[u8]) -> Result<(), OyreinError> {
        if report.len() != OYREIN_REPORT_LEN {
            return Err(OyreinError::Invalid("必须发送 64 字节特征报告"));
        }
        let mut wire = [0u8; OYREIN_REPORT_LEN + 1];
        wire[1..].copy_from_slice(report);
        #[cfg(windows)]
        {
            // hidclass.h: IOCTL_HID_SET_FEATURE = HID_IN_CTL_CODE(100), i.e.
            // CTL_CODE(FILE_DEVICE_KEYBOARD 0xB, 100, METHOD_IN_DIRECT,
            // FILE_ANY_ACCESS) = 0xB0191. Feature reports use function 100;
            // 0x191/0x192 are unrelated function numbers and are rejected by
            // the HID class driver with ERROR_INVALID_FUNCTION.
            const IOCTL_HID_SET_FEATURE: u32 = (0xB << 16) | (100 << 2) | 1;
            self.overlapped_io(IOCTL_HID_SET_FEATURE, &mut wire, OYREIN_SEND_TIMEOUT_MS)?;
            Ok(())
        }
        #[cfg(not(windows))]
        {
            self.device
                .send_feature_report(&wire)
                .map_err(|e| OyreinError::Transport(e.to_string()))
        }
    }

    pub fn receive_raw(&mut self) -> Result<OyreinReport, OyreinError> {
        // One extra byte of slack: the class driver fills report ID + payload
        // but completes with `buffer_len - 1` bytes, so a 65-byte buffer would
        // leave the last payload byte unwritten.
        let mut buf = [0u8; OYREIN_REPORT_LEN + 2];
        #[cfg(windows)]
        let read = {
            // hidclass.h: IOCTL_HID_GET_FEATURE = HID_OUT_CTL_CODE(100) = 0xB0192.
            // The zero report ID stays at index 0 and the 64-byte payload
            // follows it.
            const IOCTL_HID_GET_FEATURE: u32 = (0xB << 16) | (100 << 2) | 2;
            self.overlapped_io(IOCTL_HID_GET_FEATURE, &mut buf, OYREIN_RECEIVE_TIMEOUT_MS)?
        };
        #[cfg(not(windows))]
        let read = self
            .device
            .get_feature_report(&mut buf)
            .map_err(|e| OyreinError::Transport(e.to_string()))?;
        parse_feature_reply(read, &buf)
    }
}

/// Strip the leading zero report ID the Windows HID class keeps in the
/// caller's buffer. The class driver completes with `buffer_len - 1` bytes for
/// a zero report ID, so the payload always starts at index 1 and the reported
/// count alone must never be used as the payload offset.
fn parse_feature_reply(read: usize, buf: &[u8]) -> Result<OyreinReport, OyreinError> {
    if buf.len() < OYREIN_REPORT_LEN + 1 {
        return Err(OyreinError::Invalid("HID 应答缓冲区过小"));
    }
    // Observed on the real PONG ZERO interface: a 65-byte buffer completes
    // with count 64 while the zero report ID still occupies index 0, so the
    // payload is buf[1..65]. A device that reports no leading ID byte
    // completes with count 64 and a non-zero first byte.
    let data = if read >= OYREIN_REPORT_LEN && buf[0] == 0 {
        &buf[1..OYREIN_REPORT_LEN + 1]
    } else if read == OYREIN_REPORT_LEN && buf[0] != 0 {
        &buf[..OYREIN_REPORT_LEN]
    } else {
        return Err(OyreinError::Invalid(
            "HID 应答长度或报告 ID 不是预期的 64/65 字节",
        ));
    };
    let mut out = [0u8; OYREIN_REPORT_LEN];
    out.copy_from_slice(data);
    Ok(out)
}

impl FeatureIo for OyreinHid {
    fn send_report(&mut self, frame: &OyreinReport) -> Result<(), OyreinError> {
        self.send_raw(frame)
    }
    fn read_report(&mut self) -> Result<OyreinReport, OyreinError> {
        self.receive_raw()
    }
}

/// Low-level transport behind the single session owner. The production
/// implementation is `OyreinHid`; tests supply a scripted transport.
pub trait OyreinTransport: Send {
    fn send_raw(&mut self, report: &[u8]) -> Result<(), OyreinError>;
    fn receive_raw(&mut self) -> Result<OyreinReport, OyreinError>;
    fn interface(&self) -> &OyreinInterface;
}

impl OyreinTransport for OyreinHid {
    fn send_raw(&mut self, report: &[u8]) -> Result<(), OyreinError> {
        OyreinHid::send_raw(self, report)
    }
    fn receive_raw(&mut self) -> Result<OyreinReport, OyreinError> {
        OyreinHid::receive_raw(self)
    }
    fn interface(&self) -> &OyreinInterface {
        &self.interface
    }
}

pub(crate) fn wait_ms(ms: u64) {
    sleep(Duration::from_millis(ms));
}

/// Bounded active-profile read. Only a read is re-sent while waiting for its
/// correlated reply; unrelated/pending replies are consumed without guessing.
pub fn read_active_profile<I: FeatureIo>(
    io: &mut I,
    mut wait: impl FnMut(u64),
) -> Result<u8, OyreinError> {
    read_active_profile_for(io, OyreinEndpoint::Mouse, &mut wait)
}

pub fn read_active_profile_for<I: FeatureIo>(
    io: &mut I,
    endpoint: OyreinEndpoint,
    mut wait: impl FnMut(u64),
) -> Result<u8, OyreinError> {
    let request = profile_read_request_for(endpoint)?;
    io.send_report(&request)?;
    wait(20);
    for attempt in 0..30 {
        if attempt == 9 || attempt == 18 {
            io.send_report(&request)?;
        }
        // A bounded kernel read that expires is a pending exchange, not a
        // failure: the pinned page keeps polling for its correlated reply and
        // only gives up after the whole exchange window. Only a real transport
        // failure ends the read immediately.
        let reply = match io.read_report() {
            Ok(reply) => reply,
            Err(OyreinError::Timeout(_)) => {
                wait(50);
                continue;
            }
            Err(error) => return Err(error),
        };
        match read_profile_reply(&request, &reply)? {
            ProfileReply::Active(slot) => return Ok(slot),
            ProfileReply::Pending | ProfileReply::Stale => {}
        }
        wait(50);
    }
    Err(OyreinError::Timeout("读取活动配置"))
}

/// Readback immediately after an accepted switch acknowledgement. The real
/// SUPER 0.4.11 receiver can answer the first `0x85` readbacks with `0xA4`
/// (not linked) for a few hundred milliseconds while the newly selected
/// profile settles, then answers `0xA1` with the new slot. Treat only that
/// transitional `NotLinked` as "not ready yet" and keep polling with a bounded
/// window; the SET is never re-sent. Other protocol errors remain fatal.
fn read_active_profile_after_switch<I: FeatureIo>(
    io: &mut I,
    endpoint: OyreinEndpoint,
    mut wait: impl FnMut(u64),
) -> Result<u8, OyreinError> {
    let request = profile_read_request_for(endpoint)?;
    io.send_report(&request)?;
    wait(20);
    for attempt in 0..40 {
        if attempt == 9 || attempt == 18 || attempt == 27 {
            io.send_report(&request)?;
        }
        let reply = match io.read_report() {
            Ok(reply) => reply,
            Err(OyreinError::Timeout(_)) => {
                wait(50);
                continue;
            }
            Err(error) => return Err(error),
        };
        match read_profile_reply(&request, &reply) {
            Ok(ProfileReply::Active(slot)) => return Ok(slot),
            Ok(ProfileReply::Pending | ProfileReply::Stale) => {}
            Err(OyreinError::NotLinked) => {}
            Err(error) => return Err(error),
        }
        wait(50);
    }
    Err(OyreinError::Timeout("读取活动配置"))
}

/// Submit a switch exactly once and return as soon as the device returns a
/// correlated acknowledgement. The real SUPER receiver may keep answering a
/// following `0x85` readback with transitional `0xA4` for roughly half a
/// second; callers on the automatic path use this acknowledgement as the
/// command result and verify the slot in the background.
pub fn switch_active_profile_acked<I: FeatureIo>(
    io: &mut I,
    slot: u8,
    mut wait: impl FnMut(u64),
) -> Result<u8, OyreinError> {
    switch_active_profile_acked_for(io, OyreinEndpoint::Mouse, slot, &mut wait)
}

pub fn switch_active_profile_acked_for<I: FeatureIo>(
    io: &mut I,
    endpoint: OyreinEndpoint,
    slot: u8,
    mut wait: impl FnMut(u64),
) -> Result<u8, OyreinError> {
    let request = profile_switch_request_for(endpoint, slot)?;
    io.send_report(&request)?;
    wait(20);
    let mut acknowledged = false;
    for _ in 0..30 {
        let reply = match io.read_report() {
            Ok(reply) => reply,
            // The single SET is never re-sent; a bounded read that expires
            // only means the acknowledgement has not arrived yet.
            Err(OyreinError::Timeout(_)) => {
                wait(50);
                continue;
            }
            Err(OyreinError::Transport(_)) => {
                return Err(OyreinError::Unconfirmed("切换应答通信中断"))
            }
            Err(other) => return Err(other),
        };
        match switch_profile_reply(&request, &reply)? {
            ProfileReply::Active(_) => {
                acknowledged = true;
                break;
            }
            ProfileReply::Pending | ProfileReply::Stale => {
                wait(50);
            }
        }
    }
    if !acknowledged {
        return Err(OyreinError::Unconfirmed("切换应答未到达"));
    }
    Ok(slot)
}

/// Submit a switch exactly once, then require both an acknowledgement and a
/// fresh active-profile read. A missing acknowledgment is never retried here.
pub fn switch_active_profile<I: FeatureIo>(
    io: &mut I,
    slot: u8,
    mut wait: impl FnMut(u64),
) -> Result<u8, OyreinError> {
    switch_active_profile_for(io, OyreinEndpoint::Mouse, slot, &mut wait)
}

pub fn switch_active_profile_for<I: FeatureIo>(
    io: &mut I,
    endpoint: OyreinEndpoint,
    slot: u8,
    mut wait: impl FnMut(u64),
) -> Result<u8, OyreinError> {
    switch_active_profile_acked_for(io, endpoint, slot, &mut wait)?;
    // A separate read; a failed read never causes another SET to be sent.
    let current = read_active_profile_after_switch(io, endpoint, &mut wait).map_err(|err| {
        OyreinError::Unconfirmed(match err {
            OyreinError::Timeout(_) => "切换后回读超时",
            OyreinError::Transport(_) => "切换后回读通信失败",
            _ => "切换后回读结果无效",
        })
    })?;
    if current != slot {
        return Err(OyreinError::Unconfirmed("回读配置与目标不一致"));
    }
    Ok(current)
}

/// Factory/PONG version bytes are also shown by the original page. This small
/// helper is used only for the hub's descriptive firmware label.
pub fn read_product_version<I: FeatureIo>(
    io: &mut I,
    mut wait: impl FnMut(u64),
) -> Result<String, OyreinError> {
    read_product_version_for(io, OyreinEndpoint::Mouse, &mut wait)
}

pub fn read_product_version_for<I: FeatureIo>(
    io: &mut I,
    endpoint: OyreinEndpoint,
    mut wait: impl FnMut(u64),
) -> Result<String, OyreinError> {
    let request = product_version_request_for(endpoint)?;
    io.send_report(&request)?;
    wait(200);
    for _ in 0..30 {
        let reply = match io.read_report() {
            Ok(reply) => reply,
            Err(OyreinError::Timeout(_)) => {
                wait(50);
                continue;
            }
            Err(error) => return Err(error),
        };
        let status = reply[0];
        match status {
            0 | 0xA0 => {
                wait(50);
                continue;
            }
            0xA4 => return Err(OyreinError::NotLinked),
            0xA3 => return Err(OyreinError::Unsupported),
            0xA2 => return Err(OyreinError::Rejected),
            0xA1 | 0x02 => {}
            _ => return Err(OyreinError::Invalid("未知版本应答状态")),
        }
        if reply[3] > 58 {
            return Err(OyreinError::Invalid("版本应答长度字段错误"));
        }
        if reply[2] != request[2] || reply[4] != request[4] || reply[5] != request[5] {
            wait(50);
            continue;
        }
        let len = reply[3] as usize;
        // Pinned frontend `jl`: receiver's own version is 7 bytes; direct USB
        // mouse version is 6. A receiver can instead return 6 or 16 bytes
        // starting with four zeroes when no mouse is linked, which is not online.
        if endpoint == OyreinEndpoint::Receiver
            && matches!(len, 6 | 16)
            && reply.len() >= 6 + len
            && reply[6..10].iter().all(|byte| *byte == 0)
        {
            return Err(OyreinError::NotLinked);
        }
        if len
            != if endpoint == OyreinEndpoint::Receiver {
                7
            } else {
                6
            }
        {
            return Err(OyreinError::Invalid("产品版本应答长度不匹配当前端点"));
        }
        let payload = &reply[6..6 + len];
        // Receiver's own production version: PID field at payload[4..6] is
        // the receiver 0x0086, and the trailing byte is runtime status.
        // The mouse's production version (also 6 bytes) carries PID 0x0085.
        // Receiver identity byte: 0x86 for the receiver's own version,
        // 0x85 for the mouse version shown through it.
        let identity = u16::from_be_bytes([payload[4], payload[5]]);
        if identity != endpoint.pid() {
            return Err(OyreinError::Invalid("产品版本应答标识了另一型号或端点"));
        }
        if payload[..4].iter().all(|byte| *byte == 0) {
            return Err(OyreinError::Invalid("设备未报告生产版本"));
        }
        return Ok(format!(
            "{}.{}.{}.{}",
            payload[0], payload[1], payload[2], payload[3]
        ));
    }
    Err(OyreinError::Timeout("读取固件版本"))
}

/// Read the device-reported onboard profile count (`group 0 / command 0x86`,
/// request `length:1`, reply `length:1`, payload 1 byte). The pinned frontend
/// treats the reply like any correlated read and validates it with the same
/// `Ve(payload, 1, 3)` bound as the active profile, so this helper mirrors the
/// profile read: pending/stale replies keep polling, other statuses fail.
pub fn read_profile_count_for<I: FeatureIo>(
    io: &mut I,
    endpoint: OyreinEndpoint,
    mut wait: impl FnMut(u64),
) -> Result<u8, OyreinError> {
    let request = packet(endpoint.target(), 1, 0, 0x86, &[])?;
    io.send_report(&request)?;
    wait(20);
    for attempt in 0..30 {
        if attempt == 9 || attempt == 18 {
            io.send_report(&request)?;
        }
        let reply = match io.read_report() {
            Ok(reply) => reply,
            Err(OyreinError::Timeout(_)) => {
                wait(50);
                continue;
            }
            Err(error) => return Err(error),
        };
        let status = reply[0];
        if status == 0 || status == 0xA0 {
            wait(50);
            continue;
        }
        if reply[2] != request[2] || reply[4] != request[4] || reply[5] != request[5] {
            wait(50);
            continue;
        }
        match status {
            0xA4 => return Err(OyreinError::NotLinked),
            0xA3 => return Err(OyreinError::Unsupported),
            0xA2 => return Err(OyreinError::Rejected),
            0xA1 | 0x02 => {}
            _ => return Err(OyreinError::Invalid("未知配置数量应答状态")),
        }
        if reply[3] != 1 {
            return Err(OyreinError::Invalid("配置数量应答长度不是 1"));
        }
        let count = reply[6];
        if !(1..=OYREIN_PROFILE_COUNT).contains(&count) {
            return Err(OyreinError::Invalid("配置数量超出 1..3"));
        }
        return Ok(count);
    }
    Err(OyreinError::Timeout("读取配置数量"))
}

/// A short camera-ready probe for the hub monitor: read active profile from a
/// fresh interface handle.
pub fn probe_interface(
    interface: &str,
    with_version: bool,
) -> Result<(u8, Option<String>, OyreinEndpoint), OyreinError> {
    let mut io = open_interface(interface)?;
    let endpoint = io.interface.endpoint;
    let active = read_active_profile_for(&mut io, endpoint, wait_ms)?;
    let version = if with_version {
        read_product_version_for(&mut io, endpoint, wait_ms).ok()
    } else {
        None
    };
    Ok((active, version, io.interface.endpoint))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    struct FakeIo {
        sent: Vec<OyreinReport>,
        replies: VecDeque<Result<OyreinReport, OyreinError>>,
    }
    impl FeatureIo for FakeIo {
        fn send_report(&mut self, frame: &OyreinReport) -> Result<(), OyreinError> {
            self.sent.push(*frame);
            Ok(())
        }
        fn read_report(&mut self) -> Result<OyreinReport, OyreinError> {
            self.replies
                .pop_front()
                .unwrap_or(Err(OyreinError::Timeout("测试应答耗尽")))
        }
    }
    fn report(status: u8, target: u8, command: u8, payload: &[u8]) -> OyreinReport {
        let mut out = [0u8; 64];
        out[0] = status;
        out[2] = target;
        out[3] = payload.len() as u8;
        out[4] = 0;
        out[5] = command;
        out[6..6 + payload.len()].copy_from_slice(payload);
        out
    }
    fn fake(replies: impl IntoIterator<Item = OyreinReport>) -> FakeIo {
        FakeIo {
            sent: Vec::new(),
            replies: replies.into_iter().map(Ok).collect(),
        }
    }

    #[test]
    fn request_bytes_match_the_reference_packet_layout() {
        let read = profile_read_request().unwrap();
        assert_eq!(&read[..7], &[0, 0, 0, 1, 0, 0x85, 0]);
        let switch = profile_switch_request(2).unwrap();
        assert_eq!(&switch[..7], &[0, 0, 0, 1, 0, 0x05, 2]);
        assert!(switch[7..].iter().all(|b| *b == 0));
        assert!(profile_switch_request(0).is_err());
        assert!(profile_switch_request(4).is_err());
    }

    #[test]
    fn profile_count_read_is_correlated_and_bounded() {
        let mut io = fake([
            report(0xA0, 0, 0x86, &[]),
            report(0xA1, 0, 0x85, &[2]),
            report(0xA1, 0, 0x86, &[3]),
        ]);
        assert_eq!(
            read_profile_count_for(&mut io, OyreinEndpoint::Mouse, |_| {}),
            Ok(3)
        );
        assert_eq!(io.sent.len(), 1);
        assert_eq!(io.sent[0][5], 0x86);
        let mut bad = fake([report(0xA1, 0, 0x86, &[4])]);
        assert!(matches!(
            read_profile_count_for(&mut bad, OyreinEndpoint::Mouse, |_| {}),
            Err(OyreinError::Invalid(_))
        ));
        assert!(matches!(
            read_profile_count_for(&mut fake([]), OyreinEndpoint::Mouse, |_| {}),
            Err(OyreinError::Timeout(_))
        ));
    }

    #[test]
    fn feature_reply_framing_matches_the_observed_windows_class_behaviour() {
        // Real PONG ZERO observation: the class driver keeps the zero report ID
        // at index 0 and completes with 64 bytes for a 65-byte buffer, and with
        // 65 bytes for a 66-byte buffer. The payload always starts at index 1.
        let mut wire = [0u8; OYREIN_REPORT_LEN + 2];
        wire[0] = 0; // report ID
        wire[1] = 0xA1; // status
        wire[2] = 0; // reserved
        wire[3] = 0; // target
        wire[4] = 1; // declared length
        wire[5] = 0; // group
        wire[6] = 0x85; // command
        wire[7] = 3; // active profile
        let parsed = parse_feature_reply(64, &wire).unwrap();
        assert_eq!(parsed[0], 0xA1);
        assert_eq!(parsed[3], 1);
        assert_eq!(parsed[5], 0x85);
        assert_eq!(parsed[6], 3);
        assert_eq!(parse_feature_reply(65, &wire).unwrap(), parsed);
        // A device that answers without the leading ID byte keeps its payload
        // at index 0.
        let mut no_id = [0u8; OYREIN_REPORT_LEN + 2];
        no_id[..OYREIN_REPORT_LEN].copy_from_slice(&parsed);
        assert_eq!(parse_feature_reply(64, &no_id).unwrap(), parsed);
        // A truncated transfer is rejected instead of reading stale bytes.
        assert!(parse_feature_reply(63, &wire).is_err());
        assert!(parse_feature_reply(0, &wire).is_err());
    }

    #[test]
    fn active_profile_reply_is_exactly_correlated() {
        let req = profile_read_request().unwrap();
        assert_eq!(
            read_profile_reply(&req, &report(0xA1, 0, 0x85, &[3])),
            Ok(ProfileReply::Active(3))
        );
        assert_eq!(
            read_profile_reply(&req, &report(0xA0, 0, 0x85, &[])),
            Ok(ProfileReply::Pending)
        );
        assert_eq!(
            read_profile_reply(&req, &report(0xA1, 0, 0x84, &[3])),
            Ok(ProfileReply::Stale)
        );
        assert_eq!(
            read_profile_reply(&req, &report(0xA1, 0, 0x85, &[4])),
            Err(OyreinError::Invalid("活动配置超出 1..3"))
        );
        assert_eq!(
            read_profile_reply(&req, &report(0xA3, 0, 0x85, &[])),
            Err(OyreinError::Unsupported)
        );
        assert_eq!(
            read_profile_reply(&req, &report(0xA2, 0, 0x85, &[])),
            Err(OyreinError::Rejected)
        );
        assert_eq!(
            read_profile_reply(&req, &report(0xA4, 0, 0x85, &[])),
            Err(OyreinError::NotLinked)
        );
    }

    #[test]
    fn read_discards_stale_and_pending_responses_then_succeeds() {
        let mut io = fake([
            report(0xA0, 0, 0x85, &[]),
            report(0xA1, 0, 0x84, &[3]),
            report(0xA1, 0, 0x85, &[2]),
        ]);
        assert_eq!(read_active_profile(&mut io, |_| {}), Ok(2));
        assert_eq!(io.sent.len(), 1);
    }

    #[test]
    fn switch_writes_once_confirms_and_reads_back() {
        let mut io = fake([report(0xA1, 0, 0x85, &[2]), report(0xA1, 0, 0x85, &[2])]);
        assert_eq!(switch_active_profile(&mut io, 2, |_| {}), Ok(2));
        assert_eq!(io.sent.len(), 2);
        assert_eq!(io.sent[0][5], 0x05);
        assert_eq!(io.sent[1][5], 0x85);
    }

    #[test]
    fn acknowledged_switch_returns_on_echo_without_waiting_for_readback() {
        let mut io = fake([report(0xA0, 2, 0x05, &[]), report(0xA1, 2, 0x05, &[2])]);
        assert_eq!(
            switch_active_profile_acked_for(&mut io, OyreinEndpoint::Receiver, 2, |_| {}),
            Ok(2)
        );
        assert_eq!(io.sent.len(), 1);
        assert_eq!(io.sent[0][5], 0x05);
        assert_eq!(io.sent[0][6], 2);
    }

    #[test]
    fn switch_echo_of_the_write_is_a_confirmation_and_still_requires_readback() {
        // Real receiver observation (SUPER 0.4.11): the SET is followed by
        // A0 pending, then a direct A1/0x05/<slot> echo, then subsequent
        // A1/0x05 duplicates. The pin accepts that echo as acknowledgment.
        let mut io = fake([
            report(0xA0, 2, 0x05, &[]),
            report(0xA1, 2, 0x05, &[2]),
            report(0xA1, 2, 0x85, &[2]),
        ]);
        assert_eq!(
            switch_active_profile_for(&mut io, OyreinEndpoint::Receiver, 2, |_| {}),
            Ok(2)
        );
        assert_eq!(io.sent.len(), 2);
        assert_eq!(io.sent[0][5], 0x05);
        assert_eq!(io.sent[1][5], 0x85);
    }

    #[test]
    fn switch_echo_with_wrong_slot_is_not_confirmation() {
        let req = profile_switch_request_for(OyreinEndpoint::Receiver, 2).unwrap();
        assert_eq!(
            switch_profile_reply(&req, &report(0xA1, 2, 0x05, &[1])),
            Ok(ProfileReply::Stale)
        );
        // Echo with a payload longer than one byte must not be accepted.
        assert_eq!(
            switch_profile_reply(&req, &report(0xA1, 2, 0x05, &[2, 0])),
            Ok(ProfileReply::Stale)
        );
    }

    #[test]
    fn switch_ack_without_matching_readback_is_not_success_and_does_not_repeat_write() {
        let mut io = fake([report(0xA1, 0, 0x85, &[2]), report(0xA1, 0, 0x85, &[1])]);
        assert!(matches!(
            switch_active_profile(&mut io, 2, |_| {}),
            Err(OyreinError::Unconfirmed(_))
        ));
        assert_eq!(io.sent.iter().filter(|r| r[5] == 0x05).count(), 1);
    }

    #[test]
    fn switch_readback_tolerates_transitional_not_linked_after_set_echo() {
        // Real SUPER 0.4.11 observation: SET echo accepted, immediate 0x85
        // readbacks answer 0xA4 for a short settling window, then A1/slot.
        let mut io = fake([
            report(0xA1, 2, 0x05, &[2]),
            report(0xA4, 2, 0x85, &[]),
            report(0xA4, 2, 0x85, &[]),
            report(0xA1, 2, 0x85, &[2]),
        ]);
        assert_eq!(
            switch_active_profile_for(&mut io, OyreinEndpoint::Receiver, 2, |_| {}),
            Ok(2)
        );
        assert_eq!(io.sent.iter().filter(|frame| frame[5] == 0x05).count(), 1);
        assert!(io.sent.iter().any(|frame| frame[5] == 0x85 && frame[2] == 2));
    }

    #[test]
    fn switch_readback_gives_up_after_the_bounded_settling_window() {
        // An unlinked receiver that never recovers still fails as unconfirmed,
        // with no second SET. (The wait is a no-op so the 40 attempts are fast.)
        let mut replies = Vec::new();
        replies.push(report(0xA1, 2, 0x05, &[2]));
        for _ in 0..45 {
            replies.push(report(0xA4, 2, 0x85, &[]));
        }
        let mut io = fake(replies);
        assert!(matches!(
            switch_active_profile_for(&mut io, OyreinEndpoint::Receiver, 2, |_| {}),
            Err(OyreinError::Unconfirmed(_))
        ));
        assert_eq!(io.sent.iter().filter(|frame| frame[5] == 0x05).count(), 1);
    }

    #[test]
    fn switch_timeout_is_unconfirmed_and_never_resent() {
        let mut io = fake([]);
        assert!(matches!(
            switch_active_profile(&mut io, 2, |_| {}),
            Err(OyreinError::Unconfirmed(_))
        ));
        assert_eq!(io.sent.len(), 1);
        assert_eq!(io.sent[0][5], 0x05);
    }

    #[test]
    fn switch_rejection_is_distinct_from_a_transport_timeout() {
        let mut io = fake([report(0xA2, 0, 0x85, &[])]);
        assert_eq!(
            switch_active_profile(&mut io, 1, |_| {}),
            Err(OyreinError::Rejected)
        );
        assert_eq!(io.sent.len(), 1);
    }

    #[test]
    fn receiver_routes_to_target_two_and_confirms_its_own_ack() {
        let read = profile_read_request_for(OyreinEndpoint::Receiver).unwrap();
        assert_eq!(&read[..7], &[0, 0, 2, 1, 0, 0x85, 0]);
        let switch = profile_switch_request_for(OyreinEndpoint::Receiver, 3).unwrap();
        assert_eq!(&switch[..7], &[0, 0, 2, 1, 0, 0x05, 3]);
        let mut io = fake([report(0xA1, 2, 0x85, &[3]), report(0xA1, 2, 0x85, &[3])]);
        assert_eq!(
            switch_active_profile_for(&mut io, OyreinEndpoint::Receiver, 3, |_| {}),
            Ok(3)
        );
        assert_eq!(io.sent.len(), 2);
        assert!(io.sent.iter().all(|frame| frame[2] == 2));
    }

    #[test]
    fn link_status_and_other_endpoint_ack_never_count_as_confirmation() {
        let req = profile_switch_request_for(OyreinEndpoint::Receiver, 2).unwrap();
        assert_eq!(
            switch_profile_reply(&req, &report(0xA4, 2, 0x85, &[2])),
            Err(OyreinError::NotLinked)
        );
        assert_eq!(
            switch_profile_reply(&req, &report(0xA1, 0, 0x85, &[2])),
            Ok(ProfileReply::Stale)
        );
        let linked = report(0xA4, 2, 0x85, &[]);
        assert_eq!(
            read_profile_reply(
                &profile_read_request_for(OyreinEndpoint::Receiver).unwrap(),
                &linked
            ),
            Err(OyreinError::NotLinked)
        );
    }

    #[test]
    fn product_version_validates_local_target_endpoint_pid_and_zero_prefix() {
        let req = product_version_request_for(OyreinEndpoint::Receiver).unwrap();
        assert_eq!(&req[..6], &[0, 0, 0, 16, 0, 0x81]);
        // Real receiver local reply observed on SUPER 0.4.11:
        // a1 00 00 07 00 81 00 00 04 0b 00 86 01 00 ...
        // Four version bytes, PID 0x0086, trailing runtime status byte.
        let mut ack = report(0xA1, 0, 0x81, &[0, 0, 4, 11, 0x00, 0x86, 1]);
        ack[3] = 7;
        let mut io = fake([ack]);
        assert_eq!(
            read_product_version_for(&mut io, OyreinEndpoint::Receiver, |_| {}),
            Ok("0.0.4.11".into())
        );
        assert_eq!(io.sent.len(), 1);
        let mut wrong_pid = ack;
        wrong_pid[11] = 0x85;
        let mut io = fake([wrong_pid]);
        assert!(matches!(
            read_product_version_for(&mut io, OyreinEndpoint::Receiver, |_| {}),
            Err(OyreinError::Invalid(_))
        ));
        // A mouse-version reply relayed through the receiver (6 bytes, PID
        // 0x0085) is valid on target 2 but must not be the receiver's own
        // version reply to the local target-0 request.
        let relayed_mouse = report(0xA1, 0, 0x81, &[0, 4, 2, 0, 0x00, 0x85]);
        let mut io = fake([relayed_mouse]);
        assert!(matches!(
            read_product_version_for(&mut io, OyreinEndpoint::Receiver, |_| {}),
            Err(OyreinError::Invalid(_))
        ));
        let mut zeros = report(0xA1, 0, 0x81, &[0, 0, 0, 0, 0x00, 0x86, 1]);
        zeros[3] = 7;
        let mut io = fake([zeros]);
        assert!(matches!(
            read_product_version_for(&mut io, OyreinEndpoint::Receiver, |_| {}),
            Err(OyreinError::Invalid(_))
        ));
    }
}
