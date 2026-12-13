use crate::domain::image::ImageList;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

#[derive(Clone, Debug, Default)]
pub(crate) struct FolderContents {
    pub folders: Vec<PathBuf>,
    pub images: ImageList,
    pub error: Option<String>,
}
impl FolderContents {
    pub fn item_count(&self) -> usize {
        self.folders.len() + self.images.len()
    }
    pub fn image_index(&self, item: usize) -> Option<usize> {
        item.checked_sub(self.folders.len())
            .filter(|&i| i < self.images.len())
    }
}
#[derive(Default)]
pub(crate) struct BrowserState {
    pub selection: Option<usize>,
    pub epoch: u64,
    pub contents: HashMap<PathBuf, Arc<FolderContents>>,
    pub pending: HashSet<PathBuf>,
}
impl BrowserState {
    pub fn reset(&mut self) {
        self.epoch += 1;
        self.contents.clear();
        self.pending.clear();
    }
    pub fn accept(&mut self, epoch: u64, folder: PathBuf, contents: FolderContents) {
        if epoch == self.epoch {
            self.pending.remove(&folder);
            self.contents.insert(folder, Arc::new(contents));
        }
    }
}
