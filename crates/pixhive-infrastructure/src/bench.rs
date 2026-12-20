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

#[test]
#[ignore]
fn bench_png_decode_1920x1080() {
    let img = image::RgbaImage::from_fn(1920, 1080, |x, y| {
        image::Rgba([(x % 256) as u8, (y % 256) as u8, ((x ^ y) % 256) as u8, 255])
    });
    let mut encoded = Vec::new();
    {
        let mut cursor = std::io::Cursor::new(&mut encoded);
        img.write_to(&mut cursor, image::ImageFormat::Png)
            .expect("encode synthetic png");
    }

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
