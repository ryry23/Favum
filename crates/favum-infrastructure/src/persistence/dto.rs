use favum_application::settings::{
    AppSettings, NavExpand, SavedTab, legacy_expand, trim_media_positions, volume,
};
use favum_domain::viewing::{DisplayMode, ListViewStyle};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, path::PathBuf};

pub(super) fn canonical_roots(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut roots = Vec::with_capacity(paths.len());
    for path in paths {
        let path = crate::filesystem::canonical_folder(&path).unwrap_or(path);
        if !roots.iter().any(|kept| kept == &path) {
            roots.push(path);
        }
    }
    roots
}

/// Read the old per-folder list and legacy keys only when the new keys are absent.
#[derive(Default, Serialize, Deserialize)]
pub(super) struct SettingsDto {
    #[serde(default)]
    tabs: Option<Vec<TabDto>>,
    #[serde(default)]
    active: usize,
    #[serde(default)]
    bookmarks: Option<Vec<PathBuf>>,
    #[serde(default, skip_serializing)]
    favorites: Vec<PathBuf>,
    #[serde(default)]
    pub(super) roots: Option<Vec<PathBuf>>,
    /// Absent in files written before specified folders were split from favorites.
    #[serde(default, skip_serializing)]
    pub(super) opened: Option<Vec<PathBuf>>,
    #[serde(default)]
    recent: Vec<PathBuf>,
    root: Option<PathBuf>,
    folder: Option<PathBuf>,
    #[serde(default)]
    spread: Option<bool>,
    #[serde(default)]
    mode: Option<ModeDto>,
    #[serde(default)]
    list_view_style: Option<ListViewStyleDto>,
    #[serde(default = "default_true")]
    spread_cover: bool,
    #[serde(default = "default_true")]
    sidebar_visible: bool,
    #[serde(default)]
    thumbnail_edge: u32,
    #[serde(default)]
    list_row_edge: u32,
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
    #[serde(default)]
    expanded_root: Option<PathBuf>,
    #[serde(default)]
    branches: Option<Vec<(PathBuf, Vec<PathBuf>)>>,
    #[serde(default, skip_serializing)]
    opened_root: Option<PathBuf>,
    #[serde(default, skip_serializing)]
    opened_branches: Vec<(PathBuf, Vec<PathBuf>)>,
}

fn default_true() -> bool {
    true
}

impl From<NavDto> for NavExpand {
    fn from(dto: NavDto) -> Self {
        let expanded_root = dto.expanded_root.or(dto.opened_root);
        let branches = dto.branches.unwrap_or(dto.opened_branches);
        NavExpand::from_saved(expanded_root, branches)
    }
}

impl From<&NavExpand> for NavDto {
    fn from(nav: &NavExpand) -> Self {
        Self {
            expanded_root: nav.expanded_root.clone(),
            branches: Some(
                nav.origins()
                    .into_iter()
                    .map(|origin| {
                        let paths = nav.branches_of(&origin);
                        (origin, paths)
                    })
                    .collect(),
            ),
            opened_root: None,
            opened_branches: Vec::new(),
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

#[derive(Clone, Copy, Serialize, Deserialize)]
enum ListViewStyleDto {
    Tile,
    List,
}

impl From<ListViewStyleDto> for ListViewStyle {
    fn from(style: ListViewStyleDto) -> Self {
        match style {
            ListViewStyleDto::Tile => Self::Tile,
            ListViewStyleDto::List => Self::List,
        }
    }
}

impl From<ListViewStyle> for ListViewStyleDto {
    fn from(style: ListViewStyle) -> Self {
        match style {
            ListViewStyle::Tile => Self::Tile,
            ListViewStyle::List => Self::List,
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
    #[serde(default, skip_serializing)]
    favorites_list: bool,
    #[serde(default, skip_serializing)]
    opened_list: bool,
    #[serde(default)]
    home: bool,
}

impl From<SettingsDto> for AppSettings {
    fn from(dto: SettingsDto) -> Self {
        let raw_roots = dto.roots.or(dto.opened);
        let legacy = raw_roots.is_none();
        let (mut roots, bookmarks) = match (raw_roots, dto.bookmarks) {
            (Some(roots), Some(bookmarks)) => (roots, bookmarks),
            (Some(roots), None) => (roots, dto.favorites),
            (None, Some(bookmarks)) => (Vec::new(), bookmarks),
            (None, None) => (dto.favorites, Vec::new()),
        };
        // A file from before designated folders kept one root beside the list.
        // Once `roots` / `opened` is saved, a tab root outside that list stays out of it.
        if legacy
            && let Some(root) = dto.root.clone()
            && !roots.iter().any(|path| path == &root)
        {
            roots.push(root);
        }
        let nav = dto
            .nav
            .map(Into::into)
            .unwrap_or_else(|| legacy_expand(&roots, dto.root.as_deref(), dto.folder.as_deref()));
        Self {
            active: dto.active,
            tabs: dto.tabs.map(|tabs| {
                tabs.into_iter()
                    .map(|t| {
                        let home = t.home || t.favorites_list || t.opened_list;
                        SavedTab {
                            folder: if home { PathBuf::new() } else { t.folder },
                            image: if home { None } else { t.image },
                            selection: if home { None } else { t.selection },
                            offset: if home { 0 } else { t.offset },
                            from_list: if home { false } else { t.from_list },
                            root: if home { None } else { t.root },
                            home,
                        }
                    })
                    .collect()
            }),
            bookmarks,
            roots,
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
            list_view_style: dto
                .list_view_style
                .map(ListViewStyle::from)
                .unwrap_or_default(),
            spread_cover: dto.spread_cover,
            sidebar_visible: dto.sidebar_visible,
            thumbnail_edge: favum_application::settings::thumbnail_edge(dto.thumbnail_edge),
            list_row_edge: favum_application::settings::thumbnail_edge(dto.list_row_edge),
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

impl From<AppSettings> for SettingsDto {
    fn from(s: AppSettings) -> Self {
        Self {
            active: s.active,
            tabs: s.tabs.map(|tabs| {
                tabs.into_iter()
                    .map(|t| TabDto {
                        folder: t.folder,
                        image: t.image,
                        selection: t.selection,
                        offset: t.offset,
                        from_list: t.from_list,
                        root: t.root,
                        favorites_list: false,
                        opened_list: false,
                        home: t.home,
                    })
                    .collect()
            }),
            bookmarks: Some(s.bookmarks),
            favorites: Vec::new(),
            roots: Some(s.roots),
            opened: None,
            recent: s.recent,
            root: s.root,
            folder: s.folder,
            spread: Some(s.display_mode.is_spread()),
            mode: Some(s.display_mode.into()),
            list_view_style: Some(s.list_view_style.into()),
            spread_cover: s.spread_cover,
            sidebar_visible: s.sidebar_visible,
            thumbnail_edge: s.thumbnail_edge,
            list_row_edge: s.list_row_edge,
            nav: Some(NavDto::from(&s.nav)),
            volume: Some(s.volume),
            media_positions: s.media_positions,
            spread_folders: HashSet::new(),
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
                        favorites_list: false,
                        opened_list: false,
                        home: t.home,
                    })
                    .collect()
            }),
            bookmarks: Some(s.bookmarks.clone()),
            favorites: Vec::new(),
            roots: Some(s.roots.clone()),
            opened: None,
            recent: s.recent.clone(),
            root: s.root.clone(),
            folder: s.folder.clone(),
            spread: Some(s.display_mode.is_spread()),
            mode: Some(s.display_mode.into()),
            list_view_style: Some(s.list_view_style.into()),
            spread_cover: s.spread_cover,
            sidebar_visible: s.sidebar_visible,
            thumbnail_edge: s.thumbnail_edge,
            list_row_edge: s.list_row_edge,
            nav: Some(NavDto::from(&s.nav)),
            volume: Some(s.volume),
            media_positions: s.media_positions.clone(),
            spread_folders: HashSet::new(),
        }
    }
}
