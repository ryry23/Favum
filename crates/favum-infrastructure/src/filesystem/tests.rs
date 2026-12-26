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
        Some("cannot open folder")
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
