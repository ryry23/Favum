use std::{collections::HashSet, path::PathBuf};

pub(crate) fn max_rgba_bytes(edge: u32) -> u64 {
    u64::from(edge).pow(2).saturating_mul(4)
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ImageRequest {
    pub path: PathBuf,
    pub edge: u32,
    pub generation: u64,
    /// Set while decoding one frame of an EPUB or PDF. Ordinary files leave this empty.
    pub frame: Option<u32>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PixelOrder {
    Rgba,
    Bgra,
}
pub(crate) struct DecodedImage {
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
    pub order: PixelOrder,
}
impl DecodedImage {
    pub(crate) fn rgba(size: [usize; 2], rgba: Vec<u8>) -> Self {
        Self {
            size,
            rgba,
            order: PixelOrder::Rgba,
        }
    }
    /// Swap channels on the calling thread. The composition root asks for BGRA.
    pub(crate) fn in_order(mut self, order: PixelOrder) -> Self {
        if self.order != order {
            for pixel in self.rgba.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            self.order = order;
        }
        self
    }
}
pub(crate) struct ImageResult {
    pub request: ImageRequest,
    pub result: Result<DecodedImage, String>,
}

#[derive(Default)]
pub(crate) struct LoadingCoordinator {
    generation: u64,
    wanted: HashSet<ImageRequest>,
}
impl LoadingCoordinator {
    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn invalidate(&mut self) {
        self.generation += 1;
        self.wanted.clear();
    }
    pub fn request(&self, path: PathBuf, edge: u32) -> ImageRequest {
        ImageRequest {
            path,
            edge,
            generation: self.generation,
            frame: None,
        }
    }
    pub fn replace(&mut self, wanted: &[ImageRequest]) {
        self.wanted = wanted.iter().cloned().collect();
    }
    pub fn accepts(&self, request: &ImageRequest) -> bool {
        request.generation == self.generation && self.wanted.contains(request)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_folder_and_offscreen_results_are_rejected() {
        let mut c = LoadingCoordinator::default();
        let first = c.request("a.png".into(), 256);
        c.replace(std::slice::from_ref(&first));
        assert!(c.accepts(&first));
        c.replace(&[]);
        assert!(!c.accepts(&first));
        c.replace(std::slice::from_ref(&first));
        c.invalidate();
        assert!(!c.accepts(&first));
    }
    #[test]
    fn channel_order_swaps_on_the_caller_thread() {
        let image = DecodedImage::rgba([1, 1], vec![255, 0, 20, 128]).in_order(PixelOrder::Bgra);
        assert_eq!(image.order, PixelOrder::Bgra);
        assert_eq!(image.rgba, vec![20, 0, 255, 128]);
        let again = image.in_order(PixelOrder::Bgra);
        assert_eq!(again.rgba, vec![20, 0, 255, 128]);
    }
}
