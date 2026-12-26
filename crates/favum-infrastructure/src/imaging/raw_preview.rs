use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

const RAW_EXTENSIONS: &[&str] = &["cr2", "nef", "arw", "dng", "orf", "pef", "srw"];

const TAG_STRIP_OFFSETS: u16 = 0x0111;
const TAG_ORIENTATION: u16 = 0x0112;
const TAG_STRIP_BYTE_COUNTS: u16 = 0x0117;
const TAG_SUB_IFDS: u16 = 0x014A;
const TAG_JPEG_INTERCHANGE_FORMAT: u16 = 0x0201;
const TAG_JPEG_INTERCHANGE_FORMAT_LEN: u16 = 0x0202;

#[cfg(test)]
pub(super) struct Preview<'a> {
    pub bytes: &'a [u8],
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

const MAX_RAW_BYTES: u64 = 256 * 1024 * 1024;
const MAX_IFD_VISITS: usize = 16;
const MAX_SUB_IFDS: usize = 8;
const MAX_IFD_ENTRIES: usize = 512;

pub(super) fn read_file(path: &Path) -> Result<(Vec<u8>, Option<u16>), String> {
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let len = file.metadata().map_err(|e| e.to_string())?.len();
    if len > MAX_RAW_BYTES {
        return Err("RAW file is too large".into());
    }
    let ((start, jpeg_len), orientation) =
        find_jpeg_range(&mut file, len).ok_or("RAW embedded preview not found")?;
    let size = usize::try_from(jpeg_len).map_err(|_| "RAW preview is too large")?;
    let mut bytes = Vec::with_capacity(size);
    file.seek(SeekFrom::Start(start))
        .map_err(|e| e.to_string())?;
    file.take(jpeg_len)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() != size || !bytes.starts_with(&[0xFF, 0xD8]) {
        return Err("RAW embedded preview not found".into());
    }
    Ok((bytes, orientation))
}

#[cfg(test)]
pub(super) fn extract_jpeg(data: &[u8]) -> Option<Preview<'_>> {
    let mut cursor = std::io::Cursor::new(data);
    let ((start, len), orientation) = find_jpeg_range(&mut cursor, data.len() as u64)?;
    let start = usize::try_from(start).ok()?;
    let end = start.checked_add(usize::try_from(len).ok()?)?;
    Some(Preview {
        bytes: data.get(start..end)?,
        orientation,
    })
}

fn find_jpeg_range<R: Read + Seek>(
    reader: &mut R,
    file_len: u64,
) -> Option<((u64, u64), Option<u16>)> {
    if file_len < 8 {
        return None;
    }
    let mut header = [0u8; 8];
    reader.seek(SeekFrom::Start(0)).ok()?;
    reader.read_exact(&mut header).ok()?;
    let little = match &header[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let magic = read_u16(&header, 2, little)?;
    if magic != 42 {
        return None;
    }
    let ifd0_offset = u64::from(read_u32(&header, 4, little)?);

    let mut visited = [0u64; MAX_IFD_VISITS];
    let mut visited_len = 0usize;
    let mut queue = [0u64; MAX_IFD_VISITS * 2];
    let mut queue_len = 1usize;
    queue[0] = ifd0_offset;

    let mut orientation = None;
    let mut best: Option<(u64, u64)> = None;

    while queue_len > 0 {
        queue_len -= 1;
        let offset = queue[queue_len];
        if visited_len >= MAX_IFD_VISITS || visited[..visited_len].contains(&offset) {
            continue;
        }
        visited[visited_len] = offset;
        visited_len += 1;

        let Some(ifd) = parse_ifd(reader, file_len, offset, little) else {
            continue;
        };
        if orientation.is_none() {
            orientation = ifd.orientation;
        }
        for (start, len) in ifd.candidates.into_iter().flatten() {
            if is_jpeg_range(reader, file_len, start, len)
                && best.is_none_or(|(_, prev_len)| len > prev_len)
            {
                best = Some((start, len));
            }
        }
        for &sub in &ifd.sub_ifds[..ifd.sub_len] {
            if queue_len < queue.len() {
                queue[queue_len] = sub;
                queue_len += 1;
            }
        }
        if let Some(next) = ifd.next_ifd
            && queue_len < queue.len()
        {
            queue[queue_len] = next;
            queue_len += 1;
        }
    }

    best.map(|range| (range, orientation))
}

struct ParsedIfd {
    orientation: Option<u16>,
    candidates: [Option<(u64, u64)>; 2],
    sub_ifds: [u64; MAX_SUB_IFDS],
    sub_len: usize,
    next_ifd: Option<u64>,
}

fn parse_ifd<R: Read + Seek>(
    reader: &mut R,
    file_len: u64,
    offset: u64,
    little: bool,
) -> Option<ParsedIfd> {
    let entries_start = offset.checked_add(2)?;
    if entries_start > file_len {
        return None;
    }
    reader.seek(SeekFrom::Start(offset)).ok()?;
    let mut count_buf = [0u8; 2];
    reader.read_exact(&mut count_buf).ok()?;
    let count = read_u16(&count_buf, 0, little)? as usize;
    if count > MAX_IFD_ENTRIES {
        return None;
    }
    let table_bytes = count.checked_mul(12)?;
    let entries_end = entries_start.checked_add(table_bytes as u64)?;
    let next_end = entries_end.checked_add(4)?;
    if next_end > file_len {
        return None;
    }
    let mut table = vec![0u8; table_bytes + 4];
    reader.read_exact(&mut table).ok()?;

    let mut orientation = None;
    let mut strip_offsets = None;
    let mut strip_counts = None;
    let mut jpeg_offset = None;
    let mut jpeg_len = None;
    let mut sub_ifds = [0u64; MAX_SUB_IFDS];
    let mut sub_len = 0usize;

    for i in 0..count {
        let entry = i * 12;
        let tag = read_u16(&table, entry, little)?;
        let field_type = read_u16(&table, entry + 2, little)?;
        let field_count = read_u32(&table, entry + 4, little)? as usize;
        let value_offset = entry + 8;

        match tag {
            TAG_ORIENTATION if field_count == 1 => {
                orientation = read_scalar_u16(&table, value_offset, field_type, little);
            }
            TAG_STRIP_OFFSETS if field_count == 1 => {
                strip_offsets = read_scalar_u32(&table, value_offset, field_type, little);
            }
            TAG_STRIP_BYTE_COUNTS if field_count == 1 => {
                strip_counts = read_scalar_u32(&table, value_offset, field_type, little);
            }
            TAG_JPEG_INTERCHANGE_FORMAT if field_count == 1 => {
                jpeg_offset = read_scalar_u32(&table, value_offset, field_type, little);
            }
            TAG_JPEG_INTERCHANGE_FORMAT_LEN if field_count == 1 => {
                jpeg_len = read_scalar_u32(&table, value_offset, field_type, little);
            }
            TAG_SUB_IFDS if field_type == 4 && field_count > 0 => {
                if field_count == 1 {
                    if let Some(sub) = read_u32(&table, value_offset, little)
                        && sub_len < MAX_SUB_IFDS
                    {
                        sub_ifds[sub_len] = u64::from(sub);
                        sub_len += 1;
                    }
                } else if let Some(list_offset) = read_u32(&table, value_offset, little) {
                    let take_count = field_count.min(MAX_SUB_IFDS);
                    let list_start = u64::from(list_offset);
                    if let Some(list_end) = list_start.checked_add((take_count * 4) as u64)
                        && list_end <= file_len
                        && reader.seek(SeekFrom::Start(list_start)).is_ok()
                    {
                        let mut list_buf = [0u8; MAX_SUB_IFDS * 4];
                        let buf = &mut list_buf[..take_count * 4];
                        if reader.read_exact(buf).is_ok() {
                            for j in 0..take_count {
                                if let Some(sub) = read_u32(buf, j * 4, little)
                                    && sub_len < MAX_SUB_IFDS
                                {
                                    sub_ifds[sub_len] = u64::from(sub);
                                    sub_len += 1;
                                }
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    let mut candidates = [None; 2];
    if let (Some(off), Some(len)) = (strip_offsets, strip_counts) {
        candidates[0] = Some((u64::from(off), u64::from(len)));
    }
    if let (Some(off), Some(len)) = (jpeg_offset, jpeg_len) {
        candidates[1] = Some((u64::from(off), u64::from(len)));
    }

    let next_ifd = read_u32(&table, table_bytes, little)
        .filter(|&v| v != 0)
        .map(u64::from);

    Some(ParsedIfd {
        orientation,
        candidates,
        sub_ifds,
        sub_len,
        next_ifd,
    })
}

fn is_jpeg_range<R: Read + Seek>(reader: &mut R, file_len: u64, start: u64, len: u64) -> bool {
    let Some(end) = start.checked_add(len) else {
        return false;
    };
    if len < 4 || end > file_len {
        return false;
    }
    let mut soi = [0u8; 2];
    reader.seek(SeekFrom::Start(start)).is_ok()
        && reader.read_exact(&mut soi).is_ok()
        && soi == [0xFF, 0xD8]
}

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
