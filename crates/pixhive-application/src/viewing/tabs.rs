use super::ViewerService;
use crate::{
    browsing::FolderContents,
    loading::DecodedImage,
    navigation::{Destination, Visit},
    ports::TabPreviewRequest,
    viewing::{TabKind, ViewerState, tab::TabState},
};
use pixhive_domain::navigation::{Step, contains};
use std::{path::PathBuf, sync::Arc};

impl ViewerService {
    pub fn tab_count(&self) -> usize {
        self.background_tabs.tabs.len()
            + usize::from(
                self.folder().is_some()
                    || self.tab.content.is_root_list()
                    || self.tab.content.is_home(),
            )
    }
    pub fn tab_kind(&self, i: usize) -> TabKind {
        self.tab_at(i).map_or(TabKind::Folder, TabState::kind)
    }
    pub fn tab_tip_path(&self, i: usize) -> Option<&PathBuf> {
        self.tab_at(i)?.tip_path()
    }
    pub fn tab_label(&self, i: usize) -> String {
        let path = match self.tab_kind(i) {
            TabKind::Home => return "ホーム".into(),
            TabKind::FavoritesList => return "お気に入り".into(),
            TabKind::OpenedList => return "フォルダ".into(),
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
    fn tab_preview_target(&self, i: usize) -> Option<crate::ports::TabPreviewTarget> {
        self.tab_at(i)?.preview_target()
    }
    pub fn update_tab_preview(&mut self, index: Option<usize>, edge: u32) -> Option<u64> {
        let target = index.and_then(|i| self.tab_preview_target(i));
        let edge = edge.clamp(1, 512);
        if let Some(request) = &self.preview.request {
            if Some(&request.target) == target.as_ref() && request.edge == edge {
                return Some(request.id.get());
            }
        } else if target.is_none() {
            return None;
        }
        self.preview.id = self.preview.id.next();
        self.preview.result = None;
        self.preview.request = target.map(|target| TabPreviewRequest {
            id: self.preview.id,
            target,
            edge,
        });
        let request = self.preview.request.clone();
        self.effects
            .push(crate::effect::Effect::TabPreview(request));
        self.flush_effects();
        self.preview.request.as_ref().map(|r| r.id.get())
    }
    pub fn take_tab_preview(&mut self) -> Option<DecodedImage> {
        self.preview.take_result()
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
        self.tab_at(i)?.progress()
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
        for i in &mut self.model.mru {
            if *i == from {
                *i = to;
            } else if from < *i && *i <= to {
                *i -= 1;
            } else if to <= *i && *i < from {
                *i += 1;
            }
        }
        // The selected tab stays mounted. Only its position changes.
        if from == self.active {
            self.active = to;
            self.save();
            return;
        }
        let tab = self
            .model
            .background_tabs
            .tabs
            .remove(from - usize::from(from > self.model.active));
        if from < self.model.active && self.model.active <= to {
            self.model.active -= 1;
        } else if to <= self.model.active && self.model.active < from {
            self.model.active += 1;
        }
        self.model
            .background_tabs
            .tabs
            .insert(to - usize::from(to > self.model.active), tab);
        self.save();
    }
    pub(super) fn select_tab(&mut self, index: usize) {
        self.select_tab_with(index, true);
    }
    pub(super) fn select_tab_with(&mut self, index: usize, reveal: bool) {
        if index == self.active || index >= self.tab_count() {
            return;
        }
        let prev = self.model.active;
        self.model.mru.retain(|&i| i != prev && i != index);
        self.model.mru.push(prev);
        let next = self
            .model
            .background_tabs
            .tabs
            .remove(index - usize::from(index > self.model.active));
        let old = self.swap_tab(next);
        // The selected tab is absent from the background tabs, shifting every tab to its right.
        let background_index = self.model.active - usize::from(index < self.model.active);
        self.model
            .background_tabs
            .tabs
            .insert(background_index, old);
        self.model.active = index;
        if reveal {
            self.reveal_current();
        }
        self.save();
    }
    pub(super) fn close_tab(&mut self, index: usize) {
        if index >= self.tab_count() {
            return;
        }
        self.model.mru.retain(|&i| i != index);
        for i in &mut self.model.mru {
            if *i > index {
                *i -= 1;
            }
        }
        if index != self.model.active {
            self.model
                .background_tabs
                .tabs
                .remove(index - usize::from(index > self.model.active));
            if index < self.model.active {
                self.model.active -= 1;
            }
        } else if self.model.background_tabs.tabs.is_empty() {
            if self.model.tab.content.is_home() {
                return;
            }
            self.model.mru.clear();
            self.suspend();
            self.model.tab.root = None;
            self.model.tab.nav = Default::default();
            self.model.tab.content = super::tab_content::TabContent::Home;
            self.model.tab.browser.selection = None;
            self.activate();
        } else {
            let next_active = self
                .model
                .mru
                .pop()
                .filter(|&i| i < self.model.background_tabs.tabs.len());
            self.model.active =
                next_active.unwrap_or_else(|| if index > 0 { index - 1 } else { 0 });
            let next = self.model.background_tabs.tabs.remove(self.model.active);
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
            self.tab.content = super::tab_content::TabContent::Image(ViewerState {
                viewing: true,
                selected: Some(index),
                ..Default::default()
            });
            return;
        }
        if contents.documents.iter().any(|item| item == path) {
            self.tab.content = super::tab_content::TabContent::Document {
                path: path.clone(),
                frames: 0,
                viewer: ViewerState {
                    viewing: true,
                    selected: Some(0),
                    ..Default::default()
                },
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
        if step == Step::Forward
            && let Some(target_image) = self.tab.nav.history.target_image(step)
            && !c.images.iter().any(|img| img.path == target_image)
            && !c.documents.iter().any(|item| item == target_image)
            && !c.media.iter().any(|item| item == target_image)
        {
            self.tab.nav.history.skip(Step::Forward);
            return;
        }
        let selected = self.tab.content.viewer().and_then(|v| v.selected);
        let was_document =
            self.tab.content.document_path().is_some() || self.tab.content.media_path().is_some();
        if !self.tab.content.is_viewing() {
            let path = self
                .tab
                .browser
                .selection
                .and_then(|i| c.path_at(i).map(std::path::Path::to_path_buf));
            self.model
                .tab
                .nav
                .history
                .remember(path, self.model.tab.nav.offset);
        }
        self.suspend();
        self.tab.nav.step = Some(step);
        self.tab.browser.selection = self.tab.nav.arrived(folder, &c);
        self.tab.clear_open();
        self.restore_image();
        if !self.tab.content.is_viewing()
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
            if self.tab.content.is_root_list() {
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
            if background {
                self.open_image_tab(c, index, true);
            } else {
                self.suspend();
                self.tab.view(index);
                self.activate();
                self.save();
            }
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
        tab.content = super::tab_content::TabContent::Image(ViewerState {
            viewing: true,
            selected: Some(index),
            ..Default::default()
        });
        tab.record_image();
        self.insert_beside(tab, !background);
    }
    pub(super) fn show_image_folder(&mut self) {
        if !matches!(self.tab.content, super::tab_content::TabContent::Image(_)) {
            return;
        }
        let image = self.tab.image().cloned();
        let contents = self.current_contents();
        self.tab.clear_open();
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
        self.background_tabs.sequence = self.background_tabs.sequence.next();
        let id = crate::ids::OpenId::new(u64::MAX - self.background_tabs.sequence.get());
        self.background_tabs
            .queue
            .push_back(super::background_tabs::PendingOpen {
                id,
                requested,
                result: None,
                foreground,
                own_root,
            });
        self.effects.push(crate::effect::Effect::Visit {
            id: crate::ids::VisitId::new(id.get()),
            destination,
        });
        self.flush_effects();
    }
    pub(super) fn background_visit(
        &mut self,
        id: crate::ids::OpenId,
        result: Result<Visit, crate::error::ViewerError>,
    ) {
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
    pub(super) fn new_home_tab(&mut self) {
        let mut tab = TabState {
            content: super::tab_content::TabContent::Home,
            ..Default::default()
        };
        if self.tab_count() == 0 {
            self.swap_tab(tab);
            self.save();
            return;
        }
        let target = self.tab_count();
        let prev = self.model.active;
        self.model.mru.retain(|&i| i != prev);
        self.model.mru.push(prev);
        let old = self.swap_tab(std::mem::take(&mut tab));
        let bg_index = self.model.active;
        self.model.background_tabs.tabs.insert(bg_index, old);
        self.model.active = target;
        self.save();
    }
    pub(super) fn insert_beside(&mut self, tab: TabState, foreground: bool) {
        if self.tab_count() == 0 {
            self.swap_tab(tab);
            return;
        }
        let index = self.model.active + 1;
        for i in &mut self.model.mru {
            if *i >= index {
                *i += 1;
            }
        }
        self.model
            .background_tabs
            .tabs
            .insert(self.model.active, tab);
        if foreground {
            self.select_tab_with(index, false);
        } else {
            self.save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::harness::{folder, setup};
    use crate::viewing::ViewerCommand;
    use pixhive_domain::navigation::Step;
    use std::path::PathBuf;
    #[test]
    fn preview_tracks_only_latest_hover_and_uses_background_root() {
        use crate::{loading::DecodedImage, ports::BackgroundEvent, viewing::TabKind};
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
            id: crate::ids::PreviewId::new(id),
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
        assert_eq!(s.tab_count(), 1);
        assert!(s.state().viewing);
        assert!(s.can_navigate(Step::Back));
        s.execute(Navigate(Step::Back));
        assert!(!s.state().viewing);
        assert_eq!(s.restore_position().0, 150.);
        assert_eq!(s.folder().cloned(), Some("root/b".into()));
        assert!(s.can_navigate(Step::Forward));
        s.execute(Navigate(Step::Forward));
        assert!(s.state().viewing);
        assert_eq!(s.state().selected, Some(3));
        s.execute(Navigate(Step::Back));
        assert!(!s.state().viewing);
        s.execute(Navigate(Step::Back));
        s.poll();
        assert_eq!(s.folder().cloned(), Some("root".into()));
    }
    #[test]
    fn forward_to_missing_image_skips_history_and_stays_in_list() {
        use ViewerCommand::*;
        let (mut s, io, _) = setup();
        s.execute(OpenRoot("root".into()));
        s.poll();
        folder(&io, s.generation(), "root", 5);
        s.poll();
        s.execute(OpenItem(1));
        s.execute(Next);
        s.execute(Navigate(Step::Back));
        assert!(!s.state().viewing);
        assert!(s.can_navigate(Step::Forward));
        s.execute(RefreshFolder);
        s.poll();
        folder(&io, s.generation(), "root", 1);
        s.poll();
        s.execute(Navigate(Step::Forward));
        assert!(!s.state().viewing);
        assert!(!s.can_navigate(Step::Forward));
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
        assert_eq!(s.tab_count(), 1);
        assert_eq!(s.active_index(), 0);
        assert!(!s.state().viewing);
        assert_eq!(s.folder().cloned(), Some("r".into()));
        s.execute(CloseTab(0));
        assert_eq!(s.tab_count(), 1);
        assert_eq!(s.tab_kind(0), crate::viewing::TabKind::Home);
        assert!(s.folder().is_none());
        for step in [Step::Back, Step::Forward, Step::Up] {
            assert!(!s.can_navigate(step));
        }
        s.execute(BackgroundFolder("outside".into()));
        s.poll();
        assert_eq!(s.tab_count(), 1);
        s.execute(BackgroundFolder("r/sub".into()));
        s.poll();
        assert_eq!(s.tab_count(), 1);
        s.execute(CloseTab(0));
        assert_eq!(s.tab_count(), 1);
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
        let mut order = ["r", "r/c", "r/b", "r/a"].to_vec();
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
        s.execute(Navigate(Step::Up));
        assert!(!s.state().viewing);
        assert_eq!(s.folder().cloned(), Some(PathBuf::from("r")));
        assert_eq!(s.list_selection(), Some(1));
    }
    #[test]
    fn document_stays_out_of_the_image_list() {
        use crate::ports::BackgroundEvent;
        use ViewerCommand::*;
        use pixhive_domain::image::ImageMetadata;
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
            generation: crate::ids::Generation::new(s.generation()),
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
        if let crate::ports::BackgroundEvent::Folder { contents, .. } =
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
        assert!(!s.can_navigate(pixhive_domain::navigation::Step::Back));
        assert_eq!(s.media_path(), Some(&PathBuf::from("r/clip.mp4")));
        assert!(!s.media().playing);
    }

    #[test]
    fn tab_kind_operation_table_covers_all_five_kinds() {
        use crate::{ports::BackgroundEvent, viewing::TabKind};
        use ViewerCommand::*;
        use pixhive_domain::{image::ImageMetadata, viewing::DisplayMode};

        #[derive(Clone, Copy)]
        enum Op {
            Next,
            Previous,
            Up,
            Back,
            Seek(usize),
            ShowList,
            OpenItem(usize),
            SelectTab(usize),
            CloseTab(usize),
            SetDisplayMode(DisplayMode),
        }

        #[derive(Clone, Copy, Debug, PartialEq)]
        struct Expected {
            kind: TabKind,
            viewing: bool,
            selected: Option<usize>,
            list_selection: Option<usize>,
            tab_count: usize,
            can_back: bool,
            can_up: bool,
        }

        // Builds a service whose active tab is in the requested `TabKind`,
        // plus one background tab at index 0 ("root") so `SelectTab(0)` / `CloseTab` work uniformly.
        // Active tab is always at index 1 (`tab_count == 2`) before `op` runs:
        // - Folder: active tab at `root/sub` (entered from `root`), with 1 folder, 1 epub, 1 mp4, 3 images (6 items total), selection = Some(1)
        // - FavoritesList: active tab is FavoritesList (2 favorites: `fav/a`, `fav/b`), selection = Some(0)
        // - Image: active tab opened from `root/sub` via `OpenItem(4)` (image index 1 of 3); note `tab_count == 3`, so we close tab 1 to keep `tab_count == 2` and active == 1!
        // - Document: active tab opened `root/sub/book.epub` in-place via `OpenItem(1)` with 3 frames loaded, at frame 1
        // - Media: active tab opened `root/sub/clip.mp4` in-place via `OpenItem(2)`
        let build = |kind: TabKind| {
            let (mut s, io, _) = setup();
            s.execute(OpenRoot("root".into()));
            s.poll();
            s.execute(AddFavorite("root/fav_a".into()));
            s.execute(AddFavorite("root/fav_b".into()));
            s.execute(BackgroundFolder("root".into()));
            s.poll();
            // Tab 0 is "root" (active), Tab 1 is "root" (background). Select Tab 1 and enter "root/sub".
            s.execute(SelectTab(1));
            s.execute(OpenFolder("root/sub".into()));
            s.poll();
            folder(&io, s.generation(), "root/sub", 3);
            if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
                contents.folders.push("root/sub/child".into());
                contents.documents.push("root/sub/book.epub".into());
                contents.media.push("root/sub/clip.mp4".into());
            }
            s.poll();
            // Item indices in `root/sub`: 0 = child folder, 1 = book.epub, 2 = clip.mp4, 3 = 0.png, 4 = 1.png, 5 = 2.png.
            match kind {
                TabKind::Home => {
                    s.execute(NewHomeTab);
                }
                TabKind::Folder => {
                    s.execute(Next); // None (default 0) + 1 => selection = Some(1)
                }
                TabKind::FavoritesList => {
                    s.execute(OpenFavoritesIndex);
                    s.execute(Previous); // None (default 0) - 1 => selection = Some(0)
                }
                TabKind::OpenedList => {
                    s.execute(OpenOpenedIndex);
                    s.execute(Previous);
                }
                TabKind::Image => {
                    s.execute(OpenItem(4)); // opens image in the current tab (index 1)
                }
                TabKind::Document => {
                    s.execute(OpenItem(1));
                    s.poll();
                    io.borrow_mut().events.push(BackgroundEvent::Frames {
                        generation: crate::ids::Generation::new(s.generation()),
                        path: "root/sub/book.epub".into(),
                        result: Ok(vec![
                            ImageMetadata {
                                width: 400,
                                height: 600,
                            };
                            3
                        ]),
                    });
                    s.poll();
                    s.execute(Next); // selected = Some(1) of 3 frames
                }
                TabKind::Media => {
                    s.execute(OpenItem(2));
                    s.poll();
                }
            }
            assert_eq!(s.tab_count(), 2);
            assert_eq!(s.active_index(), 1);
            assert_eq!(s.tab_kind(s.active_index()), kind);
            (s, io)
        };

        let cases: &[(&str, TabKind, Op, Expected)] = &[
            // --- TabKind::Folder ---
            (
                "Folder: Next moves list selection forward",
                TabKind::Folder,
                Op::Next,
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: Some(2),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Folder: Previous moves list selection backward",
                TabKind::Folder,
                Op::Previous,
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: Some(0),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Folder: Up navigates to parent folder",
                TabKind::Folder,
                Op::Up,
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: None,
                    tab_count: 2,
                    can_back: true,
                    can_up: false,
                },
            ),
            (
                "Folder: Back navigates to previous folder",
                TabKind::Folder,
                Op::Back,
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: None,
                    tab_count: 2,
                    can_back: false,
                    can_up: false,
                },
            ),
            (
                "Folder: Seek is ignored while on list",
                TabKind::Folder,
                Op::Seek(2),
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: Some(1),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Folder: ShowList is a no-op on list",
                TabKind::Folder,
                Op::ShowList,
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: Some(1),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Folder: OpenItem(image) opens a new foreground Image tab without Back history",
                TabKind::Folder,
                Op::OpenItem(3),
                Expected {
                    kind: TabKind::Image,
                    viewing: true,
                    selected: Some(0),
                    list_selection: Some(3),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Folder: OpenItem(document) opens Document in the same tab with Back history",
                TabKind::Folder,
                Op::OpenItem(1),
                Expected {
                    kind: TabKind::Document,
                    viewing: true,
                    selected: Some(0),
                    list_selection: Some(1),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Folder: OpenItem(media) opens Media in the same tab with Back history",
                TabKind::Folder,
                Op::OpenItem(2),
                Expected {
                    kind: TabKind::Media,
                    viewing: true,
                    selected: Some(0),
                    list_selection: Some(2),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Folder: SelectTab switches to tab 0",
                TabKind::Folder,
                Op::SelectTab(0),
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: None,
                    tab_count: 2,
                    can_back: false,
                    can_up: false,
                },
            ),
            (
                "Folder: CloseTab(1) closes active tab and activates tab 0",
                TabKind::Folder,
                Op::CloseTab(1),
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: None,
                    tab_count: 1,
                    can_back: false,
                    can_up: false,
                },
            ),
            (
                "Folder: SetDisplayMode updates mode while staying on list",
                TabKind::Folder,
                Op::SetDisplayMode(DisplayMode::ToLeft),
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: Some(1),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            // --- TabKind::FavoritesList ---
            (
                "FavoritesList: Next moves selection within favorites",
                TabKind::FavoritesList,
                Op::Next,
                Expected {
                    kind: TabKind::FavoritesList,
                    viewing: false,
                    selected: None,
                    list_selection: Some(1),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "FavoritesList: Previous clamps at first favorite",
                TabKind::FavoritesList,
                Op::Previous,
                Expected {
                    kind: TabKind::FavoritesList,
                    viewing: false,
                    selected: None,
                    list_selection: Some(0),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "FavoritesList: ShowList is ignored",
                TabKind::FavoritesList,
                Op::ShowList,
                Expected {
                    kind: TabKind::FavoritesList,
                    viewing: false,
                    selected: None,
                    list_selection: Some(0),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "FavoritesList: Seek is ignored",
                TabKind::FavoritesList,
                Op::Seek(1),
                Expected {
                    kind: TabKind::FavoritesList,
                    viewing: false,
                    selected: None,
                    list_selection: Some(0),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "FavoritesList: OpenItem(0) selects existing nearest list tab and navigates within it",
                TabKind::FavoritesList,
                Op::OpenItem(0),
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: None,
                    tab_count: 2,
                    can_back: false,
                    can_up: false,
                },
            ),
            (
                "FavoritesList: Back returns to previous folder",
                TabKind::FavoritesList,
                Op::Back,
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: None,
                    tab_count: 2,
                    can_back: false,
                    can_up: false,
                },
            ),
            (
                "FavoritesList: Up navigates to parent of tab's underlying history",
                TabKind::FavoritesList,
                Op::Up,
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: None,
                    tab_count: 2,
                    can_back: true,
                    can_up: false,
                },
            ),
            (
                "FavoritesList: SelectTab(0) switches to folder tab",
                TabKind::FavoritesList,
                Op::SelectTab(0),
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: None,
                    tab_count: 2,
                    can_back: false,
                    can_up: false,
                },
            ),
            (
                "FavoritesList: CloseTab(1) closes favorites tab",
                TabKind::FavoritesList,
                Op::CloseTab(1),
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: None,
                    tab_count: 1,
                    can_back: false,
                    can_up: false,
                },
            ),
            // --- TabKind::Image (images only: documents & media excluded from image sequence!) ---
            (
                "Image: Next advances within images only (1 -> 2 of 3)",
                TabKind::Image,
                Op::Next,
                Expected {
                    kind: TabKind::Image,
                    viewing: true,
                    selected: Some(2),
                    list_selection: Some(4),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Image: Previous steps back within images only (1 -> 0, skipping media & epub)",
                TabKind::Image,
                Op::Previous,
                Expected {
                    kind: TabKind::Image,
                    viewing: true,
                    selected: Some(0),
                    list_selection: Some(4),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Image: Seek jumps to target image index",
                TabKind::Image,
                Op::Seek(2),
                Expected {
                    kind: TabKind::Image,
                    viewing: true,
                    selected: Some(2),
                    list_selection: Some(4),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Image: ShowList (Esc) does NOT return to list for an image tab opened from list",
                TabKind::Image,
                Op::ShowList,
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: Some(4),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Image: Back is a no-op because image tab has no back history",
                TabKind::Image,
                Op::Back,
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: Some(4),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Image: Up transitions image tab to its folder list and selects that image item",
                TabKind::Image,
                Op::Up,
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: Some(4),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Image: OpenItem is ignored while viewing",
                TabKind::Image,
                Op::OpenItem(0),
                Expected {
                    kind: TabKind::Image,
                    viewing: true,
                    selected: Some(1),
                    list_selection: Some(4),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Image: SetDisplayMode keeps viewing image",
                TabKind::Image,
                Op::SetDisplayMode(DisplayMode::ToLeft),
                Expected {
                    kind: TabKind::Image,
                    viewing: true,
                    selected: Some(1),
                    list_selection: Some(4),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Image: SelectTab(0) switches to folder tab leaving image tab intact",
                TabKind::Image,
                Op::SelectTab(0),
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: None,
                    tab_count: 2,
                    can_back: false,
                    can_up: false,
                },
            ),
            (
                "Image: CloseTab(1) closes image tab",
                TabKind::Image,
                Op::CloseTab(1),
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: None,
                    tab_count: 1,
                    can_back: false,
                    can_up: false,
                },
            ),
            // --- TabKind::Document ---
            (
                "Document: Next advances document frame",
                TabKind::Document,
                Op::Next,
                Expected {
                    kind: TabKind::Document,
                    viewing: true,
                    selected: Some(2),
                    list_selection: Some(1),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Document: Previous steps back document frame",
                TabKind::Document,
                Op::Previous,
                Expected {
                    kind: TabKind::Document,
                    viewing: true,
                    selected: Some(0),
                    list_selection: Some(1),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Document: Seek jumps to document frame",
                TabKind::Document,
                Op::Seek(0),
                Expected {
                    kind: TabKind::Document,
                    viewing: true,
                    selected: Some(0),
                    list_selection: Some(1),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Document: ShowList returns to folder list in the same tab with document selected",
                TabKind::Document,
                Op::ShowList,
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: Some(1),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Document: Back returns to folder list in the same tab",
                TabKind::Document,
                Op::Back,
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: Some(1),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Document: Up navigates to parent folder",
                TabKind::Document,
                Op::Up,
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: None,
                    tab_count: 2,
                    can_back: true,
                    can_up: false,
                },
            ),
            (
                "Document: OpenItem is ignored while viewing document",
                TabKind::Document,
                Op::OpenItem(3),
                Expected {
                    kind: TabKind::Document,
                    viewing: true,
                    selected: Some(1),
                    list_selection: Some(1),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Document: SetDisplayMode pairs portrait document frames into spread unit",
                TabKind::Document,
                Op::SetDisplayMode(DisplayMode::ToLeft),
                Expected {
                    kind: TabKind::Document,
                    viewing: true,
                    selected: Some(1),
                    list_selection: Some(1),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            // --- TabKind::Media ---
            (
                "Media: Next is ignored for media viewing",
                TabKind::Media,
                Op::Next,
                Expected {
                    kind: TabKind::Media,
                    viewing: true,
                    selected: Some(0),
                    list_selection: Some(2),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Media: Previous is ignored for media viewing",
                TabKind::Media,
                Op::Previous,
                Expected {
                    kind: TabKind::Media,
                    viewing: true,
                    selected: Some(0),
                    list_selection: Some(2),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Media: Seek(usize) is ignored for media viewing",
                TabKind::Media,
                Op::Seek(2),
                Expected {
                    kind: TabKind::Media,
                    viewing: true,
                    selected: Some(0),
                    list_selection: Some(2),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Media: ShowList returns to folder list in the same tab with media selected",
                TabKind::Media,
                Op::ShowList,
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: Some(2),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Media: Back returns to folder list in the same tab",
                TabKind::Media,
                Op::Back,
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: Some(2),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Media: Up navigates to parent folder",
                TabKind::Media,
                Op::Up,
                Expected {
                    kind: TabKind::Folder,
                    viewing: false,
                    selected: None,
                    list_selection: None,
                    tab_count: 2,
                    can_back: true,
                    can_up: false,
                },
            ),
            (
                "Media: OpenItem is ignored while viewing media",
                TabKind::Media,
                Op::OpenItem(3),
                Expected {
                    kind: TabKind::Media,
                    viewing: true,
                    selected: Some(0),
                    list_selection: Some(2),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
            (
                "Media: SetDisplayMode is ignored while viewing media",
                TabKind::Media,
                Op::SetDisplayMode(DisplayMode::ToLeft),
                Expected {
                    kind: TabKind::Media,
                    viewing: true,
                    selected: Some(0),
                    list_selection: Some(2),
                    tab_count: 2,
                    can_back: true,
                    can_up: true,
                },
            ),
        ];

        for (case, initial_kind, op, expected) in cases {
            let (mut s, _) = build(*initial_kind);
            match *op {
                Op::Next => s.execute(Next),
                Op::Previous => s.execute(Previous),
                Op::Up => s.execute(Navigate(Step::Up)),
                Op::Back => s.execute(Navigate(Step::Back)),
                Op::Seek(i) => s.execute(Seek(i)),
                Op::ShowList => s.execute(ShowList),
                Op::OpenItem(i) => s.execute(OpenItem(i)),
                Op::SelectTab(i) => s.execute(SelectTab(i)),
                Op::CloseTab(i) => s.execute(CloseTab(i)),
                Op::SetDisplayMode(m) => s.execute(SetDisplayMode(m)),
            }
            s.poll();
            let actual = Expected {
                kind: s.tab_kind(s.active_index()),
                viewing: s.state().viewing,
                selected: s.state().selected,
                list_selection: s.list_selection(),
                tab_count: s.tab_count(),
                can_back: s.can_navigate(Step::Back),
                can_up: s.can_navigate(Step::Up),
            };
            assert_eq!(actual, *expected, "{case}");
        }
    }
}
