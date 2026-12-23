//! Enable only the receiver LCD switch, then read it back. Microphone is untouched.
use huan_core::device::HuanHid;
use std::thread::sleep;
use std::time::Duration;

fn main() {
    let mut link = match HuanHid::open_best() {
        Ok(link) => link,
        Err(error) => { eprintln!("open failed: {error}"); std::process::exit(1); }
    };
    if link.connection() != "receiver" {
        eprintln!("wireless receiver link required");
        std::process::exit(1);
    }
    let before = link.read_dongle_lcd_state();
    println!("lcd_before={before:?}");
    if !matches!(before, Ok(Some(true))) {
        let applied = link.set_dongle_lcd_state(true);
        println!("lcd_set_true={applied:?}");
        sleep(Duration::from_millis(350));
    }
    let after = link.read_dongle_lcd_state();
    println!("lcd_after={after:?}");
    println!("mic_after={:?}", link.read_audio_mic_state());
    if !matches!(after, Ok(Some(true))) {
        eprintln!("LCD did not read back enabled");
        std::process::exit(1);
    }
}
