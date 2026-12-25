use favum_application::browsing::FolderContents;
use std::path::Path;

// Preserve text order. Encode each decimal run by significant length, then
// digits, so even numbers larger than u64 compare without parsing or overflow.
pub(crate) fn natural_key(name: &str) -> Vec<u8> {
    let lower = name.to_lowercase();
    let mut key = Vec::with_capacity(lower.len());
    let mut rest = lower.as_bytes();
    while let Some((&first, tail)) = rest.split_first() {
        if !first.is_ascii_digit() {
            key.push(first);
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
