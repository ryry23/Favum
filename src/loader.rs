use eframe::egui;
use image::ImageDecoder;
use std::{
    collections::VecDeque,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, mpsc},
    thread,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Request {
    pub path: PathBuf,
    pub edge: u32,
    pub generation: u64,
}
pub struct Loaded {
    pub request: Request,
    pub result: Result<egui::ColorImage, String>,
}
type Queue = Arc<(Mutex<VecDeque<Request>>, Condvar)>;
pub struct Loader {
    queue: Queue,
    pub results: mpsc::Receiver<Loaded>,
}
impl Loader {
    pub fn new(ctx: egui::Context) -> Self {
        let queue: Queue = Arc::new((Mutex::new(VecDeque::new()), Condvar::new()));
        let (tx, results) = mpsc::sync_channel(4);
        let worker = queue.clone();
        thread::spawn(move || {
            loop {
                let request = {
                    let (lock, wake) = &*worker;
                    let mut q = lock.lock().unwrap();
                    while q.is_empty() {
                        q = wake.wait(q).unwrap();
                    }
                    q.pop_front().unwrap()
                };
                let result = cached_decode(&request.path, request.edge).map_err(|e| e.to_string());
                if tx.send(Loaded { request, result }).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self { queue, results }
    }
    // Replace queued work every frame: obsolete folders/scroll positions never pile up.
    pub fn set_requests(&self, requests: Vec<Request>) {
        let (lock, wake) = &*self.queue;
        *lock.lock().unwrap() = requests.into();
        wake.notify_one();
    }
}
pub fn data_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.join("viewer-data")))
        .unwrap_or_else(|| PathBuf::from("viewer-data"))
}
fn cached_decode(path: &Path, edge: u32) -> Result<egui::ColorImage, Box<dyn std::error::Error>> {
    if edge != 256 {
        return decode(path, edge);
    }
    let metadata = std::fs::metadata(path)?;
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    ("thumbnail-v1", path, metadata.len(), metadata.modified()?).hash(&mut hash);
    let cache = data_dir().join("thumbnails");
    let target = cache.join(format!("{:016x}.png", hash.finish()));
    if let Ok(image) = decode(&target, edge) {
        return Ok(image);
    }
    let image = decode(path, edge)?;
    if std::fs::create_dir_all(&cache).is_ok() {
        let bytes: Vec<u8> = image
            .pixels
            .iter()
            .flat_map(|p| p.to_srgba_unmultiplied())
            .collect();
        let _ = image::save_buffer(
            &target,
            &bytes,
            image.size[0] as u32,
            image.size[1] as u32,
            image::ColorType::Rgba8,
        );
        static WRITES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        if WRITES
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            .is_multiple_of(32)
        {
            trim_cache(&cache);
        }
    }
    Ok(image)
}
fn trim_cache(path: &Path) {
    let Ok(entries) = std::fs::read_dir(path) else {
        return;
    };
    let mut entries: Vec<_> = entries
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((m.modified().ok()?, m.len(), e.path()))
        })
        .collect();
    let mut bytes: u64 = entries.iter().map(|e| e.1).sum();
    if bytes <= 128 * 1024 * 1024 && entries.len() <= 2048 {
        return;
    }
    entries.sort_by_key(|e| e.0);
    let mut count = entries.len();
    for (_, size, file) in entries {
        if bytes <= 96 * 1024 * 1024 && count <= 1536 {
            break;
        }
        if std::fs::remove_file(file).is_ok() {
            bytes = bytes.saturating_sub(size);
            count -= 1;
        }
    }
}
pub fn supported(path: &Path) -> bool {
    path.extension().and_then(|s| s.to_str()).is_some_and(|s| {
        matches!(
            s.to_ascii_lowercase().as_str(),
            "jpg" | "jpeg" | "png" | "webp" | "bmp"
        )
    })
}
/// Read headers only; use the same EXIF rotation as the actual image display.
pub fn is_portrait(path: &Path) -> bool {
    let result = (|| -> Result<bool, Box<dyn std::error::Error>> {
        let mut decoder = image::ImageReader::open(path)?.into_decoder()?;
        let (mut width, mut height) = decoder.dimensions();
        use image::metadata::Orientation::*;
        if matches!(
            decoder.orientation()?,
            Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH
        ) {
            std::mem::swap(&mut width, &mut height);
        }
        Ok(height > width)
    })();
    result.unwrap_or(false)
}
fn decode(path: &Path, edge: u32) -> Result<egui::ColorImage, Box<dyn std::error::Error>> {
    let mut reader = image::ImageReader::open(path)?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(256 * 1024 * 1024);
    limits.max_image_width = Some(32768);
    limits.max_image_height = Some(32768);
    reader.limits(limits);
    let mut decoder = reader.into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut img = image::DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(orientation);
    let rgba = img.thumbnail(edge, edge).to_rgba8();
    Ok(egui::ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        &rgba,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats_ignore_case() {
        assert!(supported(Path::new("写真.JPEG")));
        assert!(!supported(Path::new("photo.svg")));
    }
    #[test]
    fn thumbnail_preserves_aspect_and_rejects_corruption() {
        let path =
            std::env::temp_dir().join(format!("minimal-viewer-test-{}.png", std::process::id()));
        image::RgbaImage::new(800, 400).save(&path).unwrap();
        assert_eq!(decode(&path, 160).unwrap().size, [160, 80]);
        std::fs::write(&path, b"broken").unwrap();
        assert!(decode(&path, 160).is_err());
        std::fs::remove_file(path).unwrap();
    }
}
