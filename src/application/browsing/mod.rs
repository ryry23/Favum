use crate::application::ids::Epoch;
use crate::domain::image::ImageList;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

#[derive(Clone, Debug, Default)]
pub(crate) struct FolderContents {
    pub folders: Vec<PathBuf>,
    pub documents: Vec<PathBuf>,
    pub media: Vec<PathBuf>,
    pub images: ImageList,
    pub error: Option<String>,
}
impl FolderContents {
    pub fn item_count(&self) -> usize {
        self.folders.len() + self.documents.len() + self.media.len() + self.images.len()
    }
    pub fn document_index(&self, item: usize) -> Option<usize> {
        let index = item.checked_sub(self.folders.len())?;
        (index < self.documents.len()).then_some(index)
    }
    pub fn media_index(&self, item: usize) -> Option<usize> {
        let index = item.checked_sub(self.folders.len() + self.documents.len())?;
        (index < self.media.len()).then_some(index)
    }
    pub fn image_index(&self, item: usize) -> Option<usize> {
        item.checked_sub(self.folders.len() + self.documents.len() + self.media.len())
            .filter(|&i| i < self.images.len())
    }
    pub fn image_item(&self, index: usize) -> Option<usize> {
        (index < self.images.len())
            .then_some(self.folders.len() + self.documents.len() + self.media.len() + index)
    }
    pub fn path_at(&self, item: usize) -> Option<&std::path::Path> {
        if let Some(path) = self.folders.get(item) {
            return Some(path);
        }
        if let Some(index) = self.document_index(item) {
            return self.documents.get(index).map(PathBuf::as_path);
        }
        if let Some(index) = self.media_index(item) {
            return self.media.get(index).map(PathBuf::as_path);
        }
        self.image_index(item)
            .and_then(|index| self.images.get(index).map(|image| image.path.as_path()))
    }
    pub fn index_of(&self, path: &std::path::Path) -> Option<usize> {
        self.folders
            .iter()
            .position(|item| item == path)
            .or_else(|| {
                self.documents
                    .iter()
                    .position(|item| item == path)
                    .map(|index| self.folders.len() + index)
            })
            .or_else(|| {
                self.media
                    .iter()
                    .position(|item| item == path)
                    .map(|index| self.folders.len() + self.documents.len() + index)
            })
            .or_else(|| {
                self.images
                    .iter()
                    .position(|image| image.path == path)
                    .map(|index| {
                        self.folders.len() + self.documents.len() + self.media.len() + index
                    })
            })
    }
}
#[derive(Default)]
pub(crate) struct BrowserState {
    pub selection: Option<usize>,
    pub epoch: Epoch,
    pub contents: HashMap<PathBuf, Arc<FolderContents>>,
    /// First image path found for a child folder that has not been fully scanned.
    pub covers: HashMap<PathBuf, Option<PathBuf>>,
    /// Child folder names for a tree node that has not been fully scanned.
    pub branches: HashMap<PathBuf, Vec<PathBuf>>,
    pub pending: HashSet<PathBuf>,
}
impl BrowserState {
    pub fn reset(&mut self) {
        self.epoch = self.epoch.next();
        self.contents.clear();
        self.covers.clear();
        self.branches.clear();
        self.pending.clear();
    }
    pub fn accept(&mut self, epoch: Epoch, folder: PathBuf, contents: FolderContents) {
        if epoch == self.epoch {
            self.pending.remove(&folder);
            self.branches.remove(&folder);
            self.contents.insert(folder, Arc::new(contents));
        }
    }
    pub fn accept_cover(&mut self, epoch: Epoch, folder: PathBuf, image: Option<PathBuf>) {
        if epoch == self.epoch {
            self.pending.remove(&folder);
            self.covers.insert(folder, image);
        }
    }
    pub fn accept_branch(&mut self, epoch: Epoch, folder: PathBuf, folders: Vec<PathBuf>) {
        if epoch == self.epoch {
            self.pending.remove(&folder);
            self.branches.insert(folder, folders);
        }
    }
}
