use std::time::{Duration, Instant};

fn report_bench(name: &str, mut samples: Vec<Duration>) {
    assert!(!samples.is_empty(), "{name}: no samples");
    samples.sort();
    let count = samples.len();
    let total: Duration = samples.iter().copied().sum();
    let avg_ms = total.as_secs_f64() * 1000.0 / count as f64;
    let p50_ms = samples[count / 2].as_secs_f64() * 1000.0;
    let p95_idx = ((count as f64) * 0.95).ceil() as usize;
    let p95_ms = samples[p95_idx.saturating_sub(1).min(count - 1)].as_secs_f64() * 1000.0;
    let max_ms = samples[count - 1].as_secs_f64() * 1000.0;
    println!(
        "BENCH {name}: n={count} avg={avg_ms:.3}ms p50={p50_ms:.3}ms p95={p95_ms:.3}ms max={max_ms:.3}ms"
    );
}

fn synthetic_rgba(width: u32, height: u32) -> image::RgbaImage {
    image::RgbaImage::from_fn(width, height, |x, y| {
        image::Rgba([(x % 256) as u8, (y % 256) as u8, ((x ^ y) % 256) as u8, 255])
    })
}

fn encode_synthetic(format: image::ImageFormat, width: u32, height: u32) -> Vec<u8> {
    let img = synthetic_rgba(width, height);
    let mut encoded = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut encoded);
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

fn temp_bench_dir(label: &str) -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("pixhive-bench-{label}-{nanos}"));
    std::fs::create_dir_all(&dir).expect("create temp bench dir");
    dir
}

#[test]
#[ignore]
fn bench_png_decode_1920x1080() {
    let encoded = encode_synthetic(image::ImageFormat::Png, 1920, 1080);

    let mut samples = Vec::with_capacity(20);
    for _ in 0..20 {
        let start = Instant::now();
        let decoded = image::load_from_memory(&encoded).expect("decode synthetic png");
        std::hint::black_box(decoded);
        samples.push(start.elapsed());
    }
    report_bench("infra.png_decode_1920x1080", samples);
}

#[test]
#[ignore]
fn bench_jpeg_decode_1920x1080() {
    let encoded = encode_synthetic(image::ImageFormat::Jpeg, 1920, 1080);

    let mut samples = Vec::with_capacity(20);
    for _ in 0..20 {
        let start = Instant::now();
        let decoded = image::load_from_memory(&encoded).expect("decode synthetic jpeg");
        std::hint::black_box(decoded);
        samples.push(start.elapsed());
    }
    report_bench("infra.jpeg_decode_1920x1080", samples);
}

#[test]
#[ignore]
fn bench_imaging_decode_png_file() {
    let dir = temp_bench_dir("imaging-png");
    let path = dir.join("sample.png");
    std::fs::write(&path, encode_synthetic(image::ImageFormat::Png, 1920, 1080))
        .expect("write synthetic png");

    let mut samples = Vec::with_capacity(20);
    for _ in 0..20 {
        let start = Instant::now();
        let decoded = crate::imaging::decode(&path, 320, 180).expect("imaging::decode png");
        std::hint::black_box(decoded);
        samples.push(start.elapsed());
    }
    let _ = std::fs::remove_dir_all(&dir);
    report_bench("infra.imaging_decode_png_file_thumb", samples);
}

#[test]
#[ignore]
fn bench_imaging_decode_jpeg_file() {
    let dir = temp_bench_dir("imaging-jpeg");
    let path = dir.join("sample.jpg");
    std::fs::write(
        &path,
        encode_synthetic(image::ImageFormat::Jpeg, 1920, 1080),
    )
    .expect("write synthetic jpeg");

    let mut samples = Vec::with_capacity(20);
    for _ in 0..20 {
        let start = Instant::now();
        let decoded = crate::imaging::decode(&path, 320, 180).expect("imaging::decode jpeg");
        std::hint::black_box(decoded);
        samples.push(start.elapsed());
    }
    let _ = std::fs::remove_dir_all(&dir);
    report_bench("infra.imaging_decode_jpeg_file_thumb", samples);
}

#[test]
#[ignore]
fn bench_resize_1920x1080_to_320x180() {
    use fast_image_resize::{PixelType, Resizer, images::Image};
    let src_buf: Vec<u8> = (0..(1920 * 1080 * 4)).map(|i| (i % 251) as u8).collect();
    let src = Image::from_vec_u8(1920, 1080, src_buf, PixelType::U8x4).expect("src image");
    let mut resizer = Resizer::new();

    let mut samples = Vec::with_capacity(30);
    for _ in 0..30 {
        let mut dst = Image::new(320, 180, PixelType::U8x4);
        let start = Instant::now();
        resizer.resize(&src, &mut dst, None).expect("resize");
        std::hint::black_box(dst.buffer());
        samples.push(start.elapsed());
    }
    report_bench("infra.resize_1920x1080_to_320x180", samples);
}

#[test]
#[ignore]
fn bench_scan_folder_2000() {
    let dir = temp_bench_dir("scan-2000");
    for i in 0..2000 {
        let file = dir.join(format!("img_{i:04}.png"));
        std::fs::write(&file, b"").expect("create dummy file");
    }

    let mut samples = Vec::with_capacity(10);
    for _ in 0..10 {
        let start = Instant::now();
        let mut entries: Vec<_> = std::fs::read_dir(&dir)
            .expect("read_dir")
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();
        entries.sort();
        std::hint::black_box(entries);
        samples.push(start.elapsed());
    }
    let _ = std::fs::remove_dir_all(&dir);
    report_bench("infra.scan_folder_2000", samples);
}
