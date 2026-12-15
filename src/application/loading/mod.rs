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
}
