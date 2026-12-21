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

#[test]
#[ignore]
fn bench_large_image_decode_4k() {
    let dir = temp_bench_dir("imaging-4k");
    let png_path = dir.join("sample_4k.png");
    let jpg_path = dir.join("sample_4k.jpg");
    std::fs::write(
        &png_path,
        encode_synthetic(image::ImageFormat::Png, 3840, 2160),
    )
    .expect("write synthetic 4k png");
    std::fs::write(
        &jpg_path,
        encode_synthetic(image::ImageFormat::Jpeg, 3840, 2160),
    )
    .expect("write synthetic 4k jpeg");

    let cases = [
        ("infra.imaging_4k_png_thumb", &png_path, 320u32, 180u32),
        ("infra.imaging_4k_png_display", &png_path, 1920u32, 1080u32),
        ("infra.imaging_4k_jpeg_thumb", &jpg_path, 320u32, 180u32),
        ("infra.imaging_4k_jpeg_display", &jpg_path, 1920u32, 1080u32),
    ];

    for (name, path, w, h) in cases {
        let mut samples = Vec::with_capacity(8);
        for _ in 0..8 {
            let start = Instant::now();
            let decoded = crate::imaging::decode(path, w, h).expect("decode 4k image");
            std::hint::black_box(decoded);
            samples.push(start.elapsed());
        }
        report_bench(name, samples);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore]
fn bench_scan_folder_10000() {
    let dir = temp_bench_dir("scan-10000");
    let root = std::fs::canonicalize(&dir).expect("canonicalize temp dir");
    for i in 0..10_000 {
        let file = root.join(format!("img_{i:05}.png"));
        std::fs::write(&file, b"").expect("create dummy file");
    }

    let mut samples = Vec::with_capacity(5);
    for _ in 0..5 {
        let start = Instant::now();
        let contents = crate::filesystem::scan(&root, &root);
        assert!(contents.error.is_none(), "scan error: {:?}", contents.error);
        assert_eq!(contents.images.len(), 10_000);
        std::hint::black_box(contents);
        samples.push(start.elapsed());
    }
    let _ = std::fs::remove_dir_all(&dir);
    report_bench("infra.filesystem_scan_10000", samples);
}

fn collect_worker_covers(
    backend: &mut crate::background::WorkerBackend,
    expected: usize,
    timeout: Duration,
) -> (Vec<std::path::PathBuf>, Duration, Duration) {
    use pixhive_application::ports::{BackgroundEvent, BackgroundPort};
    let start = Instant::now();
    let mut ttff = None;
    let mut found = Vec::with_capacity(expected);
    let mut done = 0;
    while done < expected {
        assert!(
            start.elapsed() < timeout,
            "cover scan timed out ({done}/{expected})"
        );
        let events = backend.poll();
        if events.is_empty() {
            std::thread::sleep(Duration::from_millis(1));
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
    expected: usize,
    timeout: Duration,
) -> (Duration, Duration, usize) {
    use pixhive_application::ports::{BackgroundEvent, BackgroundPort};
    let start = Instant::now();
    let mut ttff = None;
    let mut done = 0;
    let mut ok = 0;
    while done < expected {
        assert!(
            start.elapsed() < timeout,
            "image decode timed out ({done}/{expected})"
        );
        let events = backend.poll();
        if events.is_empty() {
            std::thread::sleep(Duration::from_millis(1));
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

#[test]
#[ignore]
fn bench_worker_covers_ttff_and_total() {
    use pixhive_application::{
        ids::{Epoch, Generation},
        loading::ImageRequest,
        ports::BackgroundPort,
    };
    use std::sync::Arc;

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

    let mut backend = crate::background::WorkerBackend::new(Arc::new(|| {}));
    backend.set_scope(root.clone());

    let epoch = Epoch::new(1);
    for folder in &folders {
        backend.scan_cover(epoch, root.clone(), folder.clone());
    }
    let (covers, cover_ttff, cover_total) =
        collect_worker_covers(&mut backend, folders.len(), Duration::from_secs(15));

    let generation = Generation::new(1);
    backend.set_generation(generation);
    let requests: Vec<ImageRequest> = covers
        .iter()
        .map(|path| ImageRequest {
            path: path.clone(),
            width: 320,
            height: 180,
            generation,
            frame: None,
            scope: None,
        })
        .collect();

    // Display lane (parallel across workers)
    backend.replace_images(requests.clone(), vec![]);
    let (disp_ttff, disp_total, disp_ok) =
        collect_worker_images(&mut backend, requests.len(), Duration::from_secs(30));

    // Prefetch lane (intentionally serialized to 1 ahead worker)
    let subset = requests.iter().take(12).cloned().collect::<Vec<_>>();
    let generation2 = Generation::new(2);
    backend.set_generation(generation2);
    let subset_g2: Vec<ImageRequest> = subset
        .into_iter()
        .map(|mut r| {
            r.generation = generation2;
            r
        })
        .collect();
    backend.replace_images(vec![], subset_g2.clone());
    let (pref_ttff, pref_total, pref_ok) =
        collect_worker_images(&mut backend, subset_g2.len(), Duration::from_secs(30));

    println!(
        "BENCH infra.worker_cover_scan_30: n={} ttff={:.3}ms total={:.3}ms",
        folders.len(),
        cover_ttff.as_secs_f64() * 1000.0,
        cover_total.as_secs_f64() * 1000.0
    );
    println!(
        "BENCH infra.worker_cover_decode_display_30: n={} ok={} ttff={:.3}ms total={:.3}ms",
        requests.len(),
        disp_ok,
        disp_ttff.as_secs_f64() * 1000.0,
        disp_total.as_secs_f64() * 1000.0
    );
    println!(
        "BENCH infra.worker_cover_decode_prefetch_12: n={} ok={} ttff={:.3}ms total={:.3}ms",
        subset_g2.len(),
        pref_ok,
        pref_ttff.as_secs_f64() * 1000.0,
        pref_total.as_secs_f64() * 1000.0
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore]
fn bench_worker_scroll_churn() {
    use pixhive_application::{
        ids::Generation,
        loading::{DecodedImage, ImageRequest, PixelOrder},
        ports::{BackgroundEvent, BackgroundPort},
    };
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    let executed = Arc::new(AtomicUsize::new(0));
    let executed_in_worker = executed.clone();
    let mut backend = crate::background::WorkerBackend::with_loader(
        Arc::new(|| {}),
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
    let steps = 20usize;
    let window = 10usize;
    let mut final_paths = Vec::with_capacity(window);

    for step in 0..steps {
        let base = step * 4;
        let display: Vec<ImageRequest> = (base..base + window)
            .map(|i| ImageRequest {
                path: format!("virtual/img_{i:04}.png").into(),
                width: 320,
                height: 180,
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
        assert!(Instant::now() < deadline, "scroll churn timed out");
        let events = backend.poll();
        if events.is_empty() {
            std::thread::sleep(Duration::from_millis(1));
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
    println!(
        "BENCH infra.worker_scroll_churn: steps={steps} final={} executed={executed_count} waste_ratio={waste_ratio:.2} total={total_ms:.3}ms",
        final_set.len()
    );
}

#[test]
#[ignore]
fn bench_real_folder_scenario() {
    use pixhive_application::{
        ids::{Epoch, Generation},
        loading::ImageRequest,
        ports::BackgroundPort,
    };
    use std::sync::Arc;

    let Some(raw) = std::env::var_os("PIXHIVE_BENCH_DIR") else {
        println!("BENCH infra.real_folder_scenario: skipped (set PIXHIVE_BENCH_DIR)");
        return;
    };
    let root = std::fs::canonicalize(raw).expect("canonicalize PIXHIVE_BENCH_DIR");
    let scan_start = Instant::now();
    let contents = crate::filesystem::scan(&root, &root);
    assert!(contents.error.is_none(), "scan error: {:?}", contents.error);
    let scan_ms = scan_start.elapsed().as_secs_f64() * 1000.0;

    let mut backend = crate::background::WorkerBackend::new(Arc::new(|| {}));
    backend.set_scope(root.clone());

    let limit_override = std::env::var("PIXHIVE_BENCH_LIMIT")
        .ok()
        .and_then(|s| s.parse::<usize>().ok());
    let cover_limit = limit_override.unwrap_or(50);
    let decode_limit = limit_override.unwrap_or(30);
    let cover_iter = contents.folders.iter();
    let folders: Vec<_> = if cover_limit == 0 {
        cover_iter.cloned().collect()
    } else {
        cover_iter.take(cover_limit).cloned().collect()
    };
    let (cover_paths, cover_ttff_ms, cover_total_ms) = if folders.is_empty() {
        (Vec::new(), 0.0, 0.0)
    } else {
        let epoch = Epoch::new(1);
        for folder in &folders {
            backend.scan_cover(epoch, root.clone(), folder.clone());
        }
        let (found, ttff, total) =
            collect_worker_covers(&mut backend, folders.len(), Duration::from_secs(30));
        (
            found,
            ttff.as_secs_f64() * 1000.0,
            total.as_secs_f64() * 1000.0,
        )
    };

    let targets: Vec<_> = if !contents.images.is_empty() {
        if decode_limit == 0 {
            contents.images.iter().map(|i| i.path.clone()).collect()
        } else {
            contents
                .images
                .iter()
                .take(decode_limit)
                .map(|i| i.path.clone())
                .collect()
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
                width: 320,
                height: 180,
                generation,
                frame: None,
                scope: None,
            })
            .collect();
        backend.replace_images(requests, vec![]);
        let (ttff, total, ok) =
            collect_worker_images(&mut backend, targets.len(), Duration::from_secs(60));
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
