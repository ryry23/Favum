use pixhive_application::{
    ports::SettingsStore,
    settings::{AppSettings, NavExpand, NavGroup, SavedTab, legacy_expand, volume},
};
use pixhive_domain::viewing::DisplayMode;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
    thread,
    time::Duration,
};

fn canonical_opened(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut opened = Vec::with_capacity(paths.len());
    for path in paths {
        let path = super::filesystem::canonical_folder(&path).unwrap_or(path);
        if !opened.iter().any(|kept| kept == &path) {
            opened.push(path);
        }
    }
    opened
}
/// Read the old per-folder list only when the global choice is absent.
#[derive(Default, Serialize, Deserialize)]
struct SettingsDto {
    #[serde(default)]
    tabs: Option<Vec<TabDto>>,
    #[serde(default)]
    active: usize,
    #[serde(default)]
    favorites: Vec<PathBuf>,
    /// Absent in files written before specified folders were split from favorites.
    #[serde(default)]
    opened: Option<Vec<PathBuf>>,
    #[serde(default)]
    recent: Vec<PathBuf>,
    root: Option<PathBuf>,
    folder: Option<PathBuf>,
    #[serde(default)]
    spread: Option<bool>,
    #[serde(default)]
    mode: Option<ModeDto>,
    #[serde(default)]
    thumbnail_edge: u32,
    #[serde(default)]
    nav: Option<NavDto>,
    #[serde(default)]
    volume: Option<f32>,
    #[serde(default, skip_serializing)]
    spread_folders: HashSet<PathBuf>,
}
#[derive(Default, Serialize, Deserialize)]
struct NavDto {
    #[serde(default = "default_true")]
    favorites_open: bool,
    #[serde(default = "default_true")]
    opened_open: bool,
    #[serde(default)]
    favorite_root: Option<PathBuf>,
    #[serde(default)]
    opened_root: Option<PathBuf>,
    #[serde(default)]
    favorite_branches: Vec<(PathBuf, Vec<PathBuf>)>,
    #[serde(default)]
    opened_branches: Vec<(PathBuf, Vec<PathBuf>)>,
}
fn default_true() -> bool {
    true
}
impl From<NavDto> for NavExpand {
    fn from(dto: NavDto) -> Self {
        NavExpand::from_saved(
            dto.favorites_open,
            dto.opened_open,
            dto.favorite_root,
            dto.opened_root,
            dto.favorite_branches,
            dto.opened_branches,
        )
    }
}
impl From<&NavExpand> for NavDto {
    fn from(nav: &NavExpand) -> Self {
        Self {
            favorites_open: nav.favorites_open,
            opened_open: nav.opened_open,
            favorite_root: nav.favorite_root.clone(),
            opened_root: nav.opened_root.clone(),
            favorite_branches: nav
                .origins(NavGroup::Favorites)
                .into_iter()
                .map(|origin| {
                    let paths = nav.branches_of(NavGroup::Favorites, &origin);
                    (origin, paths)
                })
                .collect(),
            opened_branches: nav
                .origins(NavGroup::Opened)
                .into_iter()
                .map(|origin| {
                    let paths = nav.branches_of(NavGroup::Opened, &origin);
                    (origin, paths)
                })
                .collect(),
        }
    }
}
#[derive(Clone, Copy, Serialize, Deserialize)]
enum ModeDto {
    Single,
    ToLeft,
    ToRight,
}
impl From<ModeDto> for DisplayMode {
    fn from(mode: ModeDto) -> Self {
        match mode {
            ModeDto::Single => Self::Single,
            ModeDto::ToLeft => Self::ToLeft,
            ModeDto::ToRight => Self::ToRight,
        }
    }
}
impl From<DisplayMode> for ModeDto {
    fn from(mode: DisplayMode) -> Self {
        match mode {
            DisplayMode::Single => Self::Single,
            DisplayMode::ToLeft => Self::ToLeft,
            DisplayMode::ToRight => Self::ToRight,
        }
    }
}
#[derive(Serialize, Deserialize)]
struct TabDto {
    folder: PathBuf,
    image: Option<PathBuf>,
    selection: Option<PathBuf>,
    offset: u32,
    from_list: bool,
    #[serde(default)]
    root: Option<PathBuf>,
    #[serde(default)]
    favorites_list: bool,
    #[serde(default)]
    opened_list: bool,
    #[serde(default)]
    home: bool,
}
impl From<SettingsDto> for AppSettings {
    fn from(dto: SettingsDto) -> Self {
        let legacy = dto.opened.is_none();
        let (mut opened, favorites) = match dto.opened {
            Some(opened) => (opened, dto.favorites),
            None => (dto.favorites, Vec::new()),
        };
        // A file from before designated folders kept one root beside the list.
        // Once `opened` is saved, a tab root outside that list stays out of it.
        if legacy
            && let Some(root) = dto.root.clone()
            && !opened.iter().any(|path| path == &root)
        {
            opened.push(root);
        }
        opened = canonical_opened(opened);
        let nav = dto.nav.map(Into::into).unwrap_or_else(|| {
            legacy_expand(
                &favorites,
                &opened,
                dto.root.as_deref(),
                dto.folder.as_deref(),
            )
        });
        Self {
            active: dto.active,
            tabs: dto.tabs.map(|tabs| {
                tabs.into_iter()
                    .map(|t| SavedTab {
                        folder: t.folder,
                        image: t.image,
                        selection: t.selection,
                        offset: t.offset,
                        from_list: t.from_list,
                        root: t.root,
                        favorites_list: t.favorites_list,
                        opened_list: t.opened_list,
                        home: t.home,
                    })
                    .collect()
            }),
            favorites,
            opened,
            recent: dto.recent,
            root: dto.root,
            display_mode: dto.mode.map(DisplayMode::from).unwrap_or_else(|| {
                if dto.spread.unwrap_or_else(|| {
                    dto.folder
                        .as_ref()
                        .is_some_and(|p| dto.spread_folders.contains(p))
                }) {
                    DisplayMode::ToLeft
                } else {
                    DisplayMode::Single
                }
            }),
            thumbnail_edge: pixhive_application::settings::thumbnail_edge(dto.thumbnail_edge),
            folder: dto.folder,
            nav,
            volume: volume(dto.volume.unwrap_or(1.)),
        }
    }
}
impl From<&AppSettings> for SettingsDto {
    fn from(s: &AppSettings) -> Self {
        Self {
            active: s.active,
            tabs: s.tabs.as_ref().map(|tabs| {
                tabs.iter()
                    .map(|t| TabDto {
                        folder: t.folder.clone(),
                        image: t.image.clone(),
                        selection: t.selection.clone(),
                        offset: t.offset,
                        from_list: t.from_list,
                        root: t.root.clone(),
                        favorites_list: t.favorites_list,
                        opened_list: t.opened_list,
                        home: t.home,
                    })
                    .collect()
            }),
            favorites: s.favorites.clone(),
            opened: Some(s.opened.clone()),
            recent: s.recent.clone(),
            root: s.root.clone(),
            folder: s.folder.clone(),
            spread: Some(s.display_mode.is_spread()),
            mode: Some(s.display_mode.into()),
            thumbnail_edge: s.thumbnail_edge,
            nav: Some(NavDto::from(&s.nav)),
            volume: Some(s.volume),
            spread_folders: HashSet::new(),
        }
    }
}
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
pub struct FileSettingsStore {
    directory: PathBuf,
    slot: Arc<(Mutex<SaveSlot>, Condvar)>,
    writer: Option<thread::JoinHandle<()>>,
}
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
        Self {
            directory,
            slot,
            writer: Some(writer),
        }
    }
    #[cfg(test)]
    fn flush(&self) {
        let (lock, wake) = &*self.slot;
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
impl Drop for FileSettingsStore {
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
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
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
            loop {
                let (next, timeout) = wake
                    .wait_timeout(guard, Duration::from_millis(200))
                    .unwrap();
                guard = next;
                if guard.hurry || guard.stop || timeout.timed_out() {
                    break;
                }
            }
        }
        let Some(settings) = guard.pending.take() else {
            break;
        };
        let mark = guard.queued;
        drop(guard);
        let _ = write_file(&directory, &settings);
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
    let temp = directory.join("app-settings.ron.tmp");
    std::fs::write(&temp, text).map_err(|e| e.to_string())?;
    std::fs::rename(temp, directory.join("app-settings.ron")).map_err(|e| e.to_string())
}
impl SettingsStore for FileSettingsStore {
    fn load(&mut self) -> Result<AppSettings, pixhive_application::error::ViewerError> {
        use pixhive_application::error::ViewerError;
        let path = self.directory.join("app-settings.ron");
        if path.exists() {
            return ron::from_str::<SettingsDto>(
                &std::fs::read_to_string(path)
                    .map_err(|e| ViewerError::SettingsLoad(e.to_string()))?,
            )
            .map(Into::into)
            .map_err(|e| ViewerError::SettingsLoad(e.to_string()));
        }
        let legacy = self.directory.join("settings.ron");
        if !legacy.exists() {
            return Ok(AppSettings::default());
        }
        let map: HashMap<String, String> = ron::from_str(
            &std::fs::read_to_string(legacy)
                .map_err(|e| ViewerError::SettingsLoad(e.to_string()))?,
        )
        .map_err(|e| ViewerError::SettingsLoad(e.to_string()))?;
        match map.get("settings") {
            Some(s) => ron::from_str::<SettingsDto>(s)
                .map(Into::into)
                .map_err(|e| ViewerError::SettingsLoad(e.to_string())),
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
        let (lock, wake) = &*self.slot;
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
    #[test]
    fn legacy_schema_without_modes_and_roundtrip() {
        let old: SettingsDto =
            ron::from_str("(root:Some(\"photos\"),folder:Some(\"photos\"))").unwrap();
        let mut settings = AppSettings::from(old);
        assert_eq!(settings.display_mode, DisplayMode::Single);
        assert!(settings.tabs.is_none());
        assert!(settings.recent.is_empty());
        assert_eq!(settings.opened, vec![PathBuf::from("photos")]);
        assert!(settings.favorites.is_empty());
        settings.tabs = Some(vec![SavedTab {
            folder: "photos".into(),
            image: Some("photos/1.png".into()),
            offset: 123,
            from_list: true,
            ..Default::default()
        }]);
        settings.favorites.push("photos".into());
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
    fn old_favorites_become_specified_folders() {
        let old = ron::from_str::<SettingsDto>(r#"(favorites:["root","root/a"])"#).unwrap();
        let settings = AppSettings::from(old);
        assert_eq!(
            settings.opened,
            vec![PathBuf::from("root"), PathBuf::from("root/a")]
        );
        assert!(settings.favorites.is_empty());
        let text = ron::to_string(&SettingsDto::from(&settings)).unwrap();
        let loaded = AppSettings::from(ron::from_str::<SettingsDto>(&text).unwrap());
        assert_eq!(loaded.opened, settings.opened);
        assert!(loaded.favorites.is_empty());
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
        let settings = AppSettings::from(SettingsDto {
            opened: Some(vec![plain, visited.clone(), missing.clone()]),
            ..Default::default()
        });
        assert_eq!(settings.opened, vec![visited, missing]);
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
        let writes = store.slot.0.lock().unwrap().writes;
        drop(store);
        let mut again = FileSettingsStore::new(dir.clone());
        let loaded = again.load().unwrap();
        drop(again);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(writes, 1);
        assert_eq!(loaded.folder.as_deref(), Some(std::path::Path::new("two")));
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
}
