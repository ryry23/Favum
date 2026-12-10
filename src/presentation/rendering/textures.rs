use crate::application::loading::{ImageRequest, ImageResult};
use eframe::egui::{self, TextureHandle};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(crate) struct TextureCache {
    textures: HashMap<ImageRequest, TextureHandle>,
    errors: HashMap<ImageRequest, String>,
    generation: u64,
}
impl TextureCache {
    pub fn sync_generation(&mut self, generation: u64) {
        if self.generation != generation {
            self.textures.clear();
            self.errors.clear();
            self.generation = generation;
        }
    }
    pub fn accept(&mut self, ctx: &egui::Context, result: ImageResult) {
        match result.result {
            Ok(image) => {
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
