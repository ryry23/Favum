use super::ViewerService;
use crate::{
    application::{
        browsing::FolderContents,
        loading::DecodedImage,
        navigation::{Destination, Visit},
        ports::{TabPreviewRequest, TabPreviewTarget},
        viewing::{TabKind, ViewerState, tab::TabState},
    },
    domain::navigation::{Step, contains},
};
use std::{path::PathBuf, sync::Arc};

impl ViewerService {
    pub fn tab_count(&self) -> usize {
        self.background_tabs.tabs.len()
            + usize::from(self.folder().is_some() || self.tab.favorites_list)
    }
    pub fn tab_kind(&self, i: usize) -> TabKind {
        let Some(tab) = self.tab_at(i) else {
            return TabKind::Folder;
        };
        if tab.favorites_list {
            TabKind::FavoritesList
        } else if !tab.viewer.viewing {
            TabKind::Folder
        } else if tab.document.is_some() {
            TabKind::Document
        } else if tab.media.is_some() {
            TabKind::Media
        } else if tab.image().is_some() {
            TabKind::Image
        } else {
            TabKind::Folder
        }
    }
    pub fn tab_tip_path(&self, i: usize) -> Option<&PathBuf> {
        match self.tab_kind(i) {
            TabKind::FavoritesList => None,
            TabKind::Folder => self.tab_folder(i),
            _ => self.tab_at(i)?.image(),
        }
    }
    pub fn tab_label(&self, i: usize) -> String {
        let path = match self.tab_kind(i) {
            TabKind::FavoritesList => return "お気に入り".into(),
            TabKind::Image | TabKind::Document | TabKind::Media => self.tab_tip_path(i),
            _ => self.tab_folder(i),
        };
        path.map(|p| {
            p.file_name()
                .unwrap_or(p.as_os_str())
                .to_string_lossy()
                .into_owned()
        })
        .unwrap_or_else(|| "一覧".into())
    }
    fn tab_preview_target(&self, i: usize) -> Option<TabPreviewTarget> {
        let tab = self.tab_at(i)?;
        let frame = match self.tab_kind(i) {
            TabKind::Image => None,
            TabKind::Document => Some(tab.viewer.selected.unwrap_or(0) as u32),
            _ => return None,
        };
        Some(TabPreviewTarget {
            root: tab.root.clone()?,
            path: tab.image()?.clone(),
            frame,
        })
    }
    pub fn update_tab_preview(&mut self, index: Option<usize>, edge: u32) -> Option<u64> {
        let target = index.and_then(|i| self.tab_preview_target(i));
        let edge = edge.clamp(1, 512);
        if let Some(request) = &self.preview_request {
            if Some(&request.target) == target.as_ref() && request.edge == edge {
                return Some(request.id);
            }
        } else if target.is_none() {
            return None;
        }
        self.preview_id = self.preview_id.wrapping_add(1);
        self.preview_result = None;
        self.preview_request = target.map(|target| TabPreviewRequest {
            id: self.preview_id,
            target,
            edge,
        });
        self.backend
            .request_tab_preview(self.preview_request.clone());
        self.preview_request.as_ref().map(|r| r.id)
    }
    pub fn take_tab_preview(&mut self) -> Option<DecodedImage> {
        self.preview_result.take()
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
    pub fn tab_progress(&self, i: usize) -> Option<(usize, usize)> {
        let tab = self.tab_at(i)?;
        if tab.document.is_some() {
            let selected = tab.viewer.selected?;
            return (tab.frames > 0).then_some((selected + 1, tab.frames));
        }
        if tab.media.is_some() {
            return None;
        }
        Some((tab.viewer.selected? + 1, tab.current()?.images.len()))
    }
    fn swap_tab(&mut self, next: TabState) -> TabState {
        self.suspend();
        let mut old = std::mem::replace(&mut self.tab, next);
        // Share scanned tree nodes, retaining each background tab's own folder snapshot.
        let keep = old.folder().cloned();
        for (path, contents) in std::mem::take(&mut old.browser.contents) {
            if Some(&path) == keep.as_ref() {
                old.browser.contents.insert(path.clone(), contents.clone());
            }
            self.tab.browser.contents.entry(path).or_insert(contents);
        }
        for (path, image) in std::mem::take(&mut old.browser.covers) {
            if Some(&path) == keep.as_ref() {
                old.browser.covers.insert(path.clone(), image.clone());
            }
            self.tab.browser.covers.entry(path).or_insert(image);
        }
        for (path, folders) in std::mem::take(&mut old.browser.branches) {
            if Some(&path) == keep.as_ref() {
                old.browser.branches.insert(path.clone(), folders.clone());
            }
            self.tab.browser.branches.entry(path).or_insert(folders);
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
        self.select_tab_with(index, true);
    }
    pub(super) fn select_tab_with(&mut self, index: usize, reveal: bool) {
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
        if reveal {
            self.reveal_current();
        }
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
            self.tab.clear_open();
            self.tab.browser.selection = None;
            self.tab.favorites_list = false;
            self.activate();
        } else {
            self.active = index.min(self.background_tabs.tabs.len() - 1);
            let next = self.background_tabs.tabs.remove(self.active);
            self.swap_tab(next);
            self.reveal_current();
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
            self.tab.clear_open();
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
            self.tab.media = None;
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
        let was_document = self.tab.document.is_some() || self.tab.media.is_some();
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
        self.tab.clear_open();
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
            if self.tab.favorites_list {
                if background {
                    self.queue_own_root(folder.clone(), false);
                } else {
                    self.open_nav(folder.clone());
                }
            } else if background {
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
                self.insert_beside(tab, false);
            } else {
                self.suspend();
                self.tab.show_document(path, true);
                self.activate();
            }
            self.save();
        } else if let Some(index) = c.media_index(i) {
            let path = c.media[index].clone();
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
                tab.show_media(path, false);
                self.insert_beside(tab, false);
            } else {
                self.suspend();
                self.tab.show_media(path, true);
                self.activate();
            }
            self.save();
        } else if let Some(index) = c.image_index(i) {
            self.open_image_tab(c, index, background);
        }
    }
    fn open_image_tab(&mut self, contents: Arc<FolderContents>, index: usize, background: bool) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        let mut tab = TabState {
            root: self.root().cloned(),
            ..Default::default()
        };
        tab.nav.history.commit(folder.clone(), None);
        // An image tab starts at the image, with no gallery entry to return to.
        tab.browser.contents.insert(folder, contents);
        tab.viewer = ViewerState {
            viewing: true,
            selected: Some(index),
            ..Default::default()
        };
        tab.record_image();
        self.insert_beside(tab, !background);
    }
    pub(super) fn show_image_folder(&mut self) {
        if self.tab.document.is_some() || self.tab.media.is_some() || !self.tab.viewer.viewing {
            return;
        }
        let image = self.tab.image().cloned();
        let contents = self.current_contents();
        self.tab.viewer = Default::default();
        self.tab.frames = 0;
        if let (Some(contents), Some(image)) = (contents, image) {
            self.tab.browser.selection = contents.index_of(&image);
        }
        self.activate();
        self.save();
    }
    pub(super) fn queue_folder(&mut self, path: PathBuf) {
        let Some(root) = self.root_for(&path) else {
            return;
        };
        self.enqueue(path.clone(), Destination::Folder(root, path), false, false);
    }
    pub(super) fn queue_own_root(&mut self, path: PathBuf, foreground: bool) {
        let requested = path.clone();
        self.enqueue(requested, Destination::Root(path), foreground, true);
    }
    fn enqueue(
        &mut self,
        requested: PathBuf,
        destination: Destination,
        foreground: bool,
        own_root: bool,
    ) {
        self.background_tabs.sequence += 1;
        let id = u64::MAX - self.background_tabs.sequence;
        self.background_tabs
            .queue
            .push_back(super::background_tabs::PendingOpen {
                id,
                requested,
                result: None,
                foreground,
                own_root,
            });
        self.backend.visit(id, destination);
    }
    pub(super) fn background_visit(&mut self, id: u64, result: Result<Visit, String>) {
        let Some(entry) = self.background_tabs.queue.iter_mut().find(|e| e.id == id) else {
            return;
        };
        entry.result = Some(result);
        while self
            .background_tabs
            .queue
            .front()
            .is_some_and(|e| e.result.is_some())
        {
            let pending = self.background_tabs.queue.pop_front().unwrap();
            let visit = match pending.result.unwrap() {
                Ok(v) => v,
                Err(e) => {
                    self.error = Some(e);
                    continue;
                }
            };
            if !contains(&visit.root, &visit.folder) {
                continue;
            }
            let accepted = if pending.own_root {
                visit.root == visit.folder
            } else {
                self.root() == Some(&visit.root) && pending.requested == visit.folder
            };
            if !accepted {
                continue;
            }
            if pending.own_root {
                self.align_opened(&pending.requested, &visit.root);
            }
            let opened = visit.folder.clone();
            let mut tab = TabState::default();
            tab.reset_root(visit.root);
            tab.arrive(visit.folder, visit.contents);
            self.remember_recent(opened);
            self.insert_beside(tab, pending.foreground);
            self.save();
        }
    }
    pub(super) fn insert_beside(&mut self, tab: TabState, foreground: bool) {
        if self.tab_count() == 0 {
            self.swap_tab(tab);
            return;
        }
        let index = self.active + 1;
        self.background_tabs.tabs.insert(self.active, tab);
        if foreground {
            self.select_tab_with(index, false);
        } else {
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
    fn preview_tracks_only_latest_hover_and_uses_background_root() {
        use crate::application::{loading::DecodedImage, ports::BackgroundEvent, viewing::TabKind};
        use ViewerCommand::*;
        let (mut s, io, _) = setup();
        s.execute(OpenRoot("r".into()));
        s.poll();
        folder(&io, s.generation(), "r", 2);
        s.poll();
        assert_eq!(s.tab_kind(0), TabKind::Folder);
        assert_eq!(s.update_tab_preview(Some(0), 256), None);
        s.execute(BackgroundItem(0));
        s.execute(BackgroundItem(1));
        assert_eq!(s.tab_kind(1), TabKind::Image);
        assert_eq!(s.tab_label(1), "1.png");
        s.execute(OpenRoot("elsewhere".into()));
        s.poll();
        let a = s.update_tab_preview(Some(1), 256).unwrap();
        assert_eq!(s.update_tab_preview(Some(1), 256), Some(a));
        assert_eq!(io.borrow().previews.len(), 1);
        assert_eq!(
            io.borrow().previews[0].as_ref().unwrap().target.root,
            PathBuf::from("r")
        );
        assert_ne!(s.root(), Some(&PathBuf::from("r")));
        let b = s.update_tab_preview(Some(2), 1024).unwrap();
        assert_eq!(io.borrow().previews[1].as_ref().unwrap().edge, 512);
        let result = |id, byte| BackgroundEvent::TabPreview {
            id,
            result: Ok(DecodedImage::rgba([1, 1], vec![byte; 4])),
        };
        io.borrow_mut().events.extend([result(b, 2), result(a, 1)]);
        s.poll();
        assert_eq!(s.take_tab_preview().unwrap().rgba, vec![2; 4]);
        s.update_tab_preview(None, 256);
        io.borrow_mut().events.push(result(b, 3));
        s.poll();
        assert!(s.take_tab_preview().is_none());
    }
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
        assert_eq!(s.tab_count(), 2);
        assert!(s.state().viewing);
        s.execute(Navigate(Step::Back));
        assert!(s.state().viewing);
        s.execute(Navigate(Step::Up));
        assert!(!s.state().viewing);
        assert_eq!(s.folder().cloned(), Some("root/b".into()));
        assert_eq!(s.list_selection(), Some(3));
        s.execute(SelectTab(0));
        assert_eq!(s.restore_position().0, 150.);
        assert!(!s.state().viewing);
        s.execute(Navigate(Step::Back));
        s.poll();
        assert_eq!(s.folder().cloned(), Some("root".into()));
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
        s.execute(SelectTab(2));
        assert_eq!(s.state().selected, Some(2));
        s.execute(Next);
        s.execute(SelectTab(1));
        assert_eq!(s.folder().cloned(), Some("r/sub".into()));
        s.execute(CloseTab(0));
        s.execute(CloseTab(0));
        assert_eq!(s.state().selected, Some(3));
        assert!(!s.can_navigate(Step::Back));
        s.execute(Navigate(Step::Back));
        s.execute(ShowList);
        assert!(s.state().viewing);
        assert_eq!(s.state().selected, Some(3));
        s.execute(OpenFolder("r".into()));
        s.poll();
        assert_eq!(s.tab_count(), 2);
        assert_eq!(s.active_index(), 1);
        assert!(!s.state().viewing);
        assert_eq!(s.folder().cloned(), Some("r".into()));
        s.execute(SelectTab(0));
        assert!(s.state().viewing);
        assert_eq!(s.state().selected, Some(3));
        s.execute(CloseTab(1));
        s.execute(CloseTab(0));
        assert_eq!(s.tab_count(), 0);
        assert!(s.folder().is_none());
        assert_eq!(s.root().cloned(), Some("r".into()));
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
            for (i, name) in ["r", "r/b", "r/a", "r"].iter().enumerate() {
                assert_eq!(s.tab_folder(i), Some(&PathBuf::from(name)));
            }
            assert_eq!(s.tab_progress(3), Some((3, 4)));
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
        let mut order = ["r", "r", "r/c", "r/b", "r/a"].to_vec();
        for from in 0..5 {
            for to in 0..5 {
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
        s.execute(Navigate(Step::Up));
        assert!(!s.state().viewing);
        assert_eq!(s.folder().cloned(), Some(PathBuf::from("r")));
        assert_eq!(s.list_selection(), Some(1));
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
            contents.media.push("r/clip.mp4".into());
        }
        s.poll();
        s.execute(OpenItem(1));
        assert!(s.state().viewing);
        assert_eq!(s.tab_label(s.active_index()), "story.epub");
        assert_eq!(
            s.tab_preview_target(s.active_index()).unwrap().frame,
            Some(0)
        );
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
        assert_eq!(
            s.tab_preview_target(s.active_index()).unwrap().frame,
            Some(1)
        );
        assert_eq!(s.document_path(), Some(&PathBuf::from("r/story.epub")));
        s.execute(ShowList);
        assert!(!s.state().viewing);
        assert_eq!(s.list_selection(), Some(1));
        s.execute(BackgroundItem(1));
        s.execute(SelectTab(1));
        assert!(!s.can_navigate(Step::Back));
        assert_eq!(s.document_path(), Some(&PathBuf::from("r/story.epub")));
    }
    #[test]
    fn media_opens_in_the_same_tab_and_stays_stopped() {
        use ViewerCommand::*;
        let (mut s, io, saved) = setup();
        s.execute(OpenRoot("r".into()));
        s.poll();
        folder(&io, s.generation(), "r", 2);
        if let crate::application::ports::BackgroundEvent::Folder { contents, .. } =
            &mut io.borrow_mut().events[0]
        {
            contents.media.push("r/clip.mp4".into());
        }
        s.poll();
        s.execute(OpenItem(0));
        assert!(s.state().viewing);
        assert_eq!(s.tab_label(s.active_index()), "clip.mp4");
        assert!(s.tab_preview_target(s.active_index()).is_none());
        assert_eq!(s.media_path(), Some(&PathBuf::from("r/clip.mp4")));
        assert_eq!(s.view_count(), 0);
        s.poll();
        assert_eq!(io.borrow().media_opens.len(), 1);
        assert!(!s.media().playing);
        s.execute(TogglePlayback);
        assert!(s.media().playing);
        s.execute(SeekMedia(0.5));
        assert_eq!(s.media().position, 5.);
        s.execute(SetVolume(0.4));
        assert_eq!(s.media().volume, 0.4);
        assert_eq!(saved.borrow().settings.volume, 0.4);
        s.execute(ShowList);
        s.poll();
        s.execute(OpenItem(0));
        s.poll();
        assert_eq!(s.media().volume, 0.4);
        s.execute(TogglePlayback);
        assert!(s.media().playing);
        s.execute(SeekMedia(0.5));
        assert_eq!(s.media().position, 5.);
        s.execute(ShowList);
        s.poll();
        assert!(!s.state().viewing);
        assert_eq!(s.list_selection(), Some(0));
        assert!(io.borrow().media.path.as_os_str().is_empty());
        s.execute(BackgroundItem(0));
        s.execute(SelectTab(1));
        s.poll();
        assert!(!s.can_navigate(crate::domain::navigation::Step::Back));
        assert_eq!(s.media_path(), Some(&PathBuf::from("r/clip.mp4")));
        assert!(!s.media().playing);
    }
}
