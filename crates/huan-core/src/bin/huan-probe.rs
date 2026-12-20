use hidapi::HidApi;
use huan_core::protocol::{build_request, canonical_response};
use huan_core::{PID_RECEIVER, PID_WIRED, VENDOR_ID};
use std::time::Duration;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

fn probe() -> Result<(), Box<dyn std::error::Error>> {
    let api = HidApi::new()?;
    let mut found = 0usize;
    let mut failures = 0usize;
    for info in api.device_list() {
        if info.vendor_id() != VENDOR_ID
            || (info.product_id() != PID_WIRED && info.product_id() != PID_RECEIVER)
        {
            continue;
        }
        found += 1;
        println!(
            "\n[{}:{:04X}] interface={} usage_page=0x{:04X} usage=0x{:04X} path={}",
            info.vendor_id(),
            info.product_id(),
            info.interface_number(),
            info.usage_page(),
            info.usage(),
            info.path().to_string_lossy()
        );
        let dev = match info.open_device(&api) {
            Ok(d) => d,
            Err(err) => {
                println!("  open failed: {err}");
                failures += 1;
                continue;
            }
        };
        if info.usage_page() != 0xFFFF {
            continue;
        }
        for report_type in [0u8, 2u8] {
            let mut tx = vec![0u8; 65];
            let mut packet = build_request(0, 0x81, &[])?;
            packet[2] = report_type;
            tx[1..].copy_from_slice(&packet);
            match dev.send_feature_report(&tx) {
                Ok(()) => {}
                Err(err) => {
                    println!("  type={report_type} send failed: {err}");
                    failures += 1;
                    continue;
                }
            }
            for attempt in 0..6 {
                if attempt > 0 {
                    std::thread::sleep(Duration::from_millis(100));
                    let _ = dev.send_feature_report(&tx);
                }
                std::thread::sleep(Duration::from_millis(140));
                let mut rx = vec![0u8; 65];
                match dev.get_feature_report(&mut rx) {
                    Ok(n) => {
                        let raw = &rx[..n];
                        println!(
                            "  type={report_type} attempt={attempt} recv={n} raw={}",
                            hex(raw)
                        );
                        if let Ok(r) = canonical_response(raw) {
                            println!("    canonical={}", hex(r));
                            break;
                        }
                    }
                    Err(err) => println!("  type={report_type} recv failed: {err}"),
                }
            }
        }
        if info.product_id() == PID_RECEIVER || info.product_id() == PID_WIRED {
            let probes: Vec<(&str, u8, u8, Vec<u8>)> = vec![
                ("active profile", 0, 0x85, vec![]),
                ("profile count", 0, 0x86, vec![]),
                ("firmware", 0, 0x81, vec![]),
                ("battery", 1, 0x83, vec![]),
                ("dpi stages", 1, 0x81, vec![1, 6]),
                ("active dpi stage", 1, 0x82, vec![1]),
                ("polling rate", 1, 0x80, vec![1, 0]),
                ("lod", 1, 0x88, vec![1, 0]),
                ("debounce", 0, 0x88, vec![1]),
                ("sleep", 0, 0x87, vec![1, 0, 0]),
                ("wheel light", 2, 0x80, vec![1, 0]),
                ("wheel brightness", 2, 0x82, vec![1, 1]),
                ("angle tune", 1, 0x94, vec![1, 0]),
                ("angle snap", 1, 0x84, vec![1, 0]),
                ("motion sync", 1, 0x89, vec![1, 0]),
                ("button combine", 3, 0x81, vec![1, 0]),
                ("hyper mode", 1, 0x8B, vec![1, 0]),
                ("ripple control", 1, 0x8A, vec![1, 0]),
                ("tracking mode", 1, 0x93, vec![1, 0]),
                ("dpi xy", 1, 0x8D, vec![1, 0]),
                ("special dpi", 1, 0x97, vec![1]),
                ("dpi colors", 2, 0x81, vec![1]),
            ];
            for report_type in [0u8, 2u8] {
                println!("  -- read probe type={report_type} --");
                for (label, group, cmd, data) in &probes {
                    let mut tx = vec![0u8; 65];
                    let mut packet = build_request(*group, *cmd, data)?;
                    packet[2] = report_type;
                    tx[1..].copy_from_slice(&packet);
                    if let Err(err) = dev.send_feature_report(&tx) {
                        println!("    {label}: send error {err}");
                        continue;
                    }
                    std::thread::sleep(Duration::from_millis(140));
                    let mut rx = vec![0u8; 65];
                    match dev.get_feature_report(&mut rx) {
                        Ok(n) => println!("    {label}: {}", hex(&rx[..n])),
                        Err(err) => println!("    {label}: recv error {err}"),
                    }
                    std::thread::sleep(Duration::from_millis(25));
                }
            }
        }
    }
    println!("\nHUAN candidate interfaces: {found}; failures: {failures}");
    Ok(())
}

fn main() {
    if let Err(err) = probe() {
        eprintln!("probe failed: {err}");
        std::process::exit(1);
    }
}
