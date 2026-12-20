//! Inspect the actual response to official setDeleteUsrImage; restore both images if cleared.
use huan_core::device::HuanHid;

fn hex(data: &[u8]) -> String { data.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ") }

fn main() {
    let raw1 = std::fs::read(r"D:\huan-build\v3j-images\image-1.raw").unwrap();
    let raw2 = std::fs::read(r"D:\huan-build\v3j-images\image-2.raw").unwrap();
    let mut link = HuanHid::open_best().unwrap_or_else(|err| { eprintln!("open: {err}"); std::process::exit(1); });
    println!("lcd_state={:?} mic_state={:?}", link.read_dongle_lcd_state(), link.read_audio_mic_state());
    println!("before={:?}", link.read_receiver_images().unwrap_or_default());
    match link.raw_read_with_type(0, 5, 0x09, &[2], Some(1)) {
        Ok(data) => println!("delete ok response len={} data=[{}]", data.len(), hex(&data)),
        Err(err) => println!("delete error={err}"),
    }
    std::thread::sleep(std::time::Duration::from_millis(800));
    let mut after = link.read_receiver_images().unwrap_or_else(|err| { eprintln!("list: {err}"); std::process::exit(1); });
    println!("after count={} meta={:?}", after.len(), after);
    let mut content_intact = after.is_empty();
    if !after.is_empty() {
        let probe = link.read_receiver_image(1);
        match probe {
            Ok((meta, bytes)) => { content_intact = bytes == raw1; println!("after clear image1 readback bytes={} same_as_backup={} meta={:?} head={:02X?}", bytes.len(), bytes == raw1, meta, &bytes[..bytes.len().min(16)]); },
            Err(err) => println!("after clear image1 readback error={err}"),
        }
        match link.raw_read_with_type(0, 5, 0x05, &[], Some(1)) {
            Ok(data) => println!("finish-state ok response len={} data=[{}]", data.len(), hex(&data)),
            Err(err) => println!("finish-state error={err}"),
        }
        std::thread::sleep(std::time::Duration::from_millis(800));
        after = link.read_receiver_images().unwrap_or_else(|err| { eprintln!("list after finish: {err}"); std::process::exit(1); });
        println!("after finish-state count={} meta={:?}", after.len(), after);
    }
    if !content_intact {
        println!("clear effective; restoring both backups...");
        match link.program_receiver_images_raw(&[(360,360,1,raw1.clone()),(224,224,4,raw2.clone())]) {
            Ok(packets) => println!("restored packets={packets}"),
            Err(err) => { eprintln!("RESTORE FAILED: {err}"); std::process::exit(1); }
        }
        std::thread::sleep(std::time::Duration::from_millis(800));
        let list = link.read_receiver_images().unwrap_or_default();
        let (_, g1) = link.read_receiver_image(1).unwrap_or_else(|e| { eprintln!("read1: {e}"); std::process::exit(1); });
        let (_, g2) = link.read_receiver_image(2).unwrap_or_else(|e| { eprintln!("read2: {e}"); std::process::exit(1); });
        println!("restored count={} meta={:?} image1_same={} image2_same={}", list.len(), list, g1==raw1, g2==raw2);
        if list.len()!=2 || g1!=raw1 || g2!=raw2 { std::process::exit(1); }
    }
}
