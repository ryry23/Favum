use super::{DocumentError, EpubIndex, cache, header, is_image_name, stamp};
use crate::imaging;
use pixhive_application::loading::DecodedImage;
use pixhive_domain::image::ImageMetadata;
use roxmltree::Document;
use std::{collections::HashMap, fs::File, io::Read, path::Path};

fn epub_frames(path: &Path) -> Result<Vec<String>, DocumentError> {
    let stamp = stamp(path)?;
    if let Some(hit) = cache().lock().unwrap().get(path)
        && hit.stamp == stamp
    {
        return Ok(hit.frames.clone());
    }
    let frames = read_spine(path)?;
    if frames.is_empty() {
        return Err(DocumentError::NoImages);
    }
    let mut map = cache().lock().unwrap();
    if map.len() >= 64 && !map.contains_key(path) {
        map.clear();
    }
    map.insert(
        path.to_path_buf(),
        EpubIndex {
            stamp,
            frames: frames.clone(),
        },
    );
    Ok(frames)
}

pub(super) fn outline(path: &Path) -> Result<Vec<ImageMetadata>, DocumentError> {
    let frames = epub_frames(path)?;
    let mut archive = open_zip(path)?;
    let mut sizes = Vec::with_capacity(frames.len());
    for name in &frames {
        let bytes = read_zip(&mut archive, name)?;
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
    let frames = epub_frames(path)?;
    let name = frames.get(frame as usize).ok_or(DocumentError::NoImages)?;
    let mut archive = open_zip(path)?;
    let bytes = read_zip(&mut archive, name)?;
    Ok(imaging::decode_bytes(&bytes, frame_w, frame_h)?)
}

fn open_zip(path: &Path) -> Result<zip::ZipArchive<File>, DocumentError> {
    let file = File::open(path).map_err(|e| DocumentError::Io(e.to_string()))?;
    let archive =
        zip::ZipArchive::new(file).map_err(|e| DocumentError::OpenFailedDetail(e.to_string()))?;
    if archive
        .file_names()
        .any(|name| name.eq_ignore_ascii_case("META-INF/encryption.xml"))
    {
        return Err(DocumentError::Protected);
    }
    Ok(archive)
}

fn read_spine(path: &Path) -> Result<Vec<String>, DocumentError> {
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
        .ok_or(DocumentError::OpenFailed)?;
    let package = read_zip(&mut archive, &opf)?;
    let package = String::from_utf8_lossy(&package);
    let doc = Document::parse(&package).map_err(|_| DocumentError::OpenFailed)?;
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
                    .or_else(|| node.attribute(("http://www.w3.org/1999/xlink", "href")))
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

fn join_zip(base: &str, href: &str) -> Option<String> {
    let href = percent_decode(href.split(['#', '?']).next().unwrap_or(href));
    let (base_dir, href) = if let Some(stripped) = href.strip_prefix('/') {
        ("", stripped)
    } else {
        (
            base.rsplit_once('/').map_or("", |(dir, _)| dir),
            href.as_str(),
        )
    };
    let mut parts: Vec<&str> = base_dir.split('/').filter(|p| !p.is_empty()).collect();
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

fn read_zip(archive: &mut zip::ZipArchive<File>, name: &str) -> Result<Vec<u8>, DocumentError> {
    let file = 'entry: {
        for candidate in [name, name.trim_start_matches('/')] {
            if let Ok(file) = archive.by_name(candidate) {
                break 'entry file;
            }
        }
        return Err(DocumentError::OpenFailedDetail(name.to_string()));
    };
    if file.size() > imaging::MAX_ALLOC {
        return Err(DocumentError::SizeLimitExceeded);
    }
    let mut bytes = Vec::new();
    file.take(imaging::MAX_ALLOC + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| DocumentError::Io(e.to_string()))?;
    if bytes.len() as u64 > imaging::MAX_ALLOC {
        return Err(DocumentError::SizeLimitExceeded);
    }
    Ok(bytes)
}
