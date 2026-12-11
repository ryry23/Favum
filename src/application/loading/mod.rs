use crate::domain::image::ImageMetadata;
use std::{collections::HashSet, path::PathBuf};

pub(crate) const PREFETCH_BYTES: u64 = 128 * 1024 * 1024;

pub(crate) fn estimated_rgba_bytes(metadata: Option<ImageMetadata>, edge: u32) -> u64 {
    let edge = u64::from(edge);
    let short = match metadata.filter(|m| m.width > 0 && m.height > 0) {
        Some(m) => (u64::from(m.width.min(m.height)) * edge)
            .div_ceil(u64::from(m.width.max(m.height)))
            .max(1),
        None => edge,
    };
    edge.saturating_mul(short).saturating_mul(4)
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ImageRequest {
    pub path: PathBuf,
    pub edge: u32,
    pub generation: u64,
}
pub(crate) struct DecodedImage {
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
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
    fn prefetch_budget_uses_oriented_dimensions_and_includes_boundary() {
        let portrait = ImageMetadata {
            width: 4135,
            height: 5845,
        };
        let landscape = ImageMetadata {
            width: 5845,
            height: 4135,
        };
        for edge in [3072, 3840, 4096] {
            let bytes = estimated_rgba_bytes(Some(portrait), edge);
            assert_eq!(bytes, estimated_rgba_bytes(Some(landscape), edge));
            assert!(bytes * 2 <= PREFETCH_BYTES);
            assert!(bytes < estimated_rgba_bytes(None, edge));
        }
        assert_eq!(estimated_rgba_bytes(None, 4096) * 2, PREFETCH_BYTES);
        assert_eq!(
            estimated_rgba_bytes(Some(ImageMetadata::default()), 4096),
            estimated_rgba_bytes(None, 4096)
        );
        assert!(estimated_rgba_bytes(None, 4097) * 2 > PREFETCH_BYTES);
    }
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
}
