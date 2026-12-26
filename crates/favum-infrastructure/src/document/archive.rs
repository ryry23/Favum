use super::{DocumentError, cached_frames, header_from_reader, is_image_name, with_zip};
use crate::imaging;
use favum_application::loading::DecodedImage;
use favum_domain::image::ImageMetadata;
use std::{fs::File, io::Read, path::Path};

pub(super) fn outline(
    path: &Path,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<ImageMetadata>, DocumentError> {
    let (stamp, frames) = cached_frames(path, |path| read_zip_images(path, cancelled))?;
    with_zip(path, stamp, open_plain_zip, |archive| {
        let mut sizes = Vec::with_capacity(frames.len());
        for name in frames.iter() {
            if cancelled() {
                return Err(DocumentError::Cancelled);
            }
            let mut file = archive
                .by_name(name)
                .map_err(|_| DocumentError::Protected)?;
            let declared = file.size();
            sizes.push(header_from_reader(&mut file, declared, |_| {
                DocumentError::Protected
            })?);
        }
        Ok(sizes)
    })
}

pub(super) fn decode_frame(
    path: &Path,
    frame: u32,
    frame_w: u32,
    frame_h: u32,
) -> Result<DecodedImage, DocumentError> {
    let (stamp, frames) = cached_frames(path, |path| read_zip_images(path, &|| false))?;
    let name = frames.get(frame as usize).ok_or(DocumentError::NoImages)?;
    let bytes = with_zip(path, stamp, open_plain_zip, |archive| {
        read_plain_zip(archive, name)
    })?;
    Ok(imaging::decode_bytes(&bytes, frame_w, frame_h)?)
}

fn open_plain_zip(path: &Path) -> Result<zip::ZipArchive<File>, DocumentError> {
    let file = File::open(path).map_err(|e| DocumentError::Io(e.to_string()))?;
    zip::ZipArchive::new(file).map_err(|_| DocumentError::Protected)
}

fn read_zip_images(
    path: &Path,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<String>, DocumentError> {
    let mut archive = open_plain_zip(path)?;
    let mut frames = Vec::with_capacity(archive.len());
    for i in 0..archive.len() {
        if cancelled() {
            return Err(DocumentError::Cancelled);
        }
        let entry = archive
            .by_index_raw(i)
            .map_err(|_| DocumentError::Protected)?;
        if !entry.is_file() {
            continue;
        }
        let name = entry.name().map_err(|_| DocumentError::Protected)?;
        if !is_image_name(&name) {
            continue;
        }
        if entry.encrypted() {
            return Err(DocumentError::Protected);
        }
        frames.push(name.into_owned());
    }
    if cancelled() {
        return Err(DocumentError::Cancelled);
    }
    frames.sort_by_cached_key(|name| {
        (
            crate::filesystem::natural_key(name),
            name.len(),
            name.clone(),
        )
    });
    Ok(frames)
}

fn read_plain_zip(
    archive: &mut zip::ZipArchive<File>,
    name: &str,
) -> Result<Vec<u8>, DocumentError> {
    let file = archive
        .by_name(name)
        .map_err(|_| DocumentError::Protected)?;
    if file.size() > imaging::MAX_ALLOC {
        return Err(DocumentError::SizeLimitExceeded);
    }
    let mut bytes = Vec::with_capacity((file.size() as usize).min(16 * 1024 * 1024));
    file.take(imaging::MAX_ALLOC + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| DocumentError::Protected)?;
    if bytes.len() as u64 > imaging::MAX_ALLOC {
        return Err(DocumentError::SizeLimitExceeded);
    }
    Ok(bytes)
}
