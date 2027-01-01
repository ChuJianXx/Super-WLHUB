//! Real HUAN 8K transport and read/write codec.
//!
//! The transport only keeps a handle during one logical operation. This makes
//! reconnects trivial and prevents stale handles when the mouse changes between
//! wired USB and its 8K receiver.

use crate::models::{
    now_iso, parse_hex_color, ButtonMapping, DeviceSnapshot, DpiStage, ProfileSettings, ReceiverImageInfo,
    WheelLighting, DPI_MAX, DPI_MIN, MAX_DPI_STAGES, PROFILE_COUNT, STANDARD_BUTTON_CODES,
};
use crate::catalog::TransportRole;
use crate::beast_x_v2::{
    bhop_write_payload, decode_bhop, decode_dynamic_dpi, decode_lod_tenths, decode_sensor_position,
    dynamic_dpi_write_payload, lod_write_payload, sensor_position_write_payload, BhopSettings,
    DynamicDpiCurve, LodMode, SensorPosition, V2ProfileSettings,
};
use crate::protocol::{
    build_request, canonical_response, parse_response, parse_response_beast_x_v2, ProtocolError,
};
use crate::receiver_image::build_type1_program_packets;
use crate::receiver_protocol::{
    receiver_status, retry_receiver_completion, ReceiverCompletionError, COMMAND_GAP_MS,
    FLUSH_READ_REPLY_DELAY_MS, PROGRAM_REPLY_DELAY_MS,
};
use crate::{PID_RECEIVER, PID_WIRED, VENDOR_ID};
use encoding_rs::{GBK, UTF_16LE};
use hidapi::HidApi;
#[cfg(not(windows))]
use hidapi::HidDevice;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::sleep;
use std::time::Duration;
use thiserror::Error;

const COMMON_DELAY: Duration = Duration::from_millis(42);
const RETRY_DELAY: Duration = Duration::from_millis(22);
const HID_BUFFER_LEN: usize = 65;
/// Backoff used only for "a real write left the device busy" recovery.
/// Discovery probes and empty macro slots must never enter this path.
const BUSY_RECOVERY_BACKOFF_MS: [u64; 6] = [120, 250, 500, 1000, 2000, 3000];
/// Empty macro slots answer immediately; one short bounded probe (with one
/// resend for a stale queued reply) is enough for both wired (A3/Unavailable)
/// and wireless (A2/A4/Busy) links.
const MACRO_EMPTY_PROBE_ATTEMPTS: usize = 2;
/// Windows hidapi 2.6.7 waits indefinitely inside IOCTL_HID_GET_FEATURE, so a
/// powered-off wireless mouse could pin the monitor thread (and `hid_lock`)
/// forever. Keep every Feature Report transfer bounded instead. Normal replies
/// arrive far inside this window; only a missing/stuck device waits it out.
#[cfg(windows)]
const FEATURE_IO_TIMEOUT_MS: u32 = 600;

/// Bounded replacement for the two feature-report methods used by `HuanHid`.
/// It keeps the exact `hidapi` wire framing (report-ID byte included) while
/// using overlapped Win32 I/O with an explicit timeout and cancellation drain.
struct FeatureDevice {
    #[cfg(windows)]
    handle: windows_sys::Win32::Foundation::HANDLE,
    #[cfg(windows)]
    event: windows_sys::Win32::Foundation::HANDLE,
    #[cfg(not(windows))]
    device: HidDevice,
}

// The HID handle is thread-agnostic on Windows; the raw handle type is not
// automatically marked Send. The service serializes all access.
#[cfg(windows)]
unsafe impl Send for FeatureDevice {}

#[cfg(windows)]
impl Drop for FeatureDevice {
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

#[cfg(windows)]
impl FeatureDevice {
    fn overlapped_io(&self, ioctl: u32, buf: &mut [u8], timeout_ms: u32) -> Result<usize, hidapi::HidError> {
        use std::mem::zeroed;
        use windows_sys::Win32::Foundation::{
            GetLastError, ERROR_IO_PENDING, ERROR_OPERATION_ABORTED, ERROR_TIMEOUT,
        };
        use windows_sys::Win32::System::IO::{
            CancelIoEx, DeviceIoControl, GetOverlappedResultEx, OVERLAPPED,
        };
        use windows_sys::Win32::System::Threading::ResetEvent;
        let io_error = |message: String| hidapi::HidError::HidApiError { message };
        if buf.is_empty() {
            return Err(hidapi::HidError::InvalidZeroSizeData);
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
            return Err(io_error(format!("DeviceIoControl failed: {initial}")));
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
        // If cancellation does not complete inside the bounded drain window,
        // leak the OVERLAPPED rather than freeing memory the kernel may still
        // write to. WAIT_TIMEOUT (258) and ERROR_TIMEOUT (1460) both mean the
        // bounded transfer expired, not that the device was removed.
        if failure == 258 || failure == ERROR_TIMEOUT || failure == ERROR_OPERATION_ABORTED {
            Err(io_error("HID feature transfer timed out".into()))
        } else {
            Err(io_error(format!("GetOverlappedResultEx failed: {failure}")))
        }
    }

    fn send_feature_report(&self, data: &[u8]) -> Result<(), hidapi::HidError> {
        if data.is_empty() {
            return Err(hidapi::HidError::InvalidZeroSizeData);
        }
        let mut wire = data.to_vec();
        // IOCTL_HID_SET_FEATURE = HID_IN_CTL_CODE(100) = 0xB0191.
        const IOCTL_HID_SET_FEATURE: u32 = (0xB << 16) | (100 << 2) | 1;
        self.overlapped_io(IOCTL_HID_SET_FEATURE, &mut wire, FEATURE_IO_TIMEOUT_MS)?;
        Ok(())
    }

    /// Read one Feature Report with an explicit timeout. Mirrors the layout
    /// returned by hidapi: the zero report ID stays at index 0 and the count
    /// includes it (the writable returned count is `transferred + 1` when the
    /// driver left the report ID at the front).
    fn get_feature_report(&self, buf: &mut [u8]) -> Result<usize, hidapi::HidError> {
        if buf.is_empty() {
            return Err(hidapi::HidError::InvalidZeroSizeData);
        }
        // IOCTL_HID_GET_FEATURE = HID_OUT_CTL_CODE(100) = 0xB0192.
        const IOCTL_HID_GET_FEATURE: u32 = (0xB << 16) | (100 << 2) | 2;
        let transferred = self.overlapped_io(IOCTL_HID_GET_FEATURE, buf, FEATURE_IO_TIMEOUT_MS)?;
        let mut read = transferred;
        if !buf.is_empty() && buf[0] == 0 {
            read += 1;
        }
        Ok(read.min(buf.len()))
    }
}

#[cfg(not(windows))]
impl FeatureDevice {
    fn send_feature_report(&self, data: &[u8]) -> Result<(), hidapi::HidError> {
        self.device.send_feature_report(data)
    }

    fn get_feature_report(&self, buf: &mut [u8]) -> Result<usize, hidapi::HidError> {
        self.device.get_feature_report(buf)
    }
}

#[cfg(windows)]
fn open_feature_device(_api: &HidApi, info: &hidapi::DeviceInfo) -> Result<FeatureDevice, hidapi::HidError> {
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
    let open = |access: u32| unsafe {
        CreateFileW(
            path.as_ptr(),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED,
            std::ptr::null_mut(),
        )
    };
    let mut handle = open(GENERIC_READ | GENERIC_WRITE);
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        // System devices such as keyboards/mice reject R/W access; feature
        // reports still work with query-only access (mirrors hidapi).
        handle = open(0);
    }
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        return Err(hidapi::HidError::HidApiError {
            message: "无法打开 HID 特征报告接口（可能被占用）".into(),
        });
    }
    let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
    if event.is_null() {
        unsafe { windows_sys::Win32::Foundation::CloseHandle(handle) };
        return Err(hidapi::HidError::HidApiError {
            message: "无法创建 HID 有界 I/O 事件".into(),
        });
    }
    Ok(FeatureDevice { handle, event })
}

#[cfg(not(windows))]
fn open_feature_device(info: &hidapi::DeviceInfo, api: &HidApi) -> Result<FeatureDevice, hidapi::HidError> {
    Ok(FeatureDevice { device: info.open_device(api)? })
}

#[derive(Debug, Error)]
pub enum DeviceError {
    #[error(transparent)]
    Protocol(#[from] ProtocolError),
    #[error("HID 通信失败：{0}")]
    Hid(#[from] hidapi::HidError),
    #[error("未检测到万灵幻 HUAN 8K 设备（36A7:A864 有线或已配对的 36A7:A863 接收器）")]
    NoDevice,
    #[error("{0}")]
    Unavailable(String),
    #[error("设备回读校验失败：{0}")]
    Verification(String),
    #[error("设备返回了不兼容的数据：{0}")]
    InvalidData(String),
    #[error("后台只读刷新已让路给交互写入")]
    Interrupted,
}

/// Group-4 macro read commands report an empty slot with `A2/A4` (Busy) on
/// the wireless receiver and with `A3` (Unavailable) on wired HUAN 8K. Both
/// are normal "no macro stored" answers, not transport failures; treating only
/// Busy as empty left wired macro editors failing and holding the HID lock.
pub(crate) fn is_empty_macro_response(err: &DeviceError) -> bool {
    matches!(
        err,
        DeviceError::Protocol(ProtocolError::Busy)
            | DeviceError::Protocol(ProtocolError::Unavailable)
    )
}

/// A queued reply from the previous macro read can surface as a command
/// mismatch on the next probe. Retry once before deciding the slot is empty,
/// and only then treat it as an empty-slot answer.
pub(crate) fn is_retryable_macro_probe_error(err: &DeviceError) -> bool {
    is_empty_macro_response(err)
        || matches!(err, DeviceError::Protocol(ProtocolError::UnexpectedResponse(_)))
}

#[derive(Debug, Clone)]
struct Handshake {
    firmware: String,
    device_pid: u16,
}

pub struct HuanHid {
    device: FeatureDevice,
    report_type: u8,
    transport_pid: u16,
    firmware: String,
    device_pid: u16,
    /// Catalog model selected from the report-type-2 mouse handshake.
    model_key: String,
    receiver_firmware: Option<String>,
    receiver_available: bool,
    cancel: Option<Arc<AtomicBool>>,
    pub interface_description: String,
    wire_trace_enabled: bool,
    wire_sequence: u64,
    wire_log: Vec<WireFrame>,
}

/// One raw Feature transaction exactly as sent or returned by the HID transport.
/// Diagnostic tools enable tracing explicitly; normal HUB sessions keep it off
/// and allocate no per-transaction strings.
#[derive(Debug, Clone, Serialize)]
pub struct WireFrame {
    pub seq: u64,
    pub direction: &'static str,
    pub group: u8,
    pub command: u8,
    pub length: usize,
    /// Complete byte string including the leading HID report ID (normally 0).
    pub hex: String,
}

impl HuanHid {
    fn new(device: FeatureDevice, transport_pid: u16, interface_description: String, wire_trace_enabled: bool) -> Self {
        Self {
            device,
            report_type: 2,
            transport_pid,
            firmware: "0.0.0.0".into(),
            device_pid: 0,
            model_key: "huan".into(),
            receiver_firmware: None,
            receiver_available: false,
            cancel: None,
            interface_description,
            wire_trace_enabled,
            wire_sequence: 0,
            wire_log: Vec::new(),
        }
    }

    fn is_cancelled(&self) -> bool {
        self.cancel
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Acquire))
    }

    fn record_wire(&mut self, direction: &'static str, group: u8, command: u8, bytes: &[u8]) {
        if !self.wire_trace_enabled || self.wire_log.len() >= 50_000 {
            return;
        }
        self.wire_sequence += 1;
        self.wire_log.push(WireFrame {
            seq: self.wire_sequence,
            direction,
            group,
            command,
            length: bytes.len(),
            hex: bytes.iter().map(|byte| format!("{byte:02X}")).collect(),
        });
    }

    /// Public WLMouse clients use one exact profile-read framing across the
    /// newer generations. Keep HUAN on its physically verified legacy path;
    /// all other resolved catalog models follow the public request lengths.
    fn uses_public_profile_framing(&self) -> bool {
        self.model_key != "huan"
    }

    /// Read-only snapshot that cooperatively yields between HID exchanges when
    /// an interactive save raises the cancellation flag.
    pub fn read_snapshot_interruptible(
        &mut self,
        cancel: Arc<AtomicBool>,
    ) -> Result<DeviceSnapshot, DeviceError> {
        self.cancel = Some(cancel);
        let result = self.read_snapshot();
        self.cancel = None;
        result
    }

    /// Open the best available HUAN link. Wired USB is preferred when both the
    /// cable and the receiver are present; otherwise a paired 8K receiver is used.
    pub fn open_best() -> Result<Self, DeviceError> {
        Self::open_internal(false)
    }

    /// Open the best supported catalog device for normal protocol operations.
    /// All official catalog models share the official new command family and
    /// are covered by this protocol implementation and public WLMouse clients;
    /// per-operation capability and receiver-image guards still apply.
    pub fn open_catalog() -> Result<Self, DeviceError> {
        Self::open_internal(true)
    }

    /// Explicit read-only discovery alias used by diagnostic probes. Normal
    /// catalog operations use `open_catalog`; receiver image operations keep
    /// `open_best`, which is HUAN-only and additionally validates wireless mode.
    pub fn open_catalog_readonly() -> Result<Self, DeviceError> {
        Self::open_internal(true)
    }

    /// Diagnostic-only catalog open retaining raw request/reply frames from
    /// handshake through the caller's final command. Bounded to 50,000 frames
    /// per handle; ordinary application paths never enable this allocation.
    pub fn open_catalog_traced() -> Result<Self, DeviceError> {
        Self::open_internal_with_trace(true, true)
    }

    pub fn take_wire_frames(&mut self) -> Vec<WireFrame> {
        std::mem::take(&mut self.wire_log)
    }

    fn open_internal(all_catalog: bool) -> Result<Self, DeviceError> {
        Self::open_internal_with_trace(all_catalog, false)
    }

    fn open_internal_with_trace(all_catalog: bool, trace: bool) -> Result<Self, DeviceError> {
        let api = HidApi::new()?;
        let mut candidates: Vec<_> = api
            .device_list()
            .filter(|info| {
                let pid = info.product_id();
                let known_product = if all_catalog {
                    crate::catalog::is_wired_transport_pid(pid) || crate::catalog::is_receiver_transport_pid(pid)
                } else {
                    pid == PID_WIRED || pid == PID_RECEIVER
                };
                info.vendor_id() == VENDOR_ID
                    && known_product
                    && info.usage_page() == 0xFFFF
                    && info.usage() == 0
            })
            .collect();
        candidates.sort_by_key(|info| {
            if if all_catalog { crate::catalog::is_wired_transport_pid(info.product_id()) } else { info.product_id() == PID_WIRED } { 0 } else { 1 }
        });

        let mut wired: Option<Self> = None;
        let mut wireless: Option<Self> = None;
        let mut receiver_firmware: Option<String> = None;

        for info in candidates {
            let dev = match open_feature_device(&api, &info) {
                Ok(dev) => dev,
                Err(_) => continue,
            };
            let description = format!(
                "{}:{:04X} / interface {} / usage page 0x{:04X}",
                info.vendor_id(),
                info.product_id(),
                info.interface_number(),
                info.usage_page()
            );
            let mut link = Self::new(dev, info.product_id(), description, trace);

            // First ask the mouse-facing channel (report type 2). Use bounded
            // attempts here: while the wired mouse is connected, the 8K receiver
            // often answers A4/Busy on its mouse channel and must not trigger
            // the ~7 s write-recovery backoff during every discovery pass.
            if let Ok(data) = link.exchange_attempts(0, 0x81, &[], 2, 2, None) {
                if let Ok(handshake) = parse_handshake(&data) {
                    if let Some((model, role)) = crate::catalog::resolve_transport_model(info.product_id(), handshake.device_pid) {
                        link.firmware = handshake.firmware;
                        link.device_pid = handshake.device_pid;
                        link.model_key = model.key.clone();
                        if role == TransportRole::Wired {
                            wired = Some(link);
                        } else {
                            // The receiver also stores its own firmware version. Query it
                            // over report type 0 before storing the wireless mouse link.
                            if let Ok(receiver_data) = link.exchange_attempts(0, 0x81, &[], 0, 1, None) {
                                if let Ok(receiver_handshake) = parse_handshake(&receiver_data) {
                                    if receiver_handshake.device_pid == info.product_id()
                                        && crate::catalog::is_receiver_transport_pid(receiver_handshake.device_pid)
                                    {
                                        receiver_firmware = Some(receiver_handshake.firmware);
                                    }
                                }
                            }
                            wireless = Some(link);
                        }
                        continue;
                    }
                }
            }

            // The 8K receiver answers its own firmware query even while the mouse
            // is charging over USB and the wireless mouse channel is temporarily busy.
            if crate::catalog::is_receiver_transport_pid(info.product_id()) {
                if let Ok(data) = link.exchange_attempts(0, 0x81, &[], 0, 1, None) {
                    if let Ok(handshake) = parse_handshake(&data) {
                        if handshake.device_pid == info.product_id() && crate::catalog::is_receiver_transport_pid(handshake.device_pid) {
                            receiver_firmware = Some(handshake.firmware);
                        }
                    }
                }
            }
        }

        let mut chosen = if let Some(link) = wired {
            link
        } else if let Some(link) = wireless {
            link
        } else {
            return Err(DeviceError::Unavailable(if all_catalog {
                match receiver_firmware {
                    Some(version) => format!("检测到万灵接收器（固件 {version}），但未检测到已配对的受支持鼠标。请确认鼠标已开机并切换到 2.4GHz，或改用数据线直连"),
                    None => "未检测到官方目录内已支持的万灵鼠标或接收器。请关闭其他鼠标驱动并确认设备已连接".into(),
                }
            } else { match receiver_firmware {
                Some(version) => format!(
                    "检测到 HUAN 8K 接收器（固件 {version}），但未检测到已配对的 HUAN 鼠标。请确认鼠标已开机并切换到 2.4GHz，或改用数据线直连"
                ),
                None => "未检测到 HUAN 8K 鼠标。请确认型号为万灵幻 HUAN 8K，并已退出其他鼠标驱动".into(),
            }}));
        };
        chosen.report_type = 2;
        chosen.receiver_available = receiver_firmware.is_some();
        chosen.receiver_firmware = receiver_firmware;
        Ok(chosen)
    }

    /// Open separate wired mouse and 8K receiver handles for official RF pairing.
    /// No commands are sent until both handles are present.
    pub fn open_for_pairing() -> Result<(Self, Self), DeviceError> {
        let api = HidApi::new()?;
        let mut wired: Option<Self> = None;
        let mut receiver: Option<Self> = None;
        for info in api.device_list().filter(|info| {
            info.vendor_id() == VENDOR_ID
                && (info.product_id() == PID_WIRED || info.product_id() == PID_RECEIVER)
                && info.usage_page() == 0xFFFF
                && info.usage() == 0
        }) {
            let pid = info.product_id();
            if (pid == PID_WIRED && wired.is_some()) || (pid == PID_RECEIVER && receiver.is_some()) { continue; }
            let dev = match open_feature_device(&api, &info) { Ok(dev) => dev, Err(_) => continue };
            let description = format!("{}:{:04X} / interface {} / pairing", info.vendor_id(), pid, info.interface_number());
        let link = Self::new(dev, pid, description, false);
            if pid == PID_WIRED { wired = Some(link); } else { receiver = Some(link); }
        }
        match (wired, receiver) {
            (Some(wired), Some(receiver)) => Ok((wired, receiver)),
            (None, _) => Err(DeviceError::Unavailable("RF 配对需要鼠标通过数据线直连并供电；当前未检测到 HUAN 有线鼠标（36A7:A864）".into())),
            (_, None) => Err(DeviceError::Unavailable("RF 配对需要 HUAN 8K 接收器插在 USB 口；当前未检测到接收器（36A7:A863）".into())),
        }
    }

    /// Reopen only the 8K receiver after a pairing-state reboot. The caller
    /// polls `is_receiver_ready` while the device re-enumerates.
    pub fn open_receiver_standalone() -> Result<Self, DeviceError> {
        let api = HidApi::new()?;
        for info in api.device_list().filter(|info| {
            info.vendor_id() == VENDOR_ID
                && info.product_id() == PID_RECEIVER
                && info.usage_page() == 0xFFFF
                && info.usage() == 0
        }) {
            if let Ok(dev) = open_feature_device(&api, &info) {
            return Ok(Self::new(dev, PID_RECEIVER, format!("36A7:A863 / interface {} / pairing reopen", info.interface_number()), false));
            }
        }
        Err(DeviceError::Unavailable("配对重启后尚未重新发现 HUAN 8K 接收器".into()))
    }

    /// Official `getFirmwareVersionDeviceID(t)`: report type / declared length
    /// 16 / group 0 / cmd 0x81. Unlike the ordinary handshake (declared length
    /// 0), the pairing reboot states must be polled with their own report type.
    /// Official pairing waits for type 1 after c0(1), then type 0 after c0(0).
    pub fn read_pairing_firmware_version(&mut self, report_type: u8) -> Result<String, DeviceError> {
        let packet = build_pairing_firmware_probe(report_type)?;
        let mut tx = [0u8; HID_BUFFER_LEN];
        tx[1..].copy_from_slice(&packet);
        self.device.send_feature_report(&tx)?;
        sleep(Duration::from_millis(100));
        let mut rx = [0u8; HID_BUFFER_LEN];
        let read = self.device.get_feature_report(&mut rx)?;
        let handshake = parse_pairing_firmware_response(&rx[..read])?;
        if handshake.firmware == "0.0.0.0" {
            Err(DeviceError::InvalidData("配对重启后的固件版本仍为 0.0.0.0".into()))
        } else {
            Ok(handshake.firmware)
        }
    }

    /// Bounded 100 x 50 ms reopen/firmware poll for a specific pairing reboot
    /// state. Returns the ready handle so the caller can send the next command.
    pub fn wait_receiver_firmware_ready(report_type: u8) -> Result<Self, DeviceError> {
        for _ in 0..100 {
            if let Ok(mut receiver) = Self::open_receiver_standalone() {
                if receiver.read_pairing_firmware_version(report_type).is_ok() {
                    return Ok(receiver);
                }
            }
            sleep(Duration::from_millis(50));
        }
        Err(DeviceError::Unavailable(format!(
            "配对重启后接收器 report type {report_type} 固件就绪轮询超时"
        )))
    }

    /// Official getRFAddr (report type 1, group 0, cmd 0x8A).
    pub fn get_rf_addr(&mut self) -> Result<[u8; 4], DeviceError> {
        let (read, frame) = self.read_rf_addr_frame()?;
        let cmd_pos = if read > 6 && frame[6] == 0x8A { 6 } else if read > 5 && frame[5] == 0x8A { 5 } else { return Err(DeviceError::InvalidData("RF 地址响应中没有 cmd 0x8A".into())); };
        if read < cmd_pos + 5 { return Err(DeviceError::InvalidData(format!("RF 地址响应过短：{read} 字节"))); }
        Ok([frame[cmd_pos + 1], frame[cmd_pos + 2], frame[cmd_pos + 3], frame[cmd_pos + 4]])
    }

    /// Diagnostic raw feature frame for official getRFAddr (no writes).
    pub fn read_rf_addr_frame(&mut self) -> Result<(usize, [u8; HID_BUFFER_LEN]), DeviceError> {
        let mut packet = build_request(0, 0x8A, &[])?;
        packet[2] = 1;
        packet[3] = 4;
        let mut tx = [0u8; HID_BUFFER_LEN];
        tx[1..].copy_from_slice(&packet);
        self.device.send_feature_report(&tx)?;
        sleep(Duration::from_millis(200));
        let mut rx = [0u8; HID_BUFFER_LEN];
        let read = self.device.get_feature_report(&mut rx)?;
        Ok((read, rx))
    }

    /// Official setRFAddr(reportType, address): report type 1, group 0, cmd 0x0A.
    pub fn set_rf_addr(&mut self, address: [u8; 4]) -> Result<(), DeviceError> {
        self.send_type_cmd_ack(1, 0x0A, &address, 4, 200)?;
        Ok(())
    }

    /// Official writeMousePIDToDongle(reportType, vid, pid): group 0, cmd 0x0B.
    pub fn write_mouse_pid_to_dongle(&mut self, report_type: u8, vid: u16, pid: u16) -> Result<(), DeviceError> {
        let mut data = vec![2u8, 1];
        data.extend_from_slice(&vid.to_be_bytes());
        data.extend_from_slice(&pid.to_be_bytes());
        self.send_type_cmd_ack(report_type, 0x0B, &data, 6, 200)?;
        Ok(())
    }

    /// Official switchDongleType(reportType, type): group 0, cmd 0x0F.
    pub fn switch_dongle_type(&mut self, report_type: u8, mode: u8) -> Result<(), DeviceError> {
        // Official UI retries and returns without treating status A3 as an error.
        let (read, rx) = self.switch_dongle_type_frame(report_type, mode)?;
        if (read > 6 && rx[6] == 0x0F) || (read > 5 && rx[5] == 0x0F) { Ok(()) } else { Err(DeviceError::InvalidData("switchDongleType 未回显 cmd 0x0F".into())) }
    }

    /// Diagnostic for the official mouse switchDongleType raw response.
    pub fn switch_dongle_type_frame(&mut self, report_type: u8, mode: u8) -> Result<(usize, [u8; HID_BUFFER_LEN]), DeviceError> {
        let mut packet = build_request(0, 0x0F, &[mode])?;
        packet[2] = report_type;
        packet[3] = 1;
        let mut tx = [0u8; HID_BUFFER_LEN];
        tx[1..].copy_from_slice(&packet);
        self.device.send_feature_report(&tx)?;
        sleep(Duration::from_millis(200));
        let mut rx = [0u8; HID_BUFFER_LEN];
        let read = self.device.get_feature_report(&mut rx)?;
        Ok((read, rx))
    }

    fn send_type_cmd_ack(&mut self, report_type: u8, cmd: u8, data: &[u8], declared: u8, wait_ms: u64) -> Result<[u8; HID_BUFFER_LEN], DeviceError> {
        let mut packet = build_request(0, cmd, data)?;
        packet[2] = report_type;
        packet[3] = declared;
        let mut tx = [0u8; HID_BUFFER_LEN];
        tx[1..].copy_from_slice(&packet);
        for _ in 0..3 {
            self.device.send_feature_report(&tx)?;
            sleep(Duration::from_millis(wait_ms));
            let mut rx = [0u8; HID_BUFFER_LEN];
            let read = self.device.get_feature_report(&mut rx)?;
            let status_a1 = rx[..read.min(3)].contains(&0xA1);
            let command_echo = (read > 6 && rx[6] == cmd) || (read > 5 && rx[5] == cmd);
            if status_a1 && command_echo { return Ok(rx); }
            sleep(Duration::from_millis(30));
        }
        Err(DeviceError::InvalidData(format!("report type {report_type} cmd 0x{cmd:02X} 未得到 A1 应答")))
    }

    /// Official defaultDevice4_7_02_c0(state): raw report, group 0, cmd 0, data [0xC0].
    pub fn default_device_4_7_02_c0(&mut self, report_type: u8) -> Result<(), DeviceError> {
        let mut packet = build_request(0, 0, &[0xC0])?;
        packet[2] = report_type;
        packet[3] = 0;
        let mut tx = [0u8; HID_BUFFER_LEN];
        tx[1..].copy_from_slice(&packet);
        self.device.send_feature_report(&tx)?;
        sleep(COMMON_DELAY);
        Ok(())
    }

    pub fn connection(&self) -> &'static str {
        if crate::catalog::transport_role(self.transport_pid) == Some(TransportRole::Receiver) {
            "receiver"
        } else {
            "wired"
        }
    }

    /// Handshake-selected catalog key for diagnostics and model-specific tests.
    pub fn model_key(&self) -> &str {
        &self.model_key
    }

    pub fn transport_pid(&self) -> u16 {
        self.transport_pid
    }

    pub fn device_pid(&self) -> u16 {
        self.device_pid
    }

    pub fn connection_label(&self) -> &'static str {
        if crate::catalog::transport_role(self.transport_pid) == Some(TransportRole::Receiver) {
            "2.4GHz · 8K 接收器"
        } else {
            "USB 有线直连"
        }
    }

    fn exchange(&mut self, group: u8, cmd: u8, data: &[u8]) -> Result<Vec<u8>, DeviceError> {
        let report_type = self.report_type;
        self.exchange_with_type_len(group, cmd, data, report_type, 3, None)
    }

    /// Low-level read-only access used by protocol diagnostics and feature
    /// bring-up binaries. Normal application code uses typed feature methods.
    pub fn raw_read(
        &mut self,
        group: u8,
        cmd: u8,
        data: &[u8],
        declared_len: Option<u8>,
    ) -> Result<Vec<u8>, DeviceError> {
        match declared_len {
            Some(len) => self.exchange_sized(group, cmd, data, len),
            None => self.exchange(group, cmd, data),
        }
    }

    /// Diagnostic variant of `raw_read` with an explicit HID report type,
    /// needed by receiver-side key tables whose device ID doubles as report type.
    pub fn raw_read_with_type(
        &mut self,
        report_type: u8,
        group: u8,
        cmd: u8,
        data: &[u8],
        declared_len: Option<u8>,
    ) -> Result<Vec<u8>, DeviceError> {
        self.exchange_with_type_len(group, cmd, data, report_type, 3, declared_len)
    }

    /// Receiver-only LCD/image state: report type 0, group 5, cmd 0x86.
    pub fn read_dongle_lcd_state(&mut self) -> Result<Option<bool>, DeviceError> {
        if self.connection() != "receiver" {
            return Ok(None);
        }
        match self.exchange_receiver_with_a3_retry(5, 0x86, &[], 3, Some(1)) {
            Ok(data) => Ok(data.first().map(|value| *value != 0)),
            Err(DeviceError::Protocol(ProtocolError::Unavailable)) => Ok(None),
            Err(err) => Err(err),
        }
    }

    pub fn set_dongle_lcd_state(&mut self, enabled: bool) -> Result<(), DeviceError> {
        self.exchange_receiver_with_a3_retry(5, 0x06, &[bool_byte(enabled)], 3, Some(1))
            .map_err(|err| annotate_write_error("接收器 LCD 状态", err))?;
        sleep(Duration::from_millis(260));
        Ok(())
    }

    /// Official HUB 1.0.46 LCDParameterState getter (report type 0, group 5,
    /// cmd 0x8A). This is distinct from screen on/off and voice/audio.
    pub fn read_lcd_parameter_state(&mut self) -> Result<Option<bool>, DeviceError> {
        if self.connection() != "receiver" {
            return Ok(None);
        }
        match self.exchange_receiver_with_a3_retry(5, 0x8A, &[], 3, Some(1)) {
            Ok(data) => Ok(data.first().map(|value| *value != 0)),
            Err(DeviceError::Protocol(ProtocolError::Unavailable)) => Ok(None),
            Err(err) => Err(err),
        }
    }

    pub fn set_lcd_parameter_state(&mut self, enabled: bool) -> Result<(), DeviceError> {
        self.exchange_receiver_with_a3_retry(5, 0x0A, &[bool_byte(enabled)], 3, Some(1))
            .map_err(|err| annotate_write_error("接收器参数显示状态", err))?;
        sleep(Duration::from_millis(260));
        Ok(())
    }

    /// Receiver-only microphone/audio state: report type 0, group 6, cmd 0x80/0x00.
    pub fn read_audio_mic_state(&mut self) -> Result<Option<bool>, DeviceError> {
        if self.connection() != "receiver" {
            return Ok(None);
        }
        match self.exchange_receiver_with_a3_retry(6, 0x80, &[], 3, Some(1)) {
            Ok(data) => Ok(data.first().map(|value| *value != 0)),
            Err(DeviceError::Protocol(ProtocolError::Unavailable)) => Ok(None),
            Err(err) => Err(err),
        }
    }

    pub fn set_audio_mic_state(&mut self, enabled: bool) -> Result<(), DeviceError> {
        self.exchange_receiver_with_a3_retry(6, 0x00, &[bool_byte(enabled)], 3, Some(1))
            .map_err(|err| annotate_write_error("接收器麦克风状态", err))?;
        sleep(Duration::from_millis(320));
        Ok(())
    }

    /// Read-only metadata inventory of user LCD images stored on the receiver.
    /// Official UI reads a picture count then metadata records; it does not
    /// transfer or modify image bytes here.
    fn require_beast_x_v2(&self) -> Result<(), DeviceError> {
        if self.model_key == "beast-x-v2" {
            Ok(())
        } else {
            Err(DeviceError::Unavailable("该扩展功能仅适用于 BEAST X V2".into()))
        }
    }

    /// V2-only exact LOD read. `A3` remains "unsupported"; malformed mode or
    /// height codes are rejected instead of being coerced to a default.
    pub fn read_beast_x_v2_lod(&mut self, profile: u8) -> Result<Option<(u8, LodMode)>, DeviceError> {
        self.require_beast_x_v2()?;
        validate_profile_id(profile)?;
        let Some(data) = self.optional_read_sized(1, 0x88, &[profile], 3)? else {
            return Ok(None);
        };
        if data.len() < 3 {
            return Err(DeviceError::InvalidData("V2 精确 LOD 回包过短".into()));
        }
        let tenths = decode_lod_tenths(data[1])
            .ok_or_else(|| DeviceError::InvalidData("V2 返回了未知的 LOD 高度码".into()))?;
        let mode = LodMode::from_wire_code(data[2])
            .ok_or_else(|| DeviceError::InvalidData("V2 返回了未知的 LOD 模式码".into()))?;
        Ok(Some((tenths, mode)))
    }

    /// Write exact LOD and mode through V2 group1 0x08, then read back both.
    pub fn write_beast_x_v2_lod(&mut self, profile: u8, tenths: u8, mode: LodMode) -> Result<(u8, LodMode), DeviceError> {
        self.require_beast_x_v2()?;
        validate_profile_id(profile)?;
        let payload = lod_write_payload(profile, tenths, mode).map_err(|err| DeviceError::InvalidData(err.to_string()))?;
        self.exchange(1, 0x08, &payload)
            .map_err(|err| annotate_write_error("V2 精确 LOD", err))?;
        sleep(Duration::from_millis(80));
        let confirmed = self
            .read_beast_x_v2_lod(profile)?
            .ok_or_else(|| DeviceError::Verification("V2 精确 LOD 回读不可用".into()))?;
        if confirmed != (tenths, mode) {
            return Err(DeviceError::Verification(format!(
                "V2 精确 LOD 回读不一致：期望 {tenths}/{mode:?}，实际 {confirmed:?}"
            )));
        }
        Ok(confirmed)
    }

    pub fn read_beast_x_v2_bhop(&mut self, profile: u8) -> Result<Option<BhopSettings>, DeviceError> {
        self.require_beast_x_v2()?;
        validate_profile_id(profile)?;
        let Some(data) = self.optional_read_sized(0, 0xA4, &[profile], 5)? else {
            return Ok(None);
        };
        decode_bhop(&data)
            .map(Some)
            .ok_or_else(|| DeviceError::InvalidData("V2 BHop 回包长度、方向或窗口无效".into()))
    }

    pub fn write_beast_x_v2_bhop(&mut self, profile: u8, settings: BhopSettings) -> Result<BhopSettings, DeviceError> {
        self.require_beast_x_v2()?;
        validate_profile_id(profile)?;
        let payload = bhop_write_payload(profile, settings).map_err(|err| DeviceError::InvalidData(err.to_string()))?;
        self.exchange(0, 0x24, &payload).map_err(|err| annotate_write_error("V2 BHop", err))?;
        sleep(Duration::from_millis(80));
        let confirmed = self
            .read_beast_x_v2_bhop(profile)?
            .ok_or_else(|| DeviceError::Verification("V2 BHop 回读不可用".into()))?;
        if confirmed != settings {
            return Err(DeviceError::Verification("V2 BHop 回读与请求不一致".into()));
        }
        Ok(confirmed)
    }

    pub fn read_beast_x_v2_sensor_position(&mut self, profile: u8) -> Result<Option<SensorPosition>, DeviceError> {
        self.require_beast_x_v2()?;
        validate_profile_id(profile)?;
        let Some(data) = self.optional_read_sized(1, 0x95, &[profile], 3)? else {
            return Ok(None);
        };
        decode_sensor_position(&data)
            .map(Some)
            .ok_or_else(|| DeviceError::InvalidData("V2 传感器位置回包无效".into()))
    }

    pub fn write_beast_x_v2_sensor_position(&mut self, profile: u8, position: SensorPosition) -> Result<SensorPosition, DeviceError> {
        self.require_beast_x_v2()?;
        validate_profile_id(profile)?;
        let payload = sensor_position_write_payload(profile, position).map_err(|err| DeviceError::InvalidData(err.to_string()))?;
        self.exchange(1, 0x15, &payload)
            .map_err(|err| annotate_write_error("V2 传感器位置", err))?;
        sleep(Duration::from_millis(80));
        let confirmed = self
            .read_beast_x_v2_sensor_position(profile)?
            .ok_or_else(|| DeviceError::Verification("V2 传感器位置回读不可用".into()))?;
        if confirmed != position {
            return Err(DeviceError::Verification("V2 传感器位置回读与请求不一致".into()));
        }
        Ok(confirmed)
    }

    pub fn read_beast_x_v2_dynamic_dpi(&mut self, profile: u8) -> Result<Option<DynamicDpiCurve>, DeviceError> {
        self.require_beast_x_v2()?;
        validate_profile_id(profile)?;
        // Public V2 client declares 9 here and decodes the reply's own count.
        let Some(data) = self.optional_read_sized(1, 0x9A, &[profile], 9)? else {
            return Ok(None);
        };
        decode_dynamic_dpi(&data)
            .map(Some)
            .ok_or_else(|| DeviceError::InvalidData("V2 动态 DPI 回包头、计数、倍率或长度无效".into()))
    }

    pub fn write_beast_x_v2_dynamic_dpi(&mut self, profile: u8, curve: &DynamicDpiCurve) -> Result<DynamicDpiCurve, DeviceError> {
        self.require_beast_x_v2()?;
        validate_profile_id(profile)?;
        let payload = dynamic_dpi_write_payload(profile, curve).map_err(|err| DeviceError::InvalidData(err.to_string()))?;
        self.exchange(1, 0x1A, &payload).map_err(|err| annotate_write_error("V2 动态 DPI", err))?;
        sleep(Duration::from_millis(100));
        let confirmed = self
            .read_beast_x_v2_dynamic_dpi(profile)?
            .ok_or_else(|| DeviceError::Verification("V2 动态 DPI 回读不可用".into()))?;
        if &confirmed != curve {
            return Err(DeviceError::Verification("V2 动态 DPI 回读与请求不一致".into()));
        }
        Ok(confirmed)
    }

    pub fn read_receiver_images(&mut self) -> Result<Vec<ReceiverImageInfo>, DeviceError> {
        if self.connection() != "receiver" {
            return Ok(Vec::new());
        }
        let count_data = match self.exchange_receiver_with_a3_retry(5, 0x07, &[2], 3, Some(1)) {
            Ok(data) => data,
            Err(DeviceError::Protocol(ProtocolError::Unavailable)) => return Ok(Vec::new()),
            Err(err) => return Err(err),
        };
        let count = count_data.first().copied().unwrap_or(0);
        if count == 0 || count == 0xFF {
            return Ok(Vec::new());
        }
        let mut images = Vec::new();
        for index in 1..=count.min(8) {
            let info = self.exchange_receiver_with_a3_retry(5, 0x88, &[0, index], 3, Some(11))?;
            if info.len() < 11 {
                return Err(DeviceError::InvalidData(format!("接收器图片 {index} 元数据过短")));
            }
            images.push(ReceiverImageInfo {
                index: info[1],
                size: u32::from_be_bytes([info[2], info[3], info[4], info[5]]),
                width: u16::from_be_bytes([info[6], info[7]]),
                height: u16::from_be_bytes([info[8], info[9]]),
                kind: info[10],
            });
        }
        Ok(images)
    }

    /// Read one stored receiver LCD image's raw bytes in official 51-byte chunks.
    pub fn read_receiver_image(&mut self, index: u8) -> Result<(ReceiverImageInfo, Vec<u8>), DeviceError> {
        if self.connection() != "receiver" { return Err(DeviceError::InvalidData("仅接收器通道可读取已存图片".into())); }
        let info = self.exchange_receiver_with_a3_retry(5, 0x88, &[0, index], 3, Some(11))?;
        if info.len() < 11 { return Err(DeviceError::InvalidData("接收器图片元数据过短".into())); }
        let meta = ReceiverImageInfo {
            index: info[1],
            size: u32::from_be_bytes([info[2], info[3], info[4], info[5]]),
            width: u16::from_be_bytes([info[6], info[7]]),
            height: u16::from_be_bytes([info[8], info[9]]),
            kind: info[10],
        };
        if meta.size > 2 * 1024 * 1024 { return Err(DeviceError::InvalidData(format!("接收器图片大小异常：{} 字节", meta.size))); }
        let chunk_size = 51usize;
        let mut payload = Vec::with_capacity(meta.size as usize);
        let mut offset = 0usize;
        let mut consecutive_a3 = 0u8;
        while offset < meta.size as usize {
            if self.is_cancelled() {
                return Err(DeviceError::Interrupted);
            }
            let len = (meta.size as usize - offset).min(chunk_size);
            let mut data = vec![1u8, index];
            data.extend_from_slice(&(offset as u32).to_be_bytes());
            let response = match self.receiver_chunk_fast(index, offset as u32, len as u8) {
                Ok(chunk) => {
                    consecutive_a3 = 0;
                    chunk
                }
                Err(DeviceError::Interrupted) => return Err(DeviceError::Interrupted),
                Err(DeviceError::Protocol(ProtocolError::Unavailable)) => {
                    consecutive_a3 = consecutive_a3.saturating_add(1);
                    if consecutive_a3 > 3 {
                        return Err(ProtocolError::Unavailable.into());
                    }
                    self.exchange_receiver_chunk_with_short_a3_retry(5, 0x88, &data, (len + 6) as u8)?
                }
                Err(_) => {
                    consecutive_a3 = 0;
                    self.exchange_with_type_len(5, 0x88, &data, 0, 3, Some((len + 6) as u8))?
                }
            };
            if response.len() < 6 + len {
                return Err(DeviceError::InvalidData(format!("图片 {index} 偏移 {offset} 数据块过短：{}", response.len())));
            }
            payload.extend_from_slice(&response[6..6 + len]);
            offset += len;
        }
        Ok((meta, payload))
    }

    /// Read an image while allowing an interactive receiver control to preempt
    /// the long transfer at the next chunk boundary. Partial data is discarded.
    pub fn read_receiver_image_interruptible(
        &mut self,
        index: u8,
        cancel: Arc<AtomicBool>,
    ) -> Result<(ReceiverImageInfo, Vec<u8>), DeviceError> {
        self.cancel = Some(cancel);
        let result = self.read_receiver_image(index);
        self.cancel = None;
        result
    }

    /// Fast path for receiver image chunks: one feature report request followed
    /// by short polls. Response header [1,index,offset_u32_be] rejects stale
    /// chunks from previous offsets. Falls back to the conservative exchange in
    /// `read_receiver_image` if no matching response arrives promptly.
    fn receiver_chunk_fast(&mut self, index: u8, offset: u32, len: u8) -> Result<Vec<u8>, DeviceError> {
        if self.is_cancelled() {
            return Err(DeviceError::Interrupted);
        }
        let declared = len + 6;
        let mut data = vec![1u8, index];
        data.extend_from_slice(&offset.to_be_bytes());
        let mut packet = build_request(5, 0x88, &data)?;
        packet[2] = 0;
        packet[3] = declared;
        let mut tx = [0u8; HID_BUFFER_LEN];
        tx[1..].copy_from_slice(&packet);
        self.device.send_feature_report(&tx)?;
        for _ in 0..40 {
            sleep(Duration::from_millis(1));
            if self.is_cancelled() {
                return Err(DeviceError::Interrupted);
            }
            let mut rx = [0u8; HID_BUFFER_LEN];
            let read = self.device.get_feature_report(&mut rx)?;
            match parse_response(&rx[..read], 5, 0x88) {
                Ok(response) => {
                    let chunk = response.data;
                    if chunk.len() >= 6 + len as usize
                        && chunk[0] == 1
                        && chunk[1] == index
                        && chunk[2..6] == offset.to_be_bytes()
                    {
                        return Ok(chunk);
                    }
                }
                Err(ProtocolError::Unavailable) => {
                    return Err(ProtocolError::Unavailable.into());
                }
                Err(_) => {}
            }
        }
        Err(ProtocolError::Busy.into())
    }

    fn send_receiver_image_command(&mut self, cmd: u8, data: &[u8], declared: u8, wait_ms: u64) -> Result<(), DeviceError> {
        let mut packet = build_request(5, cmd, data)?;
        packet[2] = 0;
        packet[3] = declared;
        let mut tx = [0u8; HID_BUFFER_LEN];
        tx[1..].copy_from_slice(&packet);
        self.device.send_feature_report(&tx)?;
        sleep(Duration::from_millis(wait_ms));
        let first = self.receive_receiver_status()?;
        self.await_receiver_reply(&packet, first, wait_ms)
    }

    fn receive_receiver_status(&mut self) -> Result<Option<u8>, DeviceError> {
        let mut rx = [0u8; HID_BUFFER_LEN];
        let read = self.device.get_feature_report(&mut rx)?;
        Ok(receiver_status(&rx[..read]))
    }

    /// Official `retrySetGetWithDelay`: exact status classification, bounded
    /// polling/resend cadence, and a hard error if the receiver never confirms.
    fn await_receiver_reply(&self, packet: &[u8; 64], first: Option<u8>, delay_ms: u64) -> Result<(), DeviceError> {
        let device = &self.device;
        let mut send = |request: &[u8; 64]| -> Result<(), hidapi::HidError> {
            let mut tx = [0u8; HID_BUFFER_LEN];
            tx[1..].copy_from_slice(request);
            device.send_feature_report(&tx)
        };
        let mut receive = || -> Result<Option<u8>, hidapi::HidError> {
            let mut rx = [0u8; HID_BUFFER_LEN];
            let read = device.get_feature_report(&mut rx)?;
            Ok(receiver_status(&rx[..read]))
        };
        let mut wait = |ms| sleep(Duration::from_millis(ms));
        retry_receiver_completion(packet, first, &mut send, &mut receive, &mut wait, delay_ms).map_err(|error| match error {
            ReceiverCompletionError::Transport(err) => DeviceError::Hid(err),
            ReceiverCompletionError::NotAcknowledged { last_status, delay_ms } => DeviceError::Protocol(
                ProtocolError::UnexpectedResponse(format!(
                    "接收器未确认图片写入：状态 {}，延时 {}ms 的重试已耗尽",
                    last_status.map(|value| format!("0x{value:02X}")).unwrap_or_else(|| "无响应".into()),
                    delay_ms
                )),
            ),
        })
    }

    fn program_receiver_image_packet(&mut self, packet: &[u8; 64]) -> Result<(), DeviceError> {
        let mut tx = [0u8; HID_BUFFER_LEN];
        tx[1..].copy_from_slice(packet);
        self.device.send_feature_report(&tx)?;
        let first = self.receive_receiver_status()?;
        self.await_receiver_reply(packet, first, PROGRAM_REPLY_DELAY_MS)
    }

    /// Official `getImageToFw`: group 5 command 0x80 with data 00 00 00 00 09.
    /// Firmware static analysis shows this flushes the pending flash page and
    /// triggers a zero-length validation read (the official request is length
    /// 0 at offset 9). It is not the raw data-write operation.
    fn flush_and_read_receiver_image(&mut self) -> Result<(), DeviceError> {
        let mut packet = build_request(5, 0x80, &[0, 0, 0, 0, 9])?;
        packet[2] = 0;
        packet[3] = 5;
        let mut tx = [0u8; HID_BUFFER_LEN];
        tx[1..].copy_from_slice(&packet);
        self.device.send_feature_report(&tx)?;
        // Official uses commonDelay (30ms) before the first readback.
        sleep(Duration::from_millis(FLUSH_READ_REPLY_DELAY_MS));
        let first = self.receive_receiver_status()?;
        self.await_receiver_reply(&packet, first, FLUSH_READ_REPLY_DELAY_MS)
    }

    /// Program one raw receiver image using the official packet layout. The
    /// caller is responsible for holding a verified offline backup first.
    pub fn program_receiver_image_raw(&mut self, width: u16, height: u16, kind: u8, data: &[u8]) -> Result<usize, DeviceError> {
        self.program_receiver_images_raw(&[(width, height, kind, data.to_vec())])
    }

    /// Official multi-image session: locate once, program each image in order,
    /// flush/read back each image, then signal update completion once.
    pub fn program_receiver_images_raw(&mut self, images: &[(u16, u16, u8, Vec<u8>)]) -> Result<usize, DeviceError> {
        if self.connection() != "receiver" {
            return Err(DeviceError::InvalidData("仅接收器通道可写入 LCD 图片".into()));
        }
        if images.is_empty() { return Err(DeviceError::InvalidData("没有待写入的接收器图片".into())); }
        let mut all_packets = Vec::with_capacity(images.len());
        for (width, height, kind, data) in images {
            all_packets.push(build_type1_program_packets(*width, *height, *kind, data).map_err(DeviceError::InvalidData)?);
        }
        self.send_receiver_image_command(0x04, &[2], 1, FLUSH_READ_REPLY_DELAY_MS)?;
        let mut total = 0usize;
        for packets in &all_packets {
            for packet in packets { self.program_receiver_image_packet(packet)?; }
            total += packets.len();
            // Official UI sleeps 50ms both before and after getImageToFw.
            sleep(Duration::from_millis(COMMAND_GAP_MS));
            self.flush_and_read_receiver_image()?;
            sleep(Duration::from_millis(COMMAND_GAP_MS));
        }
        self.send_receiver_image_command(0x05, &[], 1, FLUSH_READ_REPLY_DELAY_MS)?;
        Ok(total)
    }

    /// Official setDeleteUsrImage with data [02]. On firmware 0.1.1.4 this
    /// clears the active main/random expression selection reported by the
    /// official HUB; it does not erase the stored raw image slots. Captured
    /// official HUB trace sends only this command (no preceding locate) and
    /// expects echo payload [02].
    pub fn clear_receiver_image_expressions(&mut self) -> Result<u8, DeviceError> {
        if self.connection() != "receiver" {
            return Err(DeviceError::InvalidData("仅接收器通道可清除主/随机表情关联".into()));
        }
        // Bounded retries: outer 0xA3 backoff already covers transient not-ready windows.
        let echo = self.exchange_receiver_with_a3_retry(5, 0x09, &[2], 3, Some(1))?;
        match echo.as_slice() {
            [0x02] => Ok(0x02),
            other => Err(DeviceError::InvalidData(format!(
                "接收器逻辑清除回显异常：期望 [02]，实际 {other:02X?}"
            ))),
        }
    }

    /// Some HUAN read commands echo the requested total size in byte [3] while
    /// only two data bytes precede the returned payload (wheel effect/brightness).
    fn exchange_sized(
        &mut self,
        group: u8,
        cmd: u8,
        data: &[u8],
        declared_len: u8,
    ) -> Result<Vec<u8>, DeviceError> {
        let report_type = self.report_type;
        self.exchange_with_type_len(group, cmd, data, report_type, 3, Some(declared_len))
    }

    /// Receiver commands (report type 0) can transiently reply 0xA3 while the
    /// dongle LCD or Flash state machine is switching. Retry with bounded
    /// backoff instead of aborting on the first `ProtocolError::Unavailable`.
    /// Short bounded 0xA3 retry for per-chunk image reads so a persistent 0xA3
    /// never multiplies into a multi-minute stall across thousands of chunks.
    fn exchange_receiver_chunk_with_short_a3_retry(
        &mut self,
        group: u8,
        cmd: u8,
        data: &[u8],
        declared_len: u8,
    ) -> Result<Vec<u8>, DeviceError> {
        let mut last = Err(ProtocolError::Unavailable.into());
        for delay_ms in [40u64, 80, 150] {
            if self.is_cancelled() {
                return Err(DeviceError::Interrupted);
            }
            sleep(Duration::from_millis(delay_ms));
            last = self.exchange_with_type_len(group, cmd, data, 0, 2, Some(declared_len));
            if !matches!(last, Err(DeviceError::Protocol(ProtocolError::Unavailable))) {
                break;
            }
        }
        last
    }

    fn exchange_receiver_with_a3_retry(
        &mut self,
        group: u8,
        cmd: u8,
        data: &[u8],
        attempts: usize,
        declared_len: Option<u8>,
    ) -> Result<Vec<u8>, DeviceError> {
        let mut last = self.exchange_with_type_len(group, cmd, data, 0, attempts, declared_len);
        if matches!(last, Err(DeviceError::Protocol(ProtocolError::Unavailable))) {
            for delay_ms in [50u64, 100, 200, 350, 500, 800] {
                if self.is_cancelled() {
                    return Err(DeviceError::Interrupted);
                }
                sleep(Duration::from_millis(delay_ms));
                last = self.exchange_with_type_len(group, cmd, data, 0, attempts, declared_len);
                if !matches!(last, Err(DeviceError::Protocol(ProtocolError::Unavailable))) {
                    break;
                }
            }
        }
        last
    }

    fn exchange_with_type_len(
        &mut self,
        group: u8,
        cmd: u8,
        data: &[u8],
        report_type: u8,
        attempts: usize,
        declared_len: Option<u8>,
    ) -> Result<Vec<u8>, DeviceError> {
        let mut last = self.exchange_attempts(group, cmd, data, report_type, attempts, declared_len);
        // BEAST G wired can ACK a real independent-XY write with A1, keep
        // serving reads briefly, then answer every command with A0. Re-sending
        // on the same handle never clears that state. Only an exhausted Busy
        // takes this recovery path, with a bounded backoff for pending commit.
        if matches!(last, Err(DeviceError::Protocol(ProtocolError::Busy))) {
            for delay_ms in BUSY_RECOVERY_BACKOFF_MS {
                if self.is_cancelled() {
                    return Err(DeviceError::Interrupted);
                }
                sleep(Duration::from_millis(delay_ms));
                if self.is_cancelled() {
                    return Err(DeviceError::Interrupted);
                }
                if self.reopen_same_transport().is_ok() {
                    last = self.exchange_attempts(group, cmd, data, report_type, attempts, declared_len);
                    if !matches!(last, Err(DeviceError::Protocol(ProtocolError::Busy))) {
                        break;
                    }
                }
            }
        }
        last
    }

    /// Reopen only the already-identified vendor interface. Catalog identity,
    /// report type, firmware and tracing state stay bound to this handle.
    fn reopen_same_transport(&mut self) -> Result<(), DeviceError> {
        let api = HidApi::new()?;
        let info = api.device_list().find(|info| {
            info.vendor_id() == VENDOR_ID
                && info.product_id() == self.transport_pid
                && info.usage_page() == 0xFFFF
                && info.usage() == 0
        }).ok_or(DeviceError::NoDevice)?;
        self.device = open_feature_device(&api, &info)?;
        Ok(())
    }

    fn exchange_attempts(
        &mut self,
        group: u8,
        cmd: u8,
        data: &[u8],
        report_type: u8,
        attempts: usize,
        declared_len: Option<u8>,
    ) -> Result<Vec<u8>, DeviceError> {
        if self.is_cancelled() {
            return Err(DeviceError::Interrupted);
        }
        let mut packet = build_request(group, cmd, data)?;
        packet[2] = report_type;
        if let Some(len) = declared_len {
            packet[3] = len;
        }
        let mut tx = [0u8; HID_BUFFER_LEN];
        tx[1..].copy_from_slice(&packet);

        let mut last_error: Option<DeviceError> = None;
        for attempt in 0..attempts.max(1) {
            self.record_wire("tx", group, cmd, &tx);
            self.device.send_feature_report(&tx)?;
            sleep(if group == 0 && cmd == 0x81 {
                Duration::from_millis(68)
            } else {
                COMMON_DELAY
            });
            if self.is_cancelled() {
                return Err(DeviceError::Interrupted);
            }
            for _ in 0..4 {
                if self.is_cancelled() {
                    return Err(DeviceError::Interrupted);
                }
                let mut rx = [0u8; HID_BUFFER_LEN];
                let read = self.device.get_feature_report(&mut rx)?;
                self.record_wire("rx", group, cmd, &rx[..read]);
                let parsed = if self.uses_public_profile_framing() {
                    parse_response_beast_x_v2(&rx[..read], group, cmd)
                } else {
                    parse_response(&rx[..read], group, cmd)
                };
                match parsed {
                    Ok(response) => return Ok(response.data),
                    Err(ProtocolError::Busy) => {
                        sleep(RETRY_DELAY);
                        last_error = Some(ProtocolError::Busy.into());
                        continue;
                    }
                    Err(ProtocolError::Unavailable) => {
                        return Err(ProtocolError::Unavailable.into())
                    }
                    Err(ProtocolError::CommandMismatch { .. })
                    | Err(ProtocolError::BadStatus(_))
                    | Err(ProtocolError::BadReportType(_)) => {
                        // A late response to an earlier command may still be queued.
                        sleep(Duration::from_millis(8));
                        last_error = Some(ProtocolError::UnexpectedResponse(
                            "收到上一条命令的迟到响应".into(),
                        )
                        .into());
                        continue;
                    }
                    Err(err) => {
                        last_error = Some(err.into());
                        break;
                    }
                }
            }
            if attempt + 1 < attempts {
                sleep(Duration::from_millis(28));
            }
        }
        Err(last_error.unwrap_or(ProtocolError::Busy.into()))
    }

    fn optional_read_sized(
        &mut self,
        group: u8,
        cmd: u8,
        data: &[u8],
        declared_len: u8,
    ) -> Result<Option<Vec<u8>>, DeviceError> {
        match self.exchange_sized(group, cmd, data, declared_len) {
            Ok(payload) => Ok(Some(payload)),
            Err(DeviceError::Protocol(ProtocolError::Unavailable)) => Ok(None),
            Err(err) => Err(err),
        }
    }

    fn read_active_profile(&mut self) -> Result<u8, DeviceError> {
        let data = if self.uses_public_profile_framing() {
            self.exchange_sized(0, 0x85, &[], 1)?
        } else {
            self.exchange(0, 0x85, &[])?
        };
        let value = *data
            .first()
            .ok_or_else(|| DeviceError::InvalidData("当前配置响应为空".into()))?;
        if !(1..=PROFILE_COUNT).contains(&value) {
            return Err(DeviceError::InvalidData(format!(
                "当前配置号异常：{value}"
            )));
        }
        Ok(value)
    }

    /// Official protocol `getProfileList`: group 0 command 0x86.
    pub fn read_profile_count(&mut self) -> Result<u8, DeviceError> {
        let data = if self.uses_public_profile_framing() {
            self.exchange_sized(0, 0x86, &[], 1)?
        } else {
            self.exchange(0, 0x86, &[])?
        };
        data.first()
            .copied()
            .ok_or_else(|| DeviceError::InvalidData("配置数量响应为空".into()))
    }

    /// Official protocol `getProfileName`: group 0 command 0x8E, declared length 58.
    pub fn read_profile_name(&mut self, profile: u8) -> Result<String, DeviceError> {
        validate_profile_id(profile)?;
        let data = self.exchange_sized(0, 0x8E, &[profile], 58)?;
        parse_profile_name_payload(&data).map_err(DeviceError::InvalidData)
    }

    /// Official protocol `setProfileName`: group 0 command 0x0E. Names are sent
    /// as GBK (the vendor UI limits by encoded bytes); readback may be GBK or
    /// UTF-16LE depending on the firmware build.
    pub fn write_profile_name(&mut self, profile: u8, name: &str) -> Result<(), DeviceError> {
        validate_profile_id(profile)?;
        let encoded = encode_profile_name_gbk(name).map_err(DeviceError::InvalidData)?;
        let mut data = Vec::with_capacity(encoded.len() + 2);
        data.push(profile);
        data.push(encoded.len() as u8);
        data.extend_from_slice(&encoded);
        self.exchange(0, 0x0E, &data)?;
        sleep(Duration::from_millis(140));
        Ok(())
    }

    /// Official protocol `resetProfile`: group 0 command 0x0D. Resets one
    /// onboard profile slot to firmware defaults. Callers must back up first.
    pub fn reset_profile(&mut self, profile: u8) -> Result<(), DeviceError> {
        validate_profile_id(profile)?;
        self.exchange(0, 0x0D, &[profile])?;
        sleep(Duration::from_millis(260));
        Ok(())
    }

    /// Official protocol `GetDPIStageColors`: group 2 command 0x81, declared
    /// length 19. Response data = [profile, r,g,b × 6].
    pub fn read_dpi_colors(&mut self, profile: u8) -> Result<Vec<String>, DeviceError> {
        validate_profile_id(profile)?;
        let data = self.exchange_sized(2, 0x81, &[profile], 19)?;
        parse_dpi_colors_payload(&data).map_err(DeviceError::InvalidData)
    }

    /// Official protocol `SetDPIStageColors`: group 2 command 0x01, data =
    /// [profile, r,g,b × 6].
    pub fn write_dpi_colors(&mut self, profile: u8, colors: &[String]) -> Result<(), DeviceError> {
        self.write_dpi_colors_core(profile, colors, true)
    }

    fn write_dpi_colors_core(
        &mut self,
        profile: u8,
        colors: &[String],
        settle: bool,
    ) -> Result<(), DeviceError> {
        validate_profile_id(profile)?;
        if colors.len() != MAX_DPI_STAGES {
            return Err(DeviceError::InvalidData(format!(
                "DPI 阶段颜色必须为 {MAX_DPI_STAGES} 个"
            )));
        }
        let mut data = Vec::with_capacity(19);
        data.push(profile);
        for color in colors {
            let rgb = parse_hex_color(color).map_err(DeviceError::InvalidData)?;
            data.extend_from_slice(&rgb);
        }
        self.exchange(2, 0x01, &data)
            .map_err(|err| annotate_write_error("DPI 阶段指示灯色", err))?;
        if settle {
            sleep(Duration::from_millis(100));
        }
        Ok(())
    }

    /// Official protocol `getDPIIndicator`: group 2 command 0x84. Firmware that
    /// does not support it returns A3, mapped to Ok(None).
    pub fn read_dpi_indicator(&mut self, profile: u8) -> Result<Option<bool>, DeviceError> {
        validate_profile_id(profile)?;
        match self.exchange(2, 0x84, &[profile]) {
            Ok(data) => Ok(data.get(1).map(|value| *value == 1)),
            Err(DeviceError::Protocol(ProtocolError::Unavailable)) => Ok(None),
            Err(err) => Err(err),
        }
    }

    pub fn write_dpi_indicator(&mut self, profile: u8, enabled: bool) -> Result<(), DeviceError> {
        self.write_dpi_indicator_core(profile, enabled, true)
    }

    fn write_dpi_indicator_core(
        &mut self,
        profile: u8,
        enabled: bool,
        settle: bool,
    ) -> Result<(), DeviceError> {
        validate_profile_id(profile)?;
        self.exchange(2, 0x04, &[profile, bool_byte(enabled)])
            .map_err(|err| annotate_write_error("DPI 指示灯", err))?;
        if settle {
            sleep(Duration::from_millis(80));
        }
        Ok(())
    }

    /// Official GetButton: group 3 command 0x80, declared length 15, read
    /// query [profile, buttonCode, 0, 0xFF, 10].
    pub fn read_button(&mut self, profile: u8, button_code: u8) -> Result<ButtonMapping, DeviceError> {
        validate_profile_id(profile)?;
        if !STANDARD_BUTTON_CODES.contains(&button_code) {
            return Err(DeviceError::InvalidData(format!("不支持的物理按键槽位：{button_code}")));
        }
        let data = self.exchange_sized(3, 0x80, &[profile, button_code, 0, 0xFF, 10], 15)?;
        ButtonMapping::from_wire_response(button_code, &data).map_err(DeviceError::InvalidData)
    }

    pub fn read_buttons(&mut self, profile: u8) -> Result<Vec<ButtonMapping>, DeviceError> {
        let mut buttons = Vec::with_capacity(STANDARD_BUTTON_CODES.len());
        for code in STANDARD_BUTTON_CODES {
            buttons.push(self.read_button(profile, code)?);
        }
        Ok(buttons)
    }

    /// Official SetButton: group 3 command 0x00, data
    /// [profile, buttonCode, 0, typeCode, payloadLen, payload...].
    pub fn write_button(&mut self, profile: u8, mapping: &ButtonMapping) -> Result<(), DeviceError> {
        validate_profile_id(profile)?;
        let (_, data) = mapping.to_wire_request(profile).map_err(DeviceError::InvalidData)?;
        self.exchange(3, 0x00, &data)
            .map_err(|err| annotate_write_error("按键映射", err))?;
        sleep(Duration::from_millis(120));
        Ok(())
    }

    /// Official macro storage protocol (group 4). Slots are 1..=4.
    pub fn read_macro_size(&mut self, slot: u8) -> Result<u32, DeviceError> {
        validate_macro_slot(slot)?;
        // Empty slots answer A2/A4 (wireless) or A3 (wired HUAN 8K). Handle
        // both with one short probe; never enter the ~7 s write-recovery path.
        match self.exchange_attempts(
            4,
            0x81,
            &[0, slot],
            self.report_type,
            MACRO_EMPTY_PROBE_ATTEMPTS,
            Some(6),
        ) {
            Ok(data) if data.len() >= 6 => {
                Ok(u32::from_be_bytes([data[2], data[3], data[4], data[5]]))
            }
            Ok(_) => Err(DeviceError::InvalidData("宏容量响应过短".into())),
            Err(err) if is_retryable_macro_probe_error(&err) => Ok(0),
            Err(err) => Err(err),
        }
    }

    pub fn read_macro_name(&mut self, slot: u8) -> Result<String, DeviceError> {
        validate_macro_slot(slot)?;
        // Same bounded empty-slot semantics as read_macro_size, so a direct
        // getMacroName call on an empty wired slot cannot stall ordinary UI toggles.
        match self.exchange_attempts(
            4,
            0x86,
            &[slot, 56],
            self.report_type,
            MACRO_EMPTY_PROBE_ATTEMPTS,
            Some(58),
        ) {
            Ok(data) => parse_macro_name_payload(&data).map_err(DeviceError::InvalidData),
            Err(err) if is_retryable_macro_probe_error(&err) => Ok(String::new()),
            Err(err) => Err(err),
        }
    }

    pub fn write_macro_name(&mut self, slot: u8, name: &str) -> Result<(), DeviceError> {
        validate_macro_slot(slot)?;
        let encoded = encode_profile_name_gbk(name).map_err(DeviceError::InvalidData)?;
        let mut data = Vec::with_capacity(encoded.len() + 2);
        data.push(slot);
        data.push(encoded.len() as u8);
        data.extend_from_slice(&encoded);
        self.exchange(4, 0x06, &data)
            .map_err(|err| annotate_write_error("宏名称", err))?;
        sleep(Duration::from_millis(120));
        Ok(())
    }

    pub fn allocate_macro(&mut self, slot: u8, size: u32) -> Result<(), DeviceError> {
        validate_macro_slot(slot)?;
        let mut data = vec![0, slot];
        data.extend_from_slice(&size.to_be_bytes());
        self.exchange(4, 0x01, &data)
            .map_err(|err| annotate_write_error("宏容量分配", err))?;
        sleep(Duration::from_millis(90));
        Ok(())
    }

    pub fn write_macro_chunk(&mut self, slot: u8, offset: u32, chunk: &[u8]) -> Result<(), DeviceError> {
        validate_macro_slot(slot)?;
        if chunk.is_empty() || chunk.len() > 50 {
            return Err(DeviceError::InvalidData("宏分块长度必须为 1..=50 字节".into()));
        }
        let mut data = vec![0, slot];
        data.extend_from_slice(&offset.to_be_bytes());
        data.push(chunk.len() as u8);
        data.extend_from_slice(chunk);
        self.exchange(4, 0x03, &data)
            .map_err(|err| annotate_write_error("宏数据分块", err))?;
        sleep(Duration::from_millis(45));
        Ok(())
    }

    pub fn read_macro_chunk(&mut self, slot: u8, offset: u32, len: u8) -> Result<Vec<u8>, DeviceError> {
        validate_macro_slot(slot)?;
        if len == 0 || len > 50 {
            return Err(DeviceError::InvalidData("宏读取分块长度必须为 1..=50 字节".into()));
        }
        let mut data = vec![0, slot];
        data.extend_from_slice(&offset.to_be_bytes());
        data.push(len);
        let response = self.exchange_sized(4, 0x83, &data, len + 7)?;
        if response.len() < 7 + len as usize {
            return Err(DeviceError::InvalidData(format!(
                "宏读取响应过短：期望 {} 字节，实际 {} 字节",
                7 + len as usize,
                response.len()
            )));
        }
        Ok(response[7..7 + len as usize].to_vec())
    }

    pub fn read_macro_raw(&mut self, slot: u8) -> Result<(String, Vec<u8>), DeviceError> {
        // Size probe first: an empty slot returns immediately and skips
        // getMacroName entirely, for both wired (A3) and wireless (A2/A4) links.
        let size = self.read_macro_size(slot)?;
        if size == 0 {
            return Ok((String::new(), Vec::new()));
        }
        if size > 2040 {
            return Err(DeviceError::InvalidData(format!(
                "宏数据长度异常：{size} 字节"
            )));
        }
        let name = self.read_macro_name(slot)?;
        let mut payload = Vec::with_capacity(size as usize);
        let mut offset = 0u32;
        while offset < size {
            let chunk_len = (size - offset).min(50) as u8;
            let chunk = self.read_macro_chunk(slot, offset, chunk_len)?;
            payload.extend_from_slice(&chunk);
            offset += chunk_len as u32;
        }
        Ok((name, payload))
    }

    pub fn write_macro_raw(&mut self, slot: u8, name: &str, payload: &[u8]) -> Result<(), DeviceError> {
        validate_macro_slot(slot)?;
        let encoded_name = encode_profile_name_gbk(name).map_err(DeviceError::InvalidData)?;
        let _ = encoded_name;
        if payload.is_empty() || payload.len() > 2040 {
            return Err(DeviceError::InvalidData("宏数据长度必须在 1..=2040 字节之间".into()));
        }
        self.allocate_macro(slot, payload.len() as u32)?;
        let mut offset = 0usize;
        while offset < payload.len() {
            let end = (offset + 50).min(payload.len());
            self.write_macro_chunk(slot, offset as u32, &payload[offset..end])?;
            offset = end;
        }
        sleep(Duration::from_millis(120));
        self.write_macro_name(slot, name)?;
        Ok(())
    }

    pub fn delete_macro(&mut self, slot: u8) -> Result<(), DeviceError> {
        validate_macro_slot(slot)?;
        self.exchange(4, 0x02, &[0, slot])
            .map_err(|err| annotate_write_error("删除宏", err))?;
        sleep(Duration::from_millis(180));
        Ok(())
    }

    fn read_profile(&mut self, id: u8, warnings: &mut Vec<String>) -> ProfileSettings {
        let mut profile = ProfileSettings::default_for(id);
        // Read-only optional metadata. Firmware not exposing one of these
        // fields keeps the catalog default instead of raising a read warning.
        if let Ok(Some(data)) = self.optional_read_sized(0, 0x8E, &[id], 58) {
            match parse_profile_name_payload(&data) {
                Ok(name) if !name.trim().is_empty() => profile.device_name = name,
                Ok(_) => {}
                Err(err) => warnings.push(format!("配置 {id} 的板载名称解析失败：{err}")),
            }
        }
        if let Ok(Some(data)) = self.optional_read_sized(2, 0x81, &[id], 19) {
            match parse_dpi_colors_payload(&data) {
                Ok(colors) => profile.dpi_stage_colors = colors,
                Err(err) => warnings.push(format!("配置 {id} 的 DPI 阶段指示灯色解析失败：{err}")),
            }
        }
        if let Ok(Some(enabled)) = self.read_dpi_indicator(id) {
            profile.dpi_indicator = enabled;
        }
        match self.read_buttons(id) {
            Ok(buttons) => profile.buttons = buttons,
            Err(err) => {
                // Unknown button state must never be mistaken for defaults:
                // an empty vector makes write_profile_diff leave it untouched.
                profile.buttons.clear();
                warnings.push(format!("配置 {id} 的按键映射读取失败：{err}"));
            }
        }

        // --- DPI stages and active stage ---
        let dpi_stages_reply = if self.uses_public_profile_framing() {
            self.exchange_sized(1, 0x81, &[id], 10)
        } else {
            self.exchange(1, 0x81, &[id, MAX_DPI_STAGES as u8])
        };
        match dpi_stages_reply {
            Ok(data) => match parse_dpi_stages(&data) {
                Ok((count, stages)) => {
                    profile.dpi_stage_count = count;
                    profile.dpi_stages = stages;
                }
                Err(err) => warn_into(warnings, id, "DPI 阶段", err),
            },
            Err(err) => warn_into(warnings, id, "DPI 阶段", err),
        }
        let active_stage_reply = if self.uses_public_profile_framing() {
            self.exchange_sized(1, 0x82, &[id], 2)
        } else {
            self.exchange(1, 0x82, &[id])
        };
        match active_stage_reply {
            Ok(data) => {
                if let Some(value) = data.get(1).copied() {
                    if (1..=MAX_DPI_STAGES as u8).contains(&value) {
                        profile.active_dpi_stage = value.min(profile.dpi_stage_count.max(1));
                    } else {
                        warnings.push(format!("配置 {id} 的当前 DPI 阶段超出范围：{value}"));
                    }
                }
            }
            Err(err) => warn_into(warnings, id, "当前 DPI 阶段", err),
        }
        let separate_axes_reply = if self.uses_public_profile_framing() {
            self.exchange_sized(1, 0x8D, &[id], 2)
        } else {
            self.exchange(1, 0x8D, &[id, 0])
        };
        profile.independent_xy = match separate_axes_reply {
            Ok(data) => data.get(1).copied().unwrap_or(0) != 0,
            Err(err) => {
                warn_into(warnings, id, "XY 独立灵敏度", err);
                false
            }
        };
        if !profile.independent_xy {
            for stage in &mut profile.dpi_stages {
                stage.y = stage.x;
            }
        }
        let active_index = (profile.active_dpi_stage.saturating_sub(1) as usize)
            .min(MAX_DPI_STAGES - 1);
        profile.active_dpi_x = profile.dpi_stages[active_index].x;
        profile.active_dpi_y = profile.dpi_stages[active_index].y;
        // HUAN exposes an optional "audio DPI" override. Preserve awareness of it,
        // but do not overwrite it when editing the regular six stages.
        if let Ok(Some(data)) = self.optional_read_sized(1, 0x97, &[id], 6) {
            if data.len() >= 6 && data[5] != 0 {
                profile.special_dpi_active = true;
                profile.active_dpi_x = u16::from_be_bytes([data[1], data[2]]);
                profile.active_dpi_y = u16::from_be_bytes([data[3], data[4]]);
            }
        }

        // --- Performance switches ---
        let polling_reply = if self.uses_public_profile_framing() {
            self.exchange_sized(1, 0x80, &[id], 2)
        } else {
            self.exchange(1, 0x80, &[id, 0])
        };
        profile.polling_rate = match polling_reply
            .ok()
            .and_then(|data| data.get(1).copied())
            .and_then(decode_polling_rate)
        {
            Some(rate) => rate,
            None => {
                warnings.push(format!("配置 {id} 的回报率读取失败或返回未知档位，已使用默认值"));
                1000
            }
        };
        let lod_reply = if self.uses_public_profile_framing() {
            self.exchange_sized(1, 0x88, &[id], 3)
        } else {
            self.exchange(1, 0x88, &[id, 0])
        };
        match lod_reply
            .ok()
            .and_then(|data| data.get(1).copied())
            .and_then(decode_lod)
        {
            Some(lod) => profile.lod_mm = lod,
            None => warnings.push(format!("配置 {id} 的静默高度读取失败或返回未知档位，已使用默认值")),
        }
        let debounce_reply = if self.uses_public_profile_framing() {
            self.exchange_sized(0, 0x88, &[id], 2)
        } else {
            self.exchange(0, 0x88, &[id])
        };
        profile.debounce_ms = match debounce_reply
            .ok()
            .and_then(|data| data.get(1).copied())
        {
            Some(ms) => ms,
            None => {
                warnings.push(format!("配置 {id} 的按键消抖读取失败，已使用默认值"));
                4
            }
        };
        let sleep_reply = if self.uses_public_profile_framing() {
            self.exchange_sized(0, 0x87, &[id], 3)
        } else {
            self.exchange(0, 0x87, &[id, 0, 0])
        };
        profile.sleep_seconds = match sleep_reply {
            Ok(data) if data.len() >= 3 => u16::from_be_bytes([data[1], data[2]]),
            _ => {
                warnings.push(format!("配置 {id} 的休眠时间读取失败，已使用默认值"));
                300
            }
        };
        let angle_tune_reply = if self.uses_public_profile_framing() {
            self.exchange_sized(1, 0x94, &[id], 2)
        } else {
            self.exchange(1, 0x94, &[id, 0])
        };
        profile.angle_tune_deg = match angle_tune_reply {
            Ok(data) if data.get(1).is_some() => decode_angle_tune(data[1]),
            // Confirmed on BEAST MINI 1.0.2.5 (A885/A886): g1:0x94 replies A3
            // and the vendor HUB itself resets a manually set value to zero.
            // Keep the neutral internal field without claiming a real reading.
            Err(DeviceError::Protocol(ProtocolError::Unavailable)) if crate::catalog::is_beast_v1_family(&self.model_key) => 0,
            Err(_) | Ok(_) => {
                warnings.push(format!("配置 {id} 的角度调整读取失败，已使用默认值"));
                0
            }
        };
        profile.angle_snap = self.read_bool(1, 0x84, &[id, 0], "直线修正", warnings);
        profile.motion_sync = self.read_bool(1, 0x89, &[id, 0], "移动同步", warnings);
        profile.button_combine = self.read_bool(3, 0x81, &[id, 0], "按键组合", warnings);
        profile.hyper_mode = self.read_bool(1, 0x8B, &[id, 0], "高速模式", warnings);
        profile.ripple_control = self.read_bool(1, 0x8A, &[id, 0], "波纹控制", warnings);
        profile.tracking_mode = self.read_bool(1, 0x93, &[id, 0], "极速模式", warnings);

        // --- Wheel lighting (zone 0), the bug fixed by the original repository ---
        match self.exchange_sized(2, 0x80, &[id, 0], 26) {
            Ok(data) if data.len() >= 26 => {
                let raw_effect = data[2..26].to_vec();
                profile.lighting = wheel_from_raw(raw_effect, 255);
                // In normal steady/breathing modes the first RGB bytes are 0x00,0xFF,0xB7.
                let brightness = self.exchange_sized(2, 0x82, &[id, 1], 3).ok();
                if let Some(b) = brightness.and_then(|d| d.get(2).copied()) {
                    profile.lighting.brightness = b;
                } else {
                    warnings.push(format!("配置 {id} 的滚轮亮度读取失败，已使用 255"));
                }
            }
            Ok(_) => warnings.push(format!("配置 {id} 的滚轮灯效响应长度异常，已禁止直接写入")),
            Err(err) => warn_into(warnings, id, "滚轮灯效", err),
        }
        if self.model_key == "beast-x-v2" {
            let mut read_failed = false;
            let lod = match self.read_beast_x_v2_lod(id) {
                Ok(value) => value,
                Err(err) => { read_failed = true; warnings.push(format!("配置 {id} 的 V2 精确 LOD 读取失败：{err}")); None }
            };
            let bhop = match self.read_beast_x_v2_bhop(id) {
                Ok(value) => value,
                Err(err) => { read_failed = true; warnings.push(format!("配置 {id} 的 V2 BHop 读取失败：{err}")); None }
            };
            let sensor = match self.read_beast_x_v2_sensor_position(id) {
                Ok(value) => value,
                Err(err) => { read_failed = true; warnings.push(format!("配置 {id} 的 V2 传感器位置读取失败：{err}")); None }
            };
            let dynamic = match self.read_beast_x_v2_dynamic_dpi(id) {
                Ok(value) => value,
                Err(err) => { read_failed = true; warnings.push(format!("配置 {id} 的 V2 动态 DPI 读取失败：{err}")); None }
            };
            match (lod, bhop, sensor, dynamic) {
                (Some((lod_tenths, lod_mode)), Some(bhop), Some(sensor_position), Some(dynamic_dpi)) if !read_failed => {
                    profile.beast_x_v2 = Some(V2ProfileSettings { lod_tenths, lod_mode, bhop, sensor_position, dynamic_dpi });
                }
                (Some(_), Some(_), Some(_), Some(_)) => {}
                _ => {}
            }
        }
        profile
    }

    fn read_bool(
        &mut self,
        group: u8,
        cmd: u8,
        data: &[u8],
        label: &str,
        warnings: &mut Vec<String>,
    ) -> bool {
        let reply = if self.uses_public_profile_framing() {
            if let Some(&profile) = data.first() {
                self.exchange_sized(group, cmd, &[profile], 2)
            } else {
                self.exchange(group, cmd, data)
            }
        } else {
            self.exchange(group, cmd, data)
        };
        match reply {
            Ok(payload) => payload.get(1).copied().unwrap_or(0) != 0,
            Err(err) => {
                warnings.push(format!("{label}读取失败：{err}"));
                false
            }
        }
    }

    pub fn read_snapshot(&mut self) -> Result<DeviceSnapshot, DeviceError> {
        let model = crate::catalog::find_by_key(&self.model_key)
            .unwrap_or_else(|| crate::catalog::find_by_key("huan").expect("HUAN catalog entry"));
        let model_label = if model.key == "huan" { "HUAN 8K".to_string() } else { format!("{} 8K", model.name_en) };
        let mut warnings = Vec::new();
        let active = self.read_active_profile()?;
        let count = self
            .exchange(0, 0x86, &[])?
            .first()
            .copied()
            .unwrap_or(0);
        if count != PROFILE_COUNT {
            return Err(DeviceError::InvalidData(format!(
                "设备报告配置数量为 {count}，{} 需要三档配置",
                model.display_name()
            )));
        }

        let mut profiles = Vec::with_capacity(PROFILE_COUNT as usize);
        for id in 1..=PROFILE_COUNT {
            profiles.push(self.read_profile(id, &mut warnings));
        }

        // Official getBatPer: group 0 command 0x83 declared length 2. Response
        // [charging, percent]; over a wired-only link the command may return A3.
        // The vendor UI maps 100% while charging to 99% to distinguish "full
        // while plugged in"; we preserve the device's literal value.
        let (battery_percent, charging) = match self.exchange_sized(0, 0x83, &[], 2) {
            Ok(data) => parse_battery_response(&data),
            _ => (None, false),
        };

        let active_after = self.read_active_profile()?;
        if active_after != active {
            warnings.push(format!(
                "读取期间配置从 {active} 切换到 {active_after}，请刷新后核对"
            ));
        }

        Ok(DeviceSnapshot {
            model: model_label,
            connection: self.connection().into(),
            connection_label: self.connection_label().into(),
            vendor_id: VENDOR_ID,
            product_id: self.transport_pid,
            device_pid: self.device_pid,
            firmware: self.firmware.clone(),
            receiver_firmware: self.receiver_firmware.clone(),
            receiver_available: self.receiver_available,
            battery_percent,
            charging,
            active_profile: active_after,
            profile_count: count,
            profiles,
            connected: true,
            demo: false,
            read_at: now_iso(),
            warnings,
        })
    }

    pub fn switch_profile(&mut self, profile: u8) -> Result<(), DeviceError> {
        validate_profile_id(profile)?;
        let _ = self.exchange(0, 0x05, &[profile])?;
        sleep(Duration::from_millis(90));
        let actual = self.read_active_profile()?;
        if actual != profile {
            return Err(DeviceError::Verification(format!(
                "已发送切换配置 {profile}，但设备回读为配置 {actual}"
            )));
        }
        Ok(())
    }

    /// Send only the fields that differ between `current` and `target`.
    /// The caller must validate/normalize both profiles first.
    pub fn write_profile_diff(
        &mut self,
        current: &ProfileSettings,
        target: &ProfileSettings,
    ) -> Result<(), DeviceError> {
        self.write_profile_diff_core(current, target, true)
    }

    /// Low-latency path for interactive autosave: write only changed fields,
    /// skip the fixed 180 ms settle delay, then immediately read back only the
    /// fields that changed. Buttons use a slower multi-command protocol and
    /// are deliberately excluded here.
    pub fn write_profile_diff_fast_verified(
        &mut self,
        current: &ProfileSettings,
        target: &ProfileSettings,
    ) -> Result<ProfileSettings, DeviceError> {
        if !target.buttons.is_empty() && current.buttons != target.buttons {
            return Err(DeviceError::InvalidData(
                "按键映射使用完整校验路径，不进入快速写入".into(),
            ));
        }
        self.write_profile_diff_core(current, target, false)?;
        self.read_changed_fields_fast(current, target)
    }

    /// Low-level benchmark/diagnostic entry point: write changed fields with
    /// ACK only. Application autosave uses `write_profile_diff_fast_verified`.
    pub fn write_profile_diff_fast_ack(
        &mut self,
        current: &ProfileSettings,
        target: &ProfileSettings,
    ) -> Result<(), DeviceError> {
        if !target.buttons.is_empty() && current.buttons != target.buttons {
            return Err(DeviceError::InvalidData(
                "按键映射使用完整校验路径，不进入快速写入".into(),
            ));
        }
        self.write_profile_diff_core(current, target, false)
    }

    fn write_profile_diff_core(
        &mut self,
        current: &ProfileSettings,
        target: &ProfileSettings,
        settle: bool,
    ) -> Result<(), DeviceError> {
        let id = target.id;
        validate_profile_id(id)?;
        if target.tracking_mode && !target.hyper_mode {
            return Err(DeviceError::InvalidData("极速模式需要先开启高速模式".into()));
        }

        if current.independent_xy != target.independent_xy {
            self.exchange(1, 0x0D, &[id, bool_byte(target.independent_xy)])?;
        }
        let active = target.dpi_stage_count as usize;
        if !(1..=MAX_DPI_STAGES).contains(&active)
            || current.dpi_stages.len() < active
            || target.dpi_stages.len() < active
        {
            return Err(DeviceError::InvalidData("DPI 阶段数量或数组长度异常".into()));
        }
        let dpi_payload_changed = current.dpi_stage_count != target.dpi_stage_count
            || current.independent_xy != target.independent_xy
            || current.dpi_stages[..active] != target.dpi_stages[..active];
        if dpi_payload_changed {
            let mut data = Vec::with_capacity(26);
            data.extend_from_slice(&[id, target.dpi_stage_count]);
            for stage in &target.dpi_stages {
                data.extend_from_slice(&stage.x.to_be_bytes());
                data.extend_from_slice(&stage.y.to_be_bytes());
            }
            self.exchange(1, 0x01, &data)?;
        }
        if current.active_dpi_stage != target.active_dpi_stage {
            self.exchange(1, 0x02, &[id, target.active_dpi_stage])?;
        }
        if current.polling_rate != target.polling_rate {
            let key = encode_polling_rate(target.polling_rate).ok_or_else(|| {
                DeviceError::InvalidData(format!("不支持的回报率：{}", target.polling_rate))
            })?;
            self.exchange(1, 0x00, &[id, key])?;
        }
        // When a V2 extension snapshot is present it owns the exact LOD write
        // below, avoiding a coarse Standard write followed by another LOD write.
        if target.beast_x_v2.is_none() && (current.lod_mm - target.lod_mm).abs() >= 0.005 {
            if self.model_key == "beast-x-v2" {
                // Public V2 client sends Standard mode explicitly for its
                // three-byte coarse LOD write. Editing another field leaves
                // this branch untouched, preserving a previously read mode.
                let tenths = (target.lod_mm * 10.0).round() as u8;
                let payload = lod_write_payload(id, tenths, LodMode::Standard)
                    .map_err(|err| DeviceError::InvalidData(err.to_string()))?;
                self.exchange(1, 0x08, &payload)?;
            } else {
                self.exchange(1, 0x08, &[id, encode_lod(target.lod_mm)])?;
            }
        }
        if current.debounce_ms != target.debounce_ms {
            self.exchange(0, 0x08, &[id, target.debounce_ms])?;
        }
        if current.sleep_seconds != target.sleep_seconds {
            let [hi, lo] = target.sleep_seconds.to_be_bytes();
            self.exchange(0, 0x07, &[id, hi, lo])?;
        }
        if current.angle_tune_deg != target.angle_tune_deg {
            self.exchange(1, 0x14, &[id, encode_angle_tune(target.angle_tune_deg)])?;
        }
        let bool_writes: [(bool, bool, u8, u8, &str); 6] = [
            (current.angle_snap, target.angle_snap, 1, 0x04, "直线修正"),
            (current.motion_sync, target.motion_sync, 1, 0x09, "移动同步"),
            (
                current.button_combine,
                target.button_combine,
                3,
                0x01,
                "按键组合",
            ),
            (current.hyper_mode, target.hyper_mode, 1, 0x0B, "高速模式"),
            (
                current.ripple_control,
                target.ripple_control,
                1,
                0x0A,
                "波纹控制",
            ),
            (
                current.tracking_mode,
                target.tracking_mode,
                1,
                0x13,
                "极速模式",
            ),
        ];
        for (old, new, group, cmd, label) in bool_writes {
            if old != new {
                self.exchange(group, cmd, &[id, bool_byte(new)])
                    .map_err(|err| annotate_write_error(label, err))?;
            }
        }
        if current.lighting.raw_effect != target.lighting.raw_effect {
            let mut data = Vec::with_capacity(26);
            data.extend_from_slice(&[id, 0]);
            data.extend_from_slice(&target.lighting.raw_effect);
            self.exchange(2, 0x00, &data)
                .map_err(|err| annotate_write_error("滚轮灯效", err))?;
        }
        if current.lighting.brightness != target.lighting.brightness {
            self.exchange(2, 0x02, &[id, 1, target.lighting.brightness])
                .map_err(|err| annotate_write_error("滚轮亮度", err))?;
        }
        if current.dpi_stage_colors != target.dpi_stage_colors {
            self.write_dpi_colors_core(id, &target.dpi_stage_colors, settle)?;
        }
        if current.dpi_indicator != target.dpi_indicator {
            self.write_dpi_indicator_core(id, target.dpi_indicator, settle)?;
        }
        // Empty target.buttons means a legacy backup/local profile captured
        // before button support; leave hardware mappings untouched.
        if !target.buttons.is_empty() {
            for target_mapping in &target.buttons {
                let unchanged = current
                    .buttons
                    .iter()
                    .find(|old| old.button_code == target_mapping.button_code)
                    .map(|old| old.action == target_mapping.action)
                    .unwrap_or(false);
                if !unchanged {
                    self.write_button(id, target_mapping)?;
                }
            }
        }
        if let Some(target_ext) = &target.beast_x_v2 {
            if self.model_key != "beast-x-v2" {
                return Err(DeviceError::InvalidData("仅 BEAST X V2 可写专属扩展设置".into()));
            }
            let old = current.beast_x_v2.as_ref();
            let lod_changed = old.is_none_or(|value| {
                value.lod_tenths != target_ext.lod_tenths || value.lod_mode != target_ext.lod_mode
            });
            if lod_changed {
                self.write_beast_x_v2_lod(id, target_ext.lod_tenths, target_ext.lod_mode)?;
            }
            if old.is_none_or(|value| value.bhop != target_ext.bhop) {
                self.write_beast_x_v2_bhop(id, target_ext.bhop)?;
            }
            if old.is_none_or(|value| value.sensor_position != target_ext.sensor_position) {
                self.write_beast_x_v2_sensor_position(id, target_ext.sensor_position)?;
            }
            if old.is_none_or(|value| value.dynamic_dpi != target_ext.dynamic_dpi) {
                self.write_beast_x_v2_dynamic_dpi(id, &target_ext.dynamic_dpi)?;
            }
        }
        if settle {
            sleep(Duration::from_millis(180));
        }
        Ok(())
    }

    /// Read only values touched by the interactive patch, starting from the
    /// cached profile for unchanged fields. This avoids the full snapshot
    /// handshake (name, five buttons, macros metadata) on every slider/color
    /// change while still validating exactly what was written.
    fn read_changed_fields_fast(
        &mut self,
        current: &ProfileSettings,
        target: &ProfileSettings,
    ) -> Result<ProfileSettings, DeviceError> {
        let id = target.id;
        let mut actual = current.clone();
        let dpi_changed = current.dpi_stage_count != target.dpi_stage_count
            || current.independent_xy != target.independent_xy
            || !current.active_dpi_stages_equal(target);
        if current.independent_xy != target.independent_xy {
            let data = self.exchange(1, 0x8D, &[id, 0])?;
            actual.independent_xy = data.get(1).copied().unwrap_or(0) != 0;
        }
        if dpi_changed {
            let data = self.exchange(1, 0x81, &[id, MAX_DPI_STAGES as u8])?;
            let (count, stages) = parse_dpi_stages(&data)?;
            actual.dpi_stage_count = count;
            actual.dpi_stages = stages;
        }
        if current.active_dpi_stage != target.active_dpi_stage {
            let data = self.exchange(1, 0x82, &[id])?;
            if let Some(value) = data.get(1).copied() {
                if (1..=MAX_DPI_STAGES as u8).contains(&value) {
                    actual.active_dpi_stage = value.min(actual.dpi_stage_count.max(1));
                }
            }
        }
        if dpi_changed || current.active_dpi_stage != target.active_dpi_stage {
            if !actual.independent_xy {
                for stage in &mut actual.dpi_stages {
                    stage.y = stage.x;
                }
            }
            let index = (actual.active_dpi_stage.saturating_sub(1) as usize)
                .min(MAX_DPI_STAGES - 1);
            if !actual.special_dpi_active {
                actual.active_dpi_x = actual.dpi_stages[index].x;
                actual.active_dpi_y = actual.dpi_stages[index].y;
            }
        }
        if current.polling_rate != target.polling_rate {
            let data = self.exchange(1, 0x80, &[id, 0])?;
            actual.polling_rate = data
                .get(1)
                .copied()
                .and_then(decode_polling_rate)
                .ok_or_else(|| DeviceError::InvalidData("快速回读回报率失败".into()))?;
        }
        if (current.lod_mm - target.lod_mm).abs() >= 0.005 {
            let data = self.exchange(1, 0x88, &[id, 0])?;
            actual.lod_mm = data
                .get(1)
                .copied()
                .and_then(decode_lod)
                .ok_or_else(|| DeviceError::InvalidData("快速回读静默高度失败".into()))?;
        }
        if current.debounce_ms != target.debounce_ms {
            let data = self.exchange(0, 0x88, &[id])?;
            actual.debounce_ms = data
                .get(1)
                .copied()
                .ok_or_else(|| DeviceError::InvalidData("快速回读按键消抖失败".into()))?;
        }
        if current.sleep_seconds != target.sleep_seconds {
            let data = self.exchange(0, 0x87, &[id, 0, 0])?;
            if data.len() < 3 {
                return Err(DeviceError::InvalidData("快速回读休眠时间响应过短".into()));
            }
            actual.sleep_seconds = u16::from_be_bytes([data[1], data[2]]);
        }
        if current.angle_tune_deg != target.angle_tune_deg {
            let data = self.exchange(1, 0x94, &[id, 0])?;
            actual.angle_tune_deg = data
                .get(1)
                .copied()
                .map(decode_angle_tune)
                .ok_or_else(|| DeviceError::InvalidData("快速回读角度调整失败".into()))?;
        }
        let bool_reads: [(&mut bool, bool, u8, u8); 6] = [
            (&mut actual.angle_snap, current.angle_snap != target.angle_snap, 1, 0x84),
            (&mut actual.motion_sync, current.motion_sync != target.motion_sync, 1, 0x89),
            (&mut actual.button_combine, current.button_combine != target.button_combine, 3, 0x81),
            (&mut actual.hyper_mode, current.hyper_mode != target.hyper_mode, 1, 0x8B),
            (&mut actual.ripple_control, current.ripple_control != target.ripple_control, 1, 0x8A),
            (&mut actual.tracking_mode, current.tracking_mode != target.tracking_mode, 1, 0x93),
        ];
        for (slot, changed, group, cmd) in bool_reads {
            if changed {
                let data = self.exchange(group, cmd, &[id, 0])?;
                *slot = data.get(1).copied().unwrap_or(0) != 0;
            }
        }
        if current.lighting.raw_effect != target.lighting.raw_effect {
            let data = self.exchange_sized(2, 0x80, &[id, 0], 26)?;
            if data.len() < 26 {
                return Err(DeviceError::InvalidData("快速回读滚轮灯效响应过短".into()));
            }
            let brightness = actual.lighting.brightness;
            actual.lighting = wheel_from_raw(data[2..26].to_vec(), brightness);
        }
        if current.lighting.brightness != target.lighting.brightness {
            let data = self.exchange_sized(2, 0x82, &[id, 1], 3)?;
            actual.lighting.brightness = data
                .get(2)
                .copied()
                .ok_or_else(|| DeviceError::InvalidData("快速回读滚轮亮度响应过短".into()))?;
        }
        if current.dpi_stage_colors != target.dpi_stage_colors {
            actual.dpi_stage_colors = self.read_dpi_colors(id)?;
        }
        if current.dpi_indicator != target.dpi_indicator {
            actual.dpi_indicator = self
                .read_dpi_indicator(id)?
                .unwrap_or(current.dpi_indicator);
        }
        Ok(actual)
    }

    pub fn read_profile_only(&mut self, id: u8) -> Result<(ProfileSettings, Vec<String>), DeviceError> {
        validate_profile_id(id)?;
        let mut warnings = Vec::new();
        let profile = self.read_profile(id, &mut warnings);
        Ok((profile, warnings))
    }
}

fn decode_profile_name_bytes(bytes: &[u8]) -> Result<String, String> {
    // Observed firmware returns UTF-16LE for built-in ASCII names, while
    // vendor-written localized names are GBK. Prefer UTF-16LE when the UTF-16
    // NUL/interleaving pattern is present or GBK cannot be decoded cleanly.
    let looks_utf16 = bytes.len() % 2 == 0
        && bytes.chunks_exact(2).any(|pair| pair[1] == 0);
    let decode_utf16 = || {
        UTF_16LE
            .decode_without_bom_handling_and_without_replacement(bytes)
            .map(|text| text.trim_end_matches('\0').to_string())
    };
    if looks_utf16 {
        if let Some(text) = decode_utf16() {
            return Ok(text);
        }
    }
    if let Some(text) = GBK.decode_without_bom_handling_and_without_replacement(bytes) {
        let text = text.into_owned();
        if !text.contains('\0') && !text.chars().any(|ch| ch.is_control()) {
            return Ok(text);
        }
    }
    if bytes.len() % 2 == 0 {
        if let Some(text) = decode_utf16() {
            if !text.contains('\0') {
                return Ok(text);
            }
        }
    }
    Err("板载配置名既不是有效 GBK 也不是有效 UTF-16LE".into())
}

const MACRO_SLOT_COUNT: u8 = 4;

fn validate_macro_slot(slot: u8) -> Result<(), DeviceError> {
    if (1..=MACRO_SLOT_COUNT).contains(&slot) {
        Ok(())
    } else {
        Err(DeviceError::InvalidData(format!("宏槽位必须在 1..=4 之间，收到 {slot}")))
    }
}

/// Official getMacroName response: `[slot, buffer_len, GBK bytes padded with 0]`.
pub fn parse_macro_name_payload(data: &[u8]) -> Result<String, String> {
    if data.len() < 2 {
        return Err("宏名称响应过短".into());
    }
    let declared = data[1] as usize;
    let available = data.len().saturating_sub(2).min(declared.max(0));
    if available == 0 {
        return Ok(String::new());
    }
    let raw = &data[2..2 + available];
    let end = raw.iter().rposition(|byte| *byte != 0).map(|index| index + 1).unwrap_or(0);
    if end == 0 {
        return Ok(String::new());
    }
    decode_profile_name_bytes(&raw[..end])
}

pub fn parse_profile_name_payload(data: &[u8]) -> Result<String, String> {
    if data.len() < 2 {
        return Err("配置名响应过短".into());
    }
    let length = data[1] as usize;
    if length == 0 || length > 56 || data.len() < 2 + length {
        return Err(format!(
            "配置名响应长度异常：声明 {length} 字节，实际 {} 字节",
            data.len()
        ));
    }
    decode_profile_name_bytes(&data[2..2 + length])
}

pub fn encode_profile_name_gbk(name: &str) -> Result<Vec<u8>, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("板载配置名称不能为空".into());
    }
    if trimmed.chars().count() > 24 {
        return Err("板载配置名称最多 24 个字符".into());
    }
    if trimmed.chars().any(|ch| ch == '\0' || ch.is_control()) {
        return Err("板载配置名称不能包含控制字符".into());
    }
    let (encoded, _, had_errors) = GBK.encode(trimmed);
    if had_errors {
        return Err("板载配置名称包含 GBK 无法表示的字符".into());
    }
    let bytes = encoded.into_owned();
    if bytes.is_empty() || bytes.len() > 56 {
        return Err(format!(
            "板载配置名称编码后为 {} 字节，超过 56 字节上限",
            bytes.len()
        ));
    }
    Ok(bytes)
}

pub fn parse_dpi_colors_payload(data: &[u8]) -> Result<Vec<String>, String> {
    if data.len() != 19 {
        return Err(format!(
            "DPI 阶段颜色响应应为 19 字节，收到 {} 字节",
            data.len()
        ));
    }
    if !(1..=PROFILE_COUNT).contains(&data[0]) {
        return Err(format!("DPI 阶段颜色响应配置号异常：{}", data[0]));
    }
    let mut colors = Vec::with_capacity(MAX_DPI_STAGES);
    for index in 0..MAX_DPI_STAGES {
        let start = 1 + index * 3;
        colors.push(format!(
            "#{:02X}{:02X}{:02X}",
            data[start],
            data[start + 1],
            data[start + 2]
        ));
    }
    Ok(colors)
}

/// Official getBatPer payload: `[charging_flag, percent]` (group 0 command 0x83).
pub fn parse_battery_response(data: &[u8]) -> (Option<u8>, bool) {
    match data {
        [charging, percent, ..] if *percent <= 100 => (Some(*percent), *charging == 1),
        _ => (None, false),
    }
}

fn annotate_write_error(label: &str, err: DeviceError) -> DeviceError {
    match err {
        DeviceError::Unavailable(_) => DeviceError::Unavailable(format!(
            "写入{label}时设备返回不可用，可能已部分写入；请刷新并核对备份"
        )),
        other => DeviceError::Protocol(ProtocolError::Transport(format!(
            "写入{label}失败：{other}"
        ))),
    }
}

fn warn_into(warnings: &mut Vec<String>, id: u8, field: &str, err: DeviceError) {
    warnings.push(format!(
        "配置 {id} 的{field}读取失败：{err}（已使用默认值，写入前请重新读取）"
    ));
}

/// Official pairing-only firmware probe frame. Report type selects the reboot
/// phase (1 while entering pairing, 0 after requesting normal operation).
fn build_pairing_firmware_probe(report_type: u8) -> Result<[u8; 64], ProtocolError> {
    let mut packet = build_request(0, 0x81, &[])?;
    packet[2] = report_type;
    packet[3] = 16;
    Ok(packet)
}

/// Parse the raw official HUB response for getFirmwareVersionDeviceID(t).
/// During pairing reboot the receiver answers report type 1 with declared
/// payload length 6 (`A1 00 01 06 00 81 <fw4> <pid2>`). The generic parser
/// intentionally accepts only normal report types 0/2, so pairing readiness
/// must follow the vendor helper's raw layout instead.
fn parse_pairing_firmware_response(raw: &[u8]) -> Result<Handshake, DeviceError> {
    let frame = canonical_response(raw)?;
    if frame[4] != 0 || frame[5] != 0x81 {
        return Err(ProtocolError::CommandMismatch {
            group: 0,
            cmd: 0x81,
            actual_group: frame[4],
            actual_cmd: frame[5],
        }
        .into());
    }
    let declared = frame[3] as usize;
    if declared > 58 || frame.len() < 6 + declared {
        return Err(ProtocolError::PayloadTooShort {
            declared,
            available: frame.len().saturating_sub(6),
        }
        .into());
    }
    parse_handshake(&frame[6..6 + declared])
}

fn parse_handshake(data: &[u8]) -> Result<Handshake, DeviceError> {
    if data.len() < 6 {
        return Err(DeviceError::InvalidData(format!(
            "固件握手响应长度不足：{data:?}"
        )));
    }
    if data[..4].iter().all(|b| *b == 0 || *b == 0xFF) {
        return Err(DeviceError::InvalidData("固件版本为空".into()));
    }
    Ok(Handshake {
        firmware: format!("{}.{}.{}.{}", data[0], data[1], data[2], data[3]),
        device_pid: u16::from_be_bytes([data[4], data[5]]),
    })
}

fn validate_profile_id(id: u8) -> Result<(), DeviceError> {
    if (1..=PROFILE_COUNT).contains(&id) {
        Ok(())
    } else {
        Err(DeviceError::InvalidData(format!(
            "配置槽位必须在 1..=3 之间，收到 {id}"
        )))
    }
}

fn bool_byte(value: bool) -> u8 {
    if value { 1 } else { 0 }
}

/// Parse the device response for group 1, command 0x81.
/// Layout: `[profile, stage_count, x0_hi, x0_lo, y0_hi, y0_lo, ...]`.
pub fn parse_dpi_stages(data: &[u8]) -> Result<(u8, Vec<DpiStage>), DeviceError> {
    if data.len() < 2 {
        return Err(DeviceError::InvalidData("DPI 阶段响应过短".into()));
    }
    let count = data[1];
    if !(1..=MAX_DPI_STAGES as u8).contains(&count) {
        return Err(DeviceError::InvalidData(format!(
            "DPI 阶段数量异常：{count}"
        )));
    }
    let count_usize = count as usize;
    if data.len() < 2 + count_usize * 4 {
        return Err(DeviceError::InvalidData(format!(
            "DPI 阶段响应只有 {} 字节，无法容纳 {} 个阶段",
            data.len(),
            count
        )));
    }
    let mut stages = Vec::with_capacity(MAX_DPI_STAGES);
    for index in 0..count_usize {
        let offset = 2 + index * 4;
        let x = u16::from_be_bytes([data[offset], data[offset + 1]]);
        let y = u16::from_be_bytes([data[offset + 2], data[offset + 3]]);
        if x == 0 && y == 0 {
            return Err(DeviceError::InvalidData(format!(
                "DPI 阶段 {} 的响应值为 0",
                index + 1
            )));
        }
        stages.push(DpiStage { x, y });
    }
    // Inactive stage slots are not sent by the device. Fill them with values
    // mirroring the vendor UI so a user can enable more stages without zeros.
    let fallback = [800u16, 1600, 3200, 6400, 12000, 24000];
    for value in &fallback[count_usize..] {
        let v = (*value).min(DPI_MAX).max(DPI_MIN);
        stages.push(DpiStage { x: v, y: v });
    }
    Ok((count, stages))
}

pub fn decode_polling_rate(key: u8) -> Option<u16> {
    match key {
        8 => Some(125),
        4 => Some(250),
        2 => Some(500),
        1 | 16 => Some(1000),
        32 => Some(2000),
        64 => Some(4000),
        128 => Some(8000),
        _ => None,
    }
}

pub fn encode_polling_rate(rate: u16) -> Option<u8> {
    match rate {
        125 => Some(8),
        250 => Some(4),
        500 => Some(2),
        1000 => Some(1),
        2000 => Some(32),
        4000 => Some(64),
        8000 => Some(128),
        _ => None,
    }
}

pub fn decode_lod(value: u8) -> Option<f32> {
    if value >= 128 {
        Some((value - 128) as f32 / 10.0)
    } else if value == 1 || value == 2 {
        Some(value as f32)
    } else if value <= 0x99 && (value & 0x0F) <= 9 {
        Some(((value >> 4) * 10 + (value & 0x0F)) as f32 / 10.0)
    } else {
        None
    }
}

pub fn encode_lod(value: f32) -> u8 {
    let whole = value.floor() as u8;
    let fraction = ((value - value.floor()) * 10.0).round() as u8;
    if (0.0..1.0).contains(&value) {
        fraction | 0x80
    } else if fraction == 0 {
        whole
    } else {
        (whole << 4) | fraction.min(9)
    }
}

pub fn decode_angle_tune(raw: u8) -> i8 {
    if raw <= 30 {
        raw as i8
    } else {
        (raw as i16 - 256) as i8
    }
}

pub fn encode_angle_tune(degrees: i8) -> u8 {
    if degrees >= 0 {
        degrees as u8
    } else {
        (256 + degrees as i16) as u8
    }
}

pub fn wheel_from_raw(raw_effect: Vec<u8>, brightness: u8) -> WheelLighting {
    let mode = raw_effect.first().copied().unwrap_or(0);
    let speed = raw_effect.get(2).copied().unwrap_or(0);
    let color = if raw_effect.len() >= 6 {
        format!("#{:02X}{:02X}{:02X}", raw_effect[3], raw_effect[4], raw_effect[5])
    } else {
        "#FFFFFF".into()
    };
    WheelLighting {
        mode,
        color,
        brightness,
        speed,
        raw_effect,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{decode_macro_steps, encode_macro_steps, ButtonAction, MacroMouseButton, MacroStep};

    #[test]
    fn empty_macro_response_covers_wired_a3_and_wireless_a2_a4() {
        // Wired HUAN 8K empty macro slots answer A3 (Unavailable), while the
        // wireless receiver answers A2/A4 (Busy). v0.9.2 handled only Busy.
        assert!(is_empty_macro_response(&DeviceError::Protocol(ProtocolError::Busy)));
        assert!(is_empty_macro_response(&DeviceError::Protocol(ProtocolError::Unavailable)));
        assert!(!is_empty_macro_response(&DeviceError::Protocol(ProtocolError::BadStatus(0xA1))));
        assert!(!is_empty_macro_response(&DeviceError::Interrupted));
        assert!(!is_empty_macro_response(&DeviceError::InvalidData("bad".into())));
    }

    #[test]
    fn macro_probe_is_bounded_and_kept_out_of_write_recovery_backoff() {
        assert_eq!(MACRO_EMPTY_PROBE_ATTEMPTS, 2);
        let stale = DeviceError::Protocol(ProtocolError::UnexpectedResponse(
            "收到上一条命令的迟到响应".into(),
        ));
        assert!(is_retryable_macro_probe_error(&stale));
        assert!(!is_retryable_macro_probe_error(&DeviceError::Interrupted));
        // Discovery probes and macro reads must never enter this ~6.87 s path.
        assert_eq!(BUSY_RECOVERY_BACKOFF_MS.iter().sum::<u64>(), 6870);
    }

    #[test]
    fn official_pairing_firmware_probes_use_phase_report_type_and_16_byte_declared_length() {
        for report_type in [0u8, 1] {
            let packet = build_pairing_firmware_probe(report_type).unwrap();
            assert_eq!(&packet[..6], &[0, 0, report_type, 16, 0, 0x81]);
            assert!(packet[6..].iter().all(|byte| *byte == 0));
        }
    }

    #[test]
    fn pairing_firmware_parser_accepts_real_report_type1_response() {
        let mut raw = [0u8; 64];
        raw[..12].copy_from_slice(&[0xA1, 0x00, 0x01, 0x06, 0x00, 0x81, 0x00, 0x01, 0x01, 0x04, 0xA8, 0x63]);
        let parsed = parse_pairing_firmware_response(&raw).unwrap();
        assert_eq!(parsed.firmware, "0.1.1.4");
        assert_eq!(parsed.device_pid, PID_RECEIVER);
        // WebHID exposes the unnumbered report with a leading zero report ID.
        let mut with_report_id = [0u8; 65];
        with_report_id[1..].copy_from_slice(&raw);
        let parsed = parse_pairing_firmware_response(&with_report_id).unwrap();
        assert_eq!(parsed.firmware, "0.1.1.4");
        assert_eq!(parsed.device_pid, PID_RECEIVER);
    }

    #[test]
    fn parses_real_receiver_dpi_payload() {
        let data = [0x01, 0x02, 0x01, 0xF4, 0x01, 0xF4, 0x04, 0x4C, 0x04, 0x4C];
        let (count, stages) = parse_dpi_stages(&data).unwrap();
        assert_eq!(count, 2);
        assert_eq!(stages.len(), 6);
        assert_eq!(stages[0], DpiStage { x: 500, y: 500 });
        assert_eq!(stages[1], DpiStage { x: 1100, y: 1100 });
    }

    #[test]
    fn polling_rate_round_trip_matches_vendor_keys() {
        let pairs = [
            (125u16, 8u8),
            (250, 4),
            (500, 2),
            (1000, 1),
            (2000, 32),
            (4000, 64),
            (8000, 128),
        ];
        for (rate, key) in pairs {
            assert_eq!(encode_polling_rate(rate), Some(key));
            assert_eq!(decode_polling_rate(key), Some(rate));
        }
        assert_eq!(decode_polling_rate(16), Some(1000));
        assert_eq!(decode_polling_rate(7), None);
    }

    #[test]
    fn lod_round_trip_for_huan_options() {
        for lod in [0.7f32, 1.0, 2.0] {
            let raw = encode_lod(lod);
            assert!((decode_lod(raw).unwrap() - lod).abs() < 0.001, "{lod} -> {raw}");
        }
        assert_eq!(decode_lod(0x13), Some(1.3));
    }

    #[test]
    fn angle_tune_is_signed_twos_complement() {
        for degrees in -30i8..=30 {
            assert_eq!(decode_angle_tune(encode_angle_tune(degrees)), degrees);
        }
        assert_eq!(decode_angle_tune(0xFB), -5);
        assert_eq!(encode_angle_tune(-5), 0xFB);
    }

    #[test]
    fn wheel_payload_keeps_vendor_palette_untouched() {
        let raw: Vec<u8> = [
            0x04, 0x00, 0x06, 0x00, 0xFF, 0xB7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0,
        ]
        .to_vec();
        let mut light = wheel_from_raw(raw.clone(), 0xFE);
        light.mode = 5;
        light.speed = 0;
        light.color = "#3366cc".into();
        light.validate_and_normalize().unwrap();
        assert_eq!(light.speed, 6);
        assert_eq!(&light.raw_effect[3..6], &[0x33, 0x66, 0xCC]);
        assert_eq!(&light.raw_effect[6..], &raw[6..]);
    }

    #[test]
    fn inactive_dpi_slots_do_not_cause_false_readback_mismatch() {
        let mut a = ProfileSettings::default_for(1);
        a.dpi_stage_count = 5;
        a.dpi_stages[5].x = 30_000;
        a.dpi_stages[5].y = 30_000;
        let mut b = a.clone();
        // After reducing the active stage count, the device stops returning slot 6,
        // so the reader fills a default; it must not be treated as a failed write.
        b.dpi_stages[5].x = 24_000;
        b.dpi_stages[5].y = 24_000;
        assert!(a.active_dpi_stages_equal(&b));
        assert!(a.semantically_equal(&b));
        b.dpi_stages[4].x = 12_050;
        b.dpi_stages[4].y = 12_050;
        assert!(!a.active_dpi_stages_equal(&b));
        assert!(!a.semantically_equal(&b));
    }

    #[test]
    fn parses_observed_utf16le_and_gbk_profile_names() {
        let utf16 = [
            0x01, 0x12, 0x50, 0x00, 0x72, 0x00, 0x6F, 0x00, 0x66, 0x00, 0x69, 0x00, 0x6C, 0x00,
            0x65, 0x00, 0x20, 0x00, 0x31, 0x00,
        ];
        assert_eq!(parse_profile_name_payload(&utf16).unwrap(), "Profile 1");
        let gbk = [0x03, 0x09, 0xB2, 0xE2, 0xCA, 0xD4, 0x2D, 0x54, 0x65, 0x6D, 0x70];
        assert_eq!(parse_profile_name_payload(&gbk).unwrap(), "测试-Temp");
        assert_eq!(
            encode_profile_name_gbk("测试-Temp").unwrap(),
            vec![0xB2, 0xE2, 0xCA, 0xD4, 0x2D, 0x54, 0x65, 0x6D, 0x70]
        );
        assert!(parse_profile_name_payload(&[0x01, 0x00]).is_err());
        assert!(parse_profile_name_payload(&[0x01, 0x10, 0x41]).is_err());
        assert!(encode_profile_name_gbk("   ").is_err());
        assert!(encode_profile_name_gbk(&"a".repeat(25)).is_err());
        assert!(encode_profile_name_gbk("bad\nname").is_err());
    }

    #[test]
    fn parses_observed_dpi_color_payload_and_validates_profile_colors() {
        let raw = [
            0x01, 0xFF, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x00, 0xFF, 0x00, 0xFF, 0xFF, 0x00, 0x00,
            0xFF, 0xFF, 0xFF, 0x00, 0xFF,
        ];
        let colors = parse_dpi_colors_payload(&raw).unwrap();
        assert_eq!(
            colors,
            vec!["#FF0000", "#0000FF", "#00FF00", "#FFFF00", "#00FFFF", "#FF00FF"]
        );
        assert!(parse_dpi_colors_payload(&raw[..18]).is_err());
        let mut bad_profile = raw;
        bad_profile[0] = 0;
        assert!(parse_dpi_colors_payload(&bad_profile).is_err());

        let mut profile = ProfileSettings::default_for(1);
        profile.dpi_stage_colors = ["#112233", "#445566", "#778899", "#aabbcc", "#ddeeff", "#123456"]
            .into_iter()
            .map(str::to_string)
            .collect();
        profile.validate_and_normalize().unwrap();
        assert_eq!(profile.dpi_stage_colors[3], "#AABBCC");
        let mut changed = profile.clone();
        changed.dpi_stage_colors[0] = "#FFFFFF".into();
        assert!(!profile.semantically_equal(&changed));
        profile.dpi_stage_colors.pop();
        assert!(profile.validate_and_normalize().is_err());
    }

    #[test]
    fn catalog_indicator_capability_is_enforced() {
        let model = crate::catalog::find_by_key("huan").unwrap();
        assert!(!model.capabilities.dpi_indicator);
        assert!(model.capabilities.profile_names);
        assert!(model.capabilities.dpi_stage_colors);
        let mut profile = ProfileSettings::default_for(1);
        profile.dpi_indicator = true;
        let err = crate::catalog::validate_profile_for_model(model, &mut profile, "wired").unwrap_err();
        assert!(err.contains("DPI 指示灯"));
    }

    #[test]
    fn parses_official_battery_payload() {
        // Observed on HUAN 8K over 2.4GHz receiver: [charging=false, 100%].
        assert_eq!(parse_battery_response(&[0x00, 0x64]), (Some(100), false));
        assert_eq!(parse_battery_response(&[0x01, 0x64]), (Some(100), true));
        assert_eq!(parse_battery_response(&[0x00, 0x3C]), (Some(60), false));
        assert_eq!(parse_battery_response(&[0x01, 101]), (None, false));
        assert_eq!(parse_battery_response(&[0x00]), (None, false));
        assert_eq!(parse_battery_response(&[]), (None, false));
    }

    #[test]
    fn parses_official_button_responses_and_preserves_unknown_actions() {
        let raw: [u8; 15] = [0x01, 0x04, 0x00, 0x01, 0x01, 0x04, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let mapping = ButtonMapping::from_wire_response(4, &raw).unwrap();
        assert_eq!(mapping.action, ButtonAction::MouseButton { code: 4 });
        assert_eq!(mapping.action.to_wire().unwrap(), (1, vec![4]));
        let (_, request) = mapping.to_wire_request(3).unwrap();
        assert_eq!(request, vec![3, 4, 0, 1, 1, 4]);

        let unsupported = [0x01, 0x06, 0x00, 0xFF, 0x0A, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        assert!(ButtonMapping::from_wire_response(6, &unsupported).is_err());

        let keyboard = [0x02, 0x04, 0x00, 0x04, 0x02, 0x01, 0x06, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(
            ButtonMapping::from_wire_response(4, &keyboard).unwrap().action,
            ButtonAction::Keyboard { modifiers: 1, key: 0x06 }
        );
        let consumer = [0x02, 0x04, 0x00, 0x05, 0x02, 0x00, 0xCD, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(
            ButtonMapping::from_wire_response(4, &consumer).unwrap().action,
            ButtonAction::Consumer { usage: 205 }
        );
        let dpi_lock = [0x02, 0x04, 0x00, 0x07, 0x03, 0x05, 0x00, 0x02, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(
            ButtonMapping::from_wire_response(4, &dpi_lock).unwrap().action,
            ButtonAction::Dpi { function: 5, stage: Some(2) }
        );
        let macro_binding = [0x02, 0x04, 0x00, 0x10, 0x03, 0x00, 0x01, 0x03, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(
            ButtonMapping::from_wire_response(4, &macro_binding).unwrap().action,
            ButtonAction::Macro { mode: 1, slot: 1, repeats: 3 }
        );
        // A future double-click encoding is preserved byte-for-byte.
        let double_click = [0x02, 0x04, 0x00, 0x02, 0x05, 0x01, 0x01, 0x02, 0x00, 0x64, 0, 0, 0, 0, 0];
        let preserved = ButtonMapping::from_wire_response(4, &double_click).unwrap();
        assert_eq!(preserved.action, ButtonAction::Unknown { type_code: 2, payload: vec![1, 1, 2, 0, 100] });
        assert_eq!(preserved.action.to_wire().unwrap(), (2, vec![1, 1, 2, 0, 100]));
    }

    #[test]
    fn official_macro_instruction_modes_map_to_types_16_17_18() {
        // Official HUB 1.0.43 binds Macro1/2/3 as action types 0x10/0x11/0x12:
        // fixed count carries [slot_hi, slot_lo, count]; hold-until-release and
        // press-again-to-stop carry only [slot_hi, slot_lo].
        let mut fixed = ButtonAction::Macro { mode: 1, slot: 2, repeats: 3 };
        fixed.validate_and_normalize().unwrap();
        assert_eq!(fixed.to_wire().unwrap(), (16, vec![0, 2, 3]));

        let mut max_count = ButtonAction::Macro { mode: 1, slot: 4, repeats: 255 };
        max_count.validate_and_normalize().unwrap();
        assert_eq!(max_count.to_wire().unwrap(), (16, vec![0, 4, 255]));
        assert!(ButtonAction::Macro { mode: 1, slot: 1, repeats: 0 }.validate_and_normalize().is_err());

        let mut hold = ButtonAction::Macro { mode: 2, slot: 3, repeats: 99 };
        hold.validate_and_normalize().unwrap();
        assert_eq!(hold, ButtonAction::Macro { mode: 2, slot: 3, repeats: 1 });
        assert_eq!(hold.to_wire().unwrap(), (17, vec![0, 3]));
        let hold_raw = [0x02, 0x04, 0x00, 0x11, 0x02, 0x00, 0x03, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(
            ButtonMapping::from_wire_response(4, &hold_raw).unwrap().action,
            ButtonAction::Macro { mode: 2, slot: 3, repeats: 1 }
        );

        let mut toggle = ButtonAction::Macro { mode: 3, slot: 1, repeats: 42 };
        toggle.validate_and_normalize().unwrap();
        assert_eq!(toggle, ButtonAction::Macro { mode: 3, slot: 1, repeats: 1 });
        assert_eq!(toggle.to_wire().unwrap(), (18, vec![0, 1]));
        let toggle_raw = [0x02, 0x04, 0x00, 0x12, 0x02, 0x00, 0x01, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(
            ButtonMapping::from_wire_response(4, &toggle_raw).unwrap().action,
            ButtonAction::Macro { mode: 3, slot: 1, repeats: 1 }
        );

        assert!(ButtonAction::Macro { mode: 4, slot: 1, repeats: 1 }.validate_and_normalize().is_err());
        assert!(ButtonAction::Macro { mode: 1, slot: 5, repeats: 1 }.validate_and_normalize().is_err());
    }

    #[test]
    fn button_mapping_validation_enforces_left_click_and_complete_slots() {
        let mut profile = ProfileSettings::default_for(1);
        assert_eq!(profile.buttons.len(), 5);
        profile.validate_and_normalize().unwrap();
        profile.buttons[3].action = ButtonAction::Keyboard { modifiers: 1, key: 0x06 };
        profile.validate_and_normalize().unwrap();
        assert_eq!(
            profile.buttons[3].to_wire_request(2).unwrap().1,
            vec![2, 4, 0, 4, 2, 1, 6]
        );
        let mut no_left = ProfileSettings::default_for(1);
        no_left.buttons[0].action = ButtonAction::MouseButton { code: 2 };
        no_left.buttons[1].action = ButtonAction::MouseButton { code: 3 };
        assert!(no_left.validate_and_normalize().unwrap_err().contains("左键"));
        let mut missing_slot = ProfileSettings::default_for(1);
        missing_slot.buttons.pop();
        assert!(missing_slot.validate_and_normalize().is_err());
        let mut duplicate = ProfileSettings::default_for(1);
        duplicate.buttons[4].button_code = 4;
        assert!(duplicate.validate_and_normalize().is_err());
        let mut dpi = ButtonAction::Dpi { function: 5, stage: None };
        assert!(dpi.validate_and_normalize().is_err());
        dpi = ButtonAction::Dpi { function: 5, stage: Some(2) };
        dpi.validate_and_normalize().unwrap();
        assert_eq!(dpi.to_wire().unwrap(), (7, vec![5, 0, 2]));
        let mut unknown = ButtonAction::Unknown { type_code: 2, payload: vec![1, 2, 3] };
        assert_eq!(unknown.to_wire().unwrap(), (2, vec![1, 2, 3]));
        if let ButtonAction::Unknown { payload, .. } = &mut unknown {
            *payload = vec![0; 33];
        }
        assert!(unknown.validate_and_normalize().is_err());
    }

    #[test]
    fn macro_event_codec_matches_official_opcodes() {
        let steps = vec![
            MacroStep::KeyDown { key: 0x06 },
            MacroStep::Delay { ms: 50 },
            MacroStep::KeyUp { key: 0x06 },
            MacroStep::Delay { ms: 300 },
            MacroStep::Delay { ms: 60_000 },
            MacroStep::ScrollUp,
            MacroStep::ScrollDown,
            MacroStep::MouseDown { button: MacroMouseButton::Left },
            MacroStep::MouseDown { button: MacroMouseButton::Right },
            MacroStep::MouseUp { button: MacroMouseButton::Left },
            MacroStep::MouseUp { button: MacroMouseButton::Right },
        ];
        let encoded = encode_macro_steps(&steps).unwrap();
        assert_eq!(
            encoded,
            vec![
                2, 0x06, 32, 50, 3, 0x06, 33, 0x01, 0x2C, 33, 0xEA, 0x60, 16, 1, 16, 0,
                1, 1, 1, 3, 1, 2, 1, 0,
            ]
        );
        assert_eq!(decode_macro_steps(&encoded).unwrap(), steps);
        assert_eq!(
            decode_macro_steps(&[34, 0x01, 0x00, 0x00]).unwrap(),
            vec![MacroStep::Delay { ms: 65_536 }]
        );
        assert_eq!(decode_macro_steps(&[16, 1, 16, 0]).unwrap(), vec![MacroStep::ScrollUp, MacroStep::ScrollDown]);
        assert_eq!(
            decode_macro_steps(&[1, 1, 1, 0]).unwrap(),
            vec![
                MacroStep::MouseDown { button: MacroMouseButton::Left },
                MacroStep::MouseUp { button: MacroMouseButton::Left },
            ]
        );
        // Unbalanced, simultaneous-change or unknown-bit mouse masks are rejected.
        assert!(decode_macro_steps(&[1, 1]).is_err());
        assert!(decode_macro_steps(&[1, 0]).is_err());
        assert!(decode_macro_steps(&[1, 1, 1, 2]).is_err());
        assert!(decode_macro_steps(&[1, 0x20, 1, 0]).is_err());
        assert!(encode_macro_steps(&[MacroStep::MouseDown { button: MacroMouseButton::Left }]).is_err());
        assert!(encode_macro_steps(&[
            MacroStep::MouseUp { button: MacroMouseButton::Left },
        ]).is_err());
        assert!(encode_macro_steps(&[]).is_err());
        assert!(encode_macro_steps(&[MacroStep::Delay { ms: 0 }]).is_err());
        assert!(encode_macro_steps(&[MacroStep::Delay { ms: 60_001 }]).is_err());
        assert!(encode_macro_steps(&[MacroStep::KeyDown { key: 0 }]).is_err());
    }
}
