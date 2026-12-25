use favum_application::loading::{ImageRequest, ImageResult, frame_long_side, max_rgba_bytes};
use gpui::RenderImage;
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
};

const CACHE_BYTES: u64 = 1024 * 1024 * 1024;
type ResolveKey = (
    favum_application::ids::Generation,
    std::path::PathBuf,
    Option<u32>,
);
enum CachedFrame {
    Raw { size: [usize; 2], rgba: Vec<u8> },
    Ready(Arc<RenderImage>),
    Empty,
}
pub(super) struct CachedAnimation {
    pub(super) first_delay_ms: u32,
    pub(super) total_frame_bytes: u64,
    pub(super) delays: Vec<u32>,
    frames: Mutex<Vec<CachedFrame>>,
}
impl CachedAnimation {
    pub(super) fn take_frame_image(&self, extra_index: usize) -> Option<Arc<RenderImage>> {
        let mut frames = self.frames.lock().unwrap();
        let slot = frames.get_mut(extra_index)?;
        match std::mem::replace(slot, CachedFrame::Empty) {
            CachedFrame::Ready(image) => {
                *slot = CachedFrame::Ready(Arc::clone(&image));
                Some(image)
            }
            CachedFrame::Raw { size, rgba } => {
                drop(frames);
                let image = super::ui::render_image(size[0], size[1], rgba)?;
                let mut frames = self.frames.lock().unwrap();
                if let Some(slot) = frames.get_mut(extra_index) {
                    *slot = CachedFrame::Ready(Arc::clone(&image));
                }
                Some(image)
            }
            CachedFrame::Empty => None,
        }
    }
}
#[derive(Default)]
pub(super) struct ImageCache {
    ready: HashMap<ImageRequest, Arc<RenderImage>>,
    animations: HashMap<ImageRequest, Arc<CachedAnimation>>,
    ready_by_asset: HashMap<ResolveKey, Vec<ImageRequest>>,
    errors: HashSet<ImageRequest>,
    previous_frame: Vec<ImageRequest>,
    displayed: Vec<ImageRequest>,
    displayed_ratios: Vec<f32>,
}
impl ImageCache {
    pub fn is_empty(&self) -> bool {
        self.ready.is_empty()
            && self.animations.is_empty()
            && self.errors.is_empty()
            && self.displayed.is_empty()
            && self.previous_frame.is_empty()
    }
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
            && (self.displayed != current || self.displayed_ratios != ratios)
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
                    let w = image.size[0];
                    let h = image.size[1];
                    let bytes = image.rgba.len();
                    let build_start = super::perf::enabled().then(std::time::Instant::now);
                    if let Some(render_image) = super::ui::render_image(w, h, image.rgba) {
                        let key = (
                            result.request.generation,
                            result.request.path.clone(),
                            result.request.frame,
                        );
                        let req = result.request.clone();
                        if !image.frames.is_empty() {
                            let total_frame_bytes =
                                image.frames.iter().map(|f| f.rgba.len() as u64).sum();
                            let delays = image.frames.iter().map(|f| f.delay_ms).collect();
                            let frames = image
                                .frames
                                .into_iter()
                                .map(|f| CachedFrame::Raw {
                                    size: f.size,
                                    rgba: f.rgba,
                                })
                                .collect();
                            self.animations.insert(
                                req.clone(),
                                Arc::new(CachedAnimation {
                                    first_delay_ms: image.first_frame_delay_ms,
                                    total_frame_bytes,
                                    delays,
                                    frames: Mutex::new(frames),
                                }),
                            );
                        } else {
                            self.animations.remove(&req);
                        }
                        if let Some(start) = build_start {
                            let build_ms = super::perf::ms(start.elapsed());
                            if build_ms >= 2.0 || w.max(h) >= 1000 {
                                let escaped = super::perf::json_escape(
                                    &result.request.path.to_string_lossy(),
                                );
                                super::perf::write_fields(|| {
                                    format!(
                                        r#""kind":"image_accept","build_ms":{build_ms:.3},"w":{w},"h":{h},"bytes":{bytes},"path":"{escaped}""#
                                    )
                                });
                            }
                        }
                        if self.ready.insert(result.request, render_image).is_none() {
                            self.ready_by_asset.entry(key).or_default().push(req);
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
    pub fn animation(&self, r: &ImageRequest) -> Option<Arc<CachedAnimation>> {
        self.animations.get(r).cloned()
    }
    pub fn failed(&self, r: &ImageRequest) -> bool {
        self.errors.contains(r)
    }
    /// Keeps a decoded image across a window-size change when it already has
    /// the file's own pixels, or when the new frame needs at most 1.5× fewer pixels.
    pub fn resolve(&self, request: &ImageRequest) -> ImageRequest {
        if self.ready_by_asset.is_empty()
            || self.ready.contains_key(request)
            || self.errors.contains(request)
        {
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
        self.ready.get(r).and_then(|i| {
            let s = i.size(0);
            (s.height.0 > 0).then_some(s.width.0 as f32 / s.height.0 as f32)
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
                let base = image.as_bytes(0).map_or(0, <[u8]>::len) as u64;
                let extra = self
                    .animations
                    .get(r)
                    .map_or(0, |anim| anim.total_frame_bytes);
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
        let current_set: HashSet<&ImageRequest> = current.iter().collect();
        if !self.previous_frame.is_empty() {
            let displayed_set: HashSet<&ImageRequest> = self.displayed.iter().collect();
            let next_set: HashSet<&ImageRequest> = next.iter().collect();
            for r in &self.previous_frame {
                if !displayed_set.contains(r)
                    && !current_set.contains(r)
                    && next_set.contains(r)
                    && let Some(image) = self.get(r)
                {
                    retire(image);
                }
            }
        }
        self.previous_frame.clone_from(&self.displayed);
        let (keep, mut missing) = self.prepare(current, &next, retire);
        if paused {
            missing.retain(|r| current_set.contains(r));
        }
        (keep, missing)
    }
    pub fn prepare(
        &mut self,
        current: &[ImageRequest],
        next: &[ImageRequest],
        mut retire: impl FnMut(Arc<RenderImage>),
    ) -> (Vec<ImageRequest>, Vec<ImageRequest>) {
        let mut retained = Vec::with_capacity(current.len() + next.len());
        retained.extend_from_slice(current);
        retained.extend_from_slice(next);
        let retained_set: HashSet<&ImageRequest> = retained.iter().collect();
        let displayed_set: HashSet<&ImageRequest> = self.displayed.iter().collect();
        let mut removed_any = false;
        self.ready.retain(|r, image| {
            if retained_set.contains(r) || displayed_set.contains(r) {
                true
            } else {
                self.animations.remove(r);
                retire(image.clone());
                removed_any = true;
                false
            }
        });
        if removed_any {
            self.ready_by_asset.retain(|_, entries| {
                entries.retain(|r| self.ready.contains_key(r));
                !entries.is_empty()
            });
            shrink_map(&mut self.ready);
            shrink_map(&mut self.animations);
            shrink_map(&mut self.ready_by_asset);
        }
        self.errors
            .retain(|r| retained_set.contains(r) || displayed_set.contains(r));
        shrink_set(&mut self.errors);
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

fn shrink_map<K: Eq + std::hash::Hash, V>(map: &mut HashMap<K, V>) {
    if map.capacity() > 256 && map.len().saturating_mul(4) < map.capacity() {
        map.shrink_to_fit();
    }
}

fn shrink_set<K: Eq + std::hash::Hash>(set: &mut HashSet<K>) {
    if set.capacity() > 256 && set.len().saturating_mul(4) < set.capacity() {
        set.shrink_to_fit();
    }
}

#[cfg(test)]
mod tests;
