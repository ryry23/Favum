mod archive;
mod cache;
mod epub;
mod pdf;

#[cfg(test)]
pub(super) use cache::ZIP_CACHE;
pub(super) use cache::cache;
pub use cache::clear_caches;
pub(crate) use cache::{header_from_reader, insert_cached_index, with_zip};

use crate::imaging;
use favum_application::loading::DecodedImage;
use favum_domain::image::ImageMetadata;
use std::{fmt, path::Path, time::SystemTime};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum DocumentError {
    OpenFailed,
    OpenFailedDetail(String),
    NoImages,
    Protected,
    SizeLimitExceeded,
    Cancelled,
    Imaging(imaging::ImagingError),
    Io(String),
    Pdf(String),
}

impl fmt::Display for DocumentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OpenFailed => f.write_str("cannot open file"),
            Self::OpenFailedDetail(detail) => write!(f, "cannot open file ({detail})"),
            Self::NoImages => f.write_str("file contains no images"),
            Self::Protected => f.write_str("file is protected"),
            Self::SizeLimitExceeded => f.write_str("extracted size limit exceeded"),
            Self::Cancelled => f.write_str("loading cancelled"),
            Self::Imaging(err) => fmt::Display::fmt(err, f),
            Self::Io(detail) => f.write_str(detail),
            Self::Pdf(detail) => f.write_str(detail),
        }
    }
}

impl From<imaging::ImagingError> for DocumentError {
    fn from(err: imaging::ImagingError) -> Self {
        Self::Imaging(err)
    }
}

pub(super) fn is_document(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ext.eq_ignore_ascii_case("epub")
                || ext.eq_ignore_ascii_case("pdf")
                || ext.eq_ignore_ascii_case("zip")
                || ext.eq_ignore_ascii_case("cbz")
        })
}

pub(super) fn outline(
    path: &Path,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<ImageMetadata>, DocumentError> {
    if cancelled() {
        return Err(DocumentError::Cancelled);
    }
    match extension_kind(path) {
        Some(DocKind::Epub) => epub::outline(path, cancelled),
        Some(DocKind::Pdf) => pdf::outline(path, cancelled),
        Some(DocKind::Archive) => archive::outline(path, cancelled),
        None => Err(DocumentError::OpenFailed),
    }
}

pub(super) fn decode_frame(
    path: &Path,
    frame: u32,
    frame_w: u32,
    frame_h: u32,
) -> Result<DecodedImage, DocumentError> {
    match extension_kind(path) {
        Some(DocKind::Epub) => epub::decode_frame(path, frame, frame_w, frame_h),
        Some(DocKind::Pdf) => pdf::decode_frame(path, frame, frame_w, frame_h),
        Some(DocKind::Archive) => archive::decode_frame(path, frame, frame_w, frame_h),
        None => Err(DocumentError::OpenFailed),
    }
}

enum DocKind {
    Epub,
    Pdf,
    Archive,
}

fn extension_kind(path: &Path) -> Option<DocKind> {
    let ext = path.extension()?.to_str()?;
    if ext.eq_ignore_ascii_case("epub") {
        Some(DocKind::Epub)
    } else if ext.eq_ignore_ascii_case("pdf") {
        Some(DocKind::Pdf)
    } else if ext.eq_ignore_ascii_case("zip") || ext.eq_ignore_ascii_case("cbz") {
        Some(DocKind::Archive)
    } else {
        None
    }
}

pub(super) fn stamp(path: &Path) -> Result<(SystemTime, u64), DocumentError> {
    let meta = std::fs::metadata(path).map_err(|e| DocumentError::Io(e.to_string()))?;
    Ok((
        meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        meta.len(),
    ))
}

pub(super) fn is_image_name(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| {
            s.eq_ignore_ascii_case("jpg")
                || s.eq_ignore_ascii_case("jpeg")
                || s.eq_ignore_ascii_case("png")
                || s.eq_ignore_ascii_case("webp")
                || s.eq_ignore_ascii_case("bmp")
                || s.eq_ignore_ascii_case("gif")
        })
}

pub(super) fn header(bytes: &[u8]) -> ImageMetadata {
    imaging::bytes_metadata(bytes).unwrap_or_default()
}

pub(super) type CachedFrames = ((SystemTime, u64), std::sync::Arc<[String]>);

pub(super) fn cached_frames(
    path: &Path,
    read_frames: impl FnOnce(&Path) -> Result<Vec<String>, DocumentError>,
) -> Result<CachedFrames, DocumentError> {
    let stamp = stamp(path)?;
    if let Some(hit) = cache().lock().unwrap().get(path)
        && hit.stamp == stamp
    {
        return Ok((stamp, std::sync::Arc::clone(&hit.frames)));
    }
    let frames = read_frames(path)?;
    if frames.is_empty() {
        return Err(DocumentError::NoImages);
    }
    let frames: std::sync::Arc<[String]> = std::sync::Arc::from(frames);
    insert_cached_index(path.to_path_buf(), stamp, std::sync::Arc::clone(&frames));
    Ok((stamp, frames))
}

#[cfg(test)]
mod tests;
