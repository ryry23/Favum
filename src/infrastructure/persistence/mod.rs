use crate::{
    application::{
        ports::SettingsStore,
        settings::{AppSettings, FolderSettings},
    },
    domain::viewing::DisplayMode,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

/// Preserve the existing disk schema while keeping serialization outside the core.
#[derive(Default, Serialize, Deserialize)]
struct SettingsDto {
    root: Option<PathBuf>,
    folder: Option<PathBuf>,
    #[serde(default)]
    spread_folders: HashSet<PathBuf>,
}
impl From<SettingsDto> for AppSettings {
    fn from(dto: SettingsDto) -> Self {
        Self {
            root: dto.root,
            folder: dto.folder,
            folders: dto
                .spread_folders
                .into_iter()
                .map(|p| {
                    (
                        p,
                        FolderSettings {
                            display_mode: DisplayMode::Spread,
                        },
                    )
                })
                .collect(),
        }
    }
}
impl From<&AppSettings> for SettingsDto {
    fn from(s: &AppSettings) -> Self {
        Self {
            root: s.root.clone(),
            folder: s.folder.clone(),
            spread_folders: s
                .folders
                .iter()
                .filter(|(_, s)| s.display_mode == DisplayMode::Spread)
                .map(|(p, _)| p.clone())
                .collect(),
        }
    }
}
pub(crate) fn data_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.join("viewer-data")))
        .unwrap_or_else(|| "viewer-data".into())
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
        assert_eq!(settings.display_mode(), DisplayMode::Single);
        settings.folders.insert(
            "photos".into(),
            FolderSettings {
                display_mode: DisplayMode::Spread,
            },
        );
        let text = ron::to_string(&SettingsDto::from(&settings)).unwrap();
        let loaded = AppSettings::from(ron::from_str::<SettingsDto>(&text).unwrap());
        assert_eq!(loaded, settings);
    }
}
