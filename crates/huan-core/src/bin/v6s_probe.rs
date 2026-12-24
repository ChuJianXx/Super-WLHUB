//! Read-only Scyrox V6S research probe.
//!
//! This binary never sends configuration writes. `--read-config` sends only
//! the settings-sync request (type 0x01), whose response is an input stream.
//! It is deliberately separate from the HUB device drivers until the protocol
//! has been verified on the owner's hardware.

use hidapi::{HidApi, HidDevice};
use std::time::{Duration, Instant};

const SCYROX_VID: u16 = 0x395a;
const V6S_MOUSE_PID: u16 = 0x000b;
const V6S_RECEIVER_PID: u16 = 0x000c;
const REPORT_ID: u8 = 8;
const REPORT_LEN: usize = 64;

fn checksum(frame: &[u8; REPORT_LEN]) -> u8 {
    frame[..63].iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte))
}

fn request(kind: u8) -> [u8; REPORT_LEN] {
    let mut frame = [0u8; REPORT_LEN];
    frame[0] = REPORT_ID;
    frame[1] = kind;
    frame[63] = checksum(&frame);
    frame
}

fn valid_input(bytes: &[u8]) -> Option<[u8; REPORT_LEN]> {
    if bytes.len() != REPORT_LEN {
        return None;
    }
    let frame: [u8; REPORT_LEN] = bytes.try_into().ok()?;
    (frame[0] == REPORT_ID && frame[63] == checksum(&frame)).then_some(frame)
}

fn read_frame(device: &HidDevice, deadline: Instant) -> Result<Option<[u8; REPORT_LEN]>, String> {
    let mut buf = [0u8; REPORT_LEN + 1];
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Ok(None);
        }
        let wait = remaining.as_millis().clamp(1, 500) as i32;
        match device.read_timeout(&mut buf, wait) {
            Ok(0) => continue,
            Ok(read) => {
                if let Some(frame) = valid_input(&buf[..read]) {
                    return Ok(Some(frame));
                }
                if read == REPORT_LEN + 1 && buf[0] == REPORT_ID {
                    if let Some(frame) = valid_input(&buf[1..]) {
                        return Ok(Some(frame));
                    }
                }
                // Ordinary mouse input on the same physical interface is not
                // part of the configuration channel; ignore it.
            }
            Err(error) => return Err(error.to_string()),
        }
    }
}

fn enumerate(api: &HidApi) {
    for info in api
        .device_list()
        .filter(|info| info.vendor_id() == SCYROX_VID)
    {
        println!(
            "path={} vid={:04X} pid={:04X} interface={} usage_page=0x{:04X} usage=0x{:04X} product={:?}",
            info.path().to_string_lossy(),
            info.vendor_id(),
            info.product_id(),
            info.interface_number(),
            info.usage_page(),
            info.usage(),
            info.product_string()
        );
    }
}

fn read_identity(device: &HidDevice) {
    for (kind, label) in [
        (0x18u8, "receiver firmware major"),
        (0x21u8, "receiver firmware minor"),
        (0x2eu8, "mouse card / battery status"),
    ] {
        let tx = request(kind);
        if let Err(error) = device.write(&tx) {
            println!("IDENTITY {label}: send failed: {error}");
            continue;
        }
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            match read_frame(device, deadline) {
                Ok(Some(frame)) if frame[1] == kind => {
                    println!(
                        "IDENTITY {label} type=0x{kind:02X} status=0x{:02X} {}",
                        frame[62],
                        frame.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" ")
                    );
                    break;
                }
                Ok(Some(_)) => continue,
                Ok(None) => {
                    println!("IDENTITY {label}: no matching reply within 3 seconds");
                    break;
                }
                Err(error) => {
                    println!("IDENTITY {label}: read failed: {error}");
                    break;
                }
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let read_config = args.iter().any(|arg| arg == "--read-config");
    let query_identity = args.iter().any(|arg| arg == "--identity");
    let pid_filter = args
        .iter()
        .position(|arg| arg == "--pid")
        .and_then(|index| args.get(index + 1))
        .map(|value| u16::from_str_radix(value.trim_start_matches("0x"), 16))
        .transpose()
        .unwrap_or_else(|_| {
            eprintln!("invalid --pid hex value");
            std::process::exit(2);
        });

    let api = match HidApi::new() {
        Ok(api) => api,
        Err(error) => {
            eprintln!("hidapi init failed: {error}");
            std::process::exit(1);
        }
    };
    enumerate(&api);
    if !read_config && !query_identity {
        return;
    }

    let candidates: Vec<_> = api
        .device_list()
        .filter(|info| {
            info.vendor_id() == SCYROX_VID
                && matches!(info.product_id(), V6S_MOUSE_PID | V6S_RECEIVER_PID)
                && pid_filter.is_none_or(|pid| info.product_id() == pid)
                && info.usage_page() == 0xFF00
        })
        .collect();
    if candidates.len() != 1 {
        eprintln!(
            "expected exactly one vendor-defined configuration interface, found {}; use --pid 000b or 000c to disambiguate",
            candidates.len()
        );
        std::process::exit(1);
    }
    let info = candidates[0];
    println!(
        "selected pid={:04X} interface={} usage_page=0x{:04X} usage=0x{:04X}",
        info.product_id(),
        info.interface_number(),
        info.usage_page(),
        info.usage()
    );
    let device = match info.open_device(&api) {
        Ok(device) => device,
        Err(error) => {
            eprintln!("open failed: {error}");
            std::process::exit(1);
        }
    };
    if read_config {
        let tx = request(0x01);
        if let Err(error) = device.write(&tx) {
            eprintln!("write of read-only sync request failed: {error}");
            std::process::exit(1);
        }
        println!("TX {}", tx.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" "));
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut count = 0usize;
        let mut first = false;
        loop {
            match read_frame(&device, deadline) {
                Ok(Some(frame)) => {
                    count += 1;
                    println!(
                        "RX #{count} type=0x{:02X} index={} len={} status=0x{:02X} {}",
                        frame[1],
                        frame[2],
                        frame[3],
                        frame[62],
                        frame.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" ")
                    );
                    if frame[62] != 0 {
                        eprintln!("device rejected configuration read: status 0x{:02X}", frame[62]);
                        std::process::exit(1);
                    }
                    if frame[1] == 0x01 {
                        if frame[3] == 0 {
                            if first {
                                println!("configuration stream complete: {count} reports");
                                break;
                            }
                            eprintln!("unexpected end before first profile packet");
                            std::process::exit(1);
                        }
                        first = true;
                    }
                }
                Ok(None) => {
                    eprintln!("timed out after {count} reports");
                    std::process::exit(1);
                }
                Err(error) => {
                    eprintln!("read failed after {count} reports: {error}");
                    std::process::exit(1);
                }
            }
        }
    }
    if query_identity {
        read_identity(&device);
    }
}
