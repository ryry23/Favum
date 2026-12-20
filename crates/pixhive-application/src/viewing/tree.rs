use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

/// Cached child folder listings for navigation tree nodes.
#[allow(dead_code)]
#[derive(Default)]
pub(super) struct TreeCache {
    pub(super) branches: HashMap<PathBuf, Vec<PathBuf>>,
    pub(super) pending: HashSet<PathBuf>,
}

#[allow(dead_code)]
impl TreeCache {
    pub(super) fn is_pending(&self, path: &Path) -> bool {
        self.pending.contains(path)
    }

    pub(super) fn contains(&self, path: &Path) -> bool {
        self.branches.contains_key(path)
    }
}
