use crate::domain::navigation::contains;
use std::path::{Path, PathBuf};

const MAX_RECENT: usize = 10;

#[allow(dead_code)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Library {
    favorites: Vec<PathBuf>,
    opened: Vec<PathBuf>,
    recent: Vec<PathBuf>,
}

#[allow(dead_code)]
impl Library {
    pub(crate) fn new(favorites: Vec<PathBuf>, opened: Vec<PathBuf>, recent: Vec<PathBuf>) -> Self {
        Self {
            favorites,
            opened,
            recent,
        }
    }

    pub(crate) fn favorites(&self) -> &[PathBuf] {
        &self.favorites
    }

    pub(crate) fn opened(&self) -> &[PathBuf] {
        &self.opened
    }

    pub(crate) fn recent(&self) -> &[PathBuf] {
        &self.recent
    }

    pub(crate) fn add_favorite(&mut self, path: PathBuf) -> bool {
        if self.favorites.iter().any(|p| p == &path) {
            return false;
        }
        self.favorites.push(path);
        true
    }

    pub(crate) fn remove_favorite(&mut self, path: &Path) -> bool {
        let len = self.favorites.len();
        self.favorites.retain(|p| p.as_path() != path);
        self.favorites.len() != len
    }

    pub(crate) fn register_opened(&mut self, path: PathBuf) {
        if !self.opened.iter().any(|p| p == &path) {
            self.opened.push(path);
        }
    }

    pub(crate) fn remove_opened(&mut self, path: &Path) -> bool {
        let len = self.opened.len();
        self.opened.retain(|p| p.as_path() != path);
        self.opened.len() != len
    }

    pub(crate) fn align_opened(&mut self, requested: &Path, canonical: &Path) {
        if requested == canonical {
            return;
        }
        for entry in &mut self.opened {
            if entry.as_path() == requested {
                *entry = canonical.to_path_buf();
            }
        }
        // Deduplicate while preserving order
        let mut unique = Vec::with_capacity(self.opened.len());
        for entry in self.opened.drain(..) {
            if !unique.iter().any(|p| p == &entry) {
                unique.push(entry);
            }
        }
        self.opened = unique;
    }

    pub(crate) fn remember_recent(&mut self, path: PathBuf) {
        self.recent.retain(|p| p != &path);
        self.recent.insert(0, path);
        self.recent.truncate(MAX_RECENT);
    }

    pub(crate) fn favorite_origin(&self, path: &Path) -> Option<&Path> {
        deepest_origin(&self.favorites, path)
    }

    pub(crate) fn opened_origin(&self, path: &Path) -> Option<&Path> {
        deepest_origin(&self.opened, path)
    }

    pub(crate) fn root_for(&self, current_root: Option<&Path>, path: &Path) -> Option<PathBuf> {
        if let Some(root) = current_root
            && contains(root, path)
        {
            return Some(root.to_path_buf());
        }
        self.opened_origin(path)
            .or_else(|| self.favorite_origin(path))
            .map(Path::to_path_buf)
    }

    pub(crate) fn can_explore(&self, current_root: Option<&Path>, path: &Path) -> bool {
        self.root_for(current_root, path).is_some()
    }
}

fn deepest_origin<'a>(origins: &'a [PathBuf], path: &Path) -> Option<&'a Path> {
    origins
        .iter()
        .map(PathBuf::as_path)
        .filter(|origin| contains(origin, path))
        .max_by_key(|origin| origin.components().count())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn favorites_add_and_remove_deduplicate() {
        let mut lib = Library::default();
        assert!(lib.add_favorite(PathBuf::from("a/b")));
        assert!(!lib.add_favorite(PathBuf::from("a/b")));
        assert_eq!(lib.favorites().len(), 1);
        assert!(lib.remove_favorite(Path::new("a/b")));
        assert!(!lib.remove_favorite(Path::new("a/b")));
        assert!(lib.favorites().is_empty());
    }

    #[test]
    fn opened_register_align_and_remove() {
        let mut lib = Library::default();
        lib.register_opened(PathBuf::from("req/dir"));
        lib.register_opened(PathBuf::from("req/dir"));
        assert_eq!(lib.opened().len(), 1);

        lib.register_opened(PathBuf::from("real/dir"));
        lib.align_opened(Path::new("req/dir"), Path::new("real/dir"));
        assert_eq!(lib.opened(), &[PathBuf::from("real/dir")]);

        assert!(lib.remove_opened(Path::new("real/dir")));
        assert!(lib.opened().is_empty());
    }

    #[test]
    fn recent_keeps_newest_first_up_to_ten() {
        let mut lib = Library::default();
        for i in 0..12 {
            lib.remember_recent(PathBuf::from(format!("dir/{i}")));
        }
        assert_eq!(lib.recent().len(), 10);
        assert_eq!(lib.recent()[0], PathBuf::from("dir/11"));
        assert_eq!(lib.recent()[9], PathBuf::from("dir/2"));

        lib.remember_recent(PathBuf::from("dir/5"));
        assert_eq!(lib.recent().len(), 10);
        assert_eq!(lib.recent()[0], PathBuf::from("dir/5"));
    }

    #[test]
    fn origin_picks_deepest_matching_root() {
        let mut lib = Library::default();
        lib.add_favorite(PathBuf::from("a"));
        lib.add_favorite(PathBuf::from("a/b"));
        lib.register_opened(PathBuf::from("x/y"));

        assert_eq!(
            lib.favorite_origin(Path::new("a/b/c")),
            Some(Path::new("a/b"))
        );
        assert_eq!(
            lib.opened_origin(Path::new("x/y/z")),
            Some(Path::new("x/y"))
        );
        assert_eq!(
            lib.root_for(None, Path::new("a/b/c")),
            Some(PathBuf::from("a/b"))
        );
        assert_eq!(
            lib.root_for(Some(Path::new("a")), Path::new("a/b/c")),
            Some(PathBuf::from("a"))
        );
        assert!(lib.can_explore(None, Path::new("x/y/z")));
        assert!(!lib.can_explore(None, Path::new("other")));
    }
}
