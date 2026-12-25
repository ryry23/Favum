use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

/// Cached child folder listings for navigation tree nodes.
#[derive(Default)]
pub(super) struct TreeCache {
    pub(super) branches: HashMap<PathBuf, Vec<PathBuf>>,
    pub(super) pending: HashSet<PathBuf>,
}

impl TreeCache {
    pub(super) fn is_pending(&self, path: &Path) -> bool {
        self.pending.contains(path)
    }

    pub(super) fn contains(&self, path: &Path) -> bool {
        self.branches.contains_key(path)
    }

    pub(super) fn forget_origin(&mut self, origin: &Path) {
        self.branches
            .retain(|path, _| !favum_domain::navigation::contains(origin, path));
        self.pending
            .retain(|path| !favum_domain::navigation::contains(origin, path));
    }
}
