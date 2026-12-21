mod dto;

use dto::SettingsDto;
use pixhive_application::{ports::SettingsStore, settings::AppSettings};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
    thread,
    time::Duration,
};

pub fn data_dir() -> PathBuf {
    let base = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    choose_data_dir(&base)
}

fn choose_data_dir(base: &Path) -> PathBuf {
    let current = base.join("viewer-data");
    let previous = base.join("viewer-data-gpui");
    if !current.exists() && previous.is_dir() && std::fs::rename(&previous, &current).is_err() {
        return previous;
    }
    current
}

struct SaveSlot {
    pending: Option<AppSettings>,
    queued: u64,
    done: u64,
    #[cfg(test)]
    writes: u64,
    stop: bool,
    hurry: bool,
}

struct StoreInner {
    directory: PathBuf,
    slot: Arc<(Mutex<SaveSlot>, Condvar)>,
    writer: Mutex<Option<thread::JoinHandle<()>>>,
}

impl Drop for StoreInner {
    fn drop(&mut self) {
        let (lock, wake) = &*self.slot;
        let mut slot = lock.lock().unwrap();
        if thread::panicking() {
            slot.pending = None;
        }
        slot.hurry = true;
        slot.stop = true;
        wake.notify_one();
        drop(slot);
        if let Some(writer) = self.writer.lock().unwrap().take() {
            let _ = writer.join();
        }
    }
}

#[derive(Clone)]
pub struct FileSettingsStore(Arc<StoreInner>);

impl FileSettingsStore {
    pub fn new(directory: PathBuf) -> Self {
        let slot = Arc::new((
            Mutex::new(SaveSlot {
                pending: None,
                queued: 0,
                done: 0,
                #[cfg(test)]
                writes: 0,
                stop: false,
                hurry: false,
            }),
            Condvar::new(),
        ));
        let shared = slot.clone();
        let writing = directory.clone();
        let writer = thread::spawn(move || write_settings(writing, shared));
        Self(Arc::new(StoreInner {
            directory,
            slot,
            writer: Mutex::new(Some(writer)),
        }))
    }

    #[cfg(test)]
    fn flush(&self) {
        let (lock, wake) = &*self.0.slot;
        let mut slot = lock.lock().unwrap();
        let target = slot.queued;
        slot.hurry = true;
        wake.notify_one();
        while slot.done < target || slot.pending.is_some() {
            slot = wake.wait(slot).unwrap();
        }
        slot.hurry = false;
    }
}

fn write_settings(directory: PathBuf, slot: Arc<(Mutex<SaveSlot>, Condvar)>) {
    let (lock, wake) = &*slot;
    loop {
        let mut guard = lock.lock().unwrap();
        while guard.pending.is_none() && !guard.stop {
            guard = wake.wait(guard).unwrap();
        }
        if guard.pending.is_none() {
            break;
        }
        if !guard.hurry && !guard.stop {
            let deadline = std::time::Instant::now() + Duration::from_millis(1000);
            loop {
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                if remaining.is_zero() {
                    break;
                }
                let wait = remaining.min(Duration::from_millis(200));
                let (next, _timeout) = wake.wait_timeout(guard, wait).unwrap();
                guard = next;
                if guard.hurry || guard.stop {
                    break;
                }
            }
        }
        let Some(settings) = guard.pending.take() else {
            break;
        };
        let mark = guard.queued;
        drop(guard);
        if let Err(err) = write_file(&directory, &settings) {
            eprintln!("設定の保存に失敗しました: {err}");
        }
        let mut guard = lock.lock().unwrap();
        #[cfg(test)]
        {
            guard.writes += 1;
        }
        if guard.done < mark {
            guard.done = mark;
        }
        wake.notify_all();
        if guard.stop && guard.pending.is_none() {
            break;
        }
    }
}

fn write_file(directory: &Path, settings: &AppSettings) -> Result<(), String> {
    if thread::panicking() {
        return Err("異常終了中の設定更新を中止しました".into());
    }
    std::fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    let text = ron::to_string(&SettingsDto::from(settings)).map_err(|e| e.to_string())?;
    use std::io::Write;
    let temp = directory.join(format!("app-settings.{}.ron.tmp", std::process::id()));
    {
        let mut file = std::fs::File::create(&temp).map_err(|e| e.to_string())?;
        file.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
    }
    std::fs::rename(temp, directory.join("app-settings.ron")).map_err(|e| e.to_string())
}

fn decode_settings(text: &str) -> Result<AppSettings, pixhive_application::error::ViewerError> {
    use pixhive_application::error::ViewerError;
    let mut settings: AppSettings = ron::from_str::<SettingsDto>(text)
        .map(Into::into)
        .map_err(|e| ViewerError::SettingsLoad(e.to_string()))?;
    settings.roots = dto::canonical_roots(settings.roots);
    Ok(settings)
}

impl SettingsStore for FileSettingsStore {
    fn load(&mut self) -> Result<AppSettings, pixhive_application::error::ViewerError> {
        use pixhive_application::error::ViewerError;
        let path = self.0.directory.join("app-settings.ron");
        if path.exists() {
            return decode_settings(
                &std::fs::read_to_string(path)
                    .map_err(|e| ViewerError::SettingsLoad(e.to_string()))?,
            );
        }
        let legacy = self.0.directory.join("settings.ron");
        if !legacy.exists() {
            return Ok(AppSettings::default());
        }
        let map: HashMap<String, String> = ron::from_str(
            &std::fs::read_to_string(legacy)
                .map_err(|e| ViewerError::SettingsLoad(e.to_string()))?,
        )
        .map_err(|e| ViewerError::SettingsLoad(e.to_string()))?;
        match map.get("settings") {
            Some(s) => decode_settings(s),
            None => Ok(AppSettings::default()),
        }
    }

    fn save(
        &mut self,
        settings: &AppSettings,
    ) -> Result<(), pixhive_application::error::ViewerError> {
        use pixhive_application::error::ViewerError;
        if thread::panicking() {
            return Err(ViewerError::SettingsSave(
                "異常終了中の設定更新を中止しました".into(),
            ));
        }
        let (lock, wake) = &*self.0.slot;
        let mut slot = lock.lock().unwrap();
        slot.pending = Some(settings.clone());
        slot.queued += 1;
        wake.notify_one();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixhive_application::settings::SavedTab;
    use pixhive_domain::viewing::DisplayMode;

    #[test]
    fn legacy_schema_without_modes_and_roundtrip() {
        let old: SettingsDto =
            ron::from_str("(root:Some(\"photos\"),folder:Some(\"photos\"))").unwrap();
        let mut settings = AppSettings::from(old);
        assert_eq!(settings.display_mode, DisplayMode::Single);
        assert!(settings.tabs.is_none());
        assert!(settings.recent.is_empty());
        assert_eq!(settings.roots, vec![PathBuf::from("photos")]);
        assert!(settings.bookmarks.is_empty());
        settings.tabs = Some(vec![SavedTab {
            folder: "photos".into(),
            image: Some("photos/1.png".into()),
            offset: 123,
            from_list: true,
            ..Default::default()
        }]);
        settings.bookmarks.push("photos".into());
        settings.display_mode = DisplayMode::ToLeft;
        let text = ron::to_string(&SettingsDto::from(&settings)).unwrap();
        let loaded = AppSettings::from(ron::from_str::<SettingsDto>(&text).unwrap());
        assert_eq!(loaded, settings);
        assert!(!text.contains("spread_folders"));
        assert!(text.contains("mode:Some(ToLeft)"));
        settings.display_mode = DisplayMode::ToRight;
        let text = ron::to_string(&SettingsDto::from(&settings)).unwrap();
        let loaded = AppSettings::from(ron::from_str::<SettingsDto>(&text).unwrap());
        assert_eq!(loaded.display_mode, DisplayMode::ToRight);
        assert!(text.contains("spread:Some(true)"));
        let legacy =
            ron::from_str::<SettingsDto>("(spread:Some(true),mode:Some(ToRight))").unwrap();
        assert_eq!(AppSettings::from(legacy).display_mode, DisplayMode::ToRight);
        assert_eq!(settings.thumbnail_edge, 224);
        settings.thumbnail_edge = 160;
        let text = ron::to_string(&SettingsDto::from(&settings)).unwrap();
        let loaded = AppSettings::from(ron::from_str::<SettingsDto>(&text).unwrap());
        assert_eq!(loaded.thumbnail_edge, 160);
        let missing = ron::from_str::<SettingsDto>("(thumbnail_edge:100)").unwrap();
        assert_eq!(AppSettings::from(missing).thumbnail_edge, 224);
        assert_eq!(settings.volume, 1.);
        settings.volume = 0.4;
        let text = ron::to_string(&SettingsDto::from(&settings)).unwrap();
        let loaded = AppSettings::from(ron::from_str::<SettingsDto>(&text).unwrap());
        assert_eq!(loaded.volume, 0.4);
        let missing = ron::from_str::<SettingsDto>("(thumbnail_edge:160)").unwrap();
        assert_eq!(AppSettings::from(missing).volume, 1.);
        let invalid = ron::from_str::<SettingsDto>("(volume:Some(2.5))").unwrap();
        assert_eq!(AppSettings::from(invalid).volume, 1.);
    }

    #[test]
    fn previous_data_directory_is_renamed_once() {
        let root = std::env::temp_dir().join(format!("pixhive-data-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("viewer-data-gpui")).unwrap();
        std::fs::write(root.join("viewer-data-gpui/app-settings.ron"), "x").unwrap();
        assert_eq!(choose_data_dir(&root), root.join("viewer-data"));
        assert_eq!(
            std::fs::read_to_string(root.join("viewer-data/app-settings.ron")).unwrap(),
            "x"
        );
        std::fs::create_dir_all(root.join("viewer-data-gpui")).unwrap();
        assert_eq!(choose_data_dir(&root), root.join("viewer-data"));
        assert!(root.join("viewer-data-gpui").is_dir());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn old_favorites_become_roots() {
        let old = ron::from_str::<SettingsDto>(r#"(favorites:["root","root/a"])"#).unwrap();
        let settings = AppSettings::from(old);
        assert_eq!(
            settings.roots,
            vec![PathBuf::from("root"), PathBuf::from("root/a")]
        );
        assert!(settings.bookmarks.is_empty());
        let text = ron::to_string(&SettingsDto::from(&settings)).unwrap();
        let loaded = AppSettings::from(ron::from_str::<SettingsDto>(&text).unwrap());
        assert_eq!(loaded.roots, settings.roots);
        assert!(loaded.bookmarks.is_empty());
    }

    #[test]
    fn old_opened_favorites_and_favorites_list_tab_migrate() {
        let old = ron::from_str::<SettingsDto>(
            r#"(
                favorites:["fav/a"],
                opened:Some(["lib/b"]),
                tabs:Some([(folder:"",image:None,selection:None,offset:0,from_list:false,favorites_list:true)]),
                nav:Some((opened_root:Some("lib/b"),opened_branches:[("lib/b",["lib/b/sub"])]))
            )"#,
        )
        .unwrap();
        let settings = AppSettings::from(old);
        assert_eq!(settings.bookmarks, vec![PathBuf::from("fav/a")]);
        assert_eq!(settings.roots, vec![PathBuf::from("lib/b")]);
        assert_eq!(settings.nav.expanded_root(), Some(&PathBuf::from("lib/b")));
        assert!(
            settings
                .nav
                .is_expanded(Path::new("lib/b"), Path::new("lib/b/sub"))
        );
        assert!(settings.tabs.as_ref().unwrap()[0].home);
    }

    #[test]
    fn dialog_and_visited_paths_load_as_one_folder() {
        let dir = std::env::temp_dir().join(format!("pixhive-opened-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let visited = super::super::filesystem::canonical_folder(&dir).unwrap();
        let plain = dunce::simplified(&visited).to_path_buf();
        assert_ne!(plain, visited);
        let missing = PathBuf::from(format!("pixhive-missing-{}", std::process::id()));
        let mut dto = SettingsDto::default();
        dto.roots = Some(vec![plain, visited.clone(), missing.clone()]);
        let mut settings = AppSettings::from(dto);
        settings.roots = dto::canonical_roots(settings.roots);
        assert_eq!(settings.roots, vec![visited, missing]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn migrate_last_folder_and_respect_explicit_single() {
        for (folder, extra, expected) in [
            ("books", "", DisplayMode::ToLeft),
            ("photos", "", DisplayMode::Single),
            ("photos", ",spread:Some(true)", DisplayMode::ToLeft),
            ("books", ",spread:Some(false)", DisplayMode::Single),
        ] {
            let text =
                format!(r#"(root:None,folder:Some("{folder}"),spread_folders:["books"]{extra})"#);
            let settings = AppSettings::from(ron::from_str::<SettingsDto>(&text).unwrap());
            assert_eq!(settings.display_mode, expected);
        }
    }

    #[test]
    fn repeated_saves_become_one_write() {
        use pixhive_application::ports::SettingsStore;
        let dir = std::env::temp_dir().join(format!("pixhive-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut store = FileSettingsStore::new(dir.clone());
        let first = AppSettings {
            folder: Some("one".into()),
            ..Default::default()
        };
        let second = AppSettings {
            folder: Some("two".into()),
            ..Default::default()
        };
        store.save(&first).unwrap();
        store.save(&second).unwrap();
        store.flush();
        let writes = store.0.slot.0.lock().unwrap().writes;
        drop(store);
        let mut again = FileSettingsStore::new(dir.clone());
        let loaded = again.load().unwrap();
        drop(again);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(writes, 1);
        assert_eq!(loaded.folder.as_deref(), Some(Path::new("two")));
    }

    #[test]
    fn broken_settings_file_returns_parse_error_on_load() {
        use pixhive_application::ports::SettingsStore;
        let dir = std::env::temp_dir().join(format!("pixhive-badron-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("app-settings.ron"), "not valid ron (").unwrap();
        let mut store = FileSettingsStore::new(dir.clone());
        let err = store.load().unwrap_err();
        drop(store);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!err.to_string().is_empty());
    }

    #[test]
    fn spread_cover_defaults_to_true_and_round_trips_false() {
        use pixhive_application::ports::SettingsStore;
        let dir = std::env::temp_dir().join(format!("pixhive-spread-cover-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("app-settings.ron"),
            "(favorites:[],recent:[],root:None,folder:None,thumbnail_edge:224)",
        )
        .unwrap();
        let mut store = FileSettingsStore::new(dir.clone());
        assert!(store.load().unwrap().spread_cover);
        store
            .save(&AppSettings {
                spread_cover: false,
                ..Default::default()
            })
            .unwrap();
        store.flush();
        assert!(!store.load().unwrap().spread_cover);
        drop(store);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
