use pixhive_application::settings::{
    AppSettings, NavExpand, NavGroup, SavedTab, legacy_expand, trim_media_positions, volume,
};
use pixhive_domain::viewing::DisplayMode;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, path::PathBuf};

fn canonical_opened(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut opened = Vec::with_capacity(paths.len());
    for path in paths {
        let path = crate::filesystem::canonical_folder(&path).unwrap_or(path);
        if !opened.iter().any(|kept| kept == &path) {
            opened.push(path);
        }
    }
    opened
}

/// Read the old per-folder list only when the global choice is absent.
#[derive(Default, Serialize, Deserialize)]
pub(super) struct SettingsDto {
    #[serde(default)]
    tabs: Option<Vec<TabDto>>,
    #[serde(default)]
    active: usize,
    #[serde(default)]
    favorites: Vec<PathBuf>,
    /// Absent in files written before specified folders were split from favorites.
    #[serde(default)]
    pub(super) opened: Option<Vec<PathBuf>>,
    #[serde(default)]
    recent: Vec<PathBuf>,
    root: Option<PathBuf>,
    folder: Option<PathBuf>,
    #[serde(default)]
    spread: Option<bool>,
    #[serde(default)]
    mode: Option<ModeDto>,
    #[serde(default = "default_true")]
    spread_cover: bool,
    #[serde(default)]
    thumbnail_edge: u32,
    #[serde(default)]
    nav: Option<NavDto>,
    #[serde(default)]
    volume: Option<f32>,
    #[serde(default)]
    media_positions: Vec<(PathBuf, f64)>,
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
            spread_cover: dto.spread_cover,
            thumbnail_edge: pixhive_application::settings::thumbnail_edge(dto.thumbnail_edge),
            folder: dto.folder,
            nav,
            volume: volume(dto.volume.unwrap_or(1.)),
            media_positions: {
                let mut positions = dto.media_positions;
                trim_media_positions(&mut positions);
                positions
            },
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
            spread_cover: s.spread_cover,
            thumbnail_edge: s.thumbnail_edge,
            nav: Some(NavDto::from(&s.nav)),
            volume: Some(s.volume),
            media_positions: s.media_positions.clone(),
            spread_folders: HashSet::new(),
        }
    }
}
