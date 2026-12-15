use crate::application::{navigation::Visit, viewing::tab::TabState};
use std::{collections::VecDeque, path::PathBuf};

type PendingFolder = (u64, PathBuf, Option<Result<Visit, String>>);

#[derive(Default)]
pub(super) struct BackgroundTabs {
    // The selected tab lives in ViewerService.tab. Others stay in display order.
    pub(super) tabs: Vec<TabState>,
    pub(super) queue: VecDeque<PendingFolder>,
    pub(super) sequence: u64,
}
