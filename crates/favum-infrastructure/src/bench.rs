use crate::alloc_counter::{AllocStats, measure_alloc};
use favum_application::{
    ids::{Epoch, Generation},
    loading::{DecodedImage, ImageRequest, PixelOrder},
    ports::{BackgroundEvent, BackgroundPort},
};
use std::{
    fs::File,
    io::{Cursor, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

fn percentile_ms(sorted: &[Duration], pct: f64) -> f64 {
    let count = sorted.len();
    let idx = ((count as f64) * pct).ceil() as usize;
    sorted[idx.saturating_sub(1).min(count - 1)].as_secs_f64() * 1000.0
}

fn report_bench(name: &str, warmup: usize, (mut samples, alloc): (Vec<Duration>, AllocStats)) {
    assert!(!samples.is_empty(), "{name}: no samples");
    samples.sort();
    let count = samples.len();
    let total: Duration = samples.iter().copied().sum();
    let avg_ms = total.as_secs_f64() * 1000.0 / count as f64;
    let p25_ms = percentile_ms(&samples, 0.25);
    let p50_ms = samples[count / 2].as_secs_f64() * 1000.0;
    let p75_ms = percentile_ms(&samples, 0.75);
    let p95_ms = percentile_ms(&samples, 0.95);
    let max_ms = samples[count - 1].as_secs_f64() * 1000.0;
    let iqr_ms = (p75_ms - p25_ms).max(0.0);
    println!(
        "BENCH {name}: n={count} warmup={warmup} avg={avg_ms:.3}ms p50={p50_ms:.3}ms p95={p95_ms:.3}ms max={max_ms:.3}ms iqr={iqr_ms:.3}ms allocs={} alloc_kb={:.1}KB peak_kb={:.1}KB",
        alloc.allocs,
        alloc.alloc_kb(),
        alloc.peak_kb()
    );
}

fn report_bench_with_mp(
    name: &str,
    warmup: usize,
    pixels: u64,
    (mut samples, alloc): (Vec<Duration>, AllocStats),
) {
    assert!(!samples.is_empty(), "{name}: no samples");
    samples.sort();
    let count = samples.len();
    let total: Duration = samples.iter().copied().sum();
    let avg_ms = total.as_secs_f64() * 1000.0 / count as f64;
    let p25_ms = percentile_ms(&samples, 0.25);
    let p50_ms = samples[count / 2].as_secs_f64() * 1000.0;
    let p75_ms = percentile_ms(&samples, 0.75);
    let p95_ms = percentile_ms(&samples, 0.95);
    let max_ms = samples[count - 1].as_secs_f64() * 1000.0;
    let iqr_ms = (p75_ms - p25_ms).max(0.0);
    let mp_s = if p50_ms > 0.0 {
        (pixels as f64 / 1_000_000.0) / (p50_ms / 1000.0)
    } else {
        0.0
    };
    println!(
        "BENCH {name}: n={count} warmup={warmup} avg={avg_ms:.3}ms p50={p50_ms:.3}ms p95={p95_ms:.3}ms max={max_ms:.3}ms iqr={iqr_ms:.3}ms mp_s={mp_s:.1} allocs={} alloc_kb={:.1}KB peak_kb={:.1}KB",
        alloc.allocs,
        alloc.alloc_kb(),
        alloc.peak_kb()
    );
}

fn measure_samples(
    warmup: usize,
    min_iters: usize,
    max_iters: usize,
    min_duration: Duration,
    mut f: impl FnMut(),
) -> (Vec<Duration>, AllocStats) {
    for _ in 0..warmup {
        f();
    }
    let (_, alloc) = measure_alloc(&mut f);
    let mut samples = Vec::with_capacity(min_iters);
    let started = Instant::now();
    while samples.len() < min_iters
        || (samples.len() < max_iters && started.elapsed() < min_duration)
    {
        let t0 = Instant::now();
        f();
        samples.push(t0.elapsed());
    }
    (samples, alloc)
}

fn median_f64(values: &mut [f64]) -> f64 {
    values.sort_by(|a, b| a.total_cmp(b));
    values[values.len() / 2]
}

/// Deterministic photo/illustration-like RGBA texture with smooth gradients,
/// edges, and fine grain so PNG/JPEG/WebP entropy resembles real assets.
fn photo_like_rgba(width: u32, height: u32) -> image::RgbaImage {
    let mut seed: u32 = 0x9E37_79B9;
    let w = width.max(1) as f32;
    let h = height.max(1) as f32;
    image::RgbaImage::from_fn(width, height, |x, y| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let grain = ((seed & 0x1F) as i32) - 16;
        let gx = (x as f32 / w * 220.0) as i32;
        let gy = (y as f32 / h * 200.0) as i32;
        let block = if ((x / 64) ^ (y / 64)) & 1 == 0 {
            18
        } else {
            -18
        };
        let r = (gx + block + grain).clamp(0, 255) as u8;
        let g = (gy + ((x as i32 / 3) & 31) + grain).clamp(0, 255) as u8;
        let b = (240 - (gx + gy) / 2 + block + grain).clamp(0, 255) as u8;
        image::Rgba([r, g, b, 255])
    })
}

fn encode_synthetic(format: image::ImageFormat, width: u32, height: u32) -> Vec<u8> {
    let img = photo_like_rgba(width, height);
    let mut encoded = Vec::new();
    let mut cursor = Cursor::new(&mut encoded);
    if format == image::ImageFormat::Jpeg {
        image::DynamicImage::ImageRgba8(img)
            .to_rgb8()
            .write_to(&mut cursor, format)
            .expect("encode synthetic jpeg");
    } else {
        img.write_to(&mut cursor, format)
            .expect("encode synthetic image");
    }
    encoded
}

fn encode_jpeg_exif_orientation_6(width: u32, height: u32) -> Vec<u8> {
    let mut raw = encode_synthetic(image::ImageFormat::Jpeg, width, height);
    let mut exif = b"Exif\0\0II*\0\x08\0\0\0\x01\0".to_vec();
    exif.extend_from_slice(&[0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0]);
    let seg_len = (exif.len() + 2) as u16;
    let mut out = Vec::with_capacity(raw.len() + exif.len() + 4);
    out.extend_from_slice(&raw[..2]);
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&seg_len.to_be_bytes());
    out.extend_from_slice(&exif);
    out.extend_from_slice(&raw[2..]);
    raw.clear();
    out
}

fn encode_jpeg_with_exif_thumb(main_w: u32, main_h: u32, thumb_w: u32, thumb_h: u32) -> Vec<u8> {
    let main = encode_synthetic(image::ImageFormat::Jpeg, main_w, main_h);
    let thumb = encode_synthetic(image::ImageFormat::Jpeg, thumb_w, thumb_h);
    let mut tiff = Vec::with_capacity(64 + thumb.len());
    tiff.extend_from_slice(b"MM");
    tiff.extend_from_slice(&42u16.to_be_bytes());
    tiff.extend_from_slice(&8u32.to_be_bytes());
    // IFD0: 1 entry (Orientation = 1), next IFD1 at offset 26
    tiff.extend_from_slice(&1u16.to_be_bytes());
    tiff.extend_from_slice(&0x0112u16.to_be_bytes());
    tiff.extend_from_slice(&3u16.to_be_bytes());
    tiff.extend_from_slice(&1u32.to_be_bytes());
    tiff.extend_from_slice(&1u16.to_be_bytes());
    tiff.extend_from_slice(&0u16.to_be_bytes());
    tiff.extend_from_slice(&26u32.to_be_bytes());
    // IFD1: 2 entries (JPEGInterchangeFormat=0x0201, Length=0x0202), thumb data at offset 56
    tiff.extend_from_slice(&2u16.to_be_bytes());
    tiff.extend_from_slice(&0x0201u16.to_be_bytes());
    tiff.extend_from_slice(&4u16.to_be_bytes());
    tiff.extend_from_slice(&1u32.to_be_bytes());
    tiff.extend_from_slice(&56u32.to_be_bytes());
    tiff.extend_from_slice(&0x0202u16.to_be_bytes());
    tiff.extend_from_slice(&4u16.to_be_bytes());
    tiff.extend_from_slice(&1u32.to_be_bytes());
    tiff.extend_from_slice(&(thumb.len() as u32).to_be_bytes());
    tiff.extend_from_slice(&0u32.to_be_bytes());
    tiff.extend_from_slice(&thumb);

    let mut exif = Vec::with_capacity(6 + tiff.len());
    exif.extend_from_slice(b"Exif\0\0");
    exif.extend_from_slice(&tiff);
    let seg_len = (exif.len() + 2) as u16;
    let mut out = Vec::with_capacity(main.len() + exif.len() + 4);
    out.extend_from_slice(&main[..2]);
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&seg_len.to_be_bytes());
    out.extend_from_slice(&exif);
    out.extend_from_slice(&main[2..]);
    out
}

fn encode_animated_gif(width: u32, height: u32, frames: usize) -> Vec<u8> {
    use image::{Delay, Frame, codecs::gif::GifEncoder};
    let base = photo_like_rgba(width, height);
    let mut encoded = Vec::new();
    {
        let mut encoder = GifEncoder::new(&mut encoded);
        for f in 0..frames {
            let mut img = base.clone();
            let shift = (f * 37) as u8;
            for p in img.pixels_mut() {
                p.0[0] = p.0[0].wrapping_add(shift);
            }
            encoder
                .encode_frame(Frame::from_parts(
                    img,
                    0,
                    0,
                    Delay::from_numer_denom_ms(40, 1),
                ))
                .expect("encode gif frame");
        }
    }
    encoded
}

fn temp_bench_dir(label: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "favum-bench-{label}-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("create temp bench dir");
    dir
}

struct WakeSignal {
    state: Mutex<bool>,
    cv: Condvar,
}

impl WakeSignal {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(false),
            cv: Condvar::new(),
        })
    }

    fn wake_fn(self: &Arc<Self>) -> Arc<dyn Fn() + Send + Sync> {
        let sig = Arc::clone(self);
        Arc::new(move || {
            let mut notified = sig.state.lock().unwrap();
            *notified = true;
            sig.cv.notify_one();
        })
    }

    fn wait_timeout(&self, max_wait: Duration) {
        let mut notified = self.state.lock().unwrap();
        if !*notified {
            let (guard, _) = self.cv.wait_timeout(notified, max_wait).unwrap();
            notified = guard;
        }
        *notified = false;
    }
}

fn collect_worker_covers(
    backend: &mut crate::background::WorkerBackend,
    signal: &WakeSignal,
    expected: usize,
    timeout: Duration,
) -> (Vec<PathBuf>, Duration, Duration) {
    let start = Instant::now();
    let mut ttff = None;
    let mut found = Vec::with_capacity(expected);
    let mut done = 0;
    while done < expected {
        let elapsed = start.elapsed();
        assert!(
            elapsed < timeout,
            "cover scan timed out ({done}/{expected})"
        );
        let events = backend.poll();
        if events.is_empty() {
            signal.wait_timeout((timeout - elapsed).min(Duration::from_millis(25)));
            continue;
        }
        for event in events {
            if let BackgroundEvent::Cover { image, .. } = event {
                done += 1;
                if ttff.is_none() {
                    ttff = Some(start.elapsed());
                }
                if let Some(path) = image {
                    found.push(path);
                }
            }
        }
    }
    let total = start.elapsed();
    (found, ttff.unwrap_or(total), total)
}

fn collect_worker_images(
    backend: &mut crate::background::WorkerBackend,
    signal: &WakeSignal,
    expected: usize,
    timeout: Duration,
) -> (Duration, Duration, usize) {
    let start = Instant::now();
    let mut ttff = None;
    let mut done = 0;
    let mut ok = 0;
    while done < expected {
        let elapsed = start.elapsed();
        assert!(
            elapsed < timeout,
            "image decode timed out ({done}/{expected})"
        );
        let events = backend.poll();
        if events.is_empty() {
            signal.wait_timeout((timeout - elapsed).min(Duration::from_millis(25)));
            continue;
        }
        for event in events {
            if let BackgroundEvent::Image(result) = event {
                done += 1;
                if result.result.is_ok() {
                    ok += 1;
                }
                if ttff.is_none() {
                    ttff = Some(start.elapsed());
                }
            }
        }
    }
    let total = start.elapsed();
    (ttff.unwrap_or(total), total, ok)
}

fn bench_decode_case(
    name: &str,
    path: &Path,
    src_pixels: u64,
    target: (u32, u32),
    iters: (usize, usize, usize),
) {
    let (w, h) = target;
    let (warmup, min_iters, max_iters) = iters;
    let samples = measure_samples(
        warmup,
        min_iters,
        max_iters,
        Duration::from_millis(300),
        || {
            let decoded = crate::imaging::decode(path, w, h)
                .expect("imaging::decode")
                .in_order(PixelOrder::Bgra);
            std::hint::black_box(decoded);
        },
    );
    report_bench_with_mp(name, warmup, src_pixels, samples);
}

#[test]
#[ignore]
fn bench_image_decode_matrix_1080p() {
    let dir = temp_bench_dir("matrix-1080p");
    let jpg = dir.join("sample.jpg");
    let jpg_rot = dir.join("sample_rot6.jpg");
    let png = dir.join("sample.png");
    let webp = dir.join("sample.webp");

    std::fs::write(&jpg, encode_synthetic(image::ImageFormat::Jpeg, 1920, 1080)).unwrap();
    std::fs::write(&jpg_rot, encode_jpeg_exif_orientation_6(1920, 1080)).unwrap();
    std::fs::write(&png, encode_synthetic(image::ImageFormat::Png, 1920, 1080)).unwrap();
    std::fs::write(
        &webp,
        encode_synthetic(image::ImageFormat::WebP, 1920, 1080),
    )
    .unwrap();

    let px = 1920 * 1080;
    bench_decode_case(
        "infra.decode_1080p_jpeg_thumb",
        &jpg,
        px,
        (256, 256),
        (3, 12, 40),
    );
    bench_decode_case(
        "infra.decode_1080p_jpeg_display",
        &jpg,
        px,
        (1920, 1080),
        (3, 12, 40),
    );
    bench_decode_case(
        "infra.decode_1080p_jpeg_rot6_display",
        &jpg_rot,
        px,
        (1920, 1080),
        (3, 10, 30),
    );
    bench_decode_case(
        "infra.decode_1080p_png_thumb",
        &png,
        px,
        (256, 256),
        (3, 10, 30),
    );
    bench_decode_case(
        "infra.decode_1080p_png_display",
        &png,
        px,
        (1920, 1080),
        (3, 10, 30),
    );
    bench_decode_case(
        "infra.decode_1080p_webp_thumb",
        &webp,
        px,
        (256, 256),
        (3, 10, 30),
    );
    bench_decode_case(
        "infra.decode_1080p_webp_display",
        &webp,
        px,
        (1920, 1080),
        (3, 10, 30),
    );
    let bmp = dir.join("sample.bmp");
    std::fs::write(&bmp, encode_synthetic(image::ImageFormat::Bmp, 1920, 1080)).unwrap();
    bench_decode_case(
        "infra.decode_1080p_bmp_thumb",
        &bmp,
        px,
        (256, 256),
        (3, 12, 40),
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore]
fn bench_image_decode_matrix_4k() {
    let dir = temp_bench_dir("matrix-4k");
    let jpg = dir.join("sample_4k.jpg");
    let jpg_exif = dir.join("sample_4k_exif.jpg");
    let png = dir.join("sample_4k.png");
    let bmp = dir.join("sample_4k.bmp");

    std::fs::write(&jpg, encode_synthetic(image::ImageFormat::Jpeg, 3840, 2160)).unwrap();
    std::fs::write(&jpg_exif, encode_jpeg_with_exif_thumb(3840, 2160, 320, 180)).unwrap();
    std::fs::write(&png, encode_synthetic(image::ImageFormat::Png, 3840, 2160)).unwrap();
    std::fs::write(&bmp, encode_synthetic(image::ImageFormat::Bmp, 3840, 2160)).unwrap();

    let px = 3840 * 2160;
    bench_decode_case(
        "infra.decode_4k_jpeg_thumb",
        &jpg,
        px,
        (256, 256),
        (2, 8, 20),
    );
    bench_decode_case(
        "infra.decode_4k_jpeg_exif_thumb",
        &jpg_exif,
        px,
        (256, 256),
        (3, 15, 50),
    );
    bench_decode_case(
        "infra.decode_4k_jpeg_display",
        &jpg,
        px,
        (1920, 1080),
        (2, 8, 20),
    );
    bench_decode_case(
        "infra.decode_4k_png_thumb",
        &png,
        px,
        (256, 256),
        (2, 6, 15),
    );
    bench_decode_case(
        "infra.decode_4k_png_display",
        &png,
        px,
        (1920, 1080),
        (2, 6, 15),
    );
    bench_decode_case(
        "infra.decode_4k_bmp_thumb",
        &bmp,
        px,
        (256, 256),
        (2, 8, 20),
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore]
fn bench_gif_animated_decode() {
    let dir = temp_bench_dir("gif-anim");
    let gif_path = dir.join("anim.gif");
    std::fs::write(&gif_path, encode_animated_gif(480, 360, 12)).unwrap();

    let samples = measure_samples(2, 6, 20, Duration::from_millis(300), || {
        let decoded = crate::imaging::decode_display(&gif_path, 960, 720)
            .expect("decode animated gif")
            .in_order(PixelOrder::Bgra);
        std::hint::black_box(decoded);
    });
    report_bench("infra.decode_gif_anim_12f", 2, samples);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore]
fn bench_resize_and_bgra() {
    use fast_image_resize::{PixelType, Resizer, images::Image};

    let src_buf: Vec<u8> = photo_like_rgba(1920, 1080).into_raw();
    let src = Image::from_vec_u8(1920, 1080, src_buf.clone(), PixelType::U8x4).expect("src");
    let mut resizer = Resizer::new();
    let resize_samples = measure_samples(5, 25, 80, Duration::from_millis(250), || {
        let mut dst = Image::new(256, 144, PixelType::U8x4);
        resizer.resize(&src, &mut dst, None).expect("resize");
        std::hint::black_box(dst.buffer());
    });
    report_bench_with_mp("infra.resize_1080p_to_256", 5, 1920 * 1080, resize_samples);

    let bgra_1080 = measure_samples(5, 25, 80, Duration::from_millis(250), || {
        let img = DecodedImage::rgba([1920, 1080], src_buf.clone());
        let out = img.in_order(PixelOrder::Bgra);
        std::hint::black_box(out);
    });
    report_bench_with_mp("infra.bgra_convert_1080p", 5, 1920 * 1080, bgra_1080);

    let buf_4k: Vec<u8> = photo_like_rgba(3840, 2160).into_raw();
    let bgra_4k = measure_samples(3, 10, 30, Duration::from_millis(250), || {
        let img = DecodedImage::rgba([3840, 2160], buf_4k.clone());
        let out = img.in_order(PixelOrder::Bgra);
        std::hint::black_box(out);
    });
    report_bench_with_mp("infra.bgra_convert_4k", 3, 3840 * 2160, bgra_4k);
}

#[test]
#[ignore]
fn bench_filesystem_scan_2000() {
    let dir = temp_bench_dir("scan-2000");
    let root = std::fs::canonicalize(&dir).expect("canonicalize temp dir");
    for i in 0..2_000 {
        let file = root.join(format!("img_{i:04}.png"));
        std::fs::write(&file, b"").expect("create dummy file");
    }

    let samples = measure_samples(2, 8, 25, Duration::from_millis(300), || {
        let contents = crate::filesystem::scan(&root, &root);
        assert!(contents.error.is_none());
        assert_eq!(contents.images.len(), 2_000);
        std::hint::black_box(contents);
    });
    let _ = std::fs::remove_dir_all(&dir);
    report_bench("infra.filesystem_scan_2000", 2, samples);
}

#[test]
#[ignore]
fn bench_filesystem_scan_10000() {
    let dir = temp_bench_dir("scan-10000");
    let root = std::fs::canonicalize(&dir).expect("canonicalize temp dir");
    for i in 0..10_000 {
        let file = root.join(format!("img_{i:05}.png"));
        std::fs::write(&file, b"").expect("create dummy file");
    }

    let samples = measure_samples(1, 5, 12, Duration::from_millis(400), || {
        let contents = crate::filesystem::scan(&root, &root);
        assert!(contents.error.is_none(), "scan error: {:?}", contents.error);
        assert_eq!(contents.images.len(), 10_000);
        std::hint::black_box(contents);
    });
    let _ = std::fs::remove_dir_all(&dir);
    report_bench("infra.filesystem_scan_10000", 1, samples);
}

#[test]
#[ignore]
fn bench_natural_sort_10000() {
    let base: Vec<PathBuf> = (0..10_000usize)
        .map(|i| {
            let scrambled = (i.wrapping_mul(7919)) % 10_000;
            if i % 3 == 0 {
                PathBuf::from(format!(
                    "C:/lib/vol_{}_page_{}.jpg",
                    scrambled / 100,
                    scrambled % 100
                ))
            } else {
                PathBuf::from(format!(
                    "C:/lib/chapter_{}_img_{}.png",
                    scrambled / 50,
                    scrambled
                ))
            }
        })
        .collect();

    let key_samples = measure_samples(3, 10, 30, Duration::from_millis(250), || {
        let mut items: Vec<_> = base
            .iter()
            .map(|p| {
                let k = crate::filesystem::natural_key(p.file_name().unwrap().to_str().unwrap());
                (k, p)
            })
            .collect();
        items.sort_by(|a, b| a.0.cmp(&b.0));
        std::hint::black_box(items);
    });
    report_bench("infra.natural_sort_key_10000", 3, key_samples);

    let cmp_samples = measure_samples(3, 10, 30, Duration::from_millis(250), || {
        let mut items = base.clone();
        items.sort_by(|a, b| crate::filesystem::natural_cmp_path(a, b));
        std::hint::black_box(items);
    });
    report_bench("infra.natural_sort_cmp_10000", 3, cmp_samples);
}

#[test]
#[ignore]
fn bench_header_list_500() {
    let dir = temp_bench_dir("header-list-500");
    let root = std::fs::canonicalize(&dir).expect("canonicalize temp dir");
    let jpeg_bytes = encode_synthetic(image::ImageFormat::Jpeg, 640, 480);
    for i in 0..500 {
        let file = root.join(format!("img_{i:04}.jpg"));
        std::fs::write(&file, &jpeg_bytes).expect("write jpg");
    }
    let contents = Arc::new(crate::filesystem::scan(&root, &root));
    assert_eq!(contents.images.len(), 500);
    let token = Arc::new(AtomicU64::new(1));
    let stopped = Arc::new(AtomicBool::new(false));

    let samples = measure_samples(1, 6, 15, Duration::from_millis(300), || {
        let meta = crate::background::header_list(Arc::clone(&contents), 1, &token, &stopped)
            .expect("header_list");
        assert_eq!(meta.len(), 500);
        std::hint::black_box(meta);
    });
    report_bench("infra.header_list_500", 1, samples);
    let _ = std::fs::remove_dir_all(&dir);
}

fn write_cbz(path: &Path, pages: usize, img_bytes: &[u8]) {
    let file = File::create(path).expect("create cbz");
    let mut zip = zip::ZipWriter::new(file);
    let opts =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for i in 0..pages {
        zip.start_file(format!("page_{:03}.jpg", i + 1), opts)
            .unwrap();
        zip.write_all(img_bytes).unwrap();
    }
    zip.finish().unwrap();
}

fn write_epub(path: &Path, pages: usize, img_bytes: &[u8]) {
    let file = File::create(path).expect("create epub");
    let mut zip = zip::ZipWriter::new(file);
    let opts =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("META-INF/container.xml", opts).unwrap();
    zip.write_all(br#"<?xml version="1.0"?><container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#).unwrap();

    let mut manifest = String::from(r#"<?xml version="1.0"?><package><manifest>"#);
    let mut spine = String::from("<spine>");
    for i in 0..pages {
        zip.start_file(format!("OEBPS/img/p{i:03}.jpg"), opts)
            .unwrap();
        zip.write_all(img_bytes).unwrap();
        manifest.push_str(&format!(
            r#"<item id="p{i}" href="page{i}.xhtml" media-type="application/xhtml+xml"/>"#
        ));
        spine.push_str(&format!(r#"<itemref idref="p{i}"/>"#));
    }
    manifest.push_str("</manifest>");
    spine.push_str("</spine></package>");
    zip.start_file("OEBPS/content.opf", opts).unwrap();
    zip.write_all(format!("{manifest}{spine}").as_bytes())
        .unwrap();
    for i in 0..pages {
        zip.start_file(format!("OEBPS/page{i}.xhtml"), opts)
            .unwrap();
        zip.write_all(
            format!(
                r#"<?xml version="1.0"?><html xmlns="http://www.w3.org/1999/xhtml"><body><img src="img/p{i:03}.jpg"/></body></html>"#
            )
            .as_bytes(),
        )
        .unwrap();
    }
    zip.finish().unwrap();
}

fn write_vector_pdf(path: &Path, pages: usize) {
    let mut objects = vec![b"1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n".to_vec()];
    let kids: Vec<String> = (0..pages).map(|i| format!("{} 0 R", i + 3)).collect();
    objects.push(
        format!(
            "2 0 obj<</Type/Pages/Count {pages}/Kids[{}]>>endobj\n",
            kids.join(" ")
        )
        .into_bytes(),
    );
    let content_id = pages + 3;
    for i in 0..pages {
        objects.push(
            format!(
                "{} 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Contents {content_id} 0 R>>endobj\n",
                i + 3
            )
            .into_bytes(),
        );
    }
    let mut stream = String::new();
    for row in 0..20 {
        for col in 0..14 {
            let r = (row as f32) / 20.0;
            let g = (col as f32) / 14.0;
            let b = 1.0 - r * 0.5;
            stream.push_str(&format!(
                "{r:.2} {g:.2} {b:.2} rg {} {} 36 36 re f\n",
                20 + col * 40,
                20 + row * 40
            ));
        }
    }
    objects.push(
        format!(
            "{content_id} 0 obj<</Length {}>>stream\n{stream}endstream\nendobj\n",
            stream.len()
        )
        .into_bytes(),
    );

    let mut body = b"%PDF-1.4\n".to_vec();
    let mut offsets = vec![0];
    for object in &objects {
        offsets.push(body.len());
        body.extend_from_slice(object);
    }
    let xref = body.len();
    body.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    body.extend_from_slice(b"0000000000 65535 f \n");
    for offset in offsets.iter().skip(1) {
        body.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    body.extend_from_slice(
        format!(
            "trailer<</Size {}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF",
            objects.len() + 1
        )
        .as_bytes(),
    );
    std::fs::write(path, body).expect("write pdf");
}

#[test]
#[ignore]
fn bench_document_cbz_50() {
    let dir = temp_bench_dir("doc-cbz-50");
    let path = dir.join("book.cbz");
    let page_jpg = encode_synthetic(image::ImageFormat::Jpeg, 1200, 1600);
    write_cbz(&path, 50, &page_jpg);

    let outline_samples = measure_samples(1, 6, 15, Duration::from_millis(300), || {
        crate::document::clear_caches();
        let meta = crate::document::outline(&path, &|| false).expect("cbz outline");
        assert_eq!(meta.len(), 50);
        std::hint::black_box(meta);
    });
    report_bench("infra.doc_cbz_50_outline_cold", 1, outline_samples);

    let _ = crate::document::outline(&path, &|| false).unwrap();
    let mut page = 0u32;
    let frame_samples = measure_samples(3, 15, 40, Duration::from_millis(300), || {
        let frame = crate::document::decode_frame(&path, page % 50, 1920, 1080)
            .expect("cbz frame")
            .in_order(PixelOrder::Bgra);
        page = page.wrapping_add(1);
        std::hint::black_box(frame);
    });
    report_bench("infra.doc_cbz_50_frame_warm", 3, frame_samples);

    crate::document::clear_caches();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore]
fn bench_document_cbz_switch() {
    let dir = temp_bench_dir("doc-cbz-switch");
    let path_a = dir.join("book_a.cbz");
    let path_b = dir.join("book_b.cbz");
    let page_jpg = encode_synthetic(image::ImageFormat::Jpeg, 640, 480);
    write_cbz(&path_a, 100, &page_jpg);
    write_cbz(&path_b, 100, &page_jpg);

    let _ = crate::document::outline(&path_a, &|| false).unwrap();
    let _ = crate::document::outline(&path_b, &|| false).unwrap();
    let mut page = 0u32;
    let samples = measure_samples(3, 12, 30, Duration::from_millis(300), || {
        let f_a = crate::document::decode_frame(&path_a, page % 100, 640, 480)
            .expect("cbz a")
            .in_order(PixelOrder::Bgra);
        let f_b = crate::document::decode_frame(&path_b, page % 100, 640, 480)
            .expect("cbz b")
            .in_order(PixelOrder::Bgra);
        page = page.wrapping_add(1);
        std::hint::black_box((f_a, f_b));
    });
    report_bench("infra.doc_cbz_100_switch_pair", 3, samples);

    crate::document::clear_caches();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore]
fn bench_document_epub_30() {
    let dir = temp_bench_dir("doc-epub-30");
    let path = dir.join("book.epub");
    let page_jpg = encode_synthetic(image::ImageFormat::Jpeg, 1200, 1600);
    write_epub(&path, 30, &page_jpg);

    let outline_samples = measure_samples(1, 6, 15, Duration::from_millis(300), || {
        crate::document::clear_caches();
        let meta = crate::document::outline(&path, &|| false).expect("epub outline");
        assert_eq!(meta.len(), 30);
        std::hint::black_box(meta);
    });
    report_bench("infra.doc_epub_30_outline_cold", 1, outline_samples);

    let _ = crate::document::outline(&path, &|| false).unwrap();
    let mut page = 0u32;
    let frame_samples = measure_samples(3, 15, 40, Duration::from_millis(300), || {
        let frame = crate::document::decode_frame(&path, page % 30, 1920, 1080)
            .expect("epub frame")
            .in_order(PixelOrder::Bgra);
        page = page.wrapping_add(1);
        std::hint::black_box(frame);
    });
    report_bench("infra.doc_epub_30_frame_warm", 3, frame_samples);

    crate::document::clear_caches();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore]
fn bench_document_pdf_20() {
    let dir = temp_bench_dir("doc-pdf-20");
    let path = dir.join("book.pdf");
    write_vector_pdf(&path, 20);

    let outline_samples = measure_samples(1, 6, 15, Duration::from_millis(300), || {
        crate::document::clear_caches();
        let meta = crate::document::outline(&path, &|| false).expect("pdf outline");
        assert_eq!(meta.len(), 20);
        std::hint::black_box(meta);
    });
    report_bench("infra.doc_pdf_20_outline_cold", 1, outline_samples);

    let _ = crate::document::outline(&path, &|| false).unwrap();
    let mut page = 0u32;
    let thumb_samples = measure_samples(2, 10, 30, Duration::from_millis(300), || {
        let frame = crate::document::decode_frame(&path, page % 20, 256, 256)
            .expect("pdf thumb")
            .in_order(PixelOrder::Bgra);
        page = page.wrapping_add(1);
        std::hint::black_box(frame);
    });
    report_bench("infra.doc_pdf_20_frame_thumb", 2, thumb_samples);

    let disp_samples = measure_samples(2, 8, 20, Duration::from_millis(300), || {
        let frame = crate::document::decode_frame(&path, page % 20, 1280, 1800)
            .expect("pdf display")
            .in_order(PixelOrder::Bgra);
        page = page.wrapping_add(1);
        std::hint::black_box(frame);
    });
    report_bench("infra.doc_pdf_20_frame_display", 2, disp_samples);

    crate::document::clear_caches();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore]
fn bench_worker_covers_ttff_and_total() {
    let dir = temp_bench_dir("worker-covers-30");
    let root = std::fs::canonicalize(&dir).expect("canonicalize temp dir");
    let jpeg_bytes = encode_synthetic(image::ImageFormat::Jpeg, 1280, 720);
    let mut folders = Vec::with_capacity(30);
    for i in 0..30 {
        let folder = root.join(format!("book_{i:02}"));
        std::fs::create_dir_all(&folder).expect("create book folder");
        std::fs::write(folder.join("cover.jpg"), &jpeg_bytes).expect("write cover");
        folders.push(folder);
    }

    let rounds = 3usize;
    let mut cover_ttffs = Vec::with_capacity(rounds);
    let mut cover_totals = Vec::with_capacity(rounds);
    let mut disp_ttffs = Vec::with_capacity(rounds);
    let mut disp_totals = Vec::with_capacity(rounds);
    let mut pref_ttffs = Vec::with_capacity(rounds);
    let mut pref_totals = Vec::with_capacity(rounds);

    for r in 0..rounds {
        let signal = WakeSignal::new();
        let mut backend = crate::background::WorkerBackend::new(signal.wake_fn());
        backend.set_scope(root.clone());

        let epoch = Epoch::new((r + 1) as u64);
        for folder in &folders {
            backend.scan_cover(epoch, root.clone(), folder.clone());
        }
        let (covers, c_ttff, c_total) = collect_worker_covers(
            &mut backend,
            &signal,
            folders.len(),
            Duration::from_secs(15),
        );
        cover_ttffs.push(c_ttff.as_secs_f64() * 1000.0);
        cover_totals.push(c_total.as_secs_f64() * 1000.0);

        let generation = Generation::new((r * 2 + 1) as u64);
        backend.set_generation(generation);
        let requests: Vec<ImageRequest> = covers
            .iter()
            .map(|path| ImageRequest {
                path: path.clone(),
                width: 256,
                height: 256,
                generation,
                frame: None,
                scope: None,
            })
            .collect();

        backend.replace_images(requests.clone(), vec![]);
        let (d_ttff, d_total, d_ok) = collect_worker_images(
            &mut backend,
            &signal,
            requests.len(),
            Duration::from_secs(30),
        );
        assert_eq!(d_ok, requests.len());
        disp_ttffs.push(d_ttff.as_secs_f64() * 1000.0);
        disp_totals.push(d_total.as_secs_f64() * 1000.0);

        let generation2 = Generation::new((r * 2 + 2) as u64);
        backend.set_generation(generation2);
        let subset: Vec<ImageRequest> = requests
            .into_iter()
            .take(12)
            .map(|mut req| {
                req.generation = generation2;
                req
            })
            .collect();
        backend.replace_images(vec![], subset.clone());
        let (p_ttff, p_total, p_ok) =
            collect_worker_images(&mut backend, &signal, subset.len(), Duration::from_secs(30));
        assert_eq!(p_ok, subset.len());
        pref_ttffs.push(p_ttff.as_secs_f64() * 1000.0);
        pref_totals.push(p_total.as_secs_f64() * 1000.0);
    }

    println!(
        "BENCH infra.worker_cover_scan_30: n={rounds} ttff={:.3}ms total={:.3}ms",
        median_f64(&mut cover_ttffs),
        median_f64(&mut cover_totals)
    );
    println!(
        "BENCH infra.worker_cover_decode_display_30: n={rounds} ttff={:.3}ms total={:.3}ms",
        median_f64(&mut disp_ttffs),
        median_f64(&mut disp_totals)
    );
    println!(
        "BENCH infra.worker_cover_decode_prefetch_12: n={rounds} ttff={:.3}ms total={:.3}ms",
        median_f64(&mut pref_ttffs),
        median_f64(&mut pref_totals)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

fn run_scroll_churn_once(steps: usize, window: usize) -> (usize, f64, f64) {
    let executed = Arc::new(AtomicUsize::new(0));
    let executed_in_worker = executed.clone();
    let signal = WakeSignal::new();
    let mut backend = crate::background::WorkerBackend::with_loader(
        signal.wake_fn(),
        PixelOrder::Bgra,
        2,
        move |_req| {
            executed_in_worker.fetch_add(1, Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(12));
            Ok(DecodedImage::rgba([2, 2], vec![255; 16]))
        },
    );

    let generation = Generation::new(1);
    backend.set_generation(generation);
    let start = Instant::now();
    let mut final_paths = Vec::with_capacity(window);

    for step in 0..steps {
        let base = step * 4;
        let display: Vec<ImageRequest> = (base..base + window)
            .map(|i| ImageRequest {
                path: format!("virtual/img_{i:04}.png").into(),
                width: 256,
                height: 256,
                generation,
                frame: None,
                scope: None,
            })
            .collect();
        if step + 1 == steps {
            final_paths = display.iter().map(|r| r.path.clone()).collect();
        }
        backend.replace_images(display, vec![]);
        std::thread::sleep(Duration::from_millis(5));
        let _ = backend.poll();
    }

    let final_set: std::collections::HashSet<_> = final_paths.into_iter().collect();
    let mut remaining = final_set.clone();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !remaining.is_empty() {
        let now = Instant::now();
        assert!(now < deadline, "scroll churn timed out");
        let events = backend.poll();
        if events.is_empty() {
            signal.wait_timeout((deadline - now).min(Duration::from_millis(25)));
            continue;
        }
        for event in events {
            if let BackgroundEvent::Image(result) = event {
                remaining.remove(&result.request.path);
            }
        }
    }

    let total_ms = start.elapsed().as_secs_f64() * 1000.0;
    let executed_count = executed.load(Ordering::Relaxed);
    let waste_ratio = executed_count as f64 / final_set.len() as f64;
    (executed_count, waste_ratio, total_ms)
}

#[test]
#[ignore]
fn bench_worker_scroll_churn() {
    let rounds = 3usize;
    let steps = 20usize;
    let window = 10usize;
    let mut totals = Vec::with_capacity(rounds);
    let mut wastes = Vec::with_capacity(rounds);
    let mut last_exec = 0;

    for _ in 0..rounds {
        let (exec, waste, total) = run_scroll_churn_once(steps, window);
        last_exec = exec;
        wastes.push(waste);
        totals.push(total);
    }

    println!(
        "BENCH infra.worker_scroll_churn: n={rounds} steps={steps} final={window} executed={last_exec} waste_ratio={:.2} total={:.3}ms",
        median_f64(&mut wastes),
        median_f64(&mut totals)
    );
}

#[test]
#[ignore]
fn bench_real_folder_scenario() {
    let Some(raw) = std::env::var_os("FAVUM_BENCH_DIR") else {
        println!("BENCH infra.real_folder_scenario: skipped (set FAVUM_BENCH_DIR)");
        return;
    };
    let root = std::fs::canonicalize(raw).expect("canonicalize FAVUM_BENCH_DIR");
    let scan_start = Instant::now();
    let contents = crate::filesystem::scan(&root, &root);
    assert!(contents.error.is_none(), "scan error: {:?}", contents.error);
    let scan_ms = scan_start.elapsed().as_secs_f64() * 1000.0;

    let signal = WakeSignal::new();
    let mut backend = crate::background::WorkerBackend::new(signal.wake_fn());
    backend.set_scope(root.clone());

    let limit_override = std::env::var("FAVUM_BENCH_LIMIT")
        .ok()
        .and_then(|s| s.parse::<usize>().ok());
    let cover_limit = limit_override.unwrap_or(50);
    let decode_limit = limit_override.unwrap_or(30);
    let folders: Vec<_> = if cover_limit == 0 {
        contents.folders.clone()
    } else {
        contents.folders.iter().take(cover_limit).cloned().collect()
    };
    let (cover_paths, cover_ttff_ms, cover_total_ms) = if folders.is_empty() {
        (Vec::new(), 0.0, 0.0)
    } else {
        let epoch = Epoch::new(1);
        for folder in &folders {
            backend.scan_cover(epoch, root.clone(), folder.clone());
        }
        let (found, ttff, total) = collect_worker_covers(
            &mut backend,
            &signal,
            folders.len(),
            Duration::from_secs(30),
        );
        (
            found,
            ttff.as_secs_f64() * 1000.0,
            total.as_secs_f64() * 1000.0,
        )
    };

    let targets: Vec<_> = if !contents.images.is_empty() {
        let iter = contents.images.iter().map(|i| i.path.clone());
        if decode_limit == 0 {
            iter.collect()
        } else {
            iter.take(decode_limit).collect()
        }
    } else if decode_limit == 0 {
        cover_paths
    } else {
        cover_paths.into_iter().take(decode_limit).collect()
    };

    let (decode_ttff_ms, decode_total_ms, decode_ok) = if targets.is_empty() {
        (0.0, 0.0, 0)
    } else {
        let generation = Generation::new(1);
        backend.set_generation(generation);
        let requests: Vec<ImageRequest> = targets
            .iter()
            .map(|path| ImageRequest {
                path: path.clone(),
                width: 256,
                height: 256,
                generation,
                frame: None,
                scope: None,
            })
            .collect();
        backend.replace_images(requests, vec![]);
        let (ttff, total, ok) = collect_worker_images(
            &mut backend,
            &signal,
            targets.len(),
            Duration::from_secs(60),
        );
        (
            ttff.as_secs_f64() * 1000.0,
            total.as_secs_f64() * 1000.0,
            ok,
        )
    };

    println!(
        "BENCH infra.real_folder_scenario: images={} folders={} scan={scan_ms:.3}ms cover_n={} cover_ttff={cover_ttff_ms:.3}ms cover_total={cover_total_ms:.3}ms decode_n={} decode_ok={decode_ok} decode_ttff={decode_ttff_ms:.3}ms decode_total={decode_total_ms:.3}ms",
        contents.images.len(),
        contents.folders.len(),
        folders.len(),
        targets.len()
    );
}
