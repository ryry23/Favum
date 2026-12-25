use favum_domain::navigation::contains;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

/// Shared expand state for the left nav library tree. Closing any parent also collapses its descendants.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NavExpand {
    pub expanded_root: Option<PathBuf>,
    branches: HashMap<PathBuf, HashSet<PathBuf>>,
}

impl NavExpand {
    pub fn expanded_root(&self) -> Option<&PathBuf> {
        self.expanded_root.as_ref()
    }
    pub fn is_expanded(&self, origin: &Path, path: &Path) -> bool {
        if path == origin {
            return self.expanded_root.as_deref() == Some(origin);
        }
        self.branches
            .get(origin)
            .is_some_and(|open| open.contains(path))
    }
    pub fn toggle(&mut self, origin: &Path, path: &Path) {
        if path == origin {
            self.toggle_root(origin.to_path_buf());
            return;
        }
        if !contains(origin, path) || self.expanded_root.as_deref() != Some(origin) {
            return;
        }
        let open = self.branches.entry(origin.to_path_buf()).or_default();
        if open.remove(path) {
            open.retain(|descendant| !contains(path, descendant));
            if open.is_empty() {
                self.branches.remove(origin);
            }
        } else {
            open.insert(path.to_path_buf());
        }
    }
    pub fn expand_root(&mut self, origin: PathBuf) {
        if self.expanded_root.as_deref() == Some(origin.as_path()) {
            return;
        }
        if let Some(prev) = self.expanded_root.replace(origin) {
            self.branches.remove(&prev);
        }
    }
    pub fn collapse_root(&mut self) {
        if let Some(prev) = self.expanded_root.take() {
            self.branches.remove(&prev);
        }
    }
    pub fn collapse_all(&mut self) {
        self.expanded_root = None;
        self.branches.clear();
    }
    /// Open the origin and every ancestor of `path`. Sibling branches stay as they were.
    pub fn reveal(&mut self, origin: &Path, path: &Path) -> bool {
        if !contains(origin, path) {
            return false;
        }
        let mut changed = self.expanded_root.as_deref() != Some(origin);
        if changed {
            self.expand_root(origin.to_path_buf());
        }
        if path == origin {
            return changed;
        }
        let open = if let Some(existing) = self.branches.get_mut(origin) {
            existing
        } else {
            self.branches.entry(origin.to_path_buf()).or_default()
        };
        for ancestor in path.ancestors().skip(1) {
            if ancestor == origin {
                break;
            }
            if contains(origin, ancestor) {
                changed |= open.insert(ancestor.to_path_buf());
            }
        }
        changed
    }
    pub fn forget_origin(&mut self, origin: &Path) {
        if self.expanded_root.as_deref() == Some(origin) {
            self.collapse_root();
        }
        self.branches.remove(origin);
    }
    pub fn retain_known(&mut self, roots: &[PathBuf]) {
        if self
            .expanded_root
            .as_ref()
            .is_some_and(|root| !roots.iter().any(|path| path == root))
        {
            self.expanded_root = None;
        }
        self.branches
            .retain(|origin, _| roots.iter().any(|path| path == origin));
    }
    pub fn branches_of(&self, origin: &Path) -> Vec<PathBuf> {
        self.branches
            .get(origin)
            .map(|open| open.iter().cloned().collect())
            .unwrap_or_default()
    }
    pub fn set_branches(&mut self, origin: PathBuf, paths: Vec<PathBuf>) {
        let kept: HashSet<_> = paths
            .into_iter()
            .filter(|path| path != &origin && contains(&origin, path))
            .collect();
        if kept.is_empty() {
            self.branches.remove(&origin);
        } else {
            self.branches.insert(origin, kept);
        }
    }
    pub fn origins(&self) -> Vec<PathBuf> {
        self.branches.keys().cloned().collect()
    }
    pub fn from_saved(
        expanded_root: Option<PathBuf>,
        branches: Vec<(PathBuf, Vec<PathBuf>)>,
    ) -> Self {
        let mut nav = Self {
            expanded_root,
            branches: HashMap::new(),
        };
        if let Some(root) = nav.expanded_root.clone() {
            for (origin, paths) in branches {
                if origin == root {
                    nav.set_branches(origin, paths);
                }
            }
        }
        nav
    }
    fn toggle_root(&mut self, origin: PathBuf) {
        if self.expanded_root.as_ref() == Some(&origin) {
            self.expanded_root = None;
            self.branches.remove(&origin);
        } else {
            let prev = self.expanded_root.replace(origin);
            if let Some(prev) = prev {
                self.branches.remove(&prev);
            }
        }
    }
}

/// Old settings only stored the current folder. Open that path's ancestors.
pub fn legacy_expand(roots: &[PathBuf], root: Option<&Path>, folder: Option<&Path>) -> NavExpand {
    let mut nav = NavExpand::default();
    let (Some(root), Some(folder)) = (root, folder) else {
        return nav;
    };
    if roots.iter().any(|path| path == root) {
        nav.reveal(root, folder);
    }
    nav
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roots_are_exclusive_in_library_tree() {
        let mut nav = NavExpand::default();
        nav.toggle(Path::new("photos"), Path::new("photos"));
        nav.toggle(Path::new("photos"), Path::new("photos/2026"));
        nav.toggle(Path::new("downloads"), Path::new("downloads"));
        assert_eq!(nav.expanded_root(), Some(&PathBuf::from("downloads")));
        assert!(!nav.is_expanded(Path::new("photos"), Path::new("photos")));
        assert!(!nav.is_expanded(Path::new("photos"), Path::new("photos/2026")));
        nav.toggle(Path::new("downloads"), Path::new("downloads"));
        assert!(nav.expanded_root().is_none());
        nav.toggle(Path::new("photos"), Path::new("photos"));
        assert!(!nav.is_expanded(Path::new("photos"), Path::new("photos/2026")));
    }

    #[test]
    fn closing_parent_collapses_all_descendants() {
        let mut nav = NavExpand::default();
        nav.toggle(Path::new("photos"), Path::new("photos"));
        nav.toggle(Path::new("photos"), Path::new("photos/2026"));
        nav.toggle(Path::new("photos"), Path::new("photos/2026/kyoto"));
        nav.toggle(Path::new("photos"), Path::new("photos/2026/kyoto/autumn"));
        nav.toggle(Path::new("photos"), Path::new("photos/2025"));
        nav.toggle(Path::new("photos"), Path::new("photos/2026"));
        assert!(!nav.is_expanded(Path::new("photos"), Path::new("photos/2026")));
        assert!(!nav.is_expanded(Path::new("photos"), Path::new("photos/2026/kyoto")));
        assert!(!nav.is_expanded(Path::new("photos"), Path::new("photos/2026/kyoto/autumn")));
        assert!(nav.is_expanded(Path::new("photos"), Path::new("photos/2025")));

        nav.collapse_root();
        assert!(nav.expanded_root().is_none());
        assert!(nav.branches_of(Path::new("photos")).is_empty());

        nav.toggle(Path::new("photos"), Path::new("photos"));
        nav.toggle(Path::new("photos"), Path::new("photos/2025"));
        nav.collapse_all();
        assert!(nav.expanded_root().is_none());
        assert!(nav.branches_of(Path::new("photos")).is_empty());
    }

    #[test]
    fn reveal_opens_only_the_path_and_legacy_uses_the_current_folder() {
        let mut nav = NavExpand::default();
        nav.reveal(Path::new("photos"), Path::new("photos/2026/kyoto"));
        assert!(nav.is_expanded(Path::new("photos"), Path::new("photos/2026")));
        assert!(!nav.is_expanded(Path::new("photos"), Path::new("photos/2026/kyoto")));
        let restored = legacy_expand(
            &[PathBuf::from("photos")],
            Some(Path::new("photos")),
            Some(Path::new("photos/2026/kyoto")),
        );
        assert_eq!(restored.expanded_root(), Some(&PathBuf::from("photos")));
        assert!(restored.is_expanded(Path::new("photos"), Path::new("photos/2026")));
    }

    #[test]
    fn from_saved_drops_branches_outside_expanded_root() {
        let nav = NavExpand::from_saved(
            Some(PathBuf::from("photos")),
            vec![
                (PathBuf::from("photos"), vec![PathBuf::from("photos/2026")]),
                (
                    PathBuf::from("downloads"),
                    vec![PathBuf::from("downloads/tmp")],
                ),
            ],
        );
        assert!(nav.is_expanded(Path::new("photos"), Path::new("photos/2026")));
        assert!(!nav.is_expanded(Path::new("downloads"), Path::new("downloads/tmp")));
        assert!(nav.branches_of(Path::new("downloads")).is_empty());

        let collapsed = NavExpand::from_saved(
            None,
            vec![(PathBuf::from("photos"), vec![PathBuf::from("photos/2026")])],
        );
        assert!(collapsed.branches_of(Path::new("photos")).is_empty());
    }
}
