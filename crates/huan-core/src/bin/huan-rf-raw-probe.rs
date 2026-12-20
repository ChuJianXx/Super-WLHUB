use huan_core::device::HuanHid;
fn main() {
    match HuanHid::open_for_pairing() {
        Ok((mut mouse, mut receiver)) => {
            for (name, link) in [("mouse", &mut mouse), ("receiver", &mut receiver)] {
                match link.read_rf_addr_frame() {
                    Ok((n, frame)) => println!("{name} read={n} raw={}", frame.iter().take(n).map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")),
                    Err(err) => println!("{name} error={err}"),
                }
            }
        }
        Err(err) => println!("handles missing: {err}"),
    }
}
