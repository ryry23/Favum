use gpui::RenderImage;
use pixhive_application::loading::{
    AnimationFrame, ImageRequest, ImageResult, frame_long_side, max_rgba_bytes,
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

const CACHE_BYTES: u64 = 1024 * 1024 * 1024;
type ResolveKey = (
    pixhive_application::ids::Generation,
    std::path::PathBuf,
    Option<u32>,
);
#[derive(Default)]
pub(super) struct ImageCache {
    ready: HashMap<ImageRequest, Arc<RenderImage>>,
    animations: HashMap<ImageRequest, Arc<Vec<AnimationFrame>>>,
    ready_by_asset: HashMap<ResolveKey, Vec<ImageRequest>>,
    errors: HashSet<ImageRequest>,
    previous_frame: Vec<ImageRequest>,
    displayed: Vec<ImageRequest>,
    displayed_ratios: Vec<f32>,
}
impl ImageCache {
    /// Commit a whole display unit. A failed image is terminal, so it cannot
    /// keep the previous unit visible forever. Never retain another folder.
    pub fn present(&mut self, current: &[ImageRequest], ratios: &[f32]) {
        if current.is_empty()
            || self
                .displayed
                .first()
                .zip(current.first())
                .is_some_and(|(old, new)| old.generation != new.generation)
        {
            self.displayed.clear();
            self.displayed_ratios.clear();
        }
        if !current.is_empty()
            && current
                .iter()
                .all(|r| self.ready.contains_key(r) || self.failed(r))
        {
            self.displayed = current.to_vec();
            self.displayed_ratios = ratios.to_vec();
        }
    }
    pub fn displayed(&self) -> (&[ImageRequest], &[f32]) {
        (&self.displayed, &self.displayed_ratios)
    }
    pub fn accept(&mut self, results: Vec<ImageResult>) {
        for result in results {
            match result.result {
                Ok(image) => {
                    // Each pending request reserves its maximum possible decoded size.
                    // Channel order is already the one the composition root requested.
                    if image.rgba.len() as u64
                        > max_rgba_bytes(result.request.width, result.request.height)
                    {
                        self.errors.insert(result.request);
                        continue;
                    }
                    if let Some(buffer) = image::RgbaImage::from_raw(
                        image.size[0] as u32,
                        image.size[1] as u32,
                        image.rgba,
                    ) {
                        let key = (
                            result.request.generation,
                            result.request.path.clone(),
                            result.request.frame,
                        );
                        let req = result.request.clone();
                        if !image.frames.is_empty() {
                            self.animations.insert(req.clone(), Arc::new(image.frames));
                        } else {
                            self.animations.remove(&req);
                        }
                        self.ready.insert(
                            result.request,
                            Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])),
                        );
                        let entries = self.ready_by_asset.entry(key).or_default();
                        if !entries.contains(&req) {
                            entries.push(req);
                        }
                    } else {
                        self.errors.insert(result.request);
                    }
                }
                Err(_) => {
                    self.errors.insert(result.request);
                }
            }
        }
    }
    pub fn get(&self, r: &ImageRequest) -> Option<Arc<RenderImage>> {
        self.ready.get(r).cloned()
    }
    pub fn animation(&self, r: &ImageRequest) -> Option<Arc<Vec<AnimationFrame>>> {
        self.animations.get(r).cloned()
    }
    pub fn failed(&self, r: &ImageRequest) -> bool {
        self.errors.contains(r)
    }
    /// Keeps a decoded image across a window-size change when it already has
    /// the file's own pixels, or when the new frame needs at most 1.5× fewer pixels.
    pub fn resolve(&self, request: &ImageRequest) -> ImageRequest {
        if self.ready.contains_key(request) || self.errors.contains(request) {
            return request.clone();
        }
        let key = (request.generation, request.path.clone(), request.frame);
        let Some(candidates) = self.ready_by_asset.get(&key) else {
            return request.clone();
        };
        let mut native = None;
        let mut scaled: Option<(&ImageRequest, u32)> = None;
        for cached in candidates {
            let Some(image) = self.ready.get(cached) else {
                continue;
            };
            let size = image.size(0);
            let (width, height) = (size.width.0 as u32, size.height.0 as u32);
            if u64::from(width) + 1 < u64::from(cached.width)
                && u64::from(height) + 1 < u64::from(cached.height)
            {
                native = Some(cached);
                continue;
            }
            let have = width.max(height);
            let need = frame_long_side(width, height, request.width, request.height);
            if have >= need
                && u64::from(have) * 2 <= u64::from(need) * 3
                && scaled.is_none_or(|(_, long)| have < long)
            {
                scaled = Some((cached, have));
            }
        }
        native
            .or(scaled.map(|(cached, _)| cached))
            .cloned()
            .unwrap_or_else(|| request.clone())
    }
    pub fn ratio(&self, r: &ImageRequest) -> Option<f32> {
        self.ready.get(r).map(|i| {
            let s = i.size(0);
            s.width.0 as f32 / s.height.0 as f32
        })
    }
    // Ready buffers cost their actual BGRA size. Pending images reserve the
    // requested frame until they arrive, so even stale metadata cannot overcommit the cache.
    fn cost(&self, r: &ImageRequest) -> u64 {
        if self.failed(r) {
            return 0;
        }
        self.ready.get(r).map_or_else(
            || max_rgba_bytes(r.width, r.height),
            |image| {
                let base = image.as_bytes(0).unwrap().len() as u64;
                let extra = self
                    .animations
                    .get(r)
                    .map_or(0, |frames| frames.iter().map(|f| f.rgba.len() as u64).sum());
                base.saturating_add(extra)
            },
        )
    }
    fn fit_groups(
        &self,
        current: &[ImageRequest],
        groups: &[Vec<ImageRequest>],
        budget: u64,
    ) -> Vec<ImageRequest> {
        let mut keep: HashSet<_> = current.iter().chain(&self.displayed).collect();
        let mut used: u64 = keep.iter().map(|r| self.cost(r)).sum();
        let mut next = Vec::new();
        for group in groups {
            let cost: u64 = group
                .iter()
                .filter(|r| !keep.contains(r))
                .map(|r| self.cost(r))
                .sum();
            if used.saturating_add(cost) > budget {
                break;
            }
            used += cost;
            keep.extend(group);
            next.extend_from_slice(group);
        }
        next
    }
    pub fn prepare_view(
        &mut self,
        current: &[ImageRequest],
        groups: &[Vec<ImageRequest>],
        paused: bool,
        mut retire: impl FnMut(Arc<RenderImage>),
    ) -> (Vec<ImageRequest>, Vec<ImageRequest>) {
        let next = self.fit_groups(current, groups, CACHE_BYTES);
        // Keep CPU buffers on backtracking, but release the old GPU atlas entries.
        let displayed_set: HashSet<&ImageRequest> = self.displayed.iter().collect();
        let next_set: HashSet<&ImageRequest> = next.iter().collect();
        for r in &self.previous_frame {
            if !displayed_set.contains(r)
                && next_set.contains(r)
                && let Some(image) = self.get(r)
            {
                retire(image);
            }
        }
        self.previous_frame.clone_from(&self.displayed);
        let (keep, mut missing) = self.prepare(current, &next, retire);
        if paused {
            missing.retain(|r| current.contains(r));
        }
        (keep, missing)
    }
    pub fn prepare(
        &mut self,
        current: &[ImageRequest],
        next: &[ImageRequest],
        mut retire: impl FnMut(Arc<RenderImage>),
    ) -> (Vec<ImageRequest>, Vec<ImageRequest>) {
        let mut retained = current.to_vec();
        retained.extend_from_slice(next);
        let retained_set: HashSet<&ImageRequest> = retained.iter().collect();
        let displayed_set: HashSet<&ImageRequest> = self.displayed.iter().collect();
        self.ready.retain(|r, image| {
            if retained_set.contains(r) || displayed_set.contains(r) {
                true
            } else {
                self.animations.remove(r);
                retire(image.clone());
                false
            }
        });
        self.ready_by_asset.retain(|_, entries| {
            entries.retain(|r| self.ready.contains_key(r));
            !entries.is_empty()
        });
        self.errors
            .retain(|r| retained_set.contains(r) || displayed_set.contains(r));
        let current_set: HashSet<&ImageRequest> = current.iter().collect();
        let complete = current
            .iter()
            .all(|r| self.ready.contains_key(r) || self.failed(r));
        let missing = retained
            .iter()
            .filter(|r| {
                (complete || current_set.contains(r))
                    && !self.ready.contains_key(r)
                    && !self.failed(r)
            })
            .cloned()
            .collect();
        (retained, missing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixhive_application::loading::DecodedImage;
    fn request(name: &str) -> ImageRequest {
        ImageRequest {
            path: name.into(),
            width: 256,
            height: 256,
            generation: pixhive_application::ids::Generation::new(0),
            frame: None,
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
                result: Err(pixhive_application::error::ViewerError::ImageUnreadable),
            },
        ]);
        cache.present(&resized, &[0.5, 0.5]);
        assert_eq!(
            cache.displayed().0,
            resized,
            "Failure is a terminal placeholder"
        );
        let other = vec![ImageRequest {
            generation: pixhive_application::ids::Generation::new(1),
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
            generation: pixhive_application::ids::Generation::new(1),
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
            generation: pixhive_application::ids::Generation::new(1),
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
        let steps = 100usize;
        let mut samples = Vec::with_capacity(steps);
        for step in 0..steps {
            let start_idx = (step * 8) % (all.len() - window);
            let current = &all[start_idx..start_idx + window];
            let groups: Vec<Vec<ImageRequest>> = all
                [start_idx + window..(start_idx + window + 20).min(all.len())]
                .iter()
                .cloned()
                .map(|r| vec![r])
                .collect();
            let t0 = Instant::now();
            for r in current {
                std::hint::black_box(cache.resolve(r));
            }
            let (keep, missing) = cache.prepare_view(current, &groups, false, |_| {});
            std::hint::black_box((keep, missing));
            samples.push(t0.elapsed());
        }
        samples.sort();
        let count = samples.len();
        let total: Duration = samples.iter().copied().sum();
        let avg_ms = total.as_secs_f64() * 1000.0 / count as f64;
        let p50_ms = samples[count / 2].as_secs_f64() * 1000.0;
        let p95_idx = ((count as f64) * 0.95).ceil() as usize;
        let p95_ms = samples[p95_idx.saturating_sub(1).min(count - 1)].as_secs_f64() * 1000.0;
        let max_ms = samples[count - 1].as_secs_f64() * 1000.0;
        println!(
            "BENCH pres.image_cache_scroll_1000: n={count} avg={avg_ms:.3}ms p50={p50_ms:.3}ms p95={p95_ms:.3}ms max={max_ms:.3}ms"
        );
    }
}
