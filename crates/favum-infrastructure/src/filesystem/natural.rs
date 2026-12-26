use favum_application::browsing::FolderContents;
use std::{cmp::Ordering, path::Path};

// Preserve text order. Encode each decimal run by significant length, then
// digits, so even numbers larger than u64 compare without parsing or overflow.
pub(crate) fn natural_key(name: &str) -> Vec<u8> {
    if name.is_ascii() {
        return natural_key_bytes(name.as_bytes(), true);
    }
    let lower = name.to_lowercase();
    natural_key_bytes(lower.as_bytes(), false)
}

fn natural_key_bytes(bytes: &[u8], fold_ascii: bool) -> Vec<u8> {
    let mut key = Vec::with_capacity(bytes.len() + 8);
    let mut rest = bytes;
    while let Some((&first, tail)) = rest.split_first() {
        if !first.is_ascii_digit() {
            key.push(if fold_ascii {
                first.to_ascii_lowercase()
            } else {
                first
            });
            rest = tail;
            continue;
        }
        let end = next_ascii_digit_run(rest);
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

pub(crate) fn natural_cmp_path(a: &Path, b: &Path) -> Ordering {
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

#[cfg(test)]
pub(super) type NameOrder = (Vec<u8>, usize, std::ffi::OsString);

fn natural_key_os(name: &std::ffi::OsStr) -> Vec<u8> {
    if let Some(s) = name.to_str()
        && s.is_ascii()
    {
        return natural_key_bytes(s.as_bytes(), true);
    }
    natural_key(&name.to_string_lossy())
}

#[cfg(test)]
pub(super) fn name_order(path: &Path) -> NameOrder {
    let name = path.file_name().unwrap_or_default();
    (natural_key_os(name), name.len(), name.to_os_string())
}

fn sort_slice_by_name<T>(items: &mut [T], path_of: impl Fn(&T) -> &Path) {
    if items.len() <= 1 {
        return;
    }
    let mut order: Vec<(Vec<u8>, usize, usize)> = items
        .iter()
        .enumerate()
        .map(|(idx, item)| {
            let name = path_of(item).file_name().unwrap_or_default();
            (natural_key_os(name), name.len(), idx)
        })
        .collect();
    order.sort_by(|a, b| {
        a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)).then_with(|| {
            let na = path_of(&items[a.2]).file_name().unwrap_or_default();
            let nb = path_of(&items[b.2]).file_name().unwrap_or_default();
            na.cmp(nb)
        })
    });
    // In-place cycle permutation avoids allocating a clone of `items`.
    // `order[new_idx].2` is the old index; build inverse `dst[old_idx] = new_idx`.
    let mut dst = vec![0usize; items.len()];
    for (new_idx, &(_, _, old_idx)) in order.iter().enumerate() {
        dst[old_idx] = new_idx;
    }
    drop(order);
    for i in 0..dst.len() {
        while dst[i] != i {
            let target = dst[i];
            items.swap(i, target);
            dst.swap(i, target);
        }
    }
}

pub(super) fn sort_paths_by_name(paths: &mut [std::path::PathBuf]) {
    sort_slice_by_name(paths, |path| path);
}

pub(super) fn sort_by_name(contents: &mut FolderContents) {
    sort_slice_by_name(&mut contents.folders, |path| path);
    sort_slice_by_name(&mut contents.documents, |path| path);
    sort_slice_by_name(&mut contents.media, |path| path);
    sort_slice_by_name(&mut contents.executables, |path| path);
    sort_slice_by_name(&mut contents.images, |image| &image.path);
}
