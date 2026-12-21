mod archive;
mod epub;
mod pdf;

use crate::imaging;
use image::{ImageDecoder, ImageReader};
use pixhive_application::loading::DecodedImage;
use pixhive_domain::image::ImageMetadata;
use std::{
    collections::HashMap,
    fmt,
    io::Cursor,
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
    let Ok(reader) = ImageReader::new(Cursor::new(bytes)).with_guessed_format() else {
        return ImageMetadata::default();
    };
    let Ok(mut decoder) = reader.into_decoder() else {
        return ImageMetadata::default();
    };
    let (mut width, mut height) = decoder.dimensions();
    if decoder.orientation().is_ok_and(|orientation| {
        matches!(
            orientation,
            image::metadata::Orientation::Rotate90
                | image::metadata::Orientation::Rotate270
                | image::metadata::Orientation::Rotate90FlipH
                | image::metadata::Orientation::Rotate270FlipH
        )
    }) {
        std::mem::swap(&mut width, &mut height);
    }
    ImageMetadata { width, height }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs::File, io::Write};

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
