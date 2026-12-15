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

pub(super) fn open_in_explorer(root: &Path, path: &Path) -> Result<(), String> {
    if !valid(root, path) || !clean(path) {
        return Err("エクスプローラを開けません".into());
    }
    #[cfg(windows)]
    {
        let windows = std::env::var_os("SystemRoot").ok_or("Windowsの場所を取得できません")?;
        let mut command = std::process::Command::new(Path::new(&windows).join("explorer.exe"));
        for arg in explorer_args(path)? {
            command.arg(arg);
        }
        command
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("エクスプローラを開けません ({e})"))
    }
    #[cfg(not(windows))]
    Err("この環境ではエクスプローラを利用できません".into())
}

#[cfg(windows)]
fn explorer_args(path: &Path) -> Result<Vec<std::ffi::OsString>, String> {
    let path = dunce::simplified(path);
    if path.is_dir() {
        Ok(vec![path.as_os_str().to_os_string()])
    } else if path.is_file() {
        let mut select = std::ffi::OsString::from("/select,");
        select.push(path);
        Ok(vec![select])
    } else {
        Err("エクスプローラを開けません".into())
    }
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
                    } else if kind.is_file() && super::document::is_document(&entry.path()) {
                        contents.documents.push(entry.path());
                    }
                }
            }
        }
    }
    sort_by_name(&mut contents);
    contents
}

// Preserve text order. Encode each decimal run by significant length, then
// digits, so even numbers larger than u64 compare without parsing or overflow.
fn natural_key(name: &str) -> Vec<u8> {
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

fn sort_by_name(contents: &mut FolderContents) {
    let key = |path: &Path| {
        let name = path.file_name().unwrap_or_default();
        (
            natural_key(&name.to_string_lossy()),
            name.len(),
            name.to_owned(),
        )
    };
    contents.folders.sort_by_cached_key(|p| key(p));
    contents.documents.sort_by_cached_key(|p| key(p));
    contents.images.sort_by_cached_key(|i| key(&i.path));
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
    #[cfg(windows)]
    #[test]
    fn explorer_opens_a_folder_and_selects_a_file() {
        let dir = std::env::temp_dir().join(format!("pixhive-explorer-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.png");
        fs::write(&file, b"x").unwrap();
        let folder = explorer_args(&dir).unwrap();
        assert_eq!(folder.len(), 1);
        assert!(!folder[0].to_string_lossy().starts_with("/select,"));
        let selected = explorer_args(&file).unwrap();
        assert!(selected[0].to_string_lossy().starts_with("/select,"));
        assert!(selected[0].to_string_lossy().ends_with("a.png"));
        fs::remove_file(&file).unwrap();
        fs::remove_dir(&dir).unwrap();
    }
}
