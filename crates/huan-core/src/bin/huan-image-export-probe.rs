//! Read-only export of receiver stored LCD images to local raw backup files.
use huan_core::device::HuanHid;
use huan_core::receiver_image::encode_type1_png;
use std::time::Instant;

fn main() {
    let mut link = match HuanHid::open_best() { Ok(link) => link, Err(err) => { eprintln!("open: {err}"); std::process::exit(1); } };
    let images = match link.read_receiver_images() { Ok(images) => images, Err(err) => { eprintln!("image list: {err}"); std::process::exit(1); } };
    let dir_buf = std::env::var_os("HUAN_PROBE_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("huan-image-export-probe"));
    let dir = dir_buf.as_path();
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    for image in images {
        let started = Instant::now();
        match link.read_receiver_image(image.index) {
            Ok((meta, payload)) => {
                let path = dir.join(format!("image-{}.raw", meta.index));
                std::fs::write(&path, &payload).unwrap();
                if meta.kind == 1 {
                    let png = encode_type1_png(&payload, meta.width, meta.height).unwrap();
                    let png_path = dir.join(format!("image-{}.png", meta.index));
                    std::fs::write(&png_path, &png).unwrap();
                    println!("image {} PNG preview: {} bytes path={}", meta.index, png.len(), png_path.display());
                }
                println!("image {} exported: {} bytes, {}x{}, kind={}, elapsed={:.1}s, head={:02X?}, tail={:02X?}, path={}",
                    meta.index, payload.len(), meta.width, meta.height, meta.kind, started.elapsed().as_secs_f64(),
                    &payload[..payload.len().min(16)], &payload[payload.len().saturating_sub(16)..], path.display());
                if payload.len() != meta.size as usize { eprintln!("SIZE MISMATCH"); std::process::exit(1); }
            }
            Err(err) => { eprintln!("image {} export error: {err}", image.index); std::process::exit(1); }
        }
    }
    println!("IMAGE EXPORT PROBE PASSED");
}
