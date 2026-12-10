use std::path::PathBuf;

/// File identity; pixel data and GPU resources are deliberately separate.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Image {
    pub path: PathBuf,
}
pub(crate) type ImageList = Vec<Image>;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ImageMetadata {
    pub width: u32,
    pub height: u32,
}
impl ImageMetadata {
    pub fn is_portrait(self) -> bool {
        self.height > self.width && self.width > 0
    }
}
