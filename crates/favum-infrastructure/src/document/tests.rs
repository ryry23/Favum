use super::*;
use crate::document::cache::clear_zip_cache;
use std::{
    fs::File,
    io::{Cursor, Write},
    path::PathBuf,
    sync::atomic::Ordering,
};

fn epub_named(tag: &str, images: &[(&str, Vec<u8>)]) -> PathBuf {
    let path = std::env::temp_dir().join(format!("favum-book-{tag}-{}.epub", std::process::id()));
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
        Some("cannot open file")
    );

    let empty_epub = epub_named("empty", &[]);
    assert_eq!(
        outline(&empty_epub, &|| false)
            .err()
            .map(|e| e.to_string())
            .as_deref(),
        Some("file contains no images")
    );
    std::fs::remove_file(empty_epub).unwrap();

    let protected = std::env::temp_dir().join(format!("favum-drm-{}.epub", std::process::id()));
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
        Some("file is protected")
    );
    std::fs::remove_file(protected).unwrap();
}

fn plain_zip(tag: &str, ext: &str, files: &[(&str, Vec<u8>)]) -> PathBuf {
    let path = std::env::temp_dir().join(format!("favum-zip-{tag}-{}.{ext}", std::process::id()));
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
        Some("file contains no images")
    );
    std::fs::remove_file(empty).unwrap();

    let corrupt =
        std::env::temp_dir().join(format!("favum-zip-corrupt-{}.zip", std::process::id()));
    std::fs::write(&corrupt, b"not a zip").unwrap();
    assert_eq!(
        outline(&corrupt, &|| false)
            .err()
            .map(|e| e.to_string())
            .as_deref(),
        Some("file is protected")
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
            .iter()
            .all(|(cached_path, _, _)| cached_path != path)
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
