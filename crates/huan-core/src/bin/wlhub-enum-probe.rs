//! Read-only HID enumeration probe: list VID_36A7 candidates and the first
//! report-type-2 handshake status byte per interface, with timing.

use hidapi::HidApi;
use std::time::Instant;

fn main() {
    let t0 = Instant::now();
    let api = HidApi::new().expect("HidApi::new failed");
    println!("HidApi::new: {:?}", t0.elapsed());
    for info in api.device_list() {
        if info.vendor_id() != 0x36A7 {
            continue;
        }
        let pid = info.product_id();
        let relevant = (pid == 0xA864 || pid == 0xA863)
            && info.usage_page() == 0xFFFF
            && info.usage() == 0;
        if !relevant {
            continue;
        }
        let started = Instant::now();
        let mut packet = [0u8; 65];
        // [report_id=0, 0, report_type=2, declared=0, group=0, cmd=0x81]
        packet[1..7].copy_from_slice(&[0, 0, 2, 0, 0, 0x81]);
        let status = match info.open_device(&api) {
            Ok(dev) => match dev.send_feature_report(&packet) {
                Ok(_) => {
                    std::thread::sleep(std::time::Duration::from_millis(68));
                    let mut rx = [0u8; 65];
                    match dev.get_feature_report(&mut rx) {
                        Ok(n) => format!(
                            "rx={} bytes status=0x{:02X} group={} cmd=0x{:02X}",
                            n, rx[1], rx[5], rx[6]
                        ),
                        Err(err) => format!("get err: {err}"),
                    }
                }
                Err(err) => format!("send err: {err}"),
            },
            Err(err) => format!("open err: {err}"),
        };
        println!(
            "PID={pid:04X} iface={} usage_page=0x{:04X} usage={} => {status} ({:?})",
            info.interface_number(),
            info.usage_page(),
            info.usage(),
            started.elapsed()
        );
    }
    println!("total: {:?}", t0.elapsed());
}
