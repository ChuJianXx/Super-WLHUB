//! Local, offline decoding helpers for receiver LCD image backups.
//! Nothing here writes to the receiver.

/// Type 1 receiver images are big-endian RGB565 (5-6-5 bits), top-down rows.
pub fn encode_type1_png(payload: &[u8], width: u16, height: u16) -> Result<Vec<u8>, String> {
    let pixels = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| "图片尺寸溢出".to_string())?;
    let expected = pixels
        .checked_mul(2)
        .ok_or_else(|| "图片尺寸溢出".to_string())?;
    if width == 0 || height == 0 || payload.len() != expected {
        return Err(format!("类型 1 图片尺寸不匹配：{width}x{height} 期望 {expected} 字节，实际 {}", payload.len()));
    }
    let rgb_len = pixels
        .checked_mul(3)
        .ok_or_else(|| "图片缓冲区溢出".to_string())?;
    let mut rgb = Vec::with_capacity(rgb_len);
    for pair in payload.chunks_exact(2) {
        let value = u16::from_be_bytes([pair[0], pair[1]]);
        let r = ((value >> 11) & 0x1F) as u8;
        let g = ((value >> 5) & 0x3F) as u8;
        let b = (value & 0x1F) as u8;
        rgb.push(((r as u16 * 255 + 15) / 31) as u8);
        rgb.push(((g as u16 * 255 + 31) / 63) as u8);
        rgb.push(((b as u16 * 255 + 15) / 31) as u8);
    }
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width as u32, height as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|err| format!("PNG 头写入失败：{err}"))?;
        writer.write_image_data(&rgb).map_err(|err| format!("PNG 数据写入失败：{err}"))?;
    }
    Ok(out)
}

/// Small dependency-free encoder for local read-only preview data URLs.
pub fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let a = chunk[0] as u32;
        let b = chunk.get(1).copied().unwrap_or(0) as u32;
        let c = chunk.get(2).copied().unwrap_or(0) as u32;
        let value = (a << 16) | (b << 8) | c;
        out.push(TABLE[((value >> 18) & 63) as usize] as char);
        out.push(TABLE[((value >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((value >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(value & 63) as usize] as char } else { '=' });
    }
    out
}

pub const MAX_RECEIVER_IMAGE_BYTES: usize = 650 * 1024;

/// Official `getImageDataTo2DArray(0,width,height,type,data)` packet layout.
/// Each packet is the 64-byte feature payload (without the leading report ID).
pub fn build_type1_program_packets(width: u16, height: u16, kind: u8, data: &[u8]) -> Result<Vec<[u8; 64]>, String> {
    if data.is_empty() || width == 0 || height == 0 {
        return Err("接收器图片数据或尺寸为空".into());
    }
    if data.len() > MAX_RECEIVER_IMAGE_BYTES {
        return Err(format!("接收器图片数据 {} 字节超过官方 650 KiB 限制", data.len()));
    }
    if kind == 1 {
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(2))
            .ok_or_else(|| "接收器图片尺寸溢出".to_string())?;
        if data.len() != expected {
            return Err(format!("类型 1 图片数据长度与 {width}x{height} 不匹配：期望 {expected} 字节，实际 {}", data.len()));
        }
    }
    let chunks = data.len().div_ceil(32);
    let mut packets = Vec::with_capacity(chunks + 1);
    let mut header = [0u8; 64];
    header[2] = 0;
    header[3] = 13;
    header[4] = 5;
    header[5] = 0;
    header[6..10].copy_from_slice(&0u32.to_be_bytes());
    header[10..14].copy_from_slice(&(data.len() as u32).to_be_bytes());
    header[14..16].copy_from_slice(&width.to_be_bytes());
    header[16..18].copy_from_slice(&height.to_be_bytes());
    header[18] = kind;
    packets.push(header);
    for (index, chunk) in data.chunks(32).enumerate() {
        let mut packet = [0u8; 64];
        packet[2] = 0;
        packet[3] = 4 + chunk.len() as u8;
        packet[4] = 5;
        packet[5] = 0;
        let offset = 9u32 + index as u32 * 32;
        packet[6..10].copy_from_slice(&offset.to_be_bytes());
        packet[10..10 + chunk.len()].copy_from_slice(chunk);
        packets.push(packet);
    }
    Ok(packets)
}

/// Decode an 8-bit RGB/RGBA or grayscale PNG and encode an exact-size main LCD image.
pub fn png_to_type1_rgb565(png_bytes: &[u8], expected_width: u16, expected_height: u16) -> Result<Vec<u8>, String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|err| format!("PNG 解码失败：{err}"))?;
    let header_info = reader.info();
    if header_info.width != expected_width as u32 || header_info.height != expected_height as u32 {
        return Err(format!("主图必须为 {expected_width}x{expected_height}，收到 {}x{}", header_info.width, header_info.height));
    }
    let mut buffer = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buffer).map_err(|err| format!("PNG 读取像素失败：{err}"))?;
    let pixels = &buffer[..info.buffer_size()];
    let channels = match info.color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        other => return Err(format!("不支持的 PNG 颜色类型：{other:?}")),
    };
    let count = expected_width as usize * expected_height as usize;
    if pixels.len() < count * channels {
        return Err("PNG 像素数据长度不足".into());
    }
    let mut out = Vec::with_capacity(count * 2);
    for chunk in pixels.chunks_exact(channels).take(count) {
        let (r, g, b) = match channels {
            1 => (chunk[0], chunk[0], chunk[0]),
            2 => {
                let a = chunk[1] as u16;
                let v = ((chunk[0] as u16 * a + 127) / 255) as u8;
                (v, v, v)
            }
            4 => {
                let a = chunk[3] as u16;
                (
                    ((chunk[0] as u16 * a + 127) / 255) as u8,
                    ((chunk[1] as u16 * a + 127) / 255) as u8,
                    ((chunk[2] as u16 * a + 127) / 255) as u8,
                )
            }
            _ => (chunk[0], chunk[1], chunk[2]),
        };
        let r5 = (r as u16 * 31 + 127) / 255;
        let g6 = (g as u16 * 63 + 127) / 255;
        let b5 = (b as u16 * 31 + 127) / 255;
        out.extend_from_slice(&((r5 << 11) | (g6 << 5) | b5).to_be_bytes());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb565_big_endian_decodes_to_rgb_png() {
        // Big-endian 0xF800 = pure red, 0x07E0 = green, 0x001F = blue, 0xFFFF = white.
        let payload = [0xF8, 0x00, 0x07, 0xE0, 0x00, 0x1F, 0xFF, 0xFF];
        let png = encode_type1_png(&payload, 2, 2).unwrap();
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        assert!(encode_type1_png(&payload, 3, 2).is_err());
        assert!(encode_type1_png(&payload, 0, 2).is_err());
    }

    #[test]
    fn preview_base64_matches_standard_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"hello"), "aGVsbG8=");
    }

    #[test]
    fn image_program_packets_match_official_layout() {
        let data: Vec<u8> = (0..70u8).collect();
        let packets = build_type1_program_packets(7, 5, 1, &data).unwrap();
        assert_eq!(packets.len(), 4);
        let header = packets[0];
        assert_eq!(&header[2..6], &[0, 13, 5, 0]);
        assert_eq!(&header[6..10], &[0, 0, 0, 0]);
        assert_eq!(u32::from_be_bytes(header[10..14].try_into().unwrap()), 70);
        assert_eq!(u16::from_be_bytes(header[14..16].try_into().unwrap()), 7);
        assert_eq!(u16::from_be_bytes(header[16..18].try_into().unwrap()), 5);
        assert_eq!(header[18], 1);
        assert_eq!(&packets[1][2..6], &[0, 36, 5, 0]);
        assert_eq!(u32::from_be_bytes(packets[1][6..10].try_into().unwrap()), 9);
        assert_eq!(&packets[1][10..42], &data[..32]);
        assert_eq!(u32::from_be_bytes(packets[2][6..10].try_into().unwrap()), 41);
        assert_eq!(&packets[2][10..42], &data[32..64]);
        assert_eq!(&packets[3][2..6], &[0, 10, 5, 0]);
        assert_eq!(u32::from_be_bytes(packets[3][6..10].try_into().unwrap()), 73);
        assert_eq!(&packets[3][10..16], &data[64..70]);
        assert!(build_type1_program_packets(360, 360, 1, &data).is_err());
        assert!(build_type1_program_packets(360, 360, 1, &[]).is_err());
        assert!(build_type1_program_packets(360, 360, 1, &vec![0u8; 650 * 1024 + 1]).is_err());
    }

    #[test]
    fn png_decodes_to_exact_rgb565_bytes() {
        let mut png = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut png, 2, 1);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&[255, 0, 0, 0, 255, 0]).unwrap();
        }
        let raw = png_to_type1_rgb565(&png, 2, 1).unwrap();
        assert_eq!(raw, vec![0xF8, 0x00, 0x07, 0xE0]);
        assert!(png_to_type1_rgb565(&png, 3, 1).is_err());
        assert!(png_to_type1_rgb565(b"not a png", 2, 1).is_err());
    }
}
