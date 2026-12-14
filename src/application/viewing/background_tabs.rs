use crate::application::{navigation::Visit, viewing::tab::TabState};
use std::{collections::VecDeque, path::PathBuf};

#[derive(Default)]
pub(super) struct BackgroundTabs {
    // The selected tab lives in ViewerService.tab. Others stay in display order.
    pub(super) tabs: Vec<TabState>,
    pub(super) queue: VecDeque<(u64, PathBuf, Option<Result<Visit, String>>)>,
    pub(super) sequence: u64,
}
impl BackgroundTabs {
    pub(super) fn clear(&mut self) {
        self.tabs.clear();
        self.queue.clear();
    }
}
