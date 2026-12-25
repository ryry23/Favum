use crate::{error::ViewerError, ids::Generation};
use std::{collections::HashSet, path::PathBuf};

pub fn max_rgba_bytes(width: u32, height: u32) -> u64 {
    u64::from(width)
        .saturating_mul(u64::from(height))
        .saturating_mul(4)
}
/// Long side after fitting `width`×`height` inside the frame. A file that already fits is not enlarged.
pub fn fit_long_side(width: u32, height: u32, frame_w: u32, frame_h: u32) -> u32 {
    if width == 0 || height == 0 {
        return frame_w.max(frame_h).max(1);
    }
    if width <= frame_w && height <= frame_h {
        return width.max(height).max(1);
    }
    frame_long_side(width, height, frame_w, frame_h)
}
/// Long side a large image of this aspect would occupy in the frame.
pub fn frame_long_side(width: u32, height: u32, frame_w: u32, frame_h: u32) -> u32 {
    if width == 0 || height == 0 {
        return 1;
    }
    if u64::from(width) * u64::from(frame_h) >= u64::from(height) * u64::from(frame_w) {
        let fitted_h = (u64::from(height) * u64::from(frame_w) / u64::from(width)).max(1) as u32;
        frame_w.max(fitted_h)
    } else {
        let fitted_w = (u64::from(width) * u64::from(frame_h) / u64::from(height)).max(1) as u32;
        fitted_w.max(frame_h)
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ImageRequest {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub generation: Generation,
    /// Set while decoding one frame of an EPUB or PDF. Ordinary files leave this empty.
    pub frame: Option<u32>,
    /// Optional scope override for requests outside the active tab root (e.g. Home covers).
    pub scope: Option<PathBuf>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelOrder {
    Rgba,
    Bgra,
}
pub struct AnimationFrame {
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
    pub delay_ms: u32,
}
pub struct DecodedImage {
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
    pub order: PixelOrder,
    /// Multi-frame animation data (populated only for animated GIF display requests).
    /// Frame 0 is stored in `rgba`; `frames` holds frames 1..N when non-empty.
    pub frames: Vec<AnimationFrame>,
    /// Delay in milliseconds for frame 0 when `frames` is non-empty.
    pub first_frame_delay_ms: u32,
}
impl DecodedImage {
    pub fn rgba(size: [usize; 2], rgba: Vec<u8>) -> Self {
        Self {
            size,
            rgba,
            order: PixelOrder::Rgba,
            frames: Vec::new(),
            first_frame_delay_ms: 0,
        }
    }
    pub fn bgra(size: [usize; 2], bgra: Vec<u8>) -> Self {
        Self {
            size,
            rgba: bgra,
            order: PixelOrder::Bgra,
            frames: Vec::new(),
            first_frame_delay_ms: 0,
        }
    }
    /// Swap channels on the calling thread. The composition root asks for BGRA.
    pub fn in_order(mut self, order: PixelOrder) -> Self {
        if self.order != order {
            debug_assert!(
                self.rgba.len().is_multiple_of(4),
                "pixel buffer length must be a multiple of 4"
            );
            for pixel in self.rgba.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            for frame in &mut self.frames {
                debug_assert!(
                    frame.rgba.len().is_multiple_of(4),
                    "animation frame buffer length must be a multiple of 4"
                );
                for pixel in frame.rgba.as_chunks_mut::<4>().0 {
                    pixel.swap(0, 2);
                }
            }
            self.order = order;
        }
        self
    }
}
pub struct ImageResult {
    pub request: ImageRequest,
    pub result: Result<DecodedImage, ViewerError>,
}

#[derive(Default)]
pub struct LoadingCoordinator {
    generation: Generation,
    wanted: HashSet<ImageRequest>,
    posted: Option<(Vec<ImageRequest>, Vec<ImageRequest>)>,
}
impl LoadingCoordinator {
    pub fn generation(&self) -> Generation {
        self.generation
    }
    pub fn invalidate(&mut self) {
        self.generation = self.generation.next();
        self.wanted.clear();
        self.posted = None;
    }
    pub fn request(&self, path: PathBuf, width: u32, height: u32) -> ImageRequest {
        ImageRequest {
            path,
            width,
            height,
            generation: self.generation,
            frame: None,
            scope: None,
        }
    }
    pub fn replace(&mut self, wanted: &[ImageRequest]) {
        if self.wanted.len() == wanted.len() && wanted.iter().all(|r| self.wanted.contains(r)) {
            return;
        }
        self.wanted.clear();
        self.wanted.reserve(wanted.len());
        self.wanted.extend(wanted.iter().cloned());
    }
    pub fn record_posted(&mut self, display: &[ImageRequest], prefetch: &[ImageRequest]) -> bool {
        if self
            .posted
            .as_ref()
            .is_some_and(|(sent_display, sent_prefetch)| {
                sent_display.as_slice() == display && sent_prefetch.as_slice() == prefetch
            })
        {
            return false;
        }
        self.posted = Some((display.to_vec(), prefetch.to_vec()));
        true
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
        let first = c.request("a.png".into(), 256, 256);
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
    #[test]
    fn fit_long_side_follows_the_shorter_frame_axis() {
        assert_eq!(fit_long_side(3000, 4000, 2048, 1280), 1280);
        assert_eq!(fit_long_side(4000, 2000, 2048, 1280), 2048);
        assert_eq!(fit_long_side(100, 50, 2048, 1280), 100);
        assert_eq!(fit_long_side(800, 400, 256, 256), 256);
        assert_eq!(fit_long_side(0, 0, 2048, 1280), 2048);
    }
}
