use super::{
    background_tabs::Tabs, media::MediaState, preview::PreviewState, restore::Restore,
    tab::TabState, tree::TreeCache,
};
use crate::{
    effect::Effects,
    error::ViewerError,
    ids::VisitId,
    loading::{ImageRequest, LoadingCoordinator},
    settings::NavExpand,
};
use pixhive_domain::{library::Library, viewing::DisplayMode};

pub struct Model {
    pub(super) library: Library,
    pub(super) nav: NavExpand,
    pub(super) tree: TreeCache,
    pub(super) tab: TabState,
    pub(super) background_tabs: Tabs,
    pub(super) restoring: Option<Restore>,
    pub(super) active: usize,
    pub(super) mru: Vec<usize>,
    pub(super) visit_id: VisitId,
    pub(super) display_mode: DisplayMode,
    pub(super) thumbnail_edge: u32,
    pub(super) picking: bool,
    pub(super) error: Option<ViewerError>,
    pub(super) loading: LoadingCoordinator,
    pub(super) posted: Option<(Vec<ImageRequest>, Vec<ImageRequest>)>,
    pub(super) media_state: MediaState,
    pub(super) preview: PreviewState,
    pub(super) effects: Effects,
}
