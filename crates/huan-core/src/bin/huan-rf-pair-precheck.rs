//! Read-only RF pairing precondition probe: opens handles only when both wired mouse and receiver exist.
use huan_core::device::HuanHid;

fn main() {
    match HuanHid::open_for_pairing() {
        Ok((mut mouse, mut receiver)) => {
            println!("pairing handles present; mouse_rf={:?} receiver_rf={:?}", mouse.get_rf_addr(), receiver.get_rf_addr());
        }
        Err(err) => {
            println!("PAIRING PRECONDITION NOT MET: {err}");
        }
    }
}
