use super::{background_tabs::Tabs, restore::Restore, tab::TabState};
use crate::{
    application::{
        effect::Effects,
        ids::{PreviewId, VisitId},
        loading::{DecodedImage, ImageRequest, LoadingCoordinator},
        ports::{MediaSnapshot, TabPreviewRequest},
        settings::NavExpand,
    },
    domain::{library::Library, viewing::DisplayMode},
};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

pub(crate) struct Model {
    pub(super) library: Library,
    pub(super) nav: NavExpand,
    pub(super) nav_branches: HashMap<PathBuf, Vec<PathBuf>>,
    pub(super) nav_pending: HashSet<PathBuf>,
    pub(super) tab: TabState,
    pub(super) background_tabs: Tabs,
    pub(super) restoring: Option<Restore>,
    pub(super) active: usize,
    pub(super) visit_id: VisitId,
    pub(super) display_mode: DisplayMode,
    pub(super) thumbnail_edge: u32,
    pub(super) picking: bool,
    pub(super) error: Option<String>,
    pub(super) loading: LoadingCoordinator,
    pub(super) posted: Option<(Vec<ImageRequest>, Vec<ImageRequest>)>,
    pub(super) media: MediaSnapshot,
    pub(super) volume: f32,
    pub(super) autoplay: bool,
    pub(super) volume_before_mute: Option<f32>,
    pub(super) preview_id: PreviewId,
    pub(super) preview_request: Option<TabPreviewRequest>,
    pub(super) preview_result: Option<DecodedImage>,
    pub(super) media_request: Option<(u64, PathBuf)>,
    pub(super) effects: Effects,
}
