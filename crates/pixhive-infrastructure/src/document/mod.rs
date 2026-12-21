mod archive;
mod epub;
mod pdf;

use crate::imaging;
use pixhive_application::loading::DecodedImage;
use pixhive_domain::image::ImageMetadata;
use std::{
    cell::RefCell,
    collections::HashMap,
    fmt,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::Mutex,
    time::SystemTime,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum DocumentError {
    OpenFailed,
    OpenFailedDetail(String),
    NoImages,
    Protected,
    SizeLimitExceeded,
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

thread_local! {
    static ZIP_CACHE: RefCell<Option<CachedZip>> = const { RefCell::new(None) };
}

#[expect(dead_code, reason = "helper for clearing ZIP cache when tabs close")]
pub fn clear_zip_cache() {
    ZIP_CACHE.with(|cell| {
        *cell.borrow_mut() = None;
    });
}

pub(super) fn with_zip<T>(
    path: &Path,
    stamp: (SystemTime, u64),
    open: impl FnOnce(&Path) -> Result<zip::ZipArchive<File>, DocumentError>,
    use_archive: impl FnOnce(&mut zip::ZipArchive<File>) -> Result<T, DocumentError>,
) -> Result<T, DocumentError> {
    ZIP_CACHE.with(|cell| {
        let mut slot = cell.borrow_mut();
        let reusable = slot.as_ref().is_some_and(|(cached_path, cached_stamp, _)| {
            cached_path == path && *cached_stamp == stamp
        });
        if !reusable {
            *slot = Some((path.to_path_buf(), stamp, open(path)?));
        }
        let (_, _, archive) = slot.as_mut().expect("zip cache populated");
        let result = use_archive(archive);
        if result.is_err() {
            *slot = None;
        }
        result
    })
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

pub(super) fn outline(path: &Path) -> Result<Vec<ImageMetadata>, DocumentError> {
    match extension(path).as_deref() {
        Some("epub") => epub::outline(path),
        Some("pdf") => pdf::outline(path).map_err(DocumentError::Pdf),
        Some("zip" | "cbz") => archive::outline(path),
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
        let sizes = outline(&path).unwrap();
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
            outline(Path::new("unsupported.txt"))
                .err()
                .map(|e| e.to_string())
                .as_deref(),
            Some("ファイルを開けません")
        );

        let empty_epub = epub_named("empty", &[]);
        assert_eq!(
            outline(&empty_epub).err().map(|e| e.to_string()).as_deref(),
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
            outline(&protected).err().map(|e| e.to_string()).as_deref(),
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
        let sizes = outline(&path).unwrap();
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
            outline(&empty).err().map(|e| e.to_string()).as_deref(),
            Some("このファイルには画像がありません")
        );
        std::fs::remove_file(empty).unwrap();

        let corrupt =
            std::env::temp_dir().join(format!("pixhive-zip-corrupt-{}.zip", std::process::id()));
        std::fs::write(&corrupt, b"not a zip").unwrap();
        assert_eq!(
            outline(&corrupt).err().map(|e| e.to_string()).as_deref(),
            Some("このファイルは保護されています")
        );
        std::fs::remove_file(corrupt).unwrap();
    }
}
