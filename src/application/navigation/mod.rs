use super::browsing::FolderContents;
use crate::domain::navigation::{NavigationHistory, Step, contains};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub(crate) enum Destination {
    Root(PathBuf),
    Restore(PathBuf, Option<PathBuf>),
    Folder(PathBuf, PathBuf),
}
pub(crate) struct Visit {
    pub root: PathBuf,
    pub folder: PathBuf,
    pub contents: FolderContents,
}
#[derive(Default)]
pub(crate) struct Navigation {
    pub history: NavigationHistory,
    pub pending: Option<Destination>,
    pub step: Option<Step>,
    pub offset: f32,
    pub reveal: bool,
    pub up_failed: bool,
}
impl Navigation {
    pub fn target(&self, root: &Path, step: Step) -> Option<&Path> {
        if step == Step::Up && self.up_failed {
            return None;
        }
        self.history
            .target(step)
            .filter(|path| contains(root, path))
    }
    pub fn scale_offsets(&mut self, factor: f32) {
        self.offset *= factor;
        self.history.scale_offsets(factor);
    }
    pub fn arrived(&mut self, folder: PathBuf, contents: &FolderContents) -> Option<usize> {
        self.up_failed = false;
        self.reveal = self.step == Some(Step::Up);
        self.history.commit(folder, self.step.take());
        let entry = self.history.current()?;
        self.offset = entry.offset;
        let selected = entry.selected.as_ref()?;
        contents
            .folders
            .iter()
            .chain(contents.documents.iter())
            .chain(contents.media.iter())
            .chain(contents.images.iter().map(|i| &i.path))
            .position(|p| p == selected)
    }
}
