use super::{DocumentError, cached_frames, header_from_reader, is_image_name, with_zip};
use crate::imaging;
use favum_application::loading::DecodedImage;
use favum_domain::image::ImageMetadata;
use roxmltree::Document;
use std::{collections::HashMap, fs::File, io::Read, path::Path};

pub(super) fn outline(
    path: &Path,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<ImageMetadata>, DocumentError> {
    let (stamp, frames) = cached_frames(path, |path| read_spine(path, cancelled))?;
    with_zip(path, stamp, open_zip, |archive| {
        let mut sizes = Vec::with_capacity(frames.len());
        for name in frames.iter() {
            if cancelled() {
                return Err(DocumentError::Cancelled);
            }
            let mut file = find_zip_entry(archive, name)?;
            let declared = file.size();
            sizes.push(header_from_reader(&mut file, declared, DocumentError::Io)?);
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
    let (stamp, frames) = cached_frames(path, |path| read_spine(path, &|| false))?;
    let name = frames.get(frame as usize).ok_or(DocumentError::NoImages)?;
    let bytes = with_zip(path, stamp, open_zip, |archive| read_zip(archive, name))?;
    Ok(imaging::decode_bytes(&bytes, frame_w, frame_h)?)
}

fn open_zip(path: &Path) -> Result<zip::ZipArchive<File>, DocumentError> {
    let file = File::open(path).map_err(|e| DocumentError::Io(e.to_string()))?;
    let archive =
        zip::ZipArchive::new(file).map_err(|e| DocumentError::OpenFailedDetail(e.to_string()))?;
    if archive
        .file_names()
        .any(|name| name.is_ok_and(|name| name.eq_ignore_ascii_case("META-INF/encryption.xml")))
    {
        return Err(DocumentError::Protected);
    }
    Ok(archive)
}

fn read_spine(path: &Path, cancelled: &dyn Fn() -> bool) -> Result<Vec<String>, DocumentError> {
    let mut archive = open_zip(path)?;
    if cancelled() {
        return Err(DocumentError::Cancelled);
    }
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
    if cancelled() {
        return Err(DocumentError::Cancelled);
    }
    let package = read_zip(&mut archive, &opf)?;
    let package = String::from_utf8_lossy(&package);
    let doc = Document::parse(&package).map_err(|_| DocumentError::OpenFailed)?;
    let mut manifest = HashMap::new();
    for item in doc.descendants().filter(|n| n.tag_name().name() == "item") {
        if cancelled() {
            return Err(DocumentError::Cancelled);
        }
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
        if cancelled() {
            return Err(DocumentError::Cancelled);
        }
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
        if let Ok(html) = Document::parse(&page) {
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
        } else {
            for href in extract_html_image_hrefs(&page) {
                if let Some(image) = join_zip(&full, href)
                    && is_image_name(&image)
                {
                    frames.push(image);
                }
            }
        }
    }
    Ok(frames)
}

/// Lightweight fallback for EPUB HTML pages that are not strict XML.
fn extract_html_image_hrefs(html: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = html.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let Some(rel) = html[i..].find('<') else {
            break;
        };
        let tag_start = i + rel + 1;
        let Some(end_rel) = html[tag_start..].find('>') else {
            break;
        };
        let tag = &html[tag_start..tag_start + end_rel];
        i = tag_start + end_rel + 1;
        let trimmed = tag.trim_start();
        let name_end = trimmed
            .find(|c: char| c.is_ascii_whitespace() || c == '/')
            .unwrap_or(trimmed.len());
        let name = &trimmed[..name_end];
        let attrs = &trimmed[name_end..];
        let href = if name.eq_ignore_ascii_case("img") {
            extract_attr(attrs, "src")
        } else if name.eq_ignore_ascii_case("image") {
            extract_attr(attrs, "href").or_else(|| extract_attr(attrs, "xlink:href"))
        } else {
            None
        };
        if let Some(href) = href {
            out.push(href);
        }
    }
    out
}

fn extract_attr<'a>(attrs: &'a str, target: &str) -> Option<&'a str> {
    let bytes = attrs.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let key_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let key = &attrs[key_start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            if i == key_start {
                i += 1;
            }
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let (val, next_i) = if bytes[i] == b'"' || bytes[i] == b'\'' {
            let quote = bytes[i];
            let start = i + 1;
            let end = attrs[start..]
                .find(quote as char)
                .map(|off| start + off)
                .unwrap_or(bytes.len());
            (&attrs[start..end], (end + 1).min(bytes.len()))
        } else {
            let start = i;
            let mut end = start;
            while end < bytes.len() && !bytes[end].is_ascii_whitespace() && bytes[end] != b'/' {
                end += 1;
            }
            (&attrs[start..end], end)
        };
        i = next_i;
        if key.eq_ignore_ascii_case(target) {
            return Some(val);
        }
    }
    None
}

fn join_zip(base: &str, href: &str) -> Option<String> {
    let href = percent_decode(href.split(['#', '?']).next().unwrap_or(href));
    let (base_dir, href) = if let Some(stripped) = href.strip_prefix('/') {
        ("", stripped)
    } else {
        (
            base.rsplit_once('/').map_or("", |(dir, _)| dir),
            href.as_ref(),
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

fn percent_decode(input: &str) -> std::borrow::Cow<'_, str> {
    if !input.contains('%') {
        return std::borrow::Cow::Borrowed(input);
    }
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
    std::borrow::Cow::Owned(String::from_utf8_lossy(&out).into_owned())
}

fn find_zip_entry<'a>(
    archive: &'a mut zip::ZipArchive<File>,
    name: &str,
) -> Result<zip::read::ZipFile<'a, File>, DocumentError> {
    let index = [name, name.trim_start_matches('/')]
        .into_iter()
        .find_map(|candidate| archive.index_for_name(candidate))
        .ok_or_else(|| DocumentError::OpenFailedDetail(name.to_string()))?;
    archive
        .by_index(index)
        .map_err(|_| DocumentError::OpenFailedDetail(name.to_string()))
}

fn read_zip(archive: &mut zip::ZipArchive<File>, name: &str) -> Result<Vec<u8>, DocumentError> {
    let file = find_zip_entry(archive, name)?;
    if file.size() > imaging::MAX_ALLOC {
        return Err(DocumentError::SizeLimitExceeded);
    }
    let mut bytes = Vec::with_capacity((file.size() as usize).min(16 * 1024 * 1024));
    file.take(imaging::MAX_ALLOC + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| DocumentError::Io(e.to_string()))?;
    if bytes.len() as u64 > imaging::MAX_ALLOC {
        return Err(DocumentError::SizeLimitExceeded);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::extract_html_image_hrefs;

    #[test]
    fn fallback_extracts_images_from_non_xml_html() {
        let html = r#"<html><body><br><IMG alt="p1" SRC="img/01.jpg"><svg><image xlink:href='img/02.png'/></svg></body></html>"#;
        assert_eq!(
            extract_html_image_hrefs(html),
            vec!["img/01.jpg", "img/02.png"]
        );
    }
}
