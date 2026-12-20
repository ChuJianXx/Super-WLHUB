//! Read-only probe of receiver LCD image metadata.
use huan_core::device::HuanHid;

fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

fn main() {
    let mut link = match HuanHid::open_best() { Ok(link) => link, Err(err) => { eprintln!("open: {err}"); std::process::exit(1); } };
    match link.raw_read_with_type(0, 5, 0x07, &[2], Some(1)) {
        Ok(raw) => {
            println!("imageInfo count raw=[{}]", hex(&raw));
            let count = raw.first().copied().unwrap_or(0);
            println!("first byte count candidate={count}");
            if count > 0 && count < 255 {
                for c in 1..=count.min(8) {
                    match link.raw_read_with_type(0, 5, 0x88, &[0, c], Some(11)) {
                        Ok(info) => println!("image {c} meta=[{}]", hex(&info)),
                        Err(err) => println!("image {c} meta error={err}"),
                    }
                }
            }
        }
        Err(err) => println!("imageInfo error={err}"),
    }
    match link.raw_read_with_type(0, 5, 0x88, &[1, 1, 0, 0, 0, 0], Some(57)) {
        Ok(chunk) => println!("first chunk len={} head=[{}]", chunk.len(), hex(&chunk[..chunk.len().min(16)])),
        Err(err) => println!("first chunk error={err}"),
    }
}
