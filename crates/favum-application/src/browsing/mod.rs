use crate::ids::Epoch;
use favum_domain::image::ImageList;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

#[derive(Clone, Debug, Default)]
pub struct FolderContents {
    pub folders: Vec<PathBuf>,
    pub documents: Vec<PathBuf>,
    pub media: Vec<PathBuf>,
    pub executables: Vec<PathBuf>,
    pub images: ImageList,
    pub error: Option<String>,
}
impl FolderContents {
    pub fn item_count(&self) -> usize {
        self.folders.len()
            + self.documents.len()
            + self.media.len()
            + self.executables.len()
            + self.images.len()
    }
    pub fn document_index(&self, item: usize) -> Option<usize> {
        let index = item.checked_sub(self.folders.len())?;
        (index < self.documents.len()).then_some(index)
    }
    pub fn media_index(&self, item: usize) -> Option<usize> {
        let index = item.checked_sub(self.folders.len() + self.documents.len())?;
        (index < self.media.len()).then_some(index)
    }
    pub fn executable_index(&self, item: usize) -> Option<usize> {
        let index =
            item.checked_sub(self.folders.len() + self.documents.len() + self.media.len())?;
        (index < self.executables.len()).then_some(index)
    }
    pub fn image_index(&self, item: usize) -> Option<usize> {
        item.checked_sub(
            self.folders.len() + self.documents.len() + self.media.len() + self.executables.len(),
        )
        .filter(|&i| i < self.images.len())
    }
    pub fn image_item(&self, index: usize) -> Option<usize> {
        (index < self.images.len()).then_some(
            self.folders.len()
                + self.documents.len()
                + self.media.len()
                + self.executables.len()
                + index,
        )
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
        if let Some(index) = self.executable_index(item) {
            return self.executables.get(index).map(PathBuf::as_path);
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
                self.executables
                    .iter()
                    .position(|item| item == path)
                    .map(|index| {
                        self.folders.len() + self.documents.len() + self.media.len() + index
                    })
            })
            .or_else(|| {
                self.images
                    .iter()
                    .position(|image| image.path == path)
                    .map(|index| {
                        self.folders.len()
                            + self.documents.len()
                            + self.media.len()
                            + self.executables.len()
                            + index
                    })
            })
    }
}
/// Lightweight per-item metadata shown in the list view style.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListItemMeta {
    pub size_bytes: Option<u64>,
    pub modified_secs: Option<i64>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub duration_secs: Option<u64>,
}

#[derive(Default)]
pub struct BrowserState {
    pub selection: Option<usize>,
    pub epoch: Epoch,
    pub contents: HashMap<PathBuf, Arc<FolderContents>>,
    /// First image path found for a child folder that has not been fully scanned.
    pub covers: HashMap<PathBuf, Option<PathBuf>>,
    pub item_meta: HashMap<PathBuf, ListItemMeta>,
    pub pending: HashSet<PathBuf>,
    pub pending_covers: HashSet<PathBuf>,
    pub pending_item_meta: HashSet<PathBuf>,
}
const MAX_CACHED_FOLDERS: usize = 128;
const MAX_CACHED_COVERS: usize = 512;
const MAX_CACHED_ITEM_META: usize = 1024;

fn evict_excess<V>(map: &mut HashMap<PathBuf, V>, max: usize, keep: &std::path::Path) {
    while map.len() >= max {
        let Some(victim) = map.keys().find(|p| p.as_path() != keep).cloned() else {
            break;
        };
        map.remove(&victim);
    }
}

impl BrowserState {
    pub fn reset(&mut self) {
        self.epoch = self.epoch.next();
        self.contents.clear();
        self.covers.clear();
        self.item_meta.clear();
        self.pending.clear();
        self.pending_covers.clear();
        self.pending_item_meta.clear();
    }
    pub fn accept(&mut self, epoch: Epoch, folder: PathBuf, contents: FolderContents) {
        if epoch == self.epoch {
            self.pending.remove(&folder);
            if !self.contents.contains_key(&folder) {
                evict_excess(&mut self.contents, MAX_CACHED_FOLDERS, &folder);
            }
            self.contents.insert(folder, Arc::new(contents));
        }
    }
    pub fn accept_cover(&mut self, epoch: Epoch, folder: PathBuf, image: Option<PathBuf>) {
        if epoch == self.epoch {
            self.pending_covers.remove(&folder);
            if !self.covers.contains_key(&folder) {
                evict_excess(&mut self.covers, MAX_CACHED_COVERS, &folder);
            }
            self.covers.insert(folder, image);
        }
    }
    pub fn accept_item_meta(&mut self, epoch: Epoch, path: PathBuf, meta: ListItemMeta) {
        if epoch == self.epoch {
            self.pending_item_meta.remove(&path);
            if !self.item_meta.contains_key(&path) {
                evict_excess(&mut self.item_meta, MAX_CACHED_ITEM_META, &path);
            }
            self.item_meta.insert(path, meta);
        }
    }
    /// Share scanned tree nodes with `self`, retaining `keep` inside `old` if present.
    pub fn hand_over(&mut self, old: &mut BrowserState, keep: Option<&std::path::Path>) {
        fn transfer<V: Clone>(
            src: &mut HashMap<PathBuf, V>,
            dst: &mut HashMap<PathBuf, V>,
            keep: Option<&std::path::Path>,
            max: usize,
        ) {
            for (path, value) in std::mem::take(src) {
                if keep == Some(path.as_path()) {
                    src.insert(path.clone(), value.clone());
                }
                if !dst.contains_key(&path) && dst.len() >= max {
                    continue;
                }
                dst.entry(path).or_insert(value);
            }
        }
        transfer(
            &mut old.contents,
            &mut self.contents,
            keep,
            MAX_CACHED_FOLDERS,
        );
        transfer(&mut old.covers, &mut self.covers, keep, MAX_CACHED_COVERS);
        transfer(
            &mut old.item_meta,
            &mut self.item_meta,
            None,
            MAX_CACHED_ITEM_META,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hand_over_transfers_item_meta() {
        let mut old = BrowserState::default();
        let track = PathBuf::from("music/track.mp3");
        let meta = ListItemMeta {
            size_bytes: Some(4096),
            modified_secs: Some(1_700_000_000),
            artist: Some("Artist".into()),
            album: Some("Album".into()),
            duration_secs: Some(215),
        };
        old.item_meta.insert(track.clone(), meta.clone());

        let mut next = BrowserState::default();
        next.hand_over(&mut old, None);

        assert_eq!(next.item_meta.get(&track), Some(&meta));
        assert!(old.item_meta.is_empty());
    }
}
