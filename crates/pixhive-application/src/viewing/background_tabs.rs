use crate::{error::ViewerError, ids::OpenId, navigation::Visit, viewing::tab::TabState};
use std::{collections::VecDeque, path::PathBuf};

pub(super) struct PendingOpen {
    pub(super) id: OpenId,
    pub(super) requested: PathBuf,
    pub(super) result: Option<Result<Visit, ViewerError>>,
    pub(super) foreground: bool,
    pub(super) own_root: bool,
}

#[derive(Default)]
pub(super) struct Tabs {
    // The selected tab lives in ViewerService.tab. Others stay in display order.
    pub(super) tabs: Vec<TabState>,
    pub(super) queue: VecDeque<PendingOpen>,
    pub(super) sequence: OpenId,
}
