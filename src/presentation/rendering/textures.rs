use crate::application::loading::{ImageRequest, ImageResult, PREFETCH_BYTES};
use eframe::egui::{self, TextureHandle};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(crate) struct TextureCache {
    textures: HashMap<ImageRequest, TextureHandle>,
    errors: HashMap<ImageRequest, String>,
    generation: u64,
    prefetch: HashSet<ImageRequest>,
    budget_rejected: HashSet<ImageRequest>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::loading::DecodedImage;
    #[test]
    fn actual_prefetch_bytes_are_bounded_without_blocking_current_images() {
        let ctx = egui::Context::default();
        for budget in [24, 32] {
            let mut cache = TextureCache::default();
            let current = request("current");
            let a = request("a");
            let b = request("b");
            ready(&mut cache, &ctx, &current);
            let next = vec![a.clone(), b.clone()];
            cache.prepare_requests(std::slice::from_ref(&current), &next);
            for r in [&a, &b] {
                cache.accept_with_budget(
                    &ctx,
                    ImageResult {
                        request: r.clone(),
                        result: Ok(DecodedImage {
                            size: [2, 2],
                            rgba: vec![255; 16],
                        }),
                    },
                    budget,
                );
            }
            assert!(cache.get(&a).is_some());
            assert_eq!(
                cache.get(&b).is_some(),
                budget == 32,
                "Exact boundary is accepted"
            );
            assert!(
                cache
                    .prepare_requests(std::slice::from_ref(&current), &next)
                    .1
                    .is_empty(),
                "Rejected prefetch must not retry every frame"
            );
            let missing = cache.prepare_requests(&next, &[]).1;
            assert_eq!(
                missing,
                if budget == 24 {
                    vec![b.clone()]
                } else {
                    vec![]
                }
            );
            ready(&mut cache, &ctx, &b);
            assert!(cache.get(&b).is_some());
        }
    }
    fn request(name: &str) -> ImageRequest {
        ImageRequest {
            path: name.into(),
            edge: 1024,
            generation: 0,
        }
    }
    fn ready(cache: &mut TextureCache, ctx: &egui::Context, r: &ImageRequest) {
        cache.accept(
            ctx,
            ImageResult {
                request: r.clone(),
                result: Ok(DecodedImage {
                    size: [2, 2],
                    rgba: vec![255; 16],
                }),
            },
        );
    }
    #[test]
    fn prefetch_waits_for_current_and_is_reused_without_loading_on_next() {
        let ctx = egui::Context::default();
        let mut cache = TextureCache::default();
        let a = request("a");
        let b = request("b");
        let c = request("c");
        let d = request("d");
        let current = vec![a.clone(), b.clone()];
        let next = vec![c.clone(), d.clone()];
        assert_eq!(cache.prepare_requests(&current, &next).1, current);
        ready(&mut cache, &ctx, &a);
        assert_eq!(cache.prepare_requests(&current, &next).1, vec![b.clone()]);
        ready(&mut cache, &ctx, &b);
        assert_eq!(cache.prepare_requests(&current, &next).1, next);
        ready(&mut cache, &ctx, &c);
        ready(&mut cache, &ctx, &d);
        let id = cache.get(&c).unwrap().id();
        assert!(cache.prepare_requests(&next, &[]).1.is_empty());
        assert_eq!(cache.get(&c).unwrap().id(), id);
        assert!(
            cache.get(&a).is_none(),
            "Previous unit is not retained in this step"
        );
        cache.prepare_requests(&[], &[]);
        assert!(cache.get(&c).is_none());
    }
    #[test]
    fn failures_resize_and_generation_do_not_reuse_wrong_results() {
        let ctx = egui::Context::default();
        let mut cache = TextureCache::default();
        let a = request("a");
        let b = request("b");
        cache.accept(
            &ctx,
            ImageResult {
                request: a.clone(),
                result: Err("broken".into()),
            },
        );
        assert_eq!(
            cache
                .prepare_requests(std::slice::from_ref(&a), std::slice::from_ref(&b))
                .1,
            vec![b.clone()]
        );
        ready(&mut cache, &ctx, &b);
        let resized = ImageRequest {
            edge: 2048,
            ..b.clone()
        };
        assert_eq!(
            cache
                .prepare_requests(std::slice::from_ref(&resized), &[])
                .1,
            vec![resized]
        );
        assert!(cache.get(&b).is_none());
        ready(&mut cache, &ctx, &b);
        cache.sync_generation(1);
        assert!(cache.get(&b).is_none());
    }
}
impl TextureCache {
    /// Keep a prepared next unit across navigation, but queue it only after current work.
    pub fn prepare_requests(
        &mut self,
        current: &[ImageRequest],
        prefetch: &[ImageRequest],
    ) -> (Vec<ImageRequest>, Vec<ImageRequest>) {
        self.prefetch = prefetch
            .iter()
            .filter(|r| !current.contains(r))
            .cloned()
            .collect();
        self.budget_rejected.retain(|r| self.prefetch.contains(r));
        let current_ready = current
            .iter()
            .all(|r| self.get(r).is_some() || self.failed(r));
        let mut retained = current.to_vec();
        retained.extend_from_slice(prefetch);
        let mut missing = self.retain_and_missing(&retained);
        missing.retain(|r| !self.budget_rejected.contains(r));
        if !current_ready {
            missing.retain(|r| current.contains(r));
        }
        (retained, missing)
    }
    pub fn sync_generation(&mut self, generation: u64) {
        if self.generation != generation {
            self.textures.clear();
            self.errors.clear();
            self.prefetch.clear();
            self.budget_rejected.clear();
            self.generation = generation;
        }
    }
    pub fn accept(&mut self, ctx: &egui::Context, result: ImageResult) {
        self.accept_with_budget(ctx, result, PREFETCH_BYTES);
    }
    fn accept_with_budget(&mut self, ctx: &egui::Context, result: ImageResult, budget: u64) {
        match result.result {
            Ok(image) => {
                if self.prefetch.contains(&result.request) {
                    let held = self
                        .textures
                        .iter()
                        .filter(|(r, _)| self.prefetch.contains(*r) && **r != result.request)
                        .fold(0u64, |sum, (_, t)| {
                            let size = t.size();
                            sum.saturating_add(
                                (size[0] as u64)
                                    .saturating_mul(size[1] as u64)
                                    .saturating_mul(4),
                            )
                        });
                    if held.saturating_add(image.rgba.len() as u64) > budget {
                        self.budget_rejected.insert(result.request);
                        return;
                    }
                }
                let image = egui::ColorImage::from_rgba_unmultiplied(image.size, &image.rgba);
                self.textures.insert(
                    result.request,
                    ctx.load_texture("image", image, egui::TextureOptions::LINEAR),
                );
            }
            Err(error) => {
                self.errors.insert(result.request, error);
            }
        }
    }
    pub fn get(&self, request: &ImageRequest) -> Option<&TextureHandle> {
        self.textures.get(request)
    }
    pub fn failed(&self, request: &ImageRequest) -> bool {
        self.errors.contains_key(request)
    }
    pub fn retain_and_missing(&mut self, wanted: &[ImageRequest]) -> Vec<ImageRequest> {
        let keep: HashSet<_> = wanted.iter().collect();
        self.textures.retain(|r, _| keep.contains(r));
        self.errors.retain(|r, _| keep.contains(r));
        wanted
            .iter()
            .filter(|r| !self.textures.contains_key(r) && !self.errors.contains_key(r))
            .cloned()
            .collect()
    }
}
