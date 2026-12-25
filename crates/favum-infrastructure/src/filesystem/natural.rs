use favum_application::browsing::FolderContents;
use std::{borrow::Cow, cmp::Ordering, path::Path};

// Preserve text order. Encode each decimal run by significant length, then
// digits, so even numbers larger than u64 compare without parsing or overflow.
pub(crate) fn natural_key(name: &str) -> Vec<u8> {
    let lower: Cow<'_, str> = if name.is_ascii() {
        Cow::Borrowed(name)
    } else {
        Cow::Owned(name.to_lowercase())
    };
    let is_ascii = name.is_ascii();
    let mut key = Vec::with_capacity(lower.len());
    let mut rest = lower.as_bytes();
    while let Some((&first, tail)) = rest.split_first() {
        if !first.is_ascii_digit() {
            key.push(if is_ascii {
                first.to_ascii_lowercase()
            } else {
                first
            });
            rest = tail;
            continue;
        }
        let end = rest
            .iter()
            .position(|b| !b.is_ascii_digit())
            .unwrap_or(rest.len());
        let run = &rest[..end];
        let zeros = run.iter().take_while(|&&b| b == b'0').count();
        let digits = &run[zeros..];
        key.push(b'0');
        key.extend_from_slice(&digits.len().to_be_bytes());
        key.extend_from_slice(digits);
        rest = &rest[end..];
    }
    key
}

fn next_ascii_digit_run(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|b| !b.is_ascii_digit())
        .unwrap_or(bytes.len())
}

fn cmp_ascii_natural(a: &[u8], b: &[u8]) -> Ordering {
    let (mut ra, mut rb) = (a, b);
    loop {
        match (ra.first().copied(), rb.first().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(ba), Some(bb)) if ba.is_ascii_digit() && bb.is_ascii_digit() => {
                let ea = next_ascii_digit_run(ra);
                let eb = next_ascii_digit_run(rb);
                let za = ra[..ea].iter().take_while(|&&x| x == b'0').count();
                let zb = rb[..eb].iter().take_while(|&&x| x == b'0').count();
                let da = &ra[za..ea];
                let db = &rb[zb..eb];
                match da.len().cmp(&db.len()).then_with(|| da.cmp(db)) {
                    Ordering::Equal => {
                        ra = &ra[ea..];
                        rb = &rb[eb..];
                    }
                    ord => return ord,
                }
            }
            (Some(ba), Some(bb)) => {
                let ka = if ba.is_ascii_digit() {
                    b'0'
                } else {
                    ba.to_ascii_lowercase()
                };
                let kb = if bb.is_ascii_digit() {
                    b'0'
                } else {
                    bb.to_ascii_lowercase()
                };
                match ka.cmp(&kb) {
                    Ordering::Equal => {
                        ra = &ra[1..];
                        rb = &rb[1..];
                    }
                    ord => return ord,
                }
            }
        }
    }
}

pub(super) fn natural_cmp_path(a: &Path, b: &Path) -> Ordering {
    let na = a.file_name().unwrap_or_default();
    let nb = b.file_name().unwrap_or_default();
    if let (Some(sa), Some(sb)) = (na.to_str(), nb.to_str())
        && sa.is_ascii()
        && sb.is_ascii()
    {
        return cmp_ascii_natural(sa.as_bytes(), sb.as_bytes())
            .then_with(|| na.len().cmp(&nb.len()))
            .then_with(|| na.cmp(nb));
    }
    natural_key(&na.to_string_lossy())
        .cmp(&natural_key(&nb.to_string_lossy()))
        .then_with(|| na.len().cmp(&nb.len()))
        .then_with(|| na.cmp(nb))
}

pub(super) type NameOrder = (Vec<u8>, usize, std::ffi::OsString);

pub(super) fn name_order(path: &Path) -> NameOrder {
    let name = path.file_name().unwrap_or_default();
    (
        natural_key(&name.to_string_lossy()),
        name.len(),
        name.to_os_string(),
    )
}

pub(super) fn sort_by_name(contents: &mut FolderContents) {
    contents.folders.sort_by_cached_key(|path| name_order(path));
    contents
        .documents
        .sort_by_cached_key(|path| name_order(path));
    contents.media.sort_by_cached_key(|path| name_order(path));
    contents
        .executables
        .sort_by_cached_key(|path| name_order(path));
    contents
        .images
        .sort_by_cached_key(|image| name_order(&image.path));
}
