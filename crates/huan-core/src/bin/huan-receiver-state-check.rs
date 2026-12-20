//! Read-only receiver state check through HuanHid's selected usage-0 receiver interface.
use huan_core::device::HuanHid;

fn main() {
    let mut link = match HuanHid::open_best() {
        Ok(link) => link,
        Err(err) => { eprintln!("open failed: {err}"); std::process::exit(1); }
    };
    for (label, group, cmd) in [("dongleLcdState", 5u8, 0x86u8), ("audioMicState", 6, 0x80)] {
        let result = link.raw_read_with_type(0, group, cmd, &[], Some(1));
        match result {
            Ok(data) => println!("{label} ok len={} data={:?} first={:?} second={:?}", data.len(), data.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" "), data.first(), data.get(1)),
            Err(err) => println!("{label} error: {err}"),
        }
    }
}
