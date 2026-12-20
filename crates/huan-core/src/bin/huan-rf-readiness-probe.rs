//! Read-only RF pairing readiness diagnostic.
//! Never sends setRFAddr, writeMousePIDToDongle, defaultDevice c0, or switchDongleType.
use huan_core::device::HuanHid;
use std::{thread::sleep, time::Duration};

fn main() {
    println!("RF READINESS PROBE: read-only firmware/address queries; no pairing writes");
    match HuanHid::open_receiver_standalone() {
        Ok(mut receiver) => {
            println!("receiver opened: {}", receiver.interface_description);
            for report_type in [0u8, 1u8] {
                match receiver.read_pairing_firmware_version(report_type) {
                    Ok(version) => println!("receiver firmware probe report_type={report_type} declared=16 -> {version}"),
                    Err(err) => println!("receiver firmware probe report_type={report_type} declared=16 -> error: {err}"),
                }
            }
        }
        Err(err) => println!("receiver open failed: {err}"),
    }
    match HuanHid::open_for_pairing() {
        Ok((mut mouse, mut receiver)) => {
            println!("dual-wired preflight: A864 and A863 both opened");
            match mouse.get_rf_addr() {
                Ok(address) => println!("wired mouse RF address: {}.{}.{}.{}", address[0], address[1], address[2], address[3]),
                Err(err) => println!("wired mouse RF address read failed: {err}"),
            }
            sleep(Duration::from_millis(50));
            match receiver.get_rf_addr() {
                Ok(address) => println!("receiver RF address: {}.{}.{}.{}", address[0], address[1], address[2], address[3]),
                Err(err) => println!("receiver RF address read failed: {err}"),
            }
            println!("dual-wired read-only check complete; reboot-phase type1/type0 c0 waits require deliberate pairing and were not entered");
        }
        Err(err) => println!("dual-wired preflight not available: {err}"),
    }
}
