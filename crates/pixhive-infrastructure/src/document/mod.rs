mod archive;
mod epub;
mod pdf;

use crate::imaging;
use pixhive_application::loading::DecodedImage;
use pixhive_domain::image::ImageMetadata;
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
        Some("pdf") => pdf::decode_frame(path, frame, frame_w, frame_h).map_err(DocumentError::Pdf),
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
mod tests {
    use super::*;
    use std::{
        fs::File,
        io::{Cursor, Write},
    };

    fn epub_named(tag: &str, images: &[(&str, Vec<u8>)]) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("pixhive-book-{tag}-{}.epub", std::process::id()));
        let file = File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default();
        let mut write = |name: &str, bytes: &[u8]| {
            zip.start_file(name, opts).unwrap();
            zip.write_all(bytes).unwrap();
        };
        write("META-INF/container.xml", br#"<?xml version="1.0"?><container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#);
        let mut manifest = String::from(r#"<?xml version="1.0"?><package><manifest>"#);
        let mut spine = String::from("<spine>");
        for (index, (name, bytes)) in images.iter().enumerate() {
            let inner = format!("OEBPS/img/{name}");
            write(&inner, bytes);
            let id = format!("p{index}");
            manifest.push_str(&format!(
                r#"<item id="{id}" href="page{index}.xhtml" media-type="application/xhtml+xml"/>"#
            ));
            spine.push_str(&format!(r#"<itemref idref="{id}"/>"#));
        }
        manifest.push_str("</manifest>");
        spine.push_str("</spine></package>");
        write("OEBPS/content.opf", format!("{manifest}{spine}").as_bytes());
        for (index, (name, _)) in images.iter().enumerate() {
            write(
                &format!("OEBPS/page{index}.xhtml"),
                format!(
                    r#"<?xml version="1.0"?><html xmlns="http://www.w3.org/1999/xhtml"><body><img src="img/{name}"/></body></html>"#
                )
                .as_bytes(),
            );
        }
        zip.finish().unwrap();
        path
    }

    fn epub(images: &[(&str, Vec<u8>)]) -> PathBuf {
        epub_named("spine", images)
    }

    #[test]
    fn epub_reads_images_in_spine_order() {
        let mut first = Vec::new();
        image::RgbaImage::new(8, 4)
            .write_to(&mut Cursor::new(&mut first), image::ImageFormat::Png)
            .unwrap();
        let mut second = Vec::new();
        image::RgbaImage::new(4, 8)
            .write_to(&mut Cursor::new(&mut second), image::ImageFormat::Png)
            .unwrap();
        let path = epub(&[("b.png", second), ("a.png", first)]);
        let sizes = outline(&path, &|| false).unwrap();
        assert_eq!(sizes.len(), 2);
        assert!(sizes[0].is_portrait());
        assert!(!sizes[1].is_portrait());
        let frame = decode_frame(&path, 0, 256, 256).unwrap();
        assert_eq!(frame.size, [4, 8]);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn document_error_messages_cover_unsupported_empty_and_protected_files() {
        assert_eq!(
            outline(Path::new("unsupported.txt"), &|| false)
                .err()
                .map(|e| e.to_string())
                .as_deref(),
            Some("ファイルを開けません")
        );

        let empty_epub = epub_named("empty", &[]);
        assert_eq!(
            outline(&empty_epub, &|| false)
                .err()
                .map(|e| e.to_string())
                .as_deref(),
            Some("このファイルには画像がありません")
        );
        std::fs::remove_file(empty_epub).unwrap();

        let protected =
            std::env::temp_dir().join(format!("pixhive-drm-{}.epub", std::process::id()));
        {
            let file = File::create(&protected).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            zip.start_file(
                "META-INF/encryption.xml",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            zip.write_all(b"<encryption/>").unwrap();
            zip.finish().unwrap();
        }
        assert_eq!(
            outline(&protected, &|| false)
                .err()
                .map(|e| e.to_string())
                .as_deref(),
            Some("このファイルは保護されています")
        );
        std::fs::remove_file(protected).unwrap();
    }

    fn plain_zip(tag: &str, ext: &str, files: &[(&str, Vec<u8>)]) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("pixhive-zip-{tag}-{}.{ext}", std::process::id()));
        let file = File::create(&path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default();
        for (name, bytes) in files {
            zip.start_file(*name, opts).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    #[test]
    fn zip_and_cbz_read_images_in_natural_order_and_skip_cbr() {
        assert!(is_document(Path::new("book.zip")));
        assert!(is_document(Path::new("book.CBZ")));
        assert!(!is_document(Path::new("book.cbr")));

        let mut wide = Vec::new();
        image::RgbaImage::new(8, 4)
            .write_to(&mut Cursor::new(&mut wide), image::ImageFormat::Png)
            .unwrap();
        let mut tall = Vec::new();
        image::RgbaImage::new(4, 8)
            .write_to(&mut Cursor::new(&mut tall), image::ImageFormat::Png)
            .unwrap();

        let path = plain_zip(
            "order",
            "cbz",
            &[
                ("10.png", wide),
                ("note.txt", b"hello".to_vec()),
                ("2.png", tall),
            ],
        );
        let sizes = outline(&path, &|| false).unwrap();
        assert_eq!(sizes.len(), 2);
        assert!(sizes[0].is_portrait());
        assert!(!sizes[1].is_portrait());
        let frame = decode_frame(&path, 0, 256, 256).unwrap();
        assert_eq!(frame.size, [4, 8]);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn zip_error_messages_cover_empty_and_corrupt_files() {
        let empty = plain_zip("empty", "zip", &[("note.txt", b"x".to_vec())]);
        assert_eq!(
            outline(&empty, &|| false)
                .err()
                .map(|e| e.to_string())
                .as_deref(),
            Some("このファイルには画像がありません")
        );
        std::fs::remove_file(empty).unwrap();

        let corrupt =
            std::env::temp_dir().join(format!("pixhive-zip-corrupt-{}.zip", std::process::id()));
        std::fs::write(&corrupt, b"not a zip").unwrap();
        assert_eq!(
            outline(&corrupt, &|| false)
                .err()
                .map(|e| e.to_string())
                .as_deref(),
            Some("このファイルは保護されています")
        );
        std::fs::remove_file(corrupt).unwrap();
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        image::RgbaImage::new(width, height)
            .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
            .unwrap();
        bytes
    }

    fn assert_zip_released(path: &Path) {
        assert!(
            ZIP_CACHE
                .lock()
                .unwrap()
                .as_ref()
                .is_none_or(|(cached_path, _, _)| cached_path != path)
        );
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let exclusive = std::fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(path);
            assert!(exclusive.is_ok(), "zip handle still open: {exclusive:?}");
        }
    }

    #[test]
    fn clear_caches_releases_zip_opened_on_another_thread() {
        use std::sync::mpsc;

        let path = plain_zip("cross-thread", "cbz", &[("1.png", png(4, 4))]);
        let worker_path = path.clone();
        let file_stamp = stamp(&path).unwrap();
        let (ready_tx, ready_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        let handle = std::thread::spawn(move || {
            with_zip(
                &worker_path,
                file_stamp,
                |p| {
                    let file = File::open(p).map_err(|e| DocumentError::Io(e.to_string()))?;
                    zip::ZipArchive::new(file).map_err(|_| DocumentError::Protected)
                },
                |_| Ok(()),
            )
            .unwrap();
            ready_tx.send(()).unwrap();
            done_rx.recv().unwrap();
        });
        ready_rx.recv().unwrap();
        clear_caches();
        assert_zip_released(&path);
        done_tx.send(()).unwrap();
        handle.join().unwrap();
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn clear_zip_cache_during_use_prevents_repopulation() {
        use std::sync::mpsc;

        let path = plain_zip("clear-in-use", "cbz", &[("1.png", png(4, 4))]);
        let worker_path = path.clone();
        let file_stamp = stamp(&path).unwrap();
        let (entered_tx, entered_rx) = mpsc::channel();
        let (resume_tx, resume_rx) = mpsc::channel();
        let handle = std::thread::spawn(move || {
            with_zip(
                &worker_path,
                file_stamp,
                |p| {
                    let file = File::open(p).map_err(|e| DocumentError::Io(e.to_string()))?;
                    zip::ZipArchive::new(file).map_err(|_| DocumentError::Protected)
                },
                |_| {
                    entered_tx.send(()).unwrap();
                    resume_rx.recv().unwrap();
                    Ok(())
                },
            )
            .unwrap();
        });
        entered_rx.recv().unwrap();
        clear_zip_cache();
        resume_tx.send(()).unwrap();
        handle.join().unwrap();
        assert_zip_released(&path);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn archive_outline_stops_when_cancelled() {
        use std::sync::atomic::AtomicUsize;

        let img = png(4, 4);
        let path = plain_zip(
            "cancel",
            "cbz",
            &[
                ("1.png", img.clone()),
                ("2.png", img.clone()),
                ("3.png", img.clone()),
                ("4.png", img),
            ],
        );
        let checks = AtomicUsize::new(0);
        let err = outline(&path, &|| checks.fetch_add(1, Ordering::Relaxed) >= 2).unwrap_err();
        assert_eq!(err, DocumentError::Cancelled);
        assert_eq!(checks.load(Ordering::Relaxed), 3);

        checks.store(0, Ordering::Relaxed);
        let err = outline(&path, &|| checks.fetch_add(1, Ordering::Relaxed) >= 7).unwrap_err();
        assert_eq!(err, DocumentError::Cancelled);
        assert_eq!(checks.load(Ordering::Relaxed), 8);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn epub_outline_stops_when_cancelled() {
        use std::sync::atomic::AtomicUsize;

        let img = png(4, 4);
        let path = epub_named(
            "cancel",
            &[
                ("1.png", img.clone()),
                ("2.png", img.clone()),
                ("3.png", img.clone()),
                ("4.png", img),
            ],
        );
        let checks = AtomicUsize::new(0);
        let err = outline(&path, &|| checks.fetch_add(1, Ordering::Relaxed) >= 4).unwrap_err();
        assert_eq!(err, DocumentError::Cancelled);
        assert_eq!(checks.load(Ordering::Relaxed), 5);

        checks.store(0, Ordering::Relaxed);
        let err = outline(&path, &|| checks.fetch_add(1, Ordering::Relaxed) >= 12).unwrap_err();
        assert_eq!(err, DocumentError::Cancelled);
        assert_eq!(checks.load(Ordering::Relaxed), 13);
        std::fs::remove_file(path).unwrap();
    }
}
