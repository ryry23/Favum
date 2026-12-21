use image::{DynamicImage, ImageFormat, metadata::Orientation};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

fn read_u16(bytes: &[u8], offset: usize, le: bool) -> Option<u16> {
    let slice: [u8; 2] = bytes.get(offset..offset + 2)?.try_into().ok()?;
    Some(if le {
        u16::from_le_bytes(slice)
    } else {
        u16::from_be_bytes(slice)
    })
}

fn read_u32(bytes: &[u8], offset: usize, le: bool) -> Option<u32> {
    let slice: [u8; 4] = bytes.get(offset..offset + 4)?.try_into().ok()?;
    Some(if le {
        u32::from_le_bytes(slice)
    } else {
        u32::from_be_bytes(slice)
    })
}

/// Finds the first APP1 `Exif\0\0` payload inside a JPEG byte slice.
fn find_exif_tiff(jpeg: &[u8]) -> Option<&[u8]> {
    if jpeg.get(0..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut pos = 2;
    while pos + 4 <= jpeg.len() {
        if jpeg[pos] != 0xFF {
            return None;
        }
        let marker = jpeg[pos + 1];
        if marker == 0xDA || marker == 0xD9 {
            return None;
        }
        let len = usize::from(u16::from_be_bytes([jpeg[pos + 2], jpeg[pos + 3]]));
        if len < 2 || pos + 2 + len > jpeg.len() {
            return None;
        }
        if marker == 0xE1 {
            let payload = &jpeg[pos + 4..pos + 2 + len];
            if payload.starts_with(b"Exif\0\0") {
                return payload.get(6..);
            }
        }
        pos += 2 + len;
    }
    None
}

/// Finds the first APP1 `Exif\0\0` payload inside a JPEG file without reading the whole file.
fn read_exif_tiff_file(path: &Path) -> Option<Vec<u8>> {
    let mut file = File::open(path).ok()?;
    let mut soi = [0u8; 2];
    file.read_exact(&mut soi).ok()?;
    if soi != [0xFF, 0xD8] {
        return None;
    }
    let mut header = [0u8; 4];
    loop {
        if file.read_exact(&mut header).is_err() {
            return None;
        }
        if header[0] != 0xFF {
            return None;
        }
        let marker = header[1];
        if marker == 0xDA || marker == 0xD9 {
            return None;
        }
        let len = usize::from(u16::from_be_bytes([header[2], header[3]]));
        if len < 2 {
            return None;
        }
        let payload_len = len - 2;
        if marker == 0xE1 && payload_len >= 6 {
            let mut prefix = [0u8; 6];
            file.read_exact(&mut prefix).ok()?;
            if &prefix == b"Exif\0\0" {
                let mut tiff = vec![0u8; payload_len - 6];
                file.read_exact(&mut tiff).ok()?;
                return Some(tiff);
            }
            let skip = (payload_len - 6) as i64;
            if file.seek(SeekFrom::Current(skip)).is_err() {
                return None;
            }
            continue;
        }
        if file.seek(SeekFrom::Current(payload_len as i64)).is_err() {
            return None;
        }
    }
}

/// Extracts `(thumbnail_jpeg_bytes, ifd0_orientation)` from an EXIF TIFF payload.
fn extract_exif_thumb_tiff(tiff: &[u8]) -> Option<(&[u8], Orientation)> {
    let le = match tiff.get(0..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    if read_u16(tiff, 2, le)? != 42 {
        return None;
    }
    let ifd0_off = read_u32(tiff, 4, le)? as usize;
    let ifd0_count = usize::from(read_u16(tiff, ifd0_off, le)?);
    let mut orientation = Orientation::NoTransforms;
    for i in 0..ifd0_count {
        let entry = ifd0_off + 2 + i * 12;
        if read_u16(tiff, entry, le)? == 0x0112 {
            let value = read_u16(tiff, entry + 8, le)?;
            orientation = Orientation::from_exif(value as u8).unwrap_or(Orientation::NoTransforms);
            break;
        }
    }
    let ifd1_ptr = ifd0_off + 2 + ifd0_count * 12;
    let ifd1_off = read_u32(tiff, ifd1_ptr, le)? as usize;
    if ifd1_off == 0 {
        return None;
    }
    let ifd1_count = usize::from(read_u16(tiff, ifd1_off, le)?);
    let mut thumb_off = None;
    let mut thumb_len = None;
    for i in 0..ifd1_count {
        let entry = ifd1_off + 2 + i * 12;
        let tag = read_u16(tiff, entry, le)?;
        let field_type = read_u16(tiff, entry + 2, le)?;
        let value = match field_type {
            3 => u32::from(read_u16(tiff, entry + 8, le)?) as usize,
            4 => read_u32(tiff, entry + 8, le)? as usize,
            _ => continue,
        };
        match tag {
            0x0201 => thumb_off = Some(value),
            0x0202 => thumb_len = Some(value),
            _ => {}
        }
    }
    let (off, len) = (thumb_off?, thumb_len?);
    if len as u64 > super::MAX_ALLOC {
        return None;
    }
    let thumb = tiff.get(off..off.checked_add(len)?)?;
    if thumb.len() < 4 || thumb[0..2] != [0xFF, 0xD8] {
        return None;
    }
    Some((thumb, orientation))
}

fn decode_exif_thumb_bytes(
    thumb: &[u8],
    orientation: Orientation,
    edge: u32,
) -> Option<DynamicImage> {
    let mut img = image::load_from_memory_with_format(thumb, ImageFormat::Jpeg).ok()?;
    let long = img.width().max(img.height());
    if long < edge / 2 {
        return None;
    }
    img.apply_orientation(orientation);
    Some(img)
}

/// Decodes an embedded EXIF thumbnail when it is large enough for `edge`.
pub(super) fn decode_exif_thumbnail(jpeg: &[u8], edge: u32) -> Option<DynamicImage> {
    if edge > 320 {
        return None;
    }
    let tiff = find_exif_tiff(jpeg)?;
    let (thumb, orientation) = extract_exif_thumb_tiff(tiff)?;
    decode_exif_thumb_bytes(thumb, orientation, edge)
}

/// Reads only the JPEG APP1 EXIF segment and decodes its embedded thumbnail if large enough.
pub(super) fn decode_exif_thumbnail_file(path: &Path, edge: u32) -> Option<DynamicImage> {
    if edge > 320 {
        return None;
    }
    let tiff = read_exif_tiff_file(path)?;
    let (thumb, orientation) = extract_exif_thumb_tiff(&tiff)?;
    decode_exif_thumb_bytes(thumb, orientation, edge)
}
