use favum_domain::image::ImageMetadata;
use image::{ImageFormat, metadata::Orientation};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

const PROBE_LEN: usize = 8192;
const MAX_EXIF_BYTES: usize = 256 * 1024;

pub(super) fn read_file_header(path: &Path) -> Option<ImageMetadata> {
    let mut file = File::open(path).ok()?;
    let mut buf = [0u8; PROBE_LEN];
    let n = read_prefix(&mut file, &mut buf)?;
    let slice = &buf[..n];

    if slice.starts_with(&[0xFF, 0xD8]) {
        return parse_jpeg_file(&mut file, slice).map(apply_orientation);
    }
    parse_non_jpeg_bytes(slice).map(|(meta, orientation, _)| apply_orientation((meta, orientation)))
}

pub(super) fn parse_bytes_header(
    bytes: &[u8],
) -> Option<(ImageMetadata, Orientation, ImageFormat)> {
    if bytes.starts_with(&[0xFF, 0xD8]) {
        let (meta, orientation) = parse_jpeg_bytes(bytes)?;
        return Some((
            apply_orientation((meta, orientation)),
            orientation,
            ImageFormat::Jpeg,
        ));
    }
    let (meta, orientation, format) = parse_non_jpeg_bytes(bytes)?;
    Some((apply_orientation((meta, orientation)), orientation, format))
}

fn apply_orientation((mut meta, orientation): (ImageMetadata, Orientation)) -> ImageMetadata {
    if super::swaps_axes(orientation) {
        std::mem::swap(&mut meta.width, &mut meta.height);
    }
    meta
}

fn read_prefix(file: &mut File, buf: &mut [u8]) -> Option<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match file.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        }
    }
    Some(filled)
}

fn is_sof_marker(marker: u8) -> bool {
    matches!(
        marker,
        0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
    )
}

fn parse_jpeg_bytes(bytes: &[u8]) -> Option<(ImageMetadata, Orientation)> {
    if bytes.get(0..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut pos = 2usize;
    let mut orientation = Orientation::NoTransforms;
    let mut found_exif = false;

    while pos < bytes.len() {
        while pos < bytes.len() && bytes[pos] != 0xFF {
            pos += 1;
        }
        while pos < bytes.len() && bytes[pos] == 0xFF {
            pos += 1;
        }
        if pos >= bytes.len() {
            return None;
        }
        let marker = bytes[pos];
        pos += 1;
        if marker == 0x00 || marker == 0x01 || (0xD0..=0xD8).contains(&marker) {
            continue;
        }
        if marker == 0xD9 || marker == 0xDA {
            return None;
        }
        if pos + 2 > bytes.len() {
            return None;
        }
        let seg_len = usize::from(u16::from_be_bytes([bytes[pos], bytes[pos + 1]]));
        if seg_len < 2 || pos + seg_len > bytes.len() {
            return None;
        }
        let payload = &bytes[pos + 2..pos + seg_len];
        if marker == 0xE1 && !found_exif && payload.starts_with(b"Exif\0\0") {
            if let Some(o) = Orientation::from_exif_chunk(&payload[6..]) {
                orientation = o;
            }
            found_exif = true;
        } else if is_sof_marker(marker) && payload.len() >= 5 {
            let height = u32::from(u16::from_be_bytes([payload[1], payload[2]]));
            let width = u32::from(u16::from_be_bytes([payload[3], payload[4]]));
            if width == 0 || height == 0 {
                return None;
            }
            return Some((ImageMetadata { width, height }, orientation));
        }
        pos += seg_len;
    }
    None
}

fn parse_jpeg_file(file: &mut File, prefix: &[u8]) -> Option<(ImageMetadata, Orientation)> {
    // Fast path: header (EXIF + SOF) fits completely inside the initial stack buffer.
    if let Some(result) = parse_jpeg_bytes(prefix) {
        return Some(result);
    }

    // Slow path: walk JPEG markers via seek so large APP/ICC segments never load the whole file.
    let mut pos = 2u64;
    let mut orientation = Orientation::NoTransforms;
    let mut found_exif = false;
    let mut hdr = [0u8; 4];

    file.seek(SeekFrom::Start(pos)).ok()?;
    loop {
        if file.read_exact(&mut hdr[..2]).is_err() {
            return None;
        }
        if hdr[0] != 0xFF {
            return None;
        }
        let mut marker = hdr[1];
        while marker == 0xFF {
            let mut next = [0u8; 1];
            file.read_exact(&mut next).ok()?;
            marker = next[0];
        }
        if marker == 0x00 || marker == 0x01 || (0xD0..=0xD8).contains(&marker) {
            continue;
        }
        if marker == 0xD9 || marker == 0xDA {
            return None;
        }
        file.read_exact(&mut hdr[2..4]).ok()?;
        let seg_len = usize::from(u16::from_be_bytes([hdr[2], hdr[3]]));
        if seg_len < 2 {
            return None;
        }
        let payload_len = seg_len - 2;
        if marker == 0xE1 && !found_exif && (6..=MAX_EXIF_BYTES).contains(&payload_len) {
            let mut sig = [0u8; 6];
            file.read_exact(&mut sig).ok()?;
            if &sig == b"Exif\0\0" {
                let mut tiff = vec![0u8; payload_len - 6];
                file.read_exact(&mut tiff).ok()?;
                if let Some(o) = Orientation::from_exif_chunk(&tiff) {
                    orientation = o;
                }
                found_exif = true;
            } else {
                file.seek(SeekFrom::Current((payload_len - 6) as i64))
                    .ok()?;
            }
        } else if is_sof_marker(marker) && payload_len >= 5 {
            let mut sof = [0u8; 5];
            file.read_exact(&mut sof).ok()?;
            let height = u32::from(u16::from_be_bytes([sof[1], sof[2]]));
            let width = u32::from(u16::from_be_bytes([sof[3], sof[4]]));
            if width == 0 || height == 0 {
                return None;
            }
            return Some((ImageMetadata { width, height }, orientation));
        } else {
            file.seek(SeekFrom::Current(payload_len as i64)).ok()?;
        }
        pos = pos.saturating_add(seg_len as u64 + 2);
    }
}

fn parse_non_jpeg_bytes(bytes: &[u8]) -> Option<(ImageMetadata, Orientation, ImageFormat)> {
    if bytes.len() >= 24 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" && &bytes[12..16] == b"IHDR" {
        return parse_png_bytes(bytes);
    }
    if bytes.len() >= 10 && (&bytes[0..6] == b"GIF87a" || &bytes[0..6] == b"GIF89a") {
        let width = u32::from(u16::from_le_bytes([bytes[6], bytes[7]]));
        let height = u32::from(u16::from_le_bytes([bytes[8], bytes[9]]));
        if width > 0 && height > 0 {
            return Some((
                ImageMetadata { width, height },
                Orientation::NoTransforms,
                ImageFormat::Gif,
            ));
        }
    }
    if bytes.len() >= 26 && &bytes[0..2] == b"BM" {
        return parse_bmp_bytes(bytes);
    }
    if bytes.len() >= 30 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return parse_webp_bytes(bytes);
    }
    None
}

fn parse_png_bytes(bytes: &[u8]) -> Option<(ImageMetadata, Orientation, ImageFormat)> {
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    if width == 0 || height == 0 {
        return None;
    }
    // Scan chunks before IDAT for an optional eXIf orientation chunk.
    let mut pos = 8usize;
    let mut orientation = Orientation::NoTransforms;
    while pos + 12 <= bytes.len() {
        let chunk_len =
            u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
                as usize;
        let kind = &bytes[pos + 4..pos + 8];
        if kind == b"IDAT" || kind == b"IEND" {
            return Some((
                ImageMetadata { width, height },
                orientation,
                ImageFormat::Png,
            ));
        }
        let data_start = pos + 8;
        let next = data_start
            .checked_add(chunk_len)
            .and_then(|end| end.checked_add(4))?;
        if next > bytes.len() {
            // Chunk extends beyond probe buffer; fall back to full header reader.
            return None;
        }
        if kind == b"eXIf"
            && let Some(o) =
                Orientation::from_exif_chunk(&bytes[data_start..data_start + chunk_len])
        {
            orientation = o;
        }
        pos = next;
    }
    None
}

fn parse_bmp_bytes(bytes: &[u8]) -> Option<(ImageMetadata, Orientation, ImageFormat)> {
    let dib = u32::from_le_bytes([bytes[14], bytes[15], bytes[16], bytes[17]]);
    let (width, height) = if dib >= 40 {
        let w = i32::from_le_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]);
        let h = i32::from_le_bytes([bytes[22], bytes[23], bytes[24], bytes[25]]);
        if w <= 0 || h == 0 {
            return None;
        }
        (w as u32, h.unsigned_abs())
    } else if dib == 12 {
        let w = u32::from(u16::from_le_bytes([bytes[18], bytes[19]]));
        let h = u32::from(u16::from_le_bytes([bytes[20], bytes[21]]));
        if w == 0 || h == 0 {
            return None;
        }
        (w, h)
    } else {
        return None;
    };
    Some((
        ImageMetadata { width, height },
        Orientation::NoTransforms,
        ImageFormat::Bmp,
    ))
}

fn parse_webp_bytes(bytes: &[u8]) -> Option<(ImageMetadata, Orientation, ImageFormat)> {
    let chunk = &bytes[12..16];
    let (width, height) = match chunk {
        b"VP8 " => {
            if bytes.len() < 30 || bytes[23..26] != [0x9D, 0x01, 0x2A] {
                return None;
            }
            let w = u32::from(u16::from_le_bytes([bytes[26], bytes[27]]) & 0x3FFF);
            let h = u32::from(u16::from_le_bytes([bytes[28], bytes[29]]) & 0x3FFF);
            (w, h)
        }
        b"VP8L" => {
            if bytes.len() < 25 || bytes[20] != 0x2F {
                return None;
            }
            let bits = u32::from_le_bytes([bytes[21], bytes[22], bytes[23], bytes[24]]);
            let w = (bits & 0x3FFF) + 1;
            let h = ((bits >> 14) & 0x3FFF) + 1;
            (w, h)
        }
        b"VP8X" => {
            if bytes.len() < 30 {
                return None;
            }
            // If the EXIF flag (bit 3) is set, fall back so EXIF orientation is honored.
            if bytes[20] & 0x08 != 0 {
                return None;
            }
            let w =
                (u32::from(bytes[24]) | (u32::from(bytes[25]) << 8) | (u32::from(bytes[26]) << 16))
                    + 1;
            let h =
                (u32::from(bytes[27]) | (u32::from(bytes[28]) << 8) | (u32::from(bytes[29]) << 16))
                    + 1;
            (w, h)
        }
        _ => return None,
    };
    if width == 0 || height == 0 {
        return None;
    }
    Some((
        ImageMetadata { width, height },
        Orientation::NoTransforms,
        ImageFormat::WebP,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn parses_png_gif_bmp_webp_and_jpeg_headers() {
        let img = image::RgbaImage::new(320, 180);
        for fmt in [
            ImageFormat::Png,
            ImageFormat::Gif,
            ImageFormat::Bmp,
            ImageFormat::WebP,
        ] {
            let mut buf = Vec::new();
            img.write_to(&mut Cursor::new(&mut buf), fmt).unwrap();
            let (meta, orient, detected) =
                parse_bytes_header(&buf).unwrap_or_else(|| panic!("failed for {fmt:?}"));
            assert_eq!((meta.width, meta.height), (320, 180));
            assert_eq!(orient, Orientation::NoTransforms);
            assert_eq!(detected, fmt);
        }

        let mut jpg = Vec::new();
        image::RgbImage::new(320, 180)
            .write_to(&mut Cursor::new(&mut jpg), ImageFormat::Jpeg)
            .unwrap();
        let (meta, orient, detected) = parse_bytes_header(&jpg).unwrap();
        assert_eq!((meta.width, meta.height), (320, 180));
        assert_eq!(orient, Orientation::NoTransforms);
        assert_eq!(detected, ImageFormat::Jpeg);
    }

    #[test]
    fn parses_jpeg_with_large_app_segment_beyond_probe_buffer() {
        let mut jpg = Vec::new();
        image::RgbImage::new(400, 200)
            .write_to(&mut Cursor::new(&mut jpg), ImageFormat::Jpeg)
            .unwrap();
        // Insert an 12KB APP2 dummy segment right after SOI so SOF falls past PROBE_LEN.
        let mut app2 = vec![0xFF, 0xE2];
        let payload_len = 12_000usize;
        app2.extend_from_slice(&((payload_len + 2) as u16).to_be_bytes());
        app2.resize(app2.len() + payload_len, 0xAB);
        jpg.splice(2..2, app2);

        let path =
            std::env::temp_dir().join(format!("favum-header-large-app-{}.jpg", std::process::id()));
        std::fs::write(&path, &jpg).unwrap();
        let meta = read_file_header(&path).expect("should parse via seek path");
        let _ = std::fs::remove_file(&path);
        assert_eq!((meta.width, meta.height), (400, 200));
    }
}
