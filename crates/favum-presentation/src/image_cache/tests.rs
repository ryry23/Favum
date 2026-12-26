use super::*;
use favum_application::loading::DecodedImage;
fn request(name: &str) -> ImageRequest {
    ImageRequest {
        path: name.into(),
        width: 256,
        height: 256,
        generation: favum_application::ids::Generation::new(0),
        frame: None,
        scope: None,
    }
}
fn result(r: &ImageRequest) -> ImageResult {
    ImageResult {
        request: r.clone(),
        result: Ok(DecodedImage::rgba([1, 1], vec![255, 0, 20, 128])),
    }
}
#[test]
fn backtracking_reuses_both_buffers_and_budget_never_splits_a_pair() {
    let mut cache = ImageCache::default();
    let a = vec![request("a"), request("b")];
    let b = vec![request("c"), request("d")];
    let c = vec![request("e"), request("f")];
    cache.accept(a.iter().map(result).collect());
    cache.present(&a, &[0.5, 0.5]);
    let groups = vec![b.clone(), c.clone()];
    let limit = 8 + 2 * 256 * 256 * 4;
    assert_eq!(cache.fit_groups(&a, &groups, limit), b);
    assert!(cache.fit_groups(&a, &groups, limit - 1).is_empty());
    assert_eq!(
        cache.prepare_view(&a, &groups, false, |_| {}).1,
        [b.clone(), c.clone()].concat()
    );
    let ids = a
        .iter()
        .map(|r| cache.get(r).unwrap().id)
        .collect::<Vec<_>>();
    cache.accept(b.iter().map(result).collect());
    cache.present(&b, &[0.5, 0.5]);
    let mut released = 0;
    assert!(
        cache
            .prepare_view(&b, std::slice::from_ref(&a), false, |_| released += 1)
            .1
            .is_empty()
    );
    assert_eq!(released, 2);
    cache.present(&a, &[0.5, 0.5]);
    assert!(
        cache
            .prepare_view(&a, std::slice::from_ref(&b), false, |_| {})
            .1
            .is_empty()
    );
    assert_eq!(
        a.iter()
            .map(|r| cache.get(r).unwrap().id)
            .collect::<Vec<_>>(),
        ids
    );
    let large: Vec<_> = (0..22)
        .map(|i| ImageRequest {
            width: 4096,
            height: 4096,
            ..request(&format!("large{i}"))
        })
        .collect();
    cache.present(&[], &[]);
    let neighbors = large[2..].chunks(2).map(|g| g.to_vec()).collect::<Vec<_>>();
    assert_eq!(
        cache.fit_groups(&large[..2], &neighbors, CACHE_BYTES).len(),
        14
    );
}
#[test]
fn commits_pairs_only_when_complete_and_skips_superseded_units() {
    let mut cache = ImageCache::default();
    let a = vec![request("a"), request("b")];
    let b = vec![request("c"), request("d")];
    let c = vec![request("e"), request("f")];
    cache.accept(vec![result(&a[1])]);
    cache.present(&a, &[0.5, 0.7]);
    assert!(
        cache.displayed().0.is_empty(),
        "Initial partial pair stays blank"
    );
    cache.accept(vec![result(&a[0])]);
    cache.present(&a, &[0.5, 0.7]);
    assert_eq!(cache.displayed().0, a);
    cache.prepare(&b, &c, |_| panic!("Displayed pair must stay resident"));
    cache.accept(vec![result(&b[0])]);
    cache.present(&b, &[0.8, 0.8]);
    assert_eq!(cache.displayed(), (a.as_slice(), &[0.5, 0.7][..]));
    assert_eq!(cache.prepare(&b, &c, |_| {}).1, vec![b[1].clone()]);
    cache.accept(vec![result(&b[1]), result(&c[1])]);
    cache.present(&c, &[0.6, 0.6]);
    assert_eq!(
        cache.displayed().0,
        a,
        "Late completion must not show skipped pair"
    );
    cache.prepare(&c, &[], |_| {});
    cache.accept(vec![result(&c[0])]);
    cache.present(&c, &[0.6, 0.6]);
    let mut retired = 0;
    cache.prepare(&c, &[], |_| retired += 1);
    assert_eq!(retired, 2);
    assert_eq!(cache.displayed().0, c);
}
#[test]
fn resize_failure_close_and_folder_change_do_not_leave_stale_images() {
    let mut cache = ImageCache::default();
    let a = vec![request("a"), request("b")];
    cache.accept(a.iter().map(result).collect());
    cache.present(&a, &[0.5, 0.5]);
    let resized: Vec<_> = a
        .iter()
        .map(|r| ImageRequest {
            width: 512,
            height: 512,
            ..r.clone()
        })
        .collect();
    cache.present(&resized, &[0.5, 0.5]);
    cache.prepare(&resized, &[], |_| {});
    assert_eq!(cache.displayed().0, a);
    cache.accept(vec![
        result(&resized[0]),
        ImageResult {
            request: resized[1].clone(),
            result: Err(favum_application::error::ViewerError::ImageUnreadable),
        },
    ]);
    cache.present(&resized, &[0.5, 0.5]);
    assert_eq!(
        cache.displayed().0,
        resized,
        "Failure is a terminal placeholder"
    );
    let other = vec![ImageRequest {
        generation: favum_application::ids::Generation::new(1),
        ..request("other")
    }];
    cache.present(&other, &[1.]);
    cache.prepare(&other, &[], |_| {});
    assert!(cache.displayed().0.is_empty());
    assert!(cache.ready.is_empty());
    cache.accept(vec![result(&other[0])]);
    cache.present(&other, &[1.]);
    cache.present(&[], &[]);
    cache.prepare(&[], &[], |_| {});
    assert!(cache.displayed().0.is_empty());
    assert!(cache.ready.is_empty());
}
#[test]
fn keeps_pixel_bytes_and_reuses_prefetch() {
    let mut cache = ImageCache::default();
    let a = vec![request("a")];
    let b = vec![request("b")];
    assert_eq!(cache.prepare(&a, &b, |_| {}).1, a);
    cache.accept(vec![result(&a[0])]);
    assert_eq!(
        cache.get(&a[0]).unwrap().as_bytes(0).unwrap(),
        &[255, 0, 20, 128]
    );
    assert_eq!(cache.prepare(&a, &b, |_| {}).1, b);
    cache.accept(vec![result(&b[0])]);
    let id = cache.get(&b[0]).unwrap().id;
    let mut retired = 0;
    assert!(cache.prepare(&b, &[], |_| retired += 1).1.is_empty());
    assert_eq!(retired, 1);
    assert_eq!(cache.get(&b[0]).unwrap().id, id);
    let changed = vec![ImageRequest {
        generation: favum_application::ids::Generation::new(1),
        ..b[0].clone()
    }];
    assert_eq!(cache.prepare(&changed, &[], |_| {}).1, changed);
    assert!(cache.get(&b[0]).is_none());
}
fn sized(r: &ImageRequest, width: u32, height: u32) -> ImageResult {
    ImageResult {
        request: r.clone(),
        result: Ok(DecodedImage::rgba(
            [width as usize, height as usize],
            vec![255; (width * height * 4) as usize],
        )),
    }
}
fn at(name: &str, edge: u32) -> ImageRequest {
    ImageRequest {
        width: edge,
        height: edge,
        ..request(name)
    }
}
#[test]
fn resize_reuses_native_pixels_and_modest_downscales() {
    let mut cache = ImageCache::default();
    let native = at("small", 2048);
    let sharp = at("photo", 4096);
    let medium = at("photo", 3072);
    cache.accept(vec![
        sized(&native, 100, 50),
        sized(&sharp, 4096, 1),
        sized(&medium, 3072, 1),
    ]);
    assert_eq!(cache.resolve(&at("small", 4096)), native);
    assert_eq!(cache.resolve(&at("small", 256)), native);
    // 3072 is within 1.5× of 2560 and exactly 1.5× of 2048; 4096 is not.
    assert_eq!(cache.resolve(&at("photo", 2560)), medium);
    assert_eq!(cache.resolve(&at("photo", 2048)), medium);
    assert_eq!(cache.resolve(&at("photo", 1920)), at("photo", 1920));
    assert_eq!(cache.resolve(&at("photo", 4096)), sharp);
    let other = ImageRequest {
        generation: favum_application::ids::Generation::new(1),
        ..medium.clone()
    };
    assert_eq!(cache.resolve(&other), other);
    assert_eq!(cache.resolve(&at("other", 2560)), at("other", 2560));
    cache.errors.insert(at("photo", 2048));
    assert_eq!(cache.resolve(&at("photo", 2048)).width, 2048);
    let reused = cache.resolve(&at("photo", 2560));
    assert!(
        cache
            .prepare_view(&[reused], &[], false, |_| {})
            .1
            .is_empty()
    );
}
#[test]
fn portrait_frame_reuses_a_modest_downscale_and_native_pixels() {
    let mut cache = ImageCache::default();
    let tall = ImageRequest {
        width: 2048,
        height: 1280,
        ..request("page")
    };
    cache.accept(vec![sized(&tall, 640, 1280)]);
    let shorter = ImageRequest {
        width: 2048,
        height: 1024,
        ..tall.clone()
    };
    let taller = ImageRequest {
        width: 2048,
        height: 4096,
        ..tall.clone()
    };
    assert_eq!(cache.resolve(&shorter), tall);
    assert_eq!(cache.resolve(&taller), taller);
    let small = ImageRequest {
        width: 2048,
        height: 1280,
        ..request("tiny")
    };
    cache.accept(vec![sized(&small, 100, 50)]);
    let grown = ImageRequest {
        width: 2048,
        height: 4096,
        ..small.clone()
    };
    assert_eq!(cache.resolve(&grown), small);
}
#[test]
#[ignore]
fn bench_image_cache_scroll_1000() {
    use std::time::{Duration, Instant};

    let mut cache = ImageCache::default();
    let all: Vec<ImageRequest> = (0..1000)
        .map(|i| request(&format!("img_{i:04}.png")))
        .collect();
    cache.accept(all.iter().map(result).collect());

    let window = 60usize;
    let warmup = 15usize;
    let steps = 100usize;
    let mut samples = Vec::with_capacity(steps);
    let mut alloc = crate::alloc_counter::AllocStats::default();
    for step in 0..(warmup + steps) {
        let start_idx = (step * 8) % (all.len() - window);
        let current = &all[start_idx..start_idx + window];
        let groups: Vec<Vec<ImageRequest>> = all
            [start_idx + window..(start_idx + window + 20).min(all.len())]
            .iter()
            .cloned()
            .map(|r| vec![r])
            .collect();
        if step == warmup {
            let (_, stats) = crate::alloc_counter::measure_alloc(|| {
                for r in current {
                    std::hint::black_box(cache.resolve(r));
                }
                let (keep, missing) = cache.prepare_view(current, &groups, false, |_| {});
                std::hint::black_box((keep, missing));
            });
            alloc = stats;
        } else {
            let t0 = Instant::now();
            for r in current {
                std::hint::black_box(cache.resolve(r));
            }
            let (keep, missing) = cache.prepare_view(current, &groups, false, |_| {});
            std::hint::black_box((keep, missing));
            let elapsed = t0.elapsed();
            if step > warmup {
                samples.push(elapsed);
            }
        }
    }
    samples.sort();
    let count = samples.len();
    let total: Duration = samples.iter().copied().sum();
    let avg_ms = total.as_secs_f64() * 1000.0 / count as f64;
    let p25_idx = ((count as f64) * 0.25).ceil() as usize;
    let p75_idx = ((count as f64) * 0.75).ceil() as usize;
    let p95_idx = ((count as f64) * 0.95).ceil() as usize;
    let p25_ms = samples[p25_idx.saturating_sub(1).min(count - 1)].as_secs_f64() * 1000.0;
    let p50_ms = samples[count / 2].as_secs_f64() * 1000.0;
    let p75_ms = samples[p75_idx.saturating_sub(1).min(count - 1)].as_secs_f64() * 1000.0;
    let p95_ms = samples[p95_idx.saturating_sub(1).min(count - 1)].as_secs_f64() * 1000.0;
    let max_ms = samples[count - 1].as_secs_f64() * 1000.0;
    let iqr_ms = (p75_ms - p25_ms).max(0.0);
    println!(
        "BENCH pres.image_cache_scroll_1000: n={count} warmup={warmup} avg={avg_ms:.4}ms p50={p50_ms:.4}ms p95={p95_ms:.4}ms max={max_ms:.4}ms iqr={iqr_ms:.4}ms allocs={} alloc_kb={:.1}KB peak_kb={:.1}KB",
        alloc.allocs,
        alloc.alloc_kb(),
        alloc.peak_kb()
    );
}
