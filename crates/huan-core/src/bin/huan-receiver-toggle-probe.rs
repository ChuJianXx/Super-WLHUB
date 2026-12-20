//! Toggle receiver LCD and microphone state, verify readback and restore originals.
use huan_core::device::HuanHid;

fn main() {
    let mut link = match HuanHid::open_best() {
        Ok(link) => link,
        Err(err) => { eprintln!("open failed: {err}"); std::process::exit(1); }
    };
    let snapshot = link.read_snapshot().expect("snapshot");
    println!("connection={} active={} warnings={:?}", snapshot.connection, snapshot.active_profile, snapshot.warnings);
    if snapshot.connection != "receiver" {
        eprintln!("receiver link required");
        std::process::exit(1);
    }
    let lcd_original = link.read_dongle_lcd_state();
    for lcd in [true, false] {
        let applied = if lcd { link.set_dongle_lcd_state(true) } else { link.set_dongle_lcd_state(false) };
        let readback = link.read_dongle_lcd_state();
        println!("LCD target={lcd} original={lcd_original:?} set={applied:?} readback={readback:?}");
    }
    if let Ok(Some(original)) = lcd_original {
        let _ = link.set_dongle_lcd_state(original);
        println!("LCD restored={:?}", link.read_dongle_lcd_state());
    }
    let mic_original = link.read_audio_mic_state();
    for mic in [true, false] {
        let applied = if mic { link.set_audio_mic_state(true) } else { link.set_audio_mic_state(false) };
        let readback = link.read_audio_mic_state();
        println!("MIC target={mic} original={mic_original:?} set={applied:?} readback={readback:?}");
    }
    if let Ok(Some(original)) = mic_original {
        let _ = link.set_audio_mic_state(original);
        println!("MIC restored={:?}", link.read_audio_mic_state());
    }
}
