use favum_domain::viewing::{DisplayMode, ListViewStyle};
use std::path::PathBuf;

mod nav;
pub use nav::{NavExpand, legacy_expand};

pub const THUMBNAIL_EDGES: [u32; 7] = [96, 128, 160, 224, 320, 448, 560];
pub const THUMBNAIL_EDGE: u32 = 224;
pub const THUMBNAIL_GAP: u32 = 6;
pub const MEDIA_POSITION_LIMIT: usize = 200;

pub fn trim_media_positions(positions: &mut Vec<(PathBuf, f64)>) {
    positions.retain(|(_, pos)| pos.is_finite() && *pos > 0.0);
    if positions.len() > MEDIA_POSITION_LIMIT {
        let excess = positions.len() - MEDIA_POSITION_LIMIT;
        positions.drain(0..excess);
    }
}

/// Keep a stored edge only when it is one of the steps. Anything else is the default.
pub fn thumbnail_edge(value: u32) -> u32 {
    if THUMBNAIL_EDGES.contains(&value) {
        value
    } else {
        THUMBNAIL_EDGE
    }
}

pub fn thumbnail_pitch(edge: u32) -> f32 {
    (thumbnail_edge(edge) + THUMBNAIL_GAP) as f32
}

pub fn volume(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0., 1.)
    } else {
        1.
    }
}

pub fn step_thumbnail_edge(current: u32, delta: i32) -> u32 {
    let current = thumbnail_edge(current);
    let index = THUMBNAIL_EDGES
        .iter()
        .position(|edge| *edge == current)
        .unwrap_or(3);
    let next = (index as i32 + delta).clamp(0, THUMBNAIL_EDGES.len() as i32 - 1);
    THUMBNAIL_EDGES[next as usize]
}

#[derive(Clone, Debug, PartialEq)]
pub struct AppSettings {
    pub tabs: Option<Vec<SavedTab>>,
    pub active: usize,
    pub bookmarks: Vec<PathBuf>,
    pub roots: Vec<PathBuf>,
    pub recent: Vec<PathBuf>,
    pub root: Option<PathBuf>,
    pub folder: Option<PathBuf>,
    pub display_mode: DisplayMode,
    pub list_view_style: ListViewStyle,
    pub spread_cover: bool,
    pub sidebar_visible: bool,
    pub thumbnail_edge: u32,
    pub list_row_edge: u32,
    pub nav: NavExpand,
    pub volume: f32,
    pub media_positions: Vec<(PathBuf, f64)>,
}
impl Default for AppSettings {
    fn default() -> Self {
        Self {
            tabs: None,
            active: 0,
            bookmarks: Vec::new(),
            roots: Vec::new(),
            recent: Vec::new(),
            root: None,
            folder: None,
            display_mode: DisplayMode::default(),
            list_view_style: ListViewStyle::default(),
            spread_cover: true,
            sidebar_visible: true,
            thumbnail_edge: THUMBNAIL_EDGE,
            list_row_edge: THUMBNAIL_EDGE,
            nav: NavExpand::default(),
            volume: 1.,
            media_positions: Vec::new(),
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SavedTab {
    pub folder: PathBuf,
    pub image: Option<PathBuf>,
    pub selection: Option<PathBuf>,
    pub offset: u32,
    pub from_list: bool,
    pub root: Option<PathBuf>,
    pub home: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_stop_at_the_ends_and_unknown_values_use_the_default() {
        assert_eq!(thumbnail_edge(0), 224);
        assert_eq!(thumbnail_edge(100), 224);
        assert_eq!(thumbnail_edge(160), 160);
        assert_eq!(step_thumbnail_edge(224, 1), 320);
        assert_eq!(step_thumbnail_edge(224, -1), 160);
        assert_eq!(step_thumbnail_edge(96, -5), 96);
        assert_eq!(step_thumbnail_edge(320, 1), 448);
        assert_eq!(step_thumbnail_edge(448, 1), 560);
        assert_eq!(step_thumbnail_edge(560, 3), 560);
        assert_eq!(thumbnail_pitch(224), 230.);
        assert_eq!(AppSettings::default().thumbnail_edge, 224);
        assert_eq!(AppSettings::default().volume, 1.);
        assert_eq!(volume(0.4), 0.4);
        assert_eq!(volume(-1.), 0.);
        assert_eq!(volume(2.), 1.);
        assert_eq!(volume(f32::NAN), 1.);
    }
}
