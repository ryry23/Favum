use pixhive_domain::navigation::contains;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NavGroup {
    Favorites,
    Opened,
}

/// Shared expand state for the left nav. Closing any parent also collapses its descendants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavExpand {
    pub favorites_open: bool,
    pub opened_open: bool,
    pub favorite_root: Option<PathBuf>,
    pub opened_root: Option<PathBuf>,
    favorite_branches: HashMap<PathBuf, HashSet<PathBuf>>,
    opened_branches: HashMap<PathBuf, HashSet<PathBuf>>,
}
impl Default for NavExpand {
    fn default() -> Self {
        Self {
            favorites_open: true,
            opened_open: true,
            favorite_root: None,
            opened_root: None,
            favorite_branches: HashMap::new(),
            opened_branches: HashMap::new(),
        }
    }
}
impl NavExpand {
    pub fn group_open(&self, group: NavGroup) -> bool {
        match group {
            NavGroup::Favorites => self.favorites_open,
            NavGroup::Opened => self.opened_open,
        }
    }
    pub fn expanded_root(&self, group: NavGroup) -> Option<&PathBuf> {
        match group {
            NavGroup::Favorites => self.favorite_root.as_ref(),
            NavGroup::Opened => self.opened_root.as_ref(),
        }
    }
    pub fn toggle_group(&mut self, group: NavGroup) {
        let open = match group {
            NavGroup::Favorites => {
                self.favorites_open = !self.favorites_open;
                self.favorites_open
            }
            NavGroup::Opened => {
                self.opened_open = !self.opened_open;
                self.opened_open
            }
        };
        if !open {
            self.collapse_all_in(group);
        }
    }
    pub fn is_expanded(&self, group: NavGroup, origin: &Path, path: &Path) -> bool {
        if path == origin {
            return self.expanded_root(group) == Some(&origin.to_path_buf());
        }
        self.branches(group)
            .get(origin)
            .is_some_and(|open| open.contains(path))
    }
    pub fn toggle(&mut self, group: NavGroup, origin: &Path, path: &Path) {
        if path == origin {
            self.toggle_root(group, origin.to_path_buf());
            return;
        }
        if !contains(origin, path) {
            return;
        }
        let branches = self.branches_mut(group);
        let open = branches.entry(origin.to_path_buf()).or_default();
        if open.remove(path) {
            open.retain(|descendant| !contains(path, descendant));
            if open.is_empty() {
                branches.remove(origin);
            }
        } else {
            open.insert(path.to_path_buf());
        }
    }
    pub fn expand_root(&mut self, group: NavGroup, origin: PathBuf) {
        let prev = match group {
            NavGroup::Favorites => {
                self.favorites_open = true;
                self.favorite_root.replace(origin.clone())
            }
            NavGroup::Opened => {
                self.opened_open = true;
                self.opened_root.replace(origin.clone())
            }
        };
        if let Some(prev) = prev
            && prev != origin
        {
            self.branches_mut(group).remove(&prev);
        }
    }
    pub fn collapse_root(&mut self, group: NavGroup) {
        let prev = match group {
            NavGroup::Favorites => self.favorite_root.take(),
            NavGroup::Opened => self.opened_root.take(),
        };
        if let Some(prev) = prev {
            self.branches_mut(group).remove(&prev);
        }
    }
    pub fn collapse_all_in(&mut self, group: NavGroup) {
        match group {
            NavGroup::Favorites => {
                self.favorite_root = None;
                self.favorite_branches.clear();
            }
            NavGroup::Opened => {
                self.opened_root = None;
                self.opened_branches.clear();
            }
        }
    }
    pub fn collapse_all(&mut self) {
        self.collapse_all_in(NavGroup::Favorites);
        self.collapse_all_in(NavGroup::Opened);
    }
    /// Open the origin and every ancestor of `path`. Sibling branches stay as they were.
    pub fn reveal(&mut self, group: NavGroup, origin: &Path, path: &Path) {
        if !contains(origin, path) {
            return;
        }
        self.expand_root(group, origin.to_path_buf());
        if path == origin {
            return;
        }
        let open = self
            .branches_mut(group)
            .entry(origin.to_path_buf())
            .or_default();
        for ancestor in path.ancestors().skip(1) {
            if ancestor == origin {
                break;
            }
            if contains(origin, ancestor) {
                open.insert(ancestor.to_path_buf());
            }
        }
    }
    pub fn forget_origin(&mut self, group: NavGroup, origin: &Path) {
        if self.expanded_root(group) == Some(&origin.to_path_buf()) {
            self.collapse_root(group);
        }
        self.branches_mut(group).remove(origin);
    }
    pub fn retain_known(&mut self, favorites: &[PathBuf], opened: &[PathBuf]) {
        if self
            .favorite_root
            .as_ref()
            .is_some_and(|root| !favorites.iter().any(|path| path == root))
        {
            self.favorite_root = None;
        }
        if self
            .opened_root
            .as_ref()
            .is_some_and(|root| !opened.iter().any(|path| path == root))
        {
            self.opened_root = None;
        }
        self.favorite_branches
            .retain(|origin, _| favorites.iter().any(|path| path == origin));
        self.opened_branches
            .retain(|origin, _| opened.iter().any(|path| path == origin));
    }
    pub fn branches_of(&self, group: NavGroup, origin: &Path) -> Vec<PathBuf> {
        self.branches(group)
            .get(origin)
            .map(|open| open.iter().cloned().collect())
            .unwrap_or_default()
    }
    pub fn set_branches(&mut self, group: NavGroup, origin: PathBuf, paths: Vec<PathBuf>) {
        let kept: HashSet<_> = paths
            .into_iter()
            .filter(|path| path != &origin && contains(&origin, path))
            .collect();
        if kept.is_empty() {
            self.branches_mut(group).remove(&origin);
        } else {
            self.branches_mut(group).insert(origin, kept);
        }
    }
    pub fn origins(&self, group: NavGroup) -> Vec<PathBuf> {
        self.branches(group).keys().cloned().collect()
    }
    pub fn from_saved(
        favorites_open: bool,
        opened_open: bool,
        favorite_root: Option<PathBuf>,
        opened_root: Option<PathBuf>,
        favorite_branches: Vec<(PathBuf, Vec<PathBuf>)>,
        opened_branches: Vec<(PathBuf, Vec<PathBuf>)>,
    ) -> Self {
        let mut nav = Self {
            favorites_open,
            opened_open,
            favorite_root,
            opened_root,
            ..Default::default()
        };
        for (origin, paths) in favorite_branches {
            nav.set_branches(NavGroup::Favorites, origin, paths);
        }
        for (origin, paths) in opened_branches {
            nav.set_branches(NavGroup::Opened, origin, paths);
        }
        nav
    }
    fn toggle_root(&mut self, group: NavGroup, origin: PathBuf) {
        let slot = match group {
            NavGroup::Favorites => &mut self.favorite_root,
            NavGroup::Opened => &mut self.opened_root,
        };
        if slot.as_ref() == Some(&origin) {
            *slot = None;
            self.branches_mut(group).remove(&origin);
        } else {
            let prev = slot.replace(origin.clone());
            if let Some(prev) = prev {
                self.branches_mut(group).remove(&prev);
            }
        }
    }
    fn branches(&self, group: NavGroup) -> &HashMap<PathBuf, HashSet<PathBuf>> {
        match group {
            NavGroup::Favorites => &self.favorite_branches,
            NavGroup::Opened => &self.opened_branches,
        }
    }
    fn branches_mut(&mut self, group: NavGroup) -> &mut HashMap<PathBuf, HashSet<PathBuf>> {
        match group {
            NavGroup::Favorites => &mut self.favorite_branches,
            NavGroup::Opened => &mut self.opened_branches,
        }
    }
}

/// Old settings only stored the current folder. Open that path's ancestors.
pub fn legacy_expand(
    favorites: &[PathBuf],
    opened: &[PathBuf],
    root: Option<&Path>,
    folder: Option<&Path>,
) -> NavExpand {
    let mut nav = NavExpand::default();
    let (Some(root), Some(folder)) = (root, folder) else {
        return nav;
    };
    if opened.iter().any(|path| path == root) {
        nav.reveal(NavGroup::Opened, root, folder);
    } else if favorites.iter().any(|path| path == root) {
        nav.reveal(NavGroup::Favorites, root, folder);
    }
    nav
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roots_are_exclusive_inside_a_group_and_independent_across_groups() {
        let mut nav = NavExpand::default();
        nav.toggle(NavGroup::Opened, Path::new("photos"), Path::new("photos"));
        nav.toggle(
            NavGroup::Opened,
            Path::new("photos"),
            Path::new("photos/2026"),
        );
        nav.toggle(
            NavGroup::Opened,
            Path::new("downloads"),
            Path::new("downloads"),
        );
        assert_eq!(
            nav.expanded_root(NavGroup::Opened),
            Some(&PathBuf::from("downloads"))
        );
        assert!(!nav.is_expanded(NavGroup::Opened, Path::new("photos"), Path::new("photos")));
        assert!(!nav.is_expanded(
            NavGroup::Opened,
            Path::new("photos"),
            Path::new("photos/2026")
        ));
        nav.toggle(NavGroup::Favorites, Path::new("trip"), Path::new("trip"));
        assert_eq!(
            nav.expanded_root(NavGroup::Favorites),
            Some(&PathBuf::from("trip"))
        );
        assert_eq!(
            nav.expanded_root(NavGroup::Opened),
            Some(&PathBuf::from("downloads"))
        );
        nav.toggle(
            NavGroup::Opened,
            Path::new("downloads"),
            Path::new("downloads"),
        );
        assert!(nav.expanded_root(NavGroup::Opened).is_none());
        nav.toggle(NavGroup::Opened, Path::new("photos"), Path::new("photos"));
        assert!(!nav.is_expanded(
            NavGroup::Opened,
            Path::new("photos"),
            Path::new("photos/2026")
        ));
    }

    #[test]
    fn closing_parent_collapses_all_descendants() {
        let mut nav = NavExpand::default();
        nav.toggle(NavGroup::Opened, Path::new("photos"), Path::new("photos"));
        nav.toggle(
            NavGroup::Opened,
            Path::new("photos"),
            Path::new("photos/2026"),
        );
        nav.toggle(
            NavGroup::Opened,
            Path::new("photos"),
            Path::new("photos/2026/kyoto"),
        );
        nav.toggle(
            NavGroup::Opened,
            Path::new("photos"),
            Path::new("photos/2026/kyoto/autumn"),
        );
        nav.toggle(
            NavGroup::Opened,
            Path::new("photos"),
            Path::new("photos/2025"),
        );
        // Closing a branch collapses its descendants but leaves siblings.
        nav.toggle(
            NavGroup::Opened,
            Path::new("photos"),
            Path::new("photos/2026"),
        );
        assert!(!nav.is_expanded(
            NavGroup::Opened,
            Path::new("photos"),
            Path::new("photos/2026")
        ));
        assert!(!nav.is_expanded(
            NavGroup::Opened,
            Path::new("photos"),
            Path::new("photos/2026/kyoto")
        ));
        assert!(!nav.is_expanded(
            NavGroup::Opened,
            Path::new("photos"),
            Path::new("photos/2026/kyoto/autumn")
        ));
        assert!(nav.is_expanded(
            NavGroup::Opened,
            Path::new("photos"),
            Path::new("photos/2025")
        ));

        // Closing the root collapses remaining branches.
        nav.collapse_root(NavGroup::Opened);
        assert!(nav.expanded_root(NavGroup::Opened).is_none());
        assert!(
            nav.branches_of(NavGroup::Opened, Path::new("photos"))
                .is_empty()
        );

        // Closing a group collapses its root and all branches, leaving the other group alone.
        nav.toggle(NavGroup::Opened, Path::new("photos"), Path::new("photos"));
        nav.toggle(
            NavGroup::Opened,
            Path::new("photos"),
            Path::new("photos/2025"),
        );
        nav.toggle(NavGroup::Favorites, Path::new("fav"), Path::new("fav"));
        nav.toggle(NavGroup::Favorites, Path::new("fav"), Path::new("fav/sub"));
        nav.toggle_group(NavGroup::Opened);
        assert!(!nav.group_open(NavGroup::Opened));
        assert!(nav.expanded_root(NavGroup::Opened).is_none());
        assert!(
            nav.branches_of(NavGroup::Opened, Path::new("photos"))
                .is_empty()
        );
        assert!(nav.is_expanded(NavGroup::Favorites, Path::new("fav"), Path::new("fav")));
        assert!(nav.is_expanded(NavGroup::Favorites, Path::new("fav"), Path::new("fav/sub")));

        // collapse_all clears both groups' roots and branches.
        nav.collapse_all();
        assert!(nav.expanded_root(NavGroup::Favorites).is_none());
        assert!(
            nav.branches_of(NavGroup::Favorites, Path::new("fav"))
                .is_empty()
        );
    }

    #[test]
    fn reveal_opens_only_the_path_and_legacy_uses_the_current_folder() {
        let mut nav = NavExpand::default();
        nav.reveal(
            NavGroup::Opened,
            Path::new("photos"),
            Path::new("photos/2026/kyoto"),
        );
        assert!(nav.is_expanded(
            NavGroup::Opened,
            Path::new("photos"),
            Path::new("photos/2026")
        ));
        assert!(!nav.is_expanded(
            NavGroup::Opened,
            Path::new("photos"),
            Path::new("photos/2026/kyoto")
        ));
        let restored = legacy_expand(
            &[],
            &[PathBuf::from("photos")],
            Some(Path::new("photos")),
            Some(Path::new("photos/2026/kyoto")),
        );
        assert_eq!(
            restored.expanded_root(NavGroup::Opened),
            Some(&PathBuf::from("photos"))
        );
        assert!(restored.is_expanded(
            NavGroup::Opened,
            Path::new("photos"),
            Path::new("photos/2026")
        ));
    }
}
