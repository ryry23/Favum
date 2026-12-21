use crate::navigation::contains;
use std::path::{Path, PathBuf};

const MAX_RECENT: usize = 10;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shelf {
    bookmarks: Vec<PathBuf>,
    roots: Vec<PathBuf>,
    recent: Vec<PathBuf>,
}

impl Shelf {
    pub fn new(bookmarks: Vec<PathBuf>, roots: Vec<PathBuf>, recent: Vec<PathBuf>) -> Self {
        Self {
            bookmarks,
            roots,
            recent,
        }
    }

    pub fn bookmarks(&self) -> &[PathBuf] {
        &self.bookmarks
    }

    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    pub fn recent(&self) -> &[PathBuf] {
        &self.recent
    }

    pub fn add_bookmark(&mut self, path: PathBuf) -> bool {
        if self.bookmarks.iter().any(|p| p == &path) {
            return false;
        }
        self.bookmarks.push(path);
        true
    }

    pub fn remove_bookmark(&mut self, path: &Path) -> bool {
        let len = self.bookmarks.len();
        self.bookmarks.retain(|p| p.as_path() != path);
        self.bookmarks.len() != len
    }

    pub fn move_bookmark(&mut self, from: usize, to: usize) -> bool {
        if from == to || from >= self.bookmarks.len() || to >= self.bookmarks.len() {
            return false;
        }
        let item = self.bookmarks.remove(from);
        self.bookmarks.insert(to, item);
        true
    }

    pub fn register_root(&mut self, path: PathBuf) {
        if !self.roots.iter().any(|p| p == &path) {
            self.roots.push(path);
        }
    }

    pub fn remove_root(&mut self, path: &Path) -> bool {
        let len = self.roots.len();
        self.roots.retain(|p| p.as_path() != path);
        self.roots.len() != len
    }

    pub fn move_root(&mut self, from: usize, to: usize) -> bool {
        if from == to || from >= self.roots.len() || to >= self.roots.len() {
            return false;
        }
        let item = self.roots.remove(from);
        self.roots.insert(to, item);
        true
    }

    pub fn align_root(&mut self, requested: &Path, canonical: &Path) {
        if requested == canonical {
            return;
        }
        for list in [&mut self.roots, &mut self.bookmarks, &mut self.recent] {
            for entry in list.iter_mut() {
                if let Ok(rel) = entry.strip_prefix(requested) {
                    *entry = if rel.as_os_str().is_empty() {
                        canonical.to_path_buf()
                    } else {
                        canonical.join(rel)
                    };
                }
            }
            let mut unique = Vec::with_capacity(list.len());
            for entry in list.drain(..) {
                if !unique.iter().any(|p| p == &entry) {
                    unique.push(entry);
                }
            }
            *list = unique;
        }
    }

    pub fn remember_recent(&mut self, path: PathBuf) {
        self.recent.retain(|p| p != &path);
        self.recent.insert(0, path);
        self.recent.truncate(MAX_RECENT);
    }

    pub fn bookmark_origin(&self, path: &Path) -> Option<&Path> {
        deepest_origin(&self.bookmarks, path)
    }

    pub fn root_origin(&self, path: &Path) -> Option<&Path> {
        deepest_origin(&self.roots, path)
    }

    pub fn root_for(&self, current_root: Option<&Path>, path: &Path) -> Option<PathBuf> {
        if let Some(root) = current_root
            && contains(root, path)
        {
            return Some(root.to_path_buf());
        }
        self.root_origin(path)
            .or_else(|| self.bookmark_origin(path))
            .map(Path::to_path_buf)
    }

    pub fn can_explore(&self, current_root: Option<&Path>, path: &Path) -> bool {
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
    fn bookmarks_add_remove_and_reorder() {
        let mut lib = Shelf::default();
        assert!(lib.add_bookmark(PathBuf::from("a/1")));
        assert!(!lib.add_bookmark(PathBuf::from("a/1")));
        assert!(lib.add_bookmark(PathBuf::from("a/2")));
        assert!(lib.add_bookmark(PathBuf::from("a/3")));
        assert!(lib.move_bookmark(2, 0));
        assert_eq!(
            lib.bookmarks(),
            &[
                PathBuf::from("a/3"),
                PathBuf::from("a/1"),
                PathBuf::from("a/2")
            ]
        );
        assert!(!lib.move_bookmark(1, 1));
        assert!(!lib.move_bookmark(0, 5));
        assert!(lib.remove_bookmark(Path::new("a/1")));
        assert!(!lib.remove_bookmark(Path::new("a/1")));
        assert_eq!(lib.bookmarks().len(), 2);
    }

    #[test]
    fn roots_register_align_and_remove() {
        let mut lib = Shelf::default();
        lib.register_root(PathBuf::from("req/dir"));
        lib.register_root(PathBuf::from("req/dir"));
        assert_eq!(lib.roots().len(), 1);

        lib.register_root(PathBuf::from("real/dir"));
        lib.align_root(Path::new("req/dir"), Path::new("real/dir"));
        assert_eq!(lib.roots(), &[PathBuf::from("real/dir")]);

        assert!(lib.remove_root(Path::new("real/dir")));
        assert!(lib.roots().is_empty());
    }

    #[test]
    fn recent_keeps_newest_first_up_to_ten() {
        let mut lib = Shelf::default();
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
        let mut lib = Shelf::default();
        lib.add_bookmark(PathBuf::from("a"));
        lib.add_bookmark(PathBuf::from("a/b"));
        lib.register_root(PathBuf::from("x/y"));

        assert_eq!(
            lib.bookmark_origin(Path::new("a/b/c")),
            Some(Path::new("a/b"))
        );
        assert_eq!(lib.root_origin(Path::new("x/y/z")), Some(Path::new("x/y")));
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

    #[test]
    fn align_root_updates_descendant_bookmarks_and_recent() {
        let mut lib = Shelf::default();
        lib.register_root(PathBuf::from("old"));
        lib.add_bookmark(PathBuf::from("old/sub/book"));
        lib.remember_recent(PathBuf::from("old/sub"));
        lib.align_root(Path::new("old"), Path::new("new"));

        assert_eq!(lib.roots(), &[PathBuf::from("new")]);
        assert_eq!(lib.bookmarks(), &[PathBuf::from("new/sub/book")]);
        assert_eq!(lib.recent(), &[PathBuf::from("new/sub")]);
    }
}
