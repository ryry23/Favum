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
mod tests {
    use super::*;
    #[test]
    fn folders_and_images_have_fixed_ascending_name_order() {
        let mut c = FolderContents {
            folders: vec!["第10巻".into(), "第2巻".into()],
            images: ["Z.png", "2.png", "a.png", "10.png"]
                .into_iter()
                .map(|name| Image { path: name.into() })
                .collect(),
            ..Default::default()
        };
        sort_by_name(&mut c);
        assert_eq!(c.folders[0], Path::new("第2巻"));
        assert_eq!(
            c.images
                .iter()
                .map(|i| i.path.to_str().unwrap())
                .collect::<Vec<_>>(),
            ["2.png", "10.png", "a.png", "Z.png"]
        );
    }
    #[test]
    fn numbered_pages_and_padded_names_sort_naturally() {
        let mut c = FolderContents::default();
        for n in (1..=16).rev() {
            c.images.push(Image {
                path: format!("{n}.png").into(),
            });
        }
        c.images.push(Image {
            path: "002.png".into(),
        });
        sort_by_name(&mut c);
        assert_eq!(c.images.remove(2).path, Path::new("002.png"));
        for (index, image) in c.images.iter().enumerate() {
            assert_eq!(image.path, Path::new(&format!("{}.png", index + 1)));
        }
        assert!(natural_key("Vol2-9") < natural_key("vol2-10"));
        assert!(natural_key("Vol2-10") < natural_key("vol10-1"));
        assert!(natural_key("99999999999999999999") < natural_key("100000000000000000000"));
    }
    #[test]
    fn restore_paths_stay_inside_the_saved_root() {
        let base = std::env::temp_dir().join(format!("favum-scope-{}", std::process::id()));
        fs::create_dir(&base).unwrap();
        let root = base.join("root");
        let child = root.join("child");
        fs::create_dir_all(&child).unwrap();
        let visit_root = visit(Destination::Root(root.clone())).unwrap();
        assert_eq!(visit_root.contents.folders.len(), 1);
        let canonical = visit_root.root;
        assert!(!valid(&canonical, &base));
        for invalid in [base.clone(), root.join("missing")] {
            let restored = visit(Destination::Restore(root.clone(), Some(invalid))).unwrap();
            assert_eq!(restored.folder, canonical);
        }
        fs::remove_dir(&child).unwrap();
        fs::remove_dir(&root).unwrap();
        fs::remove_dir(&base).unwrap();
    }
    #[cfg(windows)]
    #[test]
    fn explorer_opens_a_folder_and_selects_a_file() {
        let dir = std::env::temp_dir().join(format!("favum-explorer-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.png");
        fs::write(&file, b"x").unwrap();
        let folder = explorer_args(&dir).unwrap();
        assert_eq!(folder.len(), 1);
        assert!(!folder[0].to_string_lossy().starts_with("/select,"));
        let selected = explorer_args(&file).unwrap();
        assert!(selected[0].to_string_lossy().starts_with("/select,\""));
        assert!(selected[0].to_string_lossy().ends_with("a.png\""));
        let spaced = dir.join("a b.png");
        fs::write(&spaced, b"x").unwrap();
        let selected = explorer_args(&spaced).unwrap();
        let arg = selected[0].to_string_lossy();
        assert!(arg.starts_with("/select,\""));
        assert!(arg.ends_with("a b.png\""));
        fs::remove_file(&spaced).unwrap();
        fs::remove_file(&file).unwrap();
        fs::remove_dir(&dir).unwrap();
    }
    #[test]
    fn first_image_matches_the_sorted_head() {
        let names = [
            "Z.png",
            "10.png",
            "2.jpg",
            "a.PNG",
            "001.webp",
            "第10巻.png",
            "第2巻.png",
            "002.png",
        ];
        let mut listed = FolderContents {
            images: names
                .iter()
                .map(|name| Image {
                    path: (*name).into(),
                })
                .collect(),
            ..Default::default()
        };
        sort_by_name(&mut listed);
        let chosen = names
            .iter()
            .map(PathBuf::from)
            .min_by_key(|path| name_order(path))
            .unwrap();
        assert_eq!(chosen, listed.images[0].path);

        let base = std::env::temp_dir().join(format!("favum-cover-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let child = base.join("root").join("child");
        fs::create_dir_all(&child).unwrap();
        let _cleanup = TempDir(base.clone());
        for name in names {
            fs::write(child.join(name), b"x").unwrap();
        }
        fs::write(child.join("notes.txt"), b"x").unwrap();
        fs::write(child.join("book.epub"), b"x").unwrap();
        fs::write(child.join("clip.mp4"), b"x").unwrap();
        fs::write(child.join("song.mp3"), b"x").unwrap();
        let nested = child.join("nested");
        fs::create_dir(&nested).unwrap();
        fs::write(nested.join("0.png"), b"x").unwrap();
        let opened = visit(Destination::Root(base.join("root"))).unwrap();
        let folder = opened.root.join("child");
        let contents = scan(&opened.root, &folder);
        let cover = first_image(&opened.root, &folder).expect("cover");
        assert!(contents.error.is_none());
        assert_eq!(cover.file_name(), listed.images[0].path.file_name());
        assert_eq!(
            Some(cover.as_path()),
            contents.images.first().map(|image| image.path.as_path())
        );
        assert_ne!(cover.file_name().unwrap(), "0.png");
    }
    #[test]
    fn first_image_falls_back_to_first_child_folder_only() {
        let base = std::env::temp_dir().join(format!("favum-cover-child-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let parent = base.join("root").join("parent");
        let child1 = parent.join("02_first");
        let child2 = parent.join("10_second");
        let grandchild = child1.join("sub");
        fs::create_dir_all(&grandchild).unwrap();
        fs::create_dir_all(&child2).unwrap();
        let _cleanup = TempDir(base.clone());
        fs::write(child1.join("b.png"), b"x").unwrap();
        fs::write(child1.join("a.png"), b"x").unwrap();
        fs::write(child2.join("0.png"), b"x").unwrap();
        fs::write(grandchild.join("0.png"), b"x").unwrap();

        let opened = visit(Destination::Root(base.join("root"))).unwrap();
        let folder = opened.root.join("parent");
        let cover = first_image(&opened.root, &folder).expect("child cover");
        assert_eq!(
            cover,
            opened.root.join("parent").join("02_first").join("a.png")
        );

        // Grandchild-only folders stay without a cover.
        let deep = base.join("root").join("deep");
        let deep_grandchild = deep.join("only_child").join("grandchild");
        fs::create_dir_all(&deep_grandchild).unwrap();
        fs::write(deep_grandchild.join("0.png"), b"x").unwrap();
        assert!(first_image(&opened.root, &opened.root.join("deep")).is_none());
    }
    #[test]
    fn child_folders_match_the_sorted_scan() {
        let base = std::env::temp_dir().join(format!("favum-tree-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let mixed = base.join("root").join("mixed");
        fs::create_dir_all(mixed.join("第10巻")).unwrap();
        fs::create_dir_all(mixed.join("第2巻")).unwrap();
        fs::create_dir_all(mixed.join("b")).unwrap();
        let _cleanup = TempDir(base.clone());
        fs::write(mixed.join("z.png"), b"x").unwrap();
        fs::write(mixed.join("a.EPUB"), b"x").unwrap();
        fs::write(mixed.join("b.mp3"), b"x").unwrap();
        let opened = visit(Destination::Root(base.join("root"))).unwrap();
        let folder = opened.root.join("mixed");
        let contents = scan(&opened.root, &folder);
        assert_eq!(child_folders(&opened.root, &folder), contents.folders);
        assert_eq!(contents.folders.len(), 3);
        assert!(
            contents
                .images
                .iter()
                .any(|image| image.path.ends_with("z.png"))
        );
        assert!(
            contents
                .documents
                .iter()
                .any(|path| path.ends_with("a.EPUB"))
        );
        assert!(contents.media.iter().any(|path| path.ends_with("b.mp3")));
        assert!(
            !contents
                .images
                .iter()
                .any(|image| image.path.ends_with("b.mp3"))
        );
    }
    #[test]
    fn media_stays_out_of_images_and_covers() {
        let base = std::env::temp_dir().join(format!("favum-media-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let child = base.join("root").join("child");
        fs::create_dir_all(&child).unwrap();
        let _cleanup = TempDir(base.clone());
        fs::write(child.join("z.png"), b"x").unwrap();
        fs::write(child.join("a.mp4"), b"x").unwrap();
        fs::write(child.join("b.MP3"), b"x").unwrap();
        fs::write(child.join("c.wav"), b"x").unwrap();
        fs::write(child.join("d.mkv"), b"x").unwrap();
        let opened = visit(Destination::Root(base.join("root"))).unwrap();
        let folder = opened.root.join("child");
        let contents = scan(&opened.root, &folder);
        assert_eq!(contents.media.len(), 4);
        assert_eq!(contents.images.len(), 1);
        assert_eq!(
            first_image(&opened.root, &folder)
                .unwrap()
                .file_name()
                .unwrap(),
            "z.png"
        );
        assert_eq!(contents.index_of(&folder.join("a.mp4")), Some(0));
        assert_eq!(contents.image_index(0), None);
        assert_eq!(contents.media_index(0), Some(0));
    }

    #[test]
    fn filesystem_error_messages_match_current_japanese_text() {
        let base = std::env::temp_dir().join(format!("favum-fserr-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("root");
        fs::create_dir_all(&root).unwrap();
        let _cleanup = TempDir(base.clone());
        let canonical = visit(Destination::Root(root.clone())).unwrap().root;

        // Outside scope returns exact Japanese text without spawning explorer.exe
        assert_eq!(
            open_in_explorer(&canonical, &base),
            Err(FsError::ExplorerUnavailable)
        );
        assert_eq!(
            scan(&canonical, &base).error.as_deref(),
            Some("フォルダを開けません")
        );
        #[cfg(windows)]
        assert_eq!(
            explorer_args(&canonical.join("nonexistent.png")),
            Err(FsError::ExplorerUnavailable)
        );
        assert_eq!(
            launch_executable(&canonical, &base.join("outside.exe")),
            Err(FsError::ExecutableUnavailable)
        );
    }

    #[test]
    fn executables_are_listed_separately_from_images_and_covers() {
        let base = std::env::temp_dir().join(format!("favum-exe-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let child = base.join("root").join("child");
        fs::create_dir_all(&child).unwrap();
        let _cleanup = TempDir(base.clone());
        fs::write(child.join("z.png"), b"x").unwrap();
        fs::write(child.join("b.EXE"), b"x").unwrap();
        fs::write(child.join("a.exe"), b"x").unwrap();
        fs::write(child.join("c.txt"), b"x").unwrap();
        let opened = visit(Destination::Root(base.join("root"))).unwrap();
        let folder = opened.root.join("child");
        let contents = scan(&opened.root, &folder);
        assert_eq!(contents.executables.len(), 2);
        assert_eq!(contents.images.len(), 1);
        assert_eq!(contents.index_of(&folder.join("a.exe")), Some(0));
        assert_eq!(contents.index_of(&folder.join("b.EXE")), Some(1));
        assert_eq!(contents.executable_index(0), Some(0));
        assert_eq!(contents.executable_index(1), Some(1));
        assert_eq!(contents.image_index(0), None);
        assert_eq!(contents.image_index(2), Some(0));
        assert_eq!(
            first_image(&opened.root, &folder)
                .unwrap()
                .file_name()
                .unwrap(),
            "z.png"
        );
    }

    struct TempDir(PathBuf);
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}
