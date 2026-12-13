use crate::{application::browsing::FolderContents, domain::image::Image};
use crate::{
    application::navigation::{Destination, Visit},
    domain::navigation::contains,
};
use std::fs;
use std::path::Path;

fn linked(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.is_symlink()
    }
}
fn clean(path: &Path) -> bool {
    path.ancestors()
        .all(|p| fs::symlink_metadata(p).is_ok_and(|m| !linked(&m)))
}
pub(super) fn valid(root: &Path, path: &Path) -> bool {
    contains(root, path)
        && fs::canonicalize(path).is_ok_and(|actual| actual == path && contains(root, &actual))
}

pub(super) fn visit(destination: Destination) -> Result<Visit, String> {
    let (root, folder) = match destination {
        Destination::Root(path) => {
            let path = std::path::absolute(path).map_err(|e| e.to_string())?;
            if !clean(&path) {
                return Err("起点フォルダを開けません".into());
            }
            let path = fs::canonicalize(path).map_err(|e| e.to_string())?;
            (path.clone(), path)
        }
        Destination::Restore(saved, child) => {
            if !clean(&saved) {
                return Err("起点フォルダを復元できません".into());
            }
            let root = fs::canonicalize(&saved).map_err(|e| e.to_string())?;
            let folder = child
                .as_ref()
                .filter(|p| contains(&saved, p))
                .and_then(|p| p.strip_prefix(&saved).ok())
                .map(|p| root.join(p))
                .filter(|p| valid(&root, p) && clean(p) && fs::read_dir(p).is_ok())
                .unwrap_or_else(|| root.clone());
            (root, folder)
        }
        Destination::External(root, path) => {
            let absolute = std::path::absolute(path).map_err(|e| e.to_string())?;
            let path = fs::canonicalize(&absolute).map_err(|e| e.to_string())?;
            if !contains(&root, &path) || !clean(&absolute) {
                return Err("閲覧範囲外です".into());
            }
            (root, path)
        }
        Destination::Folder(root, path) => (root, path),
    };
    let contents = scan(&root, &folder);
    if let Some(error) = contents.error {
        return Err(error);
    }
    Ok(Visit {
        root,
        folder,
        contents,
    })
}
pub(super) fn scan(root: &Path, path: &Path) -> FolderContents {
    let mut contents = FolderContents::default();
    if !valid(root, path) || !clean(path) {
        contents.error = Some("フォルダを開けません".into());
        return contents;
    }
    match std::fs::read_dir(path) {
        Err(e) => contents.error = Some(e.to_string()),
        Ok(entries) => {
            for entry in entries.flatten() {
                if let Ok(kind) = entry.metadata() {
                    if linked(&kind) {
                        continue;
                    }
                    if kind.is_dir() {
                        contents.folders.push(entry.path());
                    } else if kind.is_file() && super::imaging::supported(&entry.path()) {
                        contents.images.push(Image { path: entry.path() });
                    }
                }
            }
        }
    }
    contents
        .folders
        .sort_by_cached_key(|p| p.to_string_lossy().to_lowercase());
    contents
        .images
        .sort_by_cached_key(|i| i.path.to_string_lossy().to_lowercase());
    contents
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restore_and_external_paths_are_confined() {
        let base = std::env::temp_dir().join(format!("pixhive-scope-{}", std::process::id()));
        fs::create_dir(&base).unwrap();
        let root = base.join("root");
        let child = root.join("child");
        fs::create_dir_all(&child).unwrap();
        let visit_root = visit(Destination::Root(root.clone())).unwrap();
        assert_eq!(visit_root.contents.folders.len(), 1);
        let canonical = visit_root.root;
        assert!(visit(Destination::External(canonical.clone(), base.clone())).is_err());
        assert!(visit(Destination::External(canonical.clone(), child.clone())).is_ok());
        assert!(!valid(&canonical, &base));
        for invalid in [base.clone(), root.join("missing")] {
            let restored = visit(Destination::Restore(root.clone(), Some(invalid))).unwrap();
            assert_eq!(restored.folder, canonical);
        }
        fs::remove_dir(&child).unwrap();
        fs::remove_dir(&root).unwrap();
        fs::remove_dir(&base).unwrap();
    }
}
