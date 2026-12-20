//! Read-only probe of receiver key mappings (report type = receiver key device ID).
use huan_core::device::HuanHid;

fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

fn main() {
    let mut link = match HuanHid::open_best() {
        Ok(link) => link,
        Err(err) => { eprintln!("open failed: {err}"); std::process::exit(1); }
    };
    let snap = link.read_snapshot().expect("snapshot");
    println!("device={} connection={} active={} warnings={:?}", snap.model, snap.connection, snap.active_profile, snap.warnings);
    for report_type in [1u8, 2, 0] {
        for profile in 1u8..=3 {
            for code in [48u8, 49, 50] {
                match link.raw_read_with_type(report_type, 3, 0x80, &[profile, code, 0, 0xFF, 10], Some(15)) {
                    Ok(raw) => println!("rt={report_type} P{profile} code={code} raw=[{}]", hex(&raw)),
                    Err(err) => println!("rt={report_type} P{profile} code={code} error={err}"),
                }
            }
        }
    }
}
