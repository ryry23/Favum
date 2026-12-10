use super::imaging::decode;
use crate::application::loading::DecodedImage;
use std::{
    hash::{Hash, Hasher},
    path::Path,
};

pub(super) fn load(path: &Path, edge: u32, cache: &Path) -> Result<DecodedImage, String> {
    if edge != 256 {
        return decode(path, edge);
    }
    let metadata = std::fs::metadata(path).map_err(|e| e.to_string())?;
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    (
        "thumbnail-v1",
        path,
        metadata.len(),
        metadata.modified().map_err(|e| e.to_string())?,
    )
        .hash(&mut hash);
    let target = cache.join(format!("{:016x}.png", hash.finish()));
    if let Ok(image) = decode(&target, edge) {
        return Ok(image);
    }
    let image = decode(path, edge)?;
    if std::fs::create_dir_all(cache).is_ok() {
        let _ = image::save_buffer(
            &target,
            &image.rgba,
            image.size[0] as u32,
            image.size[1] as u32,
            image::ColorType::Rgba8,
        );
        static WRITES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        if WRITES
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            .is_multiple_of(32)
        {
            trim(cache);
        }
    }
    Ok(image)
}
fn trim(path: &Path) {
    let Ok(entries) = std::fs::read_dir(path) else {
        return;
    };
    let mut entries: Vec<_> = entries
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((m.modified().ok()?, m.len(), e.path()))
        })
        .collect();
    let mut bytes: u64 = entries.iter().map(|e| e.1).sum();
    if bytes <= 128 * 1024 * 1024 && entries.len() <= 2048 {
        return;
    }
    entries.sort_by_key(|e| e.0);
    let mut count = entries.len();
    for (_, size, file) in entries {
        if bytes <= 96 * 1024 * 1024 && count <= 1536 {
            break;
        }
        if std::fs::remove_file(file).is_ok() {
            bytes = bytes.saturating_sub(size);
            count -= 1;
        }
    }
}
