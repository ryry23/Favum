use crate::{application::browsing::FolderContents, domain::image::Image};
use std::path::{Path, PathBuf};

pub(super) fn open_root(path: PathBuf) -> Result<PathBuf, String> {
    let path = std::fs::canonicalize(path).map_err(|e| e.to_string())?;
    if path.is_file() {
        path.parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| "親フォルダがありません".into())
    } else if path.is_dir() {
        Ok(path)
    } else {
        Err("フォルダを開けません".into())
    }
}
pub(super) fn scan(path: &Path) -> FolderContents {
    let mut contents = FolderContents::default();
    match std::fs::read_dir(path) {
        Err(e) => contents.error = Some(e.to_string()),
        Ok(entries) => {
            for entry in entries.flatten() {
                if let Ok(kind) = entry.file_type() {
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
