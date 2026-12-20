use huan_core::device::HuanHid;
fn main() {
    match HuanHid::open_for_pairing() {
        Ok((mut mouse, _receiver)) => match mouse.switch_dongle_type_frame(2, 3) {
            Ok((n, rx)) => println!("switch mode3 read={n} raw={}", rx.iter().take(n).map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")),
            Err(err) => println!("switch error={err}"),
        },
        Err(err) => println!("handles missing: {err}"),
    }
}
