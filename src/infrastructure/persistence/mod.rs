use crate::{
    application::{
        ports::SettingsStore,
        settings::{AppSettings, SavedTab},
    },
    domain::viewing::DisplayMode,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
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
    #[serde(default, skip_serializing)]
    spread_folders: HashSet<PathBuf>,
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
            folder: dto.folder,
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
            spread_folders: HashSet::new(),
        }
    }
}
pub(crate) fn data_dir() -> PathBuf {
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
pub(crate) struct FileSettingsStore {
    directory: PathBuf,
}
impl FileSettingsStore {
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }
}
impl SettingsStore for FileSettingsStore {
    fn load(&mut self) -> Result<AppSettings, String> {
        let path = self.directory.join("app-settings.ron");
        if path.exists() {
            return ron::from_str::<SettingsDto>(
                &std::fs::read_to_string(path).map_err(|e| e.to_string())?,
            )
            .map(Into::into)
            .map_err(|e| e.to_string());
        }
        let legacy = self.directory.join("settings.ron");
        if !legacy.exists() {
            return Ok(AppSettings::default());
        }
        let map: HashMap<String, String> =
            ron::from_str(&std::fs::read_to_string(legacy).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        match map.get("settings") {
            Some(s) => ron::from_str::<SettingsDto>(s)
                .map(Into::into)
                .map_err(|e| e.to_string()),
            None => Ok(AppSettings::default()),
        }
    }
    fn save(&mut self, settings: &AppSettings) -> Result<(), String> {
        if std::thread::panicking() {
            return Err("異常終了中の設定更新を中止しました".into());
        }
        std::fs::create_dir_all(&self.directory).map_err(|e| e.to_string())?;
        let text = ron::to_string(&SettingsDto::from(settings)).map_err(|e| e.to_string())?;
        let temp = self.directory.join("app-settings.ron.tmp");
        std::fs::write(&temp, text).map_err(|e| e.to_string())?;
        std::fs::rename(temp, self.directory.join("app-settings.ron")).map_err(|e| e.to_string())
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
}
