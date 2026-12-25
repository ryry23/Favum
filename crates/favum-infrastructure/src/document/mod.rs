mod archive;
mod epub;
mod pdf;

use crate::imaging;
use favum_application::loading::DecodedImage;
use favum_domain::image::ImageMetadata;
use std::{
    collections::HashMap,
    fmt,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::SystemTime,
};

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
            Self::OpenFailed => f.write_str("ファイルを開けません"),
            Self::OpenFailedDetail(detail) => write!(f, "ファイルを開けません ({detail})"),
            Self::NoImages => f.write_str("このファイルには画像がありません"),
            Self::Protected => f.write_str("このファイルは保護されています"),
            Self::SizeLimitExceeded => f.write_str("展開サイズの上限を超えています"),
            Self::Cancelled => f.write_str("読み込みを中断しました"),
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

pub(super) struct EpubIndex {
    pub(super) stamp: (SystemTime, u64),
    pub(super) frames: Vec<String>,
}

const MAX_INDEX_CACHE: usize = 64;
const HEADER_PROBE_BYTES: u64 = 64 * 1024;

type CachedZip = (PathBuf, (SystemTime, u64), zip::ZipArchive<File>);

static ZIP_CACHE: LazyLock<Mutex<Option<CachedZip>>> = LazyLock::new(|| Mutex::new(None));
static ZIP_CACHE_GEN: AtomicU64 = AtomicU64::new(0);

pub fn clear_caches() {
    clear_zip_cache();
    pdf::clear_cache();
}

pub fn clear_zip_cache() {
    ZIP_CACHE_GEN.fetch_add(1, Ordering::AcqRel);
    *ZIP_CACHE.lock().unwrap() = None;
}

pub(super) fn with_zip<T>(
    path: &Path,
    stamp: (SystemTime, u64),
    open: impl FnOnce(&Path) -> Result<zip::ZipArchive<File>, DocumentError>,
    use_archive: impl FnOnce(&mut zip::ZipArchive<File>) -> Result<T, DocumentError>,
) -> Result<T, DocumentError> {
    let generation = ZIP_CACHE_GEN.load(Ordering::Acquire);
    let cached = {
        let mut slot = ZIP_CACHE.lock().unwrap();
        if slot.as_ref().is_some_and(|(cached_path, cached_stamp, _)| {
            cached_path == path && *cached_stamp == stamp
        }) {
            slot.take()
        } else {
            None
        }
    };
    let mut archive = match cached {
        Some((_, _, archive)) => archive,
        None => open(path)?,
    };
    let result = use_archive(&mut archive);
    if result.is_ok() && ZIP_CACHE_GEN.load(Ordering::Acquire) == generation {
        let mut slot = ZIP_CACHE.lock().unwrap();
        if ZIP_CACHE_GEN.load(Ordering::Acquire) == generation && slot.is_none() {
            *slot = Some((path.to_path_buf(), stamp, archive));
        }
    }
    result
}

pub(super) fn header_from_reader(
    reader: &mut impl Read,
    declared_size: u64,
    io_err: impl Fn(String) -> DocumentError,
) -> Result<ImageMetadata, DocumentError> {
    if declared_size > imaging::MAX_ALLOC {
        return Err(DocumentError::SizeLimitExceeded);
    }
    let mut buf = Vec::with_capacity(declared_size.min(HEADER_PROBE_BYTES) as usize);
    reader
        .take(HEADER_PROBE_BYTES)
        .read_to_end(&mut buf)
        .map_err(|e| io_err(e.to_string()))?;
    let meta = header(&buf);
    if meta.width > 0 && meta.height > 0 {
        return Ok(meta);
    }
    if (buf.len() as u64) < HEADER_PROBE_BYTES {
        return Ok(meta);
    }
    let remaining = (imaging::MAX_ALLOC + 1).saturating_sub(buf.len() as u64);
    reader
        .take(remaining)
        .read_to_end(&mut buf)
        .map_err(|e| io_err(e.to_string()))?;
    if buf.len() as u64 > imaging::MAX_ALLOC {
        return Err(DocumentError::SizeLimitExceeded);
    }
    Ok(header(&buf))
}

pub(super) fn cache() -> &'static Mutex<HashMap<PathBuf, EpubIndex>> {
    static CACHE: std::sync::LazyLock<Mutex<HashMap<PathBuf, EpubIndex>>> =
        std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));
    &CACHE
}

pub(super) fn insert_cached_index(path: PathBuf, stamp: (SystemTime, u64), frames: Vec<String>) {
    let mut map = cache().lock().unwrap();
    if map.len() >= MAX_INDEX_CACHE && !map.contains_key(&path) {
        map.clear();
    }
    map.insert(path, EpubIndex { stamp, frames });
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
    match extension(path).as_deref() {
        Some("epub") => epub::outline(path, cancelled),
        Some("pdf") => pdf::outline(path, cancelled),
        Some("zip" | "cbz") => archive::outline(path, cancelled),
        _ => Err(DocumentError::OpenFailed),
    }
}

pub(super) fn decode_frame(
    path: &Path,
    frame: u32,
    frame_w: u32,
    frame_h: u32,
) -> Result<DecodedImage, DocumentError> {
    match extension(path).as_deref() {
        Some("epub") => epub::decode_frame(path, frame, frame_w, frame_h),
        Some("pdf") => pdf::decode_frame(path, frame, frame_w, frame_h),
        Some("zip" | "cbz") => archive::decode_frame(path, frame, frame_w, frame_h),
        _ => Err(DocumentError::OpenFailed),
    }
}

fn extension(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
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
            matches!(
                s.to_ascii_lowercase().as_str(),
                "jpg" | "jpeg" | "png" | "webp" | "bmp" | "gif"
            )
        })
}

pub(super) fn header(bytes: &[u8]) -> ImageMetadata {
    imaging::bytes_metadata(bytes).unwrap_or_default()
}

pub(super) fn cached_frames(
    path: &Path,
    read_frames: impl FnOnce(&Path) -> Result<Vec<String>, DocumentError>,
) -> Result<((SystemTime, u64), Vec<String>), DocumentError> {
    let stamp = stamp(path)?;
    if let Some(hit) = cache().lock().unwrap().get(path)
        && hit.stamp == stamp
    {
        return Ok((stamp, hit.frames.clone()));
    }
    let frames = read_frames(path)?;
    if frames.is_empty() {
        return Err(DocumentError::NoImages);
    }
    insert_cached_index(path.to_path_buf(), stamp, frames.clone());
    Ok((stamp, frames))
}

#[cfg(test)]
mod tests;
