use crate::application::{ids::OpenId, navigation::Visit, viewing::tab::TabState};
use std::{collections::VecDeque, path::PathBuf};

pub(super) struct PendingOpen {
    pub(super) id: u64,
    pub(super) requested: PathBuf,
    pub(super) result: Option<Result<Visit, String>>,
    pub(super) foreground: bool,
    pub(super) own_root: bool,
}

#[derive(Default)]
pub(super) struct BackgroundTabs {
    // The selected tab lives in ViewerService.tab. Others stay in display order.
    pub(super) tabs: Vec<TabState>,
    pub(super) queue: VecDeque<PendingOpen>,
    pub(super) sequence: OpenId,
}
