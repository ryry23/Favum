mod os;
#[cfg(all(test, windows))]
pub(super) use os::explorer_args;
pub(super) use os::{launch_executable, open_in_explorer};
mod natural;
use favum_application::{
    browsing::FolderContents,
    navigation::{Destination, Visit},
};
use favum_domain::{image::Image, navigation::contains};
pub(super) use natural::natural_key;
use natural::{name_order, natural_cmp_path, sort_by_name};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum FsError {
    ExplorerUnavailable,
    ExplorerSpawnFailed(String),
    #[cfg(not(windows))]
    ExplorerUnsupported,
    SystemRootMissing,
    ExecutableUnavailable,
    ExecutableSpawnFailed(String),
    #[cfg(not(windows))]
    ExecutableUnsupported,
    FolderUnavailable,
    RestoreUnavailable,
    Io(String),
}

impl fmt::Display for FsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ExplorerUnavailable => f.write_str("エクスプローラを開けません"),
            Self::ExplorerSpawnFailed(e) => write!(f, "エクスプローラを開けません ({e})"),
            #[cfg(not(windows))]
            Self::ExplorerUnsupported => f.write_str("この環境ではエクスプローラを利用できません"),
            Self::SystemRootMissing => f.write_str("Windowsの場所を取得できません"),
            Self::ExecutableUnavailable => f.write_str("実行ファイルを起動できません"),
            Self::ExecutableSpawnFailed(e) => write!(f, "実行ファイルを起動できません ({e})"),
            #[cfg(not(windows))]
            Self::ExecutableUnsupported => f.write_str("この環境では実行ファイルを起動できません"),
            Self::FolderUnavailable => f.write_str("フォルダを開けません"),
            Self::RestoreUnavailable => f.write_str("前回のフォルダを開けません"),
            Self::Io(e) => f.write_str(e),
        }
    }
}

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
fn clean_within(root: &Path, path: &Path) -> bool {
    for p in path.ancestors() {
        if !fs::symlink_metadata(p).is_ok_and(|m| !linked(&m)) {
            return false;
        }
        if p == root {
            break;
        }
    }
    true
}
pub(super) fn valid(root: &Path, path: &Path) -> bool {
    contains(root, path)
        && fs::canonicalize(path).is_ok_and(|actual| actual == path && contains(root, &actual))
}

pub(super) fn canonical_folder(path: &Path) -> Result<PathBuf, FsError> {
    let path = std::path::absolute(path).map_err(|e| FsError::Io(e.to_string()))?;
    if !clean(&path) {
        return Err(FsError::FolderUnavailable);
    }
    fs::canonicalize(path).map_err(|e| FsError::Io(e.to_string()))
}
pub(super) fn visit(destination: Destination) -> Result<Visit, FsError> {
    let restore = matches!(destination, Destination::Restore(..));
    let mut verified = false;
    let (root, mut folder) = match destination {
        Destination::Root(path) => {
            let path = canonical_folder(&path)?;
            verified = true;
            (path.clone(), path)
        }
        Destination::Restore(saved, child) => {
            if !clean(&saved) {
                return Err(FsError::RestoreUnavailable);
            }
            let root = fs::canonicalize(&saved).map_err(|e| FsError::Io(e.to_string()))?;
            let folder = child
                .as_ref()
                .filter(|p| contains(&saved, p))
                .and_then(|p| p.strip_prefix(&saved).ok())
                .map(|p| root.join(p))
                .filter(|p| valid(&root, p) && clean_within(&root, p))
                .unwrap_or_else(|| root.clone());
            verified = true;
            (root, folder)
        }
        Destination::Folder(root, path) => (root, path),
    };
    // A saved child that cannot be listed falls back to the root. The probe is the scan itself.
    let mut contents = if verified {
        scan_verified(&folder)
    } else {
        scan(&root, &folder)
    };
    if restore && contents.error.is_some() && folder != root {
        folder = root.clone();
        contents = scan_verified(&folder);
    }
    if let Some(error) = contents.error {
        return Err(FsError::Io(error));
    }
    Ok(Visit {
        root,
        folder,
        contents,
    })
}
pub(super) fn scan(root: &Path, path: &Path) -> FolderContents {
    if !valid(root, path) || !clean_within(root, path) {
        return FolderContents {
            error: Some("フォルダを開けません".into()),
            ..Default::default()
        };
    }
    scan_verified(path)
}
fn scan_verified(path: &Path) -> FolderContents {
    let mut contents = FolderContents::default();
    match std::fs::read_dir(path) {
        Err(e) => contents.error = Some(e.to_string()),
        Ok(entries) => {
            for entry in entries {
                let entry = match entry {
                    Ok(entry) => entry,
                    Err(_) => continue,
                };
                let Ok(file_type) = entry.file_type() else {
                    continue;
                };
                if file_type.is_symlink() {
                    continue;
                }
                if file_type.is_dir() {
                    let Ok(kind) = entry.metadata() else {
                        continue;
                    };
                    if linked(&kind) || !kind.is_dir() {
                        continue;
                    }
                    contents.folders.push(entry.path());
                } else if file_type.is_file() {
                    let file_name = entry.file_name();
                    let name_path = Path::new(&file_name);
                    let is_image = super::imaging::supported(name_path);
                    let is_doc = !is_image && super::document::is_document(name_path);
                    let is_media = !is_image && !is_doc && super::playback::is_media(name_path);
                    let is_exe = !is_image
                        && !is_doc
                        && !is_media
                        && super::exe_icon::is_executable(name_path);
                    if !is_image && !is_doc && !is_media && !is_exe {
                        continue;
                    }
                    let Ok(kind) = entry.metadata() else {
                        continue;
                    };
                    if linked(&kind) || !kind.is_file() {
                        continue;
                    }
                    let path = entry.path();
                    if is_image {
                        contents.images.push(Image { path });
                    } else if is_doc {
                        contents.documents.push(path);
                    } else if is_media {
                        contents.media.push(path);
                    } else {
                        contents.executables.push(path);
                    }
                }
            }
        }
    }
    sort_by_name(&mut contents);
    contents
}

pub(super) enum CoverScan {
    Image(PathBuf),
    Child(PathBuf),
    None,
}

pub(super) fn first_direct_image(root: &Path, path: &Path) -> Option<PathBuf> {
    if !valid(root, path) || !clean_within(root, path) {
        return None;
    }
    let entries = fs::read_dir(path).ok()?;
    let mut best: Option<PathBuf> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if !super::imaging::cover_supported(&path) {
            continue;
        }
        let Ok(kind) = entry.metadata() else {
            continue;
        };
        if linked(&kind) || !kind.is_file() {
            continue;
        }
        if best
            .as_ref()
            .is_none_or(|best_path| natural_cmp_path(&path, best_path).is_lt())
        {
            best = Some(path);
        }
    }
    best
}

pub(super) fn first_image_or_child(root: &Path, path: &Path) -> CoverScan {
    if !valid(root, path) || !clean_within(root, path) {
        return CoverScan::None;
    }
    let Ok(entries) = fs::read_dir(path) else {
        return CoverScan::None;
    };
    let mut best_image: Option<PathBuf> = None;
    let mut first_child: Option<PathBuf> = None;
    for entry in entries.flatten() {
        let entry_path = entry.path();
        if super::imaging::cover_supported(&entry_path) {
            let Ok(kind) = entry.metadata() else {
                continue;
            };
            if linked(&kind) || !kind.is_file() {
                continue;
            }
            if best_image
                .as_ref()
                .is_none_or(|best_path| natural_cmp_path(&entry_path, best_path).is_lt())
            {
                best_image = Some(entry_path);
            }
        } else if best_image.is_none() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if !file_type.is_dir() || file_type.is_symlink() {
                continue;
            }
            let Ok(kind) = entry.metadata() else {
                continue;
            };
            if linked(&kind) || !kind.is_dir() {
                continue;
            }
            if first_child
                .as_ref()
                .is_none_or(|best_path| natural_cmp_path(&entry_path, best_path).is_lt())
            {
                first_child = Some(entry_path);
            }
        }
    }
    if let Some(image) = best_image {
        CoverScan::Image(image)
    } else if let Some(child) = first_child {
        CoverScan::Child(child)
    } else {
        CoverScan::None
    }
}

#[cfg(test)]
pub(super) fn first_image(root: &Path, path: &Path) -> Option<PathBuf> {
    match first_image_or_child(root, path) {
        CoverScan::Image(image) => Some(image),
        CoverScan::Child(child) => first_direct_image(root, &child),
        CoverScan::None => None,
    }
}

pub(super) fn child_folders(root: &Path, path: &Path) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    if !valid(root, path) || !clean_within(root, path) {
        return folders;
    }
    let Ok(entries) = fs::read_dir(path) else {
        return folders;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.metadata() else {
            continue;
        };
        if linked(&kind) || !kind.is_dir() {
            continue;
        }
        folders.push(entry.path());
    }
    folders.sort_by_cached_key(|path| name_order(path));
    folders
}

#[cfg(test)]
mod tests;
