use std::{fs, path::Path};

const RAW_EXTENSIONS: &[&str] = &["cr2", "nef", "arw", "dng", "orf", "pef", "srw"];

const TAG_STRIP_OFFSETS: u16 = 0x0111;
const TAG_ORIENTATION: u16 = 0x0112;
const TAG_STRIP_BYTE_COUNTS: u16 = 0x0117;
const TAG_SUB_IFDS: u16 = 0x014A;
const TAG_JPEG_INTERCHANGE_FORMAT: u16 = 0x0201;
const TAG_JPEG_INTERCHANGE_FORMAT_LEN: u16 = 0x0202;

pub(super) struct Preview<'a> {
    pub bytes: &'a [u8],
    #[cfg(test)]
    pub orientation: Option<u16>,
}

pub(super) fn is_raw(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            RAW_EXTENSIONS
                .iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(ext))
        })
}

pub(super) fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    let data = fs::read(path).map_err(|e| e.to_string())?;
    let preview = extract_jpeg(&data).ok_or("RAW 埋め込みプレビューが見つかりません")?;
    Ok(preview.bytes.to_vec())
}

pub(super) fn extract_jpeg(data: &[u8]) -> Option<Preview<'_>> {
    if data.len() < 8 {
        return None;
    }
    let little = match &data[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let magic = read_u16(data, 2, little)?;
    if magic != 42 {
        return None;
    }
    let ifd0_offset = read_u32(data, 4, little)? as usize;

    let mut visited = Vec::new();
    let mut queue = vec![ifd0_offset];
    #[cfg(test)]
    let mut orientation = None;
    let mut best: Option<&[u8]> = None;

    while let Some(offset) = queue.pop() {
        if visited.len() >= 16 || visited.contains(&offset) {
            continue;
        }
        visited.push(offset);
        let Some(ifd) = parse_ifd(data, offset, little) else {
            continue;
        };
        #[cfg(test)]
        if orientation.is_none() {
            orientation = ifd.orientation;
        }
        for (start, len) in ifd.candidates {
            if let Some(slice) = slice_jpeg(data, start, len)
                && best.is_none_or(|prev| slice.len() > prev.len())
            {
                best = Some(slice);
            }
        }
        for sub in ifd.sub_ifds {
            queue.push(sub);
        }
        if let Some(next) = ifd.next_ifd {
            queue.push(next);
        }
    }

    best.map(|bytes| Preview {
        bytes,
        #[cfg(test)]
        orientation,
    })
}

struct ParsedIfd {
    #[cfg(test)]
    orientation: Option<u16>,
    candidates: Vec<(usize, usize)>,
    sub_ifds: Vec<usize>,
    next_ifd: Option<usize>,
}

fn parse_ifd(data: &[u8], offset: usize, little: bool) -> Option<ParsedIfd> {
    let count = read_u16(data, offset, little)? as usize;
    let entries_start = offset.checked_add(2)?;
    let entries_end = entries_start.checked_add(count.checked_mul(12)?)?;
    if entries_end > data.len() {
        return None;
    }

    #[cfg(test)]
    let mut orientation = None;
    let mut strip_offsets = None;
    let mut strip_counts = None;
    let mut jpeg_offset = None;
    let mut jpeg_len = None;
    let mut sub_ifds = Vec::new();

    for i in 0..count {
        let entry = entries_start + i * 12;
        let tag = read_u16(data, entry, little)?;
        let field_type = read_u16(data, entry + 2, little)?;
        let field_count = read_u32(data, entry + 4, little)? as usize;
        let value_offset = entry + 8;

        match tag {
            TAG_ORIENTATION if field_count == 1 => {
                #[cfg(test)]
                {
                    orientation = read_scalar_u16(data, value_offset, field_type, little);
                }
            }
            TAG_STRIP_OFFSETS if field_count == 1 => {
                strip_offsets = read_scalar_u32(data, value_offset, field_type, little);
            }
            TAG_STRIP_BYTE_COUNTS if field_count == 1 => {
                strip_counts = read_scalar_u32(data, value_offset, field_type, little);
            }
            TAG_JPEG_INTERCHANGE_FORMAT if field_count == 1 => {
                jpeg_offset = read_scalar_u32(data, value_offset, field_type, little);
            }
            TAG_JPEG_INTERCHANGE_FORMAT_LEN if field_count == 1 => {
                jpeg_len = read_scalar_u32(data, value_offset, field_type, little);
            }
            TAG_SUB_IFDS if field_type == 4 && field_count > 0 => {
                if field_count == 1 {
                    if let Some(sub) = read_u32(data, value_offset, little) {
                        sub_ifds.push(sub as usize);
                    }
                } else if let Some(list_offset) = read_u32(data, value_offset, little) {
                    let base = list_offset as usize;
                    for j in 0..field_count.min(8) {
                        if let Some(sub) = read_u32(data, base.saturating_add(j * 4), little) {
                            sub_ifds.push(sub as usize);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    let mut candidates = Vec::new();
    if let (Some(off), Some(len)) = (strip_offsets, strip_counts) {
        candidates.push((off as usize, len as usize));
    }
    if let (Some(off), Some(len)) = (jpeg_offset, jpeg_len) {
        candidates.push((off as usize, len as usize));
    }

    let next_ifd = read_u32(data, entries_end, little)
        .filter(|&v| v != 0)
        .map(|v| v as usize);

    Some(ParsedIfd {
        #[cfg(test)]
        orientation,
        candidates,
        sub_ifds,
        next_ifd,
    })
}

fn slice_jpeg(data: &[u8], start: usize, len: usize) -> Option<&[u8]> {
    let end = start.checked_add(len)?;
    if len < 4 || end > data.len() {
        return None;
    }
    let slice = &data[start..end];
    if slice.starts_with(&[0xFF, 0xD8]) {
        Some(slice)
    } else {
        None
    }
}

#[cfg(test)]
fn read_scalar_u16(data: &[u8], offset: usize, field_type: u16, little: bool) -> Option<u16> {
    match field_type {
        3 => read_u16(data, offset, little),
        4 => read_u32(data, offset, little).and_then(|v| u16::try_from(v).ok()),
        _ => None,
    }
}

fn read_scalar_u32(data: &[u8], offset: usize, field_type: u16, little: bool) -> Option<u32> {
    match field_type {
        3 => read_u16(data, offset, little).map(u32::from),
        4 => read_u32(data, offset, little),
        _ => None,
    }
}

fn read_u16(data: &[u8], offset: usize, little: bool) -> Option<u16> {
    let bytes: [u8; 2] = data.get(offset..offset.checked_add(2)?)?.try_into().ok()?;
    Some(if little {
        u16::from_le_bytes(bytes)
    } else {
        u16::from_be_bytes(bytes)
    })
}

fn read_u32(data: &[u8], offset: usize, little: bool) -> Option<u32> {
    let bytes: [u8; 4] = data.get(offset..offset.checked_add(4)?)?.try_into().ok()?;
    Some(if little {
        u32::from_le_bytes(bytes)
    } else {
        u32::from_be_bytes(bytes)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_tiff_with_jpeg(little: bool, jpeg: &[u8], use_interchange: bool) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(if little { b"II" } else { b"MM" });
        let push_u16 = |b: &mut Vec<u8>, v: u16| {
            b.extend_from_slice(&if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            });
        };
        let push_u32 = |b: &mut Vec<u8>, v: u32| {
            b.extend_from_slice(&if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            });
        };

        push_u16(&mut buf, 42);
        push_u32(&mut buf, 8); // IFD0 offset

        let jpeg_offset = 8 + 2 + 3 * 12 + 4;
        push_u16(&mut buf, 3); // 3 entries

        // Entry 1: Orientation = 6
        push_u16(&mut buf, TAG_ORIENTATION);
        push_u16(&mut buf, 3);
        push_u32(&mut buf, 1);
        push_u16(&mut buf, 6);
        push_u16(&mut buf, 0);

        let (off_tag, len_tag) = if use_interchange {
            (TAG_JPEG_INTERCHANGE_FORMAT, TAG_JPEG_INTERCHANGE_FORMAT_LEN)
        } else {
            (TAG_STRIP_OFFSETS, TAG_STRIP_BYTE_COUNTS)
        };

        // Entry 2: Offset
        push_u16(&mut buf, off_tag);
        push_u16(&mut buf, 4);
        push_u32(&mut buf, 1);
        push_u32(&mut buf, jpeg_offset as u32);

        // Entry 3: Length
        push_u16(&mut buf, len_tag);
        push_u16(&mut buf, 4);
        push_u32(&mut buf, 1);
        push_u32(&mut buf, jpeg.len() as u32);

        push_u32(&mut buf, 0); // next IFD
        buf.extend_from_slice(jpeg);
        buf
    }

    #[test]
    fn extracts_jpeg_from_little_endian_strip() {
        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0xFF, 0xD9];
        let tiff = fake_tiff_with_jpeg(true, &jpeg, false);
        let preview = extract_jpeg(&tiff).unwrap();
        assert_eq!(preview.bytes, &jpeg);
        assert_eq!(preview.orientation, Some(6));
    }

    #[test]
    fn extracts_jpeg_from_big_endian_interchange() {
        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 0x01, 0x02, 0xFF, 0xD9];
        let tiff = fake_tiff_with_jpeg(false, &jpeg, true);
        let preview = extract_jpeg(&tiff).unwrap();
        assert_eq!(preview.bytes, &jpeg);
        assert_eq!(preview.orientation, Some(6));
    }

    #[test]
    fn rejects_non_tiff_input() {
        assert!(extract_jpeg(b"not a tiff file").is_none());
    }
}
