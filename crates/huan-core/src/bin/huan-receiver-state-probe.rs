//! Read-only probe of HUAN receiver-specific report-type-0 state commands.
use hidapi::HidApi;
use huan_core::protocol::build_request;
use huan_core::{PID_RECEIVER, PID_WIRED, VENDOR_ID};
use std::time::Duration;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

fn main() {
    let api = match HidApi::new() { Ok(api) => api, Err(err) => { eprintln!("hid init: {err}"); std::process::exit(1); } };
    let mut probed = false;
    for info in api.device_list() {
        if info.vendor_id() != VENDOR_ID || !matches!(info.product_id(), PID_RECEIVER | PID_WIRED) || info.usage_page() != 0xFFFF || info.usage() != 0 { continue; }
        let dev = match info.open_device(&api) { Ok(dev) => dev, Err(err) => { println!("open {} failed: {err}", info.path().to_string_lossy()); continue; } };
        println!("interface pid={:04X} path={}", info.product_id(), info.path().to_string_lossy());
        for (label, group, cmd, declared) in [("dongleLcdState", 5u8, 0x86u8, 1u8), ("audioMicState", 6, 0x80, 1)] {
            for report_type in [0u8, 2u8] {
                let mut packet = build_request(group, cmd, &[]).expect("request");
                packet[2] = report_type;
                packet[3] = declared;
                let mut tx = [0u8; 65];
                tx[1..1 + packet.len()].copy_from_slice(&packet);
                match dev.send_feature_report(&tx) {
                    Ok(()) => {}
                    Err(err) => { println!("{label} rt={report_type} send failed: {err}"); continue; }
                }
                std::thread::sleep(Duration::from_millis(120));
                let mut rx = [0u8; 65];
                match dev.get_feature_report(&mut rx) {
                    Ok(n) => println!("{label} rt={report_type} recv={n} raw={}", hex(&rx[..n.max(16).min(20)])),
                    Err(err) => println!("{label} rt={report_type} recv failed: {err}"),
                }
                std::thread::sleep(Duration::from_millis(80));
            }
        }
        probed = true;
        break;
    }
    if !probed { println!("no matching receiver interface opened"); }
}
