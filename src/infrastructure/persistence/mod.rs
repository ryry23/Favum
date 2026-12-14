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

/// Read the old per-folder list only when the global choice is absent.
#[derive(Default, Serialize, Deserialize)]
struct SettingsDto {
    #[serde(default)]
    tabs: Option<Vec<TabDto>>,
    #[serde(default)]
    active: usize,
    #[serde(default)]
    favorites: Vec<PathBuf>,
    root: Option<PathBuf>,
    folder: Option<PathBuf>,
    #[serde(default)]
    spread: Option<bool>,
    #[serde(default, skip_serializing)]
    spread_folders: HashSet<PathBuf>,
}
#[derive(Serialize, Deserialize)]
struct TabDto {
    folder: PathBuf,
    image: Option<PathBuf>,
    selection: Option<PathBuf>,
    offset: u32,
    from_list: bool,
}
impl From<SettingsDto> for AppSettings {
    fn from(dto: SettingsDto) -> Self {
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
                    })
                    .collect()
            }),
            favorites: dto.favorites,
            root: dto.root,
            display_mode: if dto.spread.unwrap_or_else(|| {
                dto.folder
                    .as_ref()
                    .is_some_and(|p| dto.spread_folders.contains(p))
            }) {
                DisplayMode::Spread
            } else {
                DisplayMode::Single
            },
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
                    })
                    .collect()
            }),
            favorites: s.favorites.clone(),
            root: s.root.clone(),
            folder: s.folder.clone(),
            spread: Some(s.display_mode == DisplayMode::Spread),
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
        settings.tabs = Some(vec![SavedTab {
            folder: "photos".into(),
            image: Some("photos/1.png".into()),
            offset: 123,
            from_list: true,
            ..Default::default()
        }]);
        settings.favorites.push("photos".into());
        settings.display_mode = DisplayMode::Spread;
        let text = ron::to_string(&SettingsDto::from(&settings)).unwrap();
        let loaded = AppSettings::from(ron::from_str::<SettingsDto>(&text).unwrap());
        assert_eq!(loaded, settings);
        assert!(!text.contains("spread_folders"));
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
    fn migrate_last_folder_and_respect_explicit_single() {
        for (folder, extra, expected) in [
            ("books", "", DisplayMode::Spread),
            ("photos", "", DisplayMode::Single),
            ("books", ",spread:Some(false)", DisplayMode::Single),
        ] {
            let text =
                format!(r#"(root:None,folder:Some("{folder}"),spread_folders:["books"]{extra})"#);
            let settings = AppSettings::from(ron::from_str::<SettingsDto>(&text).unwrap());
            assert_eq!(settings.display_mode, expected);
        }
    }
}
