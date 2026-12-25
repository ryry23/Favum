use favum_application::{
    browsing::FolderContents,
    navigation::{Destination, Visit},
};
use favum_domain::{image::Image, navigation::contains};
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
pub(super) fn valid(root: &Path, path: &Path) -> bool {
    contains(root, path)
        && fs::canonicalize(path).is_ok_and(|actual| actual == path && contains(root, &actual))
}

pub(super) fn open_in_explorer(root: &Path, path: &Path) -> Result<(), FsError> {
    if !valid(root, path) || !clean(path) {
        return Err(FsError::ExplorerUnavailable);
    }
    #[cfg(windows)]
    {
        let windows = std::env::var_os("SystemRoot").ok_or(FsError::SystemRootMissing)?;
        let mut command = std::process::Command::new(Path::new(&windows).join("explorer.exe"));
        for arg in explorer_args(path)? {
            // explorer は /select, の直後の引用符だけをパスとして読む。空白を含むと通常の引数引用では外れる。
            if arg.to_string_lossy().starts_with("/select,") {
                std::os::windows::process::CommandExt::raw_arg(&mut command, arg);
            } else {
                command.arg(arg);
            }
        }
        command
            .spawn()
            .map(|_| ())
            .map_err(|e| FsError::ExplorerSpawnFailed(e.to_string()))
    }
    #[cfg(not(windows))]
    Err(FsError::ExplorerUnsupported)
}

pub(super) fn launch_executable(root: &Path, path: &Path) -> Result<(), FsError> {
    if !valid(root, path) || !clean(path) || !super::exe_icon::is_executable(path) {
        return Err(FsError::ExecutableUnavailable);
    }
    #[cfg(windows)]
    {
        let simplified = dunce::simplified(path);
        let mut command = std::process::Command::new(simplified);
        if let Some(parent) = simplified.parent() {
            command.current_dir(parent);
        }
        command
            .spawn()
            .map(|_| ())
            .map_err(|e| FsError::ExecutableSpawnFailed(e.to_string()))
    }
    #[cfg(not(windows))]
    Err(FsError::ExecutableUnsupported)
}

#[cfg(windows)]
fn explorer_args(path: &Path) -> Result<Vec<std::ffi::OsString>, FsError> {
    let path = dunce::simplified(path);
    if path.is_dir() {
        Ok(vec![path.as_os_str().to_os_string()])
    } else if path.is_file() {
        let mut select = std::ffi::OsString::from("/select,\"");
        select.push(path);
        select.push("\"");
        Ok(vec![select])
    } else {
        Err(FsError::ExplorerUnavailable)
    }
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
    let (root, mut folder) = match destination {
        Destination::Root(path) => {
            let path = canonical_folder(&path)?;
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
                .filter(|p| valid(&root, p) && clean(p))
                .unwrap_or_else(|| root.clone());
            (root, folder)
        }
        Destination::Folder(root, path) => (root, path),
    };
    // A saved child that cannot be listed falls back to the root. The probe is the scan itself.
    let mut contents = scan(&root, &folder);
    if restore && contents.error.is_some() && folder != root {
        folder = root.clone();
        contents = scan(&root, &folder);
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
    let mut contents = FolderContents::default();
    if !valid(root, path) || !clean(path) {
        contents.error = Some("フォルダを開けません".into());
        return contents;
    }
    match std::fs::read_dir(path) {
        Err(e) => contents.error = Some(e.to_string()),
        Ok(entries) => {
            for entry in entries {
                let entry = match entry {
                    Ok(entry) => entry,
                    Err(_) => continue,
                };
                let Ok(kind) = entry.metadata() else {
                    continue;
                };
                if linked(&kind) {
                    continue;
                }
                let path = entry.path();
                if kind.is_dir() {
                    contents.folders.push(path);
                } else if kind.is_file() && super::imaging::supported(&path) {
                    contents.images.push(Image { path });
                } else if kind.is_file() && super::document::is_document(&path) {
                    contents.documents.push(path);
                } else if kind.is_file() && super::playback::is_media(&path) {
                    contents.media.push(path);
                } else if kind.is_file() && super::exe_icon::is_executable(&path) {
                    contents.executables.push(path);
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
    if !valid(root, path) || !clean(path) {
        return None;
    }
    let entries = fs::read_dir(path).ok()?;
    let mut best: Option<(PathBuf, NameOrder)> = None;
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
        let key = name_order(&path);
        if best.as_ref().is_none_or(|(_, best_key)| key < *best_key) {
            best = Some((path, key));
        }
    }
    best.map(|(path, _)| path)
}

pub(super) fn first_image_or_child(root: &Path, path: &Path) -> CoverScan {
    if !valid(root, path) || !clean(path) {
        return CoverScan::None;
    }
    let Ok(entries) = fs::read_dir(path) else {
        return CoverScan::None;
    };
    let mut best_image: Option<(PathBuf, NameOrder)> = None;
    let mut first_child: Option<(PathBuf, NameOrder)> = None;
    for entry in entries.flatten() {
        let entry_path = entry.path();
        if super::imaging::cover_supported(&entry_path) {
            let Ok(kind) = entry.metadata() else {
                continue;
            };
            if linked(&kind) || !kind.is_file() {
                continue;
            }
            let key = name_order(&entry_path);
            if best_image
                .as_ref()
                .is_none_or(|(_, best_key)| key < *best_key)
            {
                best_image = Some((entry_path, key));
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
            let key = name_order(&entry_path);
            if first_child
                .as_ref()
                .is_none_or(|(_, best_key)| key < *best_key)
            {
                first_child = Some((entry_path, key));
            }
        }
    }
    if let Some((image, _)) = best_image {
        CoverScan::Image(image)
    } else if let Some((child, _)) = first_child {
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
    if !valid(root, path) || !clean(path) {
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

// Preserve text order. Encode each decimal run by significant length, then
// digits, so even numbers larger than u64 compare without parsing or overflow.
pub(super) fn natural_key(name: &str) -> Vec<u8> {
    let lower = name.to_lowercase();
    let mut key = Vec::with_capacity(lower.len());
    let mut rest = lower.as_bytes();
    while let Some((&first, tail)) = rest.split_first() {
        if !first.is_ascii_digit() {
            key.push(first);
            rest = tail;
            continue;
        }
        let end = rest
            .iter()
            .position(|b| !b.is_ascii_digit())
            .unwrap_or(rest.len());
        let run = &rest[..end];
        let zeros = run.iter().take_while(|&&b| b == b'0').count();
        let digits = &run[zeros..];
        key.push(b'0');
        key.extend_from_slice(&digits.len().to_be_bytes());
        key.extend_from_slice(digits);
        rest = &rest[end..];
    }
    key
}

type NameOrder = (Vec<u8>, usize, std::ffi::OsString);

fn name_order(path: &Path) -> NameOrder {
    let name = path.file_name().unwrap_or_default();
    (
        natural_key(&name.to_string_lossy()),
        name.len(),
        name.to_os_string(),
    )
}

fn sort_by_name(contents: &mut FolderContents) {
    contents.folders.sort_by_cached_key(|path| name_order(path));
    contents
        .documents
        .sort_by_cached_key(|path| name_order(path));
    contents.media.sort_by_cached_key(|path| name_order(path));
    contents
        .executables
        .sort_by_cached_key(|path| name_order(path));
    contents
        .images
        .sort_by_cached_key(|image| name_order(&image.path));
}

#[cfg(test)]
mod tests;
