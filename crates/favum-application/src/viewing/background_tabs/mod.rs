use crate::{error::ViewerError, ids::OpenId, navigation::Visit, viewing::tab::TabState};
use std::{collections::VecDeque, path::PathBuf};

pub(super) struct PendingOpen {
    pub(super) id: OpenId,
    pub(super) requested: PathBuf,
    pub(super) result: Option<Result<Visit, ViewerError>>,
    pub(super) own_root: bool,
}

const MAX_CLOSED_TABS: usize = 20;

pub(super) struct ClosedTab {
    pub(super) tab: TabState,
    pub(super) index: usize,
    pub(super) replaced_last_one: bool,
}

pub(super) enum Closed {
    OutOfRange,
    Background(Box<TabState>),
    SwitchTo(Box<TabState>),
    LastOne,
}

#[derive(Default)]
pub(super) struct Tabs {
    // The selected tab lives in ViewerService.tab. Others stay in display order.
    tabs: Vec<TabState>,
    active: usize,
    mru: Vec<usize>,
    /// Display index of the most recently inserted background tab in the current consecutive streak.
    last_opened: Option<usize>,
    closed: VecDeque<ClosedTab>,
    queue: VecDeque<PendingOpen>,
    sequence: OpenId,
}

impl Tabs {
    /// Total number of tabs including the active tab.
    pub(super) fn count(&self) -> usize {
        self.tabs.len() + 1
    }

    pub(super) fn active(&self) -> usize {
        self.active
    }

    /// Returns a background tab at display position `index`, or `None` for the active tab or out of range.
    pub(super) fn get(&self, index: usize) -> Option<&TabState> {
        if index == self.active || index >= self.count() {
            return None;
        }
        self.tabs.get(index - usize::from(index > self.active))
    }

    pub(super) fn get_mut(&mut self, index: usize) -> Option<&mut TabState> {
        if index == self.active || index >= self.count() {
            return None;
        }
        self.tabs.get_mut(index - usize::from(index > self.active))
    }

    pub(super) fn mru(&self) -> &[usize] {
        &self.mru
    }

    pub(super) fn last_opened(&self) -> Option<usize> {
        self.last_opened
    }

    pub(super) fn reset_last_opened(&mut self) {
        self.last_opened = None;
    }

    pub(super) fn iter_background(&self) -> impl Iterator<Item = &TabState> {
        self.tabs.iter()
    }

    pub(super) fn iter_background_mut(&mut self) -> impl Iterator<Item = &mut TabState> {
        self.tabs.iter_mut()
    }

    pub(super) fn replace_restored(&mut self, tabs: Vec<TabState>, active: usize) {
        self.tabs = tabs;
        self.active = active;
        self.mru.clear();
        self.last_opened = None;
    }

    pub(super) fn clear_mru(&mut self) {
        self.mru.clear();
        self.last_opened = None;
    }

    /// Moves the tab at display position `from` to `to`, updating `active` and `mru`.
    pub(super) fn reorder(&mut self, from: usize, to: usize) -> bool {
        if from == to || from >= self.count() || to >= self.count() {
            return false;
        }
        self.last_opened = None;
        for i in &mut self.mru {
            if *i == from {
                *i = to;
            } else if from < *i && *i <= to {
                *i -= 1;
            } else if to <= *i && *i < from {
                *i += 1;
            }
        }
        if from == self.active {
            self.active = to;
            return true;
        }
        let tab = self.tabs.remove(from - usize::from(from > self.active));
        if from < self.active && self.active <= to {
            self.active -= 1;
        } else if to <= self.active && self.active < from {
            self.active += 1;
        }
        self.tabs.insert(to - usize::from(to > self.active), tab);
        true
    }

    /// Removes the tab at `index` to make it active. Must be paired with `put_back`.
    pub(super) fn take_for_select(&mut self, index: usize) -> Option<TabState> {
        if index == self.active || index >= self.count() {
            return None;
        }
        let prev = self.active;
        self.mru.retain(|&i| i != prev && i != index);
        self.mru.push(prev);
        self.last_opened = None;
        Some(self.tabs.remove(index - usize::from(index > self.active)))
    }

    /// Inserts the previously active tab back into background storage after selecting `selected`.
    pub(super) fn put_back(&mut self, old: TabState, selected: usize) {
        let background_index = self.active - usize::from(selected < self.active);
        self.tabs.insert(background_index, old);
        self.active = selected;
    }

    /// Closes the tab at display position `index`.
    pub(super) fn close(&mut self, index: usize) -> Closed {
        if index >= self.count() {
            return Closed::OutOfRange;
        }
        self.mru.retain(|&i| i != index);
        for i in &mut self.mru {
            if *i > index {
                *i -= 1;
            }
        }
        if index != self.active {
            let removed = self.tabs.remove(index - usize::from(index > self.active));
            if index < self.active {
                self.active -= 1;
            }
            self.last_opened = match self.last_opened {
                Some(pos) if index < pos => Some(pos - 1),
                Some(pos) if index == pos => None,
                other => other,
            };
            Closed::Background(Box::new(removed))
        } else if self.tabs.is_empty() {
            self.last_opened = None;
            Closed::LastOne
        } else {
            self.last_opened = None;
            let next_active = self.mru.pop().filter(|&i| i < self.tabs.len());
            self.active = next_active.unwrap_or_else(|| if index > 0 { index - 1 } else { 0 });
            Closed::SwitchTo(Box::new(self.tabs.remove(self.active)))
        }
    }

    /// Inserts `tab` immediately to the right of the last consecutively opened background tab,
    /// or to the right of the active tab if none is recorded.
    /// Returns the display index of the inserted tab.
    pub(super) fn insert_beside(&mut self, tab: TabState) -> usize {
        let index = self
            .last_opened
            .map_or(self.active + 1, |pos| (pos + 1).min(self.count()));
        for i in &mut self.mru {
            if *i >= index {
                *i += 1;
            }
        }
        self.tabs.insert(index - 1, tab);
        self.last_opened = Some(index);
        index
    }

    /// Inserts `tab` at the far right of the display order.
    /// Returns the display index of the inserted tab.
    pub(super) fn insert_at_end(&mut self, tab: TabState) -> usize {
        let index = self.count();
        self.tabs.push(tab);
        self.last_opened = None;
        index
    }

    /// Inserts `tab` at display position `index` (clamped to `0..=count`).
    /// Updates `active` and `mru` so the currently active tab stays active.
    pub(super) fn insert_at(&mut self, index: usize, tab: TabState) -> usize {
        let index = index.min(self.count());
        for i in &mut self.mru {
            if *i >= index {
                *i += 1;
            }
        }
        if index <= self.active {
            self.active += 1;
        }
        self.tabs
            .insert(index - usize::from(index > self.active), tab);
        self.last_opened = None;
        index
    }

    pub(super) fn push_closed(&mut self, mut tab: TabState, index: usize, replaced_last_one: bool) {
        if tab.is_placeholder() {
            return;
        }
        // Drop bulky caches when a tab moves into the closed-tab history;
        // reopen re-scans the folder and recomputes spread units via settle().
        tab.browser.contents.clear();
        tab.browser.covers.clear();
        tab.browser.pending.clear();
        tab.browser.pending_covers.clear();
        if let Some(viewer) = tab.content.viewer_mut() {
            viewer.metadata.clear();
            viewer.units = None;
        }
        if self.closed.len() >= MAX_CLOSED_TABS {
            self.closed.pop_front();
        }
        self.closed.push_back(ClosedTab {
            tab,
            index,
            replaced_last_one,
        });
    }

    pub(super) fn pop_closed(&mut self) -> Option<ClosedTab> {
        self.closed.pop_back()
    }

    pub(super) fn enqueue(&mut self, requested: PathBuf, own_root: bool) -> OpenId {
        self.sequence = self.sequence.next();
        let id = OpenId::new(self.sequence.get());
        self.queue.push_back(PendingOpen {
            id,
            requested,
            result: None,
            own_root,
        });
        id
    }

    pub(super) fn complete_pending(
        &mut self,
        id: OpenId,
        result: Result<Visit, ViewerError>,
    ) -> bool {
        let Some(entry) = self.queue.iter_mut().find(|e| e.id == id) else {
            return false;
        };
        entry.result = Some(result);
        true
    }

    pub(super) fn cancel_pending(&mut self, id: OpenId) {
        self.queue.retain(|entry| entry.id != id);
    }

    pub(super) fn take_ready(&mut self) -> Option<PendingOpen> {
        let index = self.queue.iter().position(|entry| entry.result.is_some())?;
        self.queue.remove(index)
    }
}

#[cfg(test)]
mod tests;
