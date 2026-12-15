use super::ViewerService;
use crate::{
    application::{
        navigation::{Destination, Visit},
        viewing::{ViewerState, tab::TabState},
    },
    domain::navigation::{Step, contains},
};
use std::path::PathBuf;

impl ViewerService {
    pub fn tab_count(&self) -> usize {
        self.background_tabs.tabs.len() + usize::from(self.folder().is_some())
    }
    pub(super) fn tab_at(&self, i: usize) -> Option<&TabState> {
        if i >= self.tab_count() {
            return None;
        }
        if i == self.active {
            Some(&self.tab)
        } else {
            self.background_tabs
                .tabs
                .get(i - usize::from(i > self.active))
        }
    }
    pub fn tab_folder(&self, i: usize) -> Option<&PathBuf> {
        self.tab_at(i)?.folder()
    }
    pub fn tab_image_path(&self, i: usize) -> Option<&PathBuf> {
        self.tab_at(i)?.image()
    }
    pub fn tab_progress(&self, i: usize) -> Option<(usize, usize)> {
        let tab = self.tab_at(i)?;
        if tab.document.is_some() {
            let selected = tab.viewer.selected?;
            return (tab.frames > 0).then_some((selected + 1, tab.frames));
        }
        Some((tab.viewer.selected? + 1, tab.current()?.images.len()))
    }
    fn swap_tab(&mut self, mut next: TabState) -> TabState {
        self.suspend();
        std::mem::swap(&mut next.expanded, &mut self.tab.expanded);
        if let Some(folder) = next.folder().cloned() {
            next.expanded.extend(
                folder
                    .ancestors()
                    .skip(1)
                    .take_while(|p| next.root.as_ref().is_some_and(|r| p.starts_with(r)))
                    .map(|p| p.to_owned()),
            );
        }
        let mut old = std::mem::replace(&mut self.tab, next);
        // Share scanned tree nodes, retaining each background tab's own folder snapshot.
        let keep = old.folder().cloned();
        for (path, contents) in std::mem::take(&mut old.browser.contents) {
            if Some(&path) == keep.as_ref() {
                old.browser.contents.insert(path.clone(), contents.clone());
            }
            self.tab.browser.contents.entry(path).or_insert(contents);
        }
        self.activate();
        old
    }
    pub(super) fn move_tab(&mut self, from: usize, to: usize) {
        if from == to || from >= self.tab_count() || to >= self.tab_count() {
            return;
        }
        // The selected tab stays mounted. Only its position changes.
        if from == self.active {
            self.active = to;
            self.save();
            return;
        }
        let tab = self
            .background_tabs
            .tabs
            .remove(from - usize::from(from > self.active));
        if from < self.active && self.active <= to {
            self.active -= 1;
        } else if to <= self.active && self.active < from {
            self.active += 1;
        }
        self.background_tabs
            .tabs
            .insert(to - usize::from(to > self.active), tab);
        self.save();
    }
    pub(super) fn select_tab(&mut self, index: usize) {
        if index == self.active || index >= self.tab_count() {
            return;
        }
        let next = self
            .background_tabs
            .tabs
            .remove(index - usize::from(index > self.active));
        let old = self.swap_tab(next);
        // The selected tab is absent from the background tabs, shifting every tab to its right.
        let background_index = self.active - usize::from(index < self.active);
        self.background_tabs.tabs.insert(background_index, old);
        self.active = index;
        self.tree_collapsed = false;
        self.save();
    }
    pub(super) fn close_tab(&mut self, index: usize) {
        if index >= self.tab_count() {
            return;
        }
        if index != self.active {
            self.background_tabs
                .tabs
                .remove(index - usize::from(index > self.active));
            if index < self.active {
                self.active -= 1;
            }
        } else if self.background_tabs.tabs.is_empty() {
            self.suspend();
            self.tab.nav = Default::default();
            self.tab.viewer = Default::default();
            self.tab.browser.selection = None;
            self.activate();
        } else {
            self.active = index.min(self.background_tabs.tabs.len() - 1);
            let next = self.background_tabs.tabs.remove(self.active);
            self.swap_tab(next);
        }
        self.save();
    }
    pub(super) fn restore_image(&mut self) {
        let Some(path) = self
            .tab
            .nav
            .history
            .current()
            .and_then(|e| e.image.as_ref())
        else {
            return;
        };
        let Some(contents) = self.tab.current() else {
            return;
        };
        if let Some(index) = contents.images.iter().position(|img| img.path == *path) {
            self.tab.document = None;
            self.tab.frames = 0;
            self.tab.viewer = ViewerState {
                viewing: true,
                selected: Some(index),
                ..Default::default()
            };
            return;
        }
        if contents.documents.iter().any(|item| item == path) {
            self.tab.document = Some(path.clone());
            self.tab.frames = 0;
            self.tab.viewer = ViewerState {
                viewing: true,
                selected: Some(0),
                ..Default::default()
            };
        }
    }
    pub(super) fn local_step(&mut self, step: Step) {
        let Some(c) = self.current_contents() else {
            return;
        };
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        if self.tab.nav.history.target(step) != Some(folder.as_path()) {
            return;
        }
        let selected = self.tab.viewer.selected;
        let was_document = self.tab.document.is_some();
        if !self.tab.viewer.viewing {
            let path = self
                .tab
                .browser
                .selection
                .and_then(|i| c.path_at(i).map(std::path::Path::to_path_buf));
            self.tab.nav.history.remember(path, self.tab.nav.offset);
        }
        self.suspend();
        self.tab.nav.step = Some(step);
        self.tab.browser.selection = self.tab.nav.arrived(folder, &c);
        self.tab.document = None;
        self.tab.frames = 0;
        self.tab.viewer = Default::default();
        self.restore_image();
        if !self.tab.viewer.viewing
            && !was_document
            && let Some(i) = selected
        {
            self.tab.browser.selection = c.image_item(i);
        }
        self.activate();
    }
    pub(super) fn open_item(&mut self, i: usize, background: bool) {
        let Some(c) = self.current_contents() else {
            return;
        };
        if let Some(folder) = c.folders.get(i) {
            if background {
                self.queue_folder(folder.clone());
            } else {
                self.tab.browser.selection = Some(i);
                self.go_to(folder.clone(), None);
            }
        } else if let Some(index) = c.document_index(i) {
            let path = c.documents[index].clone();
            if background {
                let Some(folder) = self.folder().cloned() else {
                    return;
                };
                let mut tab = TabState {
                    root: self.root().cloned(),
                    ..Default::default()
                };
                tab.nav.history.commit(folder.clone(), None);
                tab.browser.contents.insert(folder, c);
                tab.show_document(path, false);
                self.background_tabs.tabs.push(tab);
            } else {
                self.suspend();
                self.tab.show_document(path, true);
                self.activate();
            }
            self.save();
        } else if let Some(index) = c.image_index(i) {
            if background {
                let Some(folder) = self.folder().cloned() else {
                    return;
                };
                let mut tab = TabState {
                    root: self.root().cloned(),
                    ..Default::default()
                };
                tab.nav.history.commit(folder.clone(), None);
                // A middle-click starts at the image, with no synthetic gallery entry.
                tab.browser.contents.insert(folder, c);
                tab.viewer = ViewerState {
                    viewing: true,
                    selected: Some(index),
                    ..Default::default()
                };
                tab.record_image();
                self.background_tabs.tabs.push(tab);
            } else {
                self.suspend();
                self.tab.view(index);
                self.activate();
            }
            self.save();
        }
    }
    pub(super) fn queue_folder(&mut self, path: PathBuf) {
        let Some(root) = self.root_for(&path) else {
            return;
        };
        self.background_tabs.sequence += 1;
        let id = u64::MAX - self.background_tabs.sequence;
        self.background_tabs
            .queue
            .push_back((id, path.clone(), None));
        self.backend.visit(id, Destination::Folder(root, path));
    }
    pub(super) fn background_visit(&mut self, id: u64, result: Result<Visit, String>) {
        let Some(entry) = self.background_tabs.queue.iter_mut().find(|e| e.0 == id) else {
            return;
        };
        entry.2 = Some(result);
        while self
            .background_tabs
            .queue
            .front()
            .is_some_and(|e| e.2.is_some())
        {
            let (_, requested, result) = self.background_tabs.queue.pop_front().unwrap();
            let visit = match result.unwrap() {
                Ok(v) => v,
                Err(e) => {
                    self.error = Some(e);
                    continue;
                }
            };
            if self.root() != Some(&visit.root)
                || requested != visit.folder
                || !contains(&visit.root, &visit.folder)
            {
                continue;
            }
            let opened = visit.folder.clone();
            let mut tab = TabState::default();
            tab.reset_root(visit.root);
            tab.arrive(visit.folder, visit.contents);
            self.remember_recent(opened);
            if self.tab_count() == 0 {
                self.swap_tab(tab);
            } else {
                self.background_tabs.tabs.push(tab);
            }
            self.save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::harness::{folder, setup};
    use crate::{application::viewing::ViewerCommand, domain::navigation::Step};
    use std::path::PathBuf;
    #[test]
    fn tab_history_tracks_the_open_image_and_truncates_on_branch() {
        use ViewerCommand::*;
        let (mut s, io, _) = setup();
        s.execute(OpenRoot("root".into()));
        s.poll();
        s.execute(OpenFolder("root/b".into()));
        s.poll();
        folder(&io, s.generation(), "root/b", 5);
        s.poll();
        s.remember_offset(150.);
        s.execute(OpenItem(1));
        s.execute(Next);
        s.execute(Next);
        assert_eq!(s.tab_count(), 1);
        s.execute(Navigate(Step::Back));
        assert!(!s.state().viewing);
        assert_eq!(s.restore_position().0, 150.);
        assert_eq!(s.list_selection(), Some(3));
        s.execute(Navigate(Step::Back));
        s.poll();
        assert_eq!(s.folder().cloned(), Some("root".into()));
        s.execute(Navigate(Step::Forward));
        s.poll();
        folder(&io, s.generation(), "root/b", 5);
        s.poll();
        s.execute(Navigate(Step::Forward));
        s.poll();
        assert_eq!(s.state().selected, Some(3));
        s.execute(ShowList);
        assert!(s.can_navigate(Step::Forward));
        s.execute(OpenItem(2));
        assert!(!s.can_navigate(Step::Forward));
    }
    #[test]
    fn background_sessions_and_empty_sidebar() {
        use ViewerCommand::*;
        let (mut s, io, _) = setup();
        s.execute(OpenRoot("r".into()));
        s.poll();
        folder(&io, s.generation(), "r", 4);
        s.poll();
        s.execute(BackgroundItem(2));
        s.execute(BackgroundFolder("r/sub".into()));
        s.poll();
        assert_eq!(s.tab_count(), 3);
        assert_eq!(s.active_index(), 0);
        assert!(!s.state().viewing);
        s.execute(SelectTab(1));
        assert_eq!(s.state().selected, Some(2));
        s.execute(Next);
        s.execute(SelectTab(2));
        assert_eq!(s.folder().cloned(), Some("r/sub".into()));
        s.execute(CloseTab(0));
        s.execute(CloseTab(1));
        assert_eq!(s.state().selected, Some(3));
        assert!(!s.can_navigate(Step::Back));
        s.execute(Navigate(Step::Back));
        s.execute(ShowList);
        assert!(s.state().viewing);
        assert_eq!(s.state().selected, Some(3));
        s.execute(OpenFolder("r".into()));
        assert!(!s.state().viewing);
        s.execute(Navigate(Step::Back));
        assert_eq!(s.state().selected, Some(3));
        assert!(!s.can_navigate(Step::Back));
        let expanded = s.is_expanded(&PathBuf::from("r"));
        s.execute(CloseTab(0));
        assert_eq!(s.tab_count(), 0);
        assert!(s.folder().is_none());
        assert_eq!(s.root().cloned(), Some("r".into()));
        assert_eq!(s.is_expanded(&PathBuf::from("r")), expanded);
        for step in [Step::Back, Step::Forward, Step::Up] {
            assert!(!s.can_navigate(step));
        }
        s.execute(BackgroundFolder("outside".into()));
        s.poll();
        assert_eq!(s.tab_count(), 0);
        s.execute(BackgroundFolder("r/sub".into()));
        s.poll();
        assert_eq!(s.tab_count(), 1);
        assert_eq!(s.folder().cloned(), Some("r/sub".into()));
        s.execute(CloseTab(0));
        s.execute(OpenFolder("r".into()));
        s.poll();
        assert_eq!(s.tab_count(), 1);
    }
    #[test]
    fn middle_click_sessions_switch_left_and_keep_order() {
        use ViewerCommand::*;
        let (mut s, io, _) = setup();
        s.execute(OpenRoot("r".into()));
        s.poll();
        folder(&io, s.generation(), "r", 4);
        s.poll();
        s.execute(BackgroundItem(2));
        assert_eq!(s.active_index(), 0);
        s.execute(SelectTab(1));
        assert!(!s.can_navigate(Step::Back));
        s.execute(SelectTab(0));
        assert!(!s.state().viewing);
        for name in ["r/a", "r/b"] {
            s.execute(BackgroundFolder(name.into()));
        }
        io.borrow_mut().events.reverse();
        s.poll();
        for index in [3, 0, 2, 1, 3, 2, 0, 1] {
            s.execute(SelectTab(index));
            assert_eq!(s.active_index(), index);
            for (i, name) in ["r", "r", "r/a", "r/b"].iter().enumerate() {
                assert_eq!(s.tab_folder(i), Some(&PathBuf::from(name)));
            }
            assert_eq!(s.tab_progress(1), Some((3, 4)));
        }
    }
    #[test]
    fn reorder_preserves_active_session_and_history() {
        use ViewerCommand::*;
        let (mut s, io, _) = setup();
        s.execute(OpenRoot("r".into()));
        s.poll();
        folder(&io, s.generation(), "r", 3);
        s.poll();
        for name in ["r/a", "r/b", "r/c"] {
            s.execute(BackgroundFolder(name.into()));
        }
        s.poll();
        s.execute(OpenItem(1));
        let generation = s.generation();
        let mut order = ["r", "r/a", "r/b", "r/c"].to_vec();
        for from in 0..4 {
            for to in 0..4 {
                s.execute(MoveTab(from, to));
                let moved = order.remove(from);
                order.insert(to, moved);
                for (i, name) in order.iter().enumerate() {
                    assert_eq!(s.tab_folder(i), Some(&PathBuf::from(name)));
                }
                assert_eq!(order[s.active_index()], "r");
                assert_eq!(s.state().selected, Some(1));
                assert_eq!(s.generation(), generation);
            }
        }
        s.execute(MoveTab(4, 0));
        s.execute(MoveTab(0, 4));
        s.execute(ShowList);
        assert!(s.can_navigate(Step::Forward));
        s.execute(Navigate(Step::Forward));
        assert_eq!(s.state().selected, Some(1));
    }
    #[test]
    fn document_stays_out_of_the_image_list() {
        use crate::{application::ports::BackgroundEvent, domain::image::ImageMetadata};
        use ViewerCommand::*;
        let (mut s, io, _) = setup();
        s.execute(OpenRoot("r".into()));
        s.poll();
        folder(&io, s.generation(), "r", 2);
        if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
            contents.folders.push("r/sub".into());
            contents.documents.push("r/story.epub".into());
        }
        s.poll();
        s.execute(OpenItem(1));
        assert!(s.state().viewing);
        assert_eq!(s.document_path(), Some(&PathBuf::from("r/story.epub")));
        assert_eq!(s.view_count(), 0);
        s.poll();
        assert_eq!(io.borrow().outlines.len(), 1);
        io.borrow_mut().events.push(BackgroundEvent::Frames {
            generation: s.generation(),
            path: "r/story.epub".into(),
            result: Ok(vec![
                ImageMetadata {
                    width: 4,
                    height: 8,
                },
                ImageMetadata {
                    width: 8,
                    height: 4,
                },
            ]),
        });
        s.poll();
        assert_eq!(s.view_count(), 2);
        s.execute(Next);
        assert_eq!(s.state().selected, Some(1));
        assert_eq!(s.document_path(), Some(&PathBuf::from("r/story.epub")));
        s.execute(ShowList);
        assert!(!s.state().viewing);
        assert_eq!(s.list_selection(), Some(1));
        s.execute(BackgroundItem(1));
        s.execute(SelectTab(1));
        assert!(!s.can_navigate(Step::Back));
        assert_eq!(s.document_path(), Some(&PathBuf::from("r/story.epub")));
    }
}
