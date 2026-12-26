use image::{DynamicImage, ImageFormat, ImageReader, Limits, metadata::Orientation};
use std::{
    fs::File,
    io::{Cursor, Read, Seek, SeekFrom},
    path::Path,
};

fn read_u16(bytes: &[u8], offset: usize, le: bool) -> Option<u16> {
    let end = offset.checked_add(2)?;
    let slice: [u8; 2] = bytes.get(offset..end)?.try_into().ok()?;
    Some(if le {
        u16::from_le_bytes(slice)
    } else {
        u16::from_be_bytes(slice)
    })
}

fn read_u32(bytes: &[u8], offset: usize, le: bool) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let slice: [u8; 4] = bytes.get(offset..end)?.try_into().ok()?;
    Some(if le {
        u32::from_le_bytes(slice)
    } else {
        u32::from_be_bytes(slice)
    })
}

type ExifProbe<T> = (T, Option<(u32, u32)>);

fn is_sof_marker(marker: u8) -> bool {
    matches!(
        marker,
        0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
    )
}

/// Finds the first APP1 `Exif\0\0` payload and main SOF dimensions inside a JPEG byte slice.
fn find_exif_tiff(jpeg: &[u8]) -> Option<ExifProbe<&[u8]>> {
    if jpeg.get(0..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut pos = 2;
    let mut tiff: Option<&[u8]> = None;
    let mut dims: Option<(u32, u32)> = None;
    while pos + 4 <= jpeg.len() {
        if jpeg[pos] != 0xFF {
            break;
        }
        let marker = jpeg[pos + 1];
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        let len = usize::from(u16::from_be_bytes([jpeg[pos + 2], jpeg[pos + 3]]));
        if len < 2 || pos + 2 + len > jpeg.len() {
            break;
        }
        let payload = &jpeg[pos + 4..pos + 2 + len];
        if marker == 0xE1 && tiff.is_none() && payload.starts_with(b"Exif\0\0") {
            tiff = payload.get(6..);
        } else if is_sof_marker(marker) && dims.is_none() && payload.len() >= 5 {
            let height = u32::from(u16::from_be_bytes([payload[1], payload[2]]));
            let width = u32::from(u16::from_be_bytes([payload[3], payload[4]]));
            if width > 0 && height > 0 {
                dims = Some((width, height));
            }
        }
        if tiff.is_some() && dims.is_some() {
            break;
        }
        pos += 2 + len;
    }
    Some((tiff?, dims))
}

/// Finds the first APP1 `Exif\0\0` payload and main SOF dimensions inside a JPEG file
/// without reading the whole file.
fn read_exif_tiff_file(path: &Path) -> Option<ExifProbe<Vec<u8>>> {
    let mut file = std::io::BufReader::with_capacity(8192, File::open(path).ok()?);
    let mut soi = [0u8; 2];
    file.read_exact(&mut soi).ok()?;
    if soi != [0xFF, 0xD8] {
        return None;
    }
    let mut header = [0u8; 4];
    let mut tiff: Option<Vec<u8>> = None;
    let mut dims: Option<(u32, u32)> = None;
    loop {
        if file.read_exact(&mut header).is_err() {
            break;
        }
        if header[0] != 0xFF {
            break;
        }
        let marker = header[1];
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        let len = usize::from(u16::from_be_bytes([header[2], header[3]]));
        if len < 2 {
            break;
        }
        let payload_len = len - 2;
        if marker == 0xE1 && tiff.is_none() && payload_len >= 6 {
            let mut prefix = [0u8; 6];
            if file.read_exact(&mut prefix).is_err() {
                break;
            }
            if &prefix == b"Exif\0\0" {
                let mut buf = vec![0u8; payload_len - 6];
                if file.read_exact(&mut buf).is_err() {
                    break;
                }
                tiff = Some(buf);
            } else {
                let skip = (payload_len - 6) as i64;
                if file.seek(SeekFrom::Current(skip)).is_err() {
                    break;
                }
            }
        } else if is_sof_marker(marker) && dims.is_none() && payload_len >= 5 {
            let mut sof = [0u8; 5];
            if file.read_exact(&mut sof).is_err() {
                break;
            }
            let height = u32::from(u16::from_be_bytes([sof[1], sof[2]]));
            let width = u32::from(u16::from_be_bytes([sof[3], sof[4]]));
            if width > 0 && height > 0 {
                dims = Some((width, height));
            }
            let rem = (payload_len - 5) as i64;
            if rem > 0 && file.seek(SeekFrom::Current(rem)).is_err() {
                break;
            }
        } else if file.seek(SeekFrom::Current(payload_len as i64)).is_err() {
            break;
        }
        if tiff.is_some() && dims.is_some() {
            break;
        }
    }
    Some((tiff?, dims))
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
        let entry = ifd0_off.checked_add(2)?.checked_add(i.checked_mul(12)?)?;
        if read_u16(tiff, entry, le)? == 0x0112 {
            let field_type = read_u16(tiff, entry.checked_add(2)?, le)?;
            let field_count = read_u32(tiff, entry.checked_add(4)?, le)?;
            if field_type == 3 && field_count == 1 {
                let value = read_u16(tiff, entry.checked_add(8)?, le)?;
                orientation = u8::try_from(value)
                    .ok()
                    .and_then(Orientation::from_exif)
                    .unwrap_or(Orientation::NoTransforms);
            }
            break;
        }
    }
    let ifd1_ptr = ifd0_off
        .checked_add(2)?
        .checked_add(ifd0_count.checked_mul(12)?)?;
    let ifd1_off = read_u32(tiff, ifd1_ptr, le)? as usize;
    if ifd1_off == 0 {
        return None;
    }
    let ifd1_count = usize::from(read_u16(tiff, ifd1_off, le)?);
    let mut thumb_off = None;
    let mut thumb_len = None;
    for i in 0..ifd1_count {
        let entry = ifd1_off.checked_add(2)?.checked_add(i.checked_mul(12)?)?;
        let tag = read_u16(tiff, entry, le)?;
        let field_type = read_u16(tiff, entry.checked_add(2)?, le)?;
        let value = match field_type {
            3 => u32::from(read_u16(tiff, entry.checked_add(8)?, le)?) as usize,
            4 => read_u32(tiff, entry.checked_add(8)?, le)? as usize,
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

fn aspect_matches(main_w: u32, main_h: u32, thumb_w: u32, thumb_h: u32) -> bool {
    let lhs = u64::from(main_w).saturating_mul(u64::from(thumb_h));
    let rhs = u64::from(main_h).saturating_mul(u64::from(thumb_w));
    let (hi, lo) = if lhs >= rhs { (lhs, rhs) } else { (rhs, lhs) };
    lo > 0 && hi.saturating_mul(10) <= lo.saturating_mul(11)
}

fn decode_exif_thumb_bytes(
    thumb: &[u8],
    orientation: Orientation,
    main_dims: Option<(u32, u32)>,
    edge: u32,
) -> Option<DynamicImage> {
    let mut limits = Limits::default();
    limits.max_alloc = Some(super::MAX_ALLOC);
    limits.max_image_width = Some(super::MAX_SIDE);
    limits.max_image_height = Some(super::MAX_SIDE);
    let mut reader = ImageReader::with_format(Cursor::new(thumb), ImageFormat::Jpeg);
    reader.limits(limits);
    let mut img = reader.decode().ok()?;
    let long = img.width().max(img.height());
    if long < edge / 2 {
        return None;
    }
    if let Some((mw, mh)) = main_dims
        && !aspect_matches(mw, mh, img.width(), img.height())
    {
        return None;
    }
    img.apply_orientation(orientation);
    Some(img)
}

/// Decodes an embedded EXIF thumbnail when it is large enough for `edge` and matches aspect ratio.
pub(super) fn decode_exif_thumbnail(jpeg: &[u8], edge: u32) -> Option<DynamicImage> {
    if edge > 320 {
        return None;
    }
    let (tiff, main_dims) = find_exif_tiff(jpeg)?;
    let (thumb, orientation) = extract_exif_thumb_tiff(tiff)?;
    decode_exif_thumb_bytes(thumb, orientation, main_dims, edge)
}

/// Reads only the JPEG APP1 EXIF segment and SOF header and decodes its embedded thumbnail if valid.
pub(super) fn decode_exif_thumbnail_file(path: &Path, edge: u32) -> Option<DynamicImage> {
    if edge > 320 {
        return None;
    }
    let (tiff, main_dims) = read_exif_tiff_file(path)?;
    let (thumb, orientation) = extract_exif_thumb_tiff(&tiff)?;
    decode_exif_thumb_bytes(thumb, orientation, main_dims, edge)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_helpers_handle_offset_overflow() {
        assert_eq!(read_u16(&[1, 2], usize::MAX, true), None);
        assert_eq!(read_u32(&[1, 2, 3, 4], usize::MAX - 1, true), None);
    }

    #[test]
    fn orientation_tag_ignores_non_short_field() {
        let mut tiff = Vec::new();
        // Big-endian TIFF header with IFD0 at 8
        tiff.extend_from_slice(b"MM");
        tiff.extend_from_slice(&42u16.to_be_bytes());
        tiff.extend_from_slice(&8u32.to_be_bytes());
        // IFD0: 1 entry (0x0112 as LONG instead of SHORT)
        tiff.extend_from_slice(&1u16.to_be_bytes());
        tiff.extend_from_slice(&0x0112u16.to_be_bytes());
        tiff.extend_from_slice(&4u16.to_be_bytes());
        tiff.extend_from_slice(&1u32.to_be_bytes());
        tiff.extend_from_slice(&6u32.to_be_bytes());
        // IFD1 offset = 26
        tiff.extend_from_slice(&26u32.to_be_bytes());
        // IFD1: 2 entries (thumb offset and length)
        tiff.extend_from_slice(&2u16.to_be_bytes());
        tiff.extend_from_slice(&0x0201u16.to_be_bytes());
        tiff.extend_from_slice(&4u16.to_be_bytes());
        tiff.extend_from_slice(&1u32.to_be_bytes());
        tiff.extend_from_slice(&56u32.to_be_bytes());
        tiff.extend_from_slice(&0x0202u16.to_be_bytes());
        tiff.extend_from_slice(&4u16.to_be_bytes());
        tiff.extend_from_slice(&1u32.to_be_bytes());
        tiff.extend_from_slice(&4u32.to_be_bytes());
        tiff.extend_from_slice(&0u32.to_be_bytes());
        tiff.extend_from_slice(&[0xFF, 0xD8, 0xFF, 0xD9]);
        let (_, orientation) = extract_exif_thumb_tiff(&tiff).expect("thumb extracted");
        assert_eq!(orientation, Orientation::NoTransforms);
    }

    #[test]
    fn orientation_tag_rejects_values_above_u8() {
        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"MM");
        tiff.extend_from_slice(&42u16.to_be_bytes());
        tiff.extend_from_slice(&8u32.to_be_bytes());
        // IFD0: 1 entry (0x0112 as SHORT with value 0x0106, whose low byte is 6 = Rotate90)
        tiff.extend_from_slice(&1u16.to_be_bytes());
        tiff.extend_from_slice(&0x0112u16.to_be_bytes());
        tiff.extend_from_slice(&3u16.to_be_bytes());
        tiff.extend_from_slice(&1u32.to_be_bytes());
        tiff.extend_from_slice(&0x0106u16.to_be_bytes());
        tiff.extend_from_slice(&0u16.to_be_bytes());
        // IFD1 offset = 26
        tiff.extend_from_slice(&26u32.to_be_bytes());
        tiff.extend_from_slice(&2u16.to_be_bytes());
        tiff.extend_from_slice(&0x0201u16.to_be_bytes());
        tiff.extend_from_slice(&4u16.to_be_bytes());
        tiff.extend_from_slice(&1u32.to_be_bytes());
        tiff.extend_from_slice(&56u32.to_be_bytes());
        tiff.extend_from_slice(&0x0202u16.to_be_bytes());
        tiff.extend_from_slice(&4u16.to_be_bytes());
        tiff.extend_from_slice(&1u32.to_be_bytes());
        tiff.extend_from_slice(&4u32.to_be_bytes());
        tiff.extend_from_slice(&0u32.to_be_bytes());
        tiff.extend_from_slice(&[0xFF, 0xD8, 0xFF, 0xD9]);
        let (_, orientation) = extract_exif_thumb_tiff(&tiff).expect("thumb extracted");
        assert_eq!(orientation, Orientation::NoTransforms);
    }

    #[test]
    fn decode_exif_thumb_rejects_oversized_dimensions() {
        // Minimal grayscale baseline JPEG SOF0 header claiming 32769 x 1 (exceeds MAX_SIDE).
        let mut jpeg = vec![0xFF, 0xD8];
        // SOF0 marker with 1 component
        jpeg.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x0B, 0x08]);
        jpeg.extend_from_slice(&1u16.to_be_bytes());
        jpeg.extend_from_slice(&32769u16.to_be_bytes());
        jpeg.extend_from_slice(&[0x01, 0x01, 0x11, 0x00]);
        jpeg.extend_from_slice(&[0xFF, 0xD9]);
        assert!(decode_exif_thumb_bytes(&jpeg, Orientation::NoTransforms, None, 256).is_none());
    }

    #[test]
    fn aspect_matches_rejects_letterboxed_thumbnail() {
        assert!(aspect_matches(3840, 2160, 320, 180));
        assert!(aspect_matches(4000, 3000, 160, 120));
        assert!(!aspect_matches(3840, 2160, 160, 120));
        assert!(!aspect_matches(3000, 2000, 160, 120));
    }
}
