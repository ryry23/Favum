use super::{DocumentError, EpubIndex, cache, header, is_image_name, stamp};
use crate::imaging;
use pixhive_application::loading::DecodedImage;
use pixhive_domain::image::ImageMetadata;
use std::{fs::File, io::Read, path::Path};

fn zip_frames(path: &Path) -> Result<Vec<String>, DocumentError> {
    let stamp = stamp(path)?;
    if let Some(hit) = cache().lock().unwrap().get(path)
        && hit.stamp == stamp
    {
        return Ok(hit.frames.clone());
    }
    let frames = read_zip_images(path)?;
    if frames.is_empty() {
        return Err(DocumentError::NoImages);
    }
    cache().lock().unwrap().insert(
        path.to_path_buf(),
        EpubIndex {
            stamp,
            frames: frames.clone(),
        },
    );
    Ok(frames)
}

pub(super) fn outline(path: &Path) -> Result<Vec<ImageMetadata>, DocumentError> {
    let frames = zip_frames(path)?;
    let mut archive = open_plain_zip(path)?;
    let mut sizes = Vec::with_capacity(frames.len());
    for name in &frames {
        let bytes = read_plain_zip(&mut archive, name)?;
        sizes.push(header(&bytes));
    }
    Ok(sizes)
}

pub(super) fn decode_frame(
    path: &Path,
    frame: u32,
    frame_w: u32,
    frame_h: u32,
) -> Result<DecodedImage, DocumentError> {
    let frames = zip_frames(path)?;
    let name = frames.get(frame as usize).ok_or(DocumentError::NoImages)?;
    let mut archive = open_plain_zip(path)?;
    let bytes = read_plain_zip(&mut archive, name)?;
    Ok(imaging::decode_bytes(&bytes, frame_w, frame_h)?)
}

fn open_plain_zip(path: &Path) -> Result<zip::ZipArchive<File>, DocumentError> {
    let file = File::open(path).map_err(|e| DocumentError::Io(e.to_string()))?;
    zip::ZipArchive::new(file).map_err(|_| DocumentError::Protected)
}

fn read_zip_images(path: &Path) -> Result<Vec<String>, DocumentError> {
    let mut archive = open_plain_zip(path)?;
    let mut frames = Vec::new();
    for i in 0..archive.len() {
        let entry = archive
            .by_index_raw(i)
            .map_err(|_| DocumentError::Protected)?;
        if !entry.is_file() {
            continue;
        }
        let name = entry.name().to_string();
        if !is_image_name(&name) {
            continue;
        }
        if entry.encrypted() {
            return Err(DocumentError::Protected);
        }
        frames.push(name);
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
    let mut bytes = Vec::new();
    file.take(imaging::MAX_ALLOC + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| DocumentError::Protected)?;
    if bytes.len() as u64 > imaging::MAX_ALLOC {
        return Err(DocumentError::SizeLimitExceeded);
    }
    Ok(bytes)
}
