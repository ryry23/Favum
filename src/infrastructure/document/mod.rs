mod pdf;

use crate::{
    application::loading::DecodedImage, domain::image::ImageMetadata, infrastructure::imaging,
};
use image::{ImageDecoder, ImageReader};
use roxmltree::Document;
use std::{
    collections::HashMap,
    fs::File,
    io::{Cursor, Read},
    path::Path,
    sync::Mutex,
    time::SystemTime,
};

struct EpubIndex {
    stamp: (SystemTime, u64),
    frames: Vec<String>,
}

fn cache() -> &'static Mutex<HashMap<std::path::PathBuf, EpubIndex>> {
    static CACHE: std::sync::LazyLock<Mutex<HashMap<std::path::PathBuf, EpubIndex>>> =
        std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));
    &CACHE
}

pub(super) fn is_document(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("epub") || ext.eq_ignore_ascii_case("pdf"))
}

pub(super) fn outline(path: &Path) -> Result<Vec<ImageMetadata>, String> {
    match extension(path).as_deref() {
        Some("epub") => epub_outline(path),
        Some("pdf") => pdf::outline(path),
        _ => Err("ファイルを開けません".into()),
    }
}

pub(super) fn decode_frame(
    path: &Path,
    frame: u32,
    frame_w: u32,
    frame_h: u32,
) -> Result<DecodedImage, String> {
    match extension(path).as_deref() {
        Some("epub") => epub_frame(path, frame, frame_w, frame_h),
        Some("pdf") => pdf::decode_frame(path, frame, frame_w, frame_h),
        _ => Err("ファイルを開けません".into()),
    }
}

fn extension(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
}

fn stamp(path: &Path) -> Result<(SystemTime, u64), String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    Ok((
        meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        meta.len(),
    ))
}

fn epub_frames(path: &Path) -> Result<Vec<String>, String> {
    let stamp = stamp(path)?;
    if let Some(hit) = cache().lock().unwrap().get(path)
        && hit.stamp == stamp
    {
        return Ok(hit.frames.clone());
    }
    let frames = read_spine(path)?;
    if frames.is_empty() {
        return Err("このファイルには画像がありません".into());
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

fn epub_outline(path: &Path) -> Result<Vec<ImageMetadata>, String> {
    let frames = epub_frames(path)?;
    let mut archive = open_zip(path)?;
    let mut sizes = Vec::with_capacity(frames.len());
    for name in &frames {
        let bytes = read_zip(&mut archive, name)?;
        sizes.push(header(&bytes));
    }
    Ok(sizes)
}

fn epub_frame(path: &Path, frame: u32, frame_w: u32, frame_h: u32) -> Result<DecodedImage, String> {
    let frames = epub_frames(path)?;
    let name = frames
        .get(frame as usize)
        .ok_or("このファイルには画像がありません")?;
    let mut archive = open_zip(path)?;
    let bytes = read_zip(&mut archive, name)?;
    imaging::decode_bytes(&bytes, frame_w, frame_h)
}

fn open_zip(path: &Path) -> Result<zip::ZipArchive<File>, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let archive = zip::ZipArchive::new(file).map_err(|e| format!("ファイルを開けません ({e})"))?;
    if archive.index_for_name("META-INF/encryption.xml").is_some() {
        return Err("このファイルは保護されています".into());
    }
    Ok(archive)
}

fn read_spine(path: &Path) -> Result<Vec<String>, String> {
    let mut archive = open_zip(path)?;
    let container = read_zip(&mut archive, "META-INF/container.xml")?;
    let container = String::from_utf8_lossy(&container);
    let opf = Document::parse(&container)
        .ok()
        .and_then(|doc| {
            doc.descendants()
                .find(|node| node.tag_name().name() == "rootfile")
                .and_then(|node| node.attribute("full-path"))
                .map(str::to_string)
        })
        .ok_or("ファイルを開けません")?;
    let package = read_zip(&mut archive, &opf)?;
    let package = String::from_utf8_lossy(&package);
    let doc = Document::parse(&package).map_err(|_| "ファイルを開けません".to_string())?;
    let mut manifest = HashMap::new();
    for item in doc.descendants().filter(|n| n.tag_name().name() == "item") {
        let Some(id) = item.attribute("id") else {
            continue;
        };
        let Some(href) = item.attribute("href") else {
            continue;
        };
        manifest.insert(
            id.to_string(),
            (
                item.attribute("media-type").unwrap_or("").to_string(),
                href.to_string(),
            ),
        );
    }
    let mut frames = Vec::new();
    for itemref in doc
        .descendants()
        .filter(|n| n.tag_name().name() == "itemref")
    {
        let Some(id) = itemref.attribute("idref") else {
            continue;
        };
        let Some((kind, href)) = manifest.get(id) else {
            continue;
        };
        let Some(full) = join_zip(&opf, href) else {
            continue;
        };
        if kind.starts_with("image/") {
            frames.push(full);
            continue;
        }
        if !kind.contains("html") && !kind.contains("xml") {
            continue;
        }
        let page = read_zip(&mut archive, &full).unwrap_or_default();
        let page = String::from_utf8_lossy(&page);
        let Ok(html) = Document::parse(&page) else {
            continue;
        };
        for node in html.descendants() {
            let href = if node.tag_name().name() == "img" {
                node.attribute("src")
            } else if node.tag_name().name() == "image" {
                node.attribute("href")
            } else {
                None
            };
            if let Some(href) = href
                && let Some(image) = join_zip(&full, href)
                && is_image_name(&image)
            {
                frames.push(image);
            }
        }
    }
    Ok(frames)
}

fn is_image_name(path: &str) -> bool {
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

fn join_zip(base: &str, href: &str) -> Option<String> {
    let href = percent_decode(href.split(['#', '?']).next().unwrap_or(href));
    if href.starts_with('/') {
        return None;
    }
    let mut parts: Vec<&str> = base
        .rsplit_once('/')
        .map(|(dir, _)| dir.split('/').filter(|p| !p.is_empty()).collect())
        .unwrap_or_default();
    for part in href.split(['/', '\\']) {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            parts.pop()?;
        } else {
            parts.push(part);
        }
    }
    Some(parts.join("/"))
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && index + 2 < bytes.len()
            && let Ok(value) = u8::from_str_radix(
                std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or(""),
                16,
            )
        {
            out.push(value);
            index += 3;
            continue;
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn read_zip(archive: &mut zip::ZipArchive<File>, name: &str) -> Result<Vec<u8>, String> {
    let mut file = 'entry: {
        for candidate in [name, name.trim_start_matches('/')] {
            if let Ok(file) = archive.by_name(candidate) {
                break 'entry file;
            }
        }
        return Err(format!("ファイルを開けません ({name})"));
    };
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn header(bytes: &[u8]) -> ImageMetadata {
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
    use std::io::Write;

    fn epub_named(tag: &str, images: &[(&str, Vec<u8>)]) -> std::path::PathBuf {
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

    fn epub(images: &[(&str, Vec<u8>)]) -> std::path::PathBuf {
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
            outline(Path::new("unsupported.txt")).err().as_deref(),
            Some("ファイルを開けません")
        );

        let empty_epub = epub_named("empty", &[]);
        assert_eq!(
            outline(&empty_epub).err().as_deref(),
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
            outline(&protected).err().as_deref(),
            Some("このファイルは保護されています")
        );
        std::fs::remove_file(protected).unwrap();
    }
}
