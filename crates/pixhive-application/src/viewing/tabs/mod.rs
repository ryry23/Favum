// 閲覧タブの切り替え・開閉・並べ替え・引き継ぎの段取り（ViewerService 側）を1ファイルにまとめている。
// 添字計算と背面待ち行列は background_tabs.rs の Tabs へ分離済み。
use super::ViewerService;
use crate::{
    browsing::FolderContents,
    loading::DecodedImage,
    navigation::{Destination, Visit},
    viewing::{TabKind, ViewerState, tab::TabState},
};
use pixhive_domain::navigation::{Step, contains};
use std::{path::PathBuf, sync::Arc};

impl ViewerService {
    pub fn tab_count(&self) -> usize {
        if self.folder().is_some() || self.model.tab.content.is_home() {
            self.model.background_tabs.count()
        } else {
            self.model.background_tabs.count() - 1
        }
    }
    pub fn tab_kind(&self, i: usize) -> TabKind {
        self.tab_at(i).map_or(TabKind::Folder, TabState::kind)
    }
    pub fn tab_tip_path(&self, i: usize) -> Option<&PathBuf> {
        self.tab_at(i)?.tip_path()
    }
    pub fn tab_label(&self, i: usize) -> String {
        self.tab_at(i)
            .map_or_else(|| "一覧".into(), TabState::label)
    }
    pub(super) fn tab_preview_target(&self, i: usize) -> Option<crate::ports::TabPreviewTarget> {
        self.tab_at(i)?.preview_target()
    }
    pub fn update_tab_preview(&mut self, index: Option<usize>, edge: u32) -> Option<u64> {
        let target = index.and_then(|i| self.tab_preview_target(i));
        let (id, effect) = self.model.preview.update(target, edge);
        if let Some(request) = effect {
            self.model
                .effects
                .push(crate::effect::Effect::TabPreview(request));
            self.flush_effects();
        }
        id
    }
    pub fn take_tab_preview(&mut self) -> Option<DecodedImage> {
        self.model.preview.take_result()
    }
    pub(super) fn tab_at(&self, i: usize) -> Option<&TabState> {
        if i >= self.tab_count() {
            return None;
        }
        if i == self.model.background_tabs.active() {
            Some(&self.model.tab)
        } else {
            self.model.background_tabs.get(i)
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
        let mut old = std::mem::replace(&mut self.model.tab, next);
        // Share scanned tree nodes, retaining each background tab's own folder snapshot.
        let keep = old.folder().cloned();
        self.model
            .tab
            .browser
            .hand_over(&mut old.browser, keep.as_deref());
        self.activate();
        old
    }
    pub(super) fn move_tab(&mut self, from: usize, to: usize) {
        let count = self.tab_count();
        if from >= count || to >= count {
            return;
        }
        if self.model.background_tabs.reorder(from, to) {
            self.save();
        }
    }
    pub(super) fn select_tab(&mut self, index: usize) {
        self.select_tab_with(index, true);
    }
    pub(super) fn select_tab_with(&mut self, index: usize, reveal: bool) {
        if index >= self.tab_count() {
            return;
        }
        let Some(next) = self.model.background_tabs.take_for_select(index) else {
            return;
        };
        let old = self.swap_tab(next);
        self.model.background_tabs.put_back(old, index);
        if reveal {
            self.reveal_current();
        }
        self.save();
    }
    pub(super) fn close_tab(&mut self, index: usize) {
        if index >= self.tab_count() {
            return;
        }
        match self.model.background_tabs.close(index) {
            super::background_tabs::Closed::OutOfRange => return,
            super::background_tabs::Closed::Background => {}
            super::background_tabs::Closed::LastOne => {
                if self.model.tab.content.is_home() {
                    return;
                }
                self.model.background_tabs.clear_mru();
                self.suspend();
                self.model.tab.root = None;
                self.model.tab.nav = Default::default();
                self.model.tab.from_home = false;
                self.model.tab.content = super::tab_content::TabContent::Home;
                self.model.tab.browser.selection = None;
                self.activate();
            }
            super::background_tabs::Closed::SwitchTo(next) => {
                self.swap_tab(*next);
                self.reveal_current();
            }
        }
        self.save();
    }
    pub(super) fn restore_image(&mut self) {
        let Some(path) = self
            .model
            .tab
            .nav
            .history
            .current()
            .and_then(|e| e.image.as_ref())
        else {
            return;
        };
        let Some(contents) = self.model.tab.current() else {
            return;
        };
        if let Some(index) = contents.images.iter().position(|img| img.path == *path) {
            self.model.tab.content = super::tab_content::TabContent::Image(ViewerState {
                viewing: true,
                selected: Some(index),
                ..Default::default()
            });
            return;
        }
        if contents.documents.iter().any(|item| item == path) {
            self.model.tab.content = super::tab_content::TabContent::Document {
                path: path.clone(),
                frames: 0,
                viewer: ViewerState {
                    viewing: true,
                    selected: Some(0),
                    ..Default::default()
                },
            };
            return;
        }
        if contents.media.iter().any(|item| item == path) {
            self.model.tab.content = super::tab_content::TabContent::Media { path: path.clone() };
        }
    }
    pub(super) fn local_step(&mut self, step: Step) {
        let Some(c) = self.current_contents() else {
            return;
        };
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        if self.model.tab.nav.history.target(step) != Some(folder.as_path()) {
            return;
        }
        if step == Step::Forward
            && let Some(target_image) = self.model.tab.nav.history.target_image(step)
            && !c.images.iter().any(|img| img.path == target_image)
            && !c.documents.iter().any(|item| item == target_image)
            && !c.media.iter().any(|item| item == target_image)
        {
            self.model.tab.nav.history.skip(Step::Forward);
            return;
        }
        let selected = self.model.tab.content.viewer().and_then(|v| v.selected);
        let was_document = self.model.tab.content.document_path().is_some()
            || self.model.tab.content.media_path().is_some();
        if !self.model.tab.content.is_viewing() {
            let path = self
                .model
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
        self.model.tab.nav.step = Some(step);
        self.model.tab.browser.selection = self.model.tab.nav.arrived(folder, &c);
        self.model.tab.clear_open();
        self.restore_image();
        if !self.model.tab.content.is_viewing()
            && !was_document
            && let Some(i) = selected
        {
            self.model.tab.browser.selection = c.image_item(i);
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
                self.model.tab.browser.selection = Some(i);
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
                self.model.tab.show_document(path, true);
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
                self.model.tab.show_media(path, true);
                self.activate();
                self.model.media_state.set_autoplay(true);
            }
            self.save();
        } else if let Some(index) = c.image_index(i) {
            if background {
                self.open_image_tab(c, index, true);
            } else {
                self.suspend();
                self.model.tab.view(index);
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
        if !self.model.tab.content.is_viewing() {
            return;
        }
        let image = self.model.tab.image().cloned();
        let contents = self.current_contents();
        self.suspend();
        self.model.tab.clear_open();
        self.model.tab.nav.history.clear_image();
        if let (Some(contents), Some(image)) = (contents, image) {
            self.model.tab.browser.selection = contents.index_of(&image);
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
    pub(super) fn queue_bookmark(&mut self, path: PathBuf) {
        if let Some(origin) = self
            .model
            .shelf
            .root_origin(&path)
            .map(std::path::Path::to_path_buf)
            && origin != path
        {
            self.enqueue(
                path.clone(),
                Destination::Folder(origin, path),
                false,
                false,
            );
        } else {
            self.queue_own_root(path, false);
        }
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
        let id = self
            .model
            .background_tabs
            .enqueue(requested, foreground, own_root);
        self.model.effects.push(crate::effect::Effect::Visit {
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
        if !self.model.background_tabs.complete_pending(id, result) {
            return;
        }
        while let Some(pending) = self.model.background_tabs.pop_ready() {
            let visit = match pending.result.unwrap() {
                Ok(v) => v,
                Err(e) => {
                    self.model.error = Some(e);
                    continue;
                }
            };
            if !contains(&visit.root, &visit.folder) {
                continue;
            }
            let accepted = if pending.own_root {
                visit.root == visit.folder
            } else {
                let known_root = self.root() == Some(&visit.root)
                    || self
                        .model
                        .background_tabs
                        .iter_background()
                        .any(|tab| tab.root.as_ref() == Some(&visit.root))
                    || self
                        .model
                        .shelf
                        .root_origin(&visit.folder)
                        .is_some_and(|origin| origin == visit.root.as_path());
                known_root && pending.requested == visit.folder
            };
            if !accepted {
                continue;
            }
            if pending.own_root {
                self.align_root(&pending.requested, &visit.root);
            }
            let opened = visit.folder.clone();
            let mut tab = TabState::default();
            tab.reset_root(visit.root);
            tab.arrive(visit.folder, visit.contents);
            self.remember_recent(opened);
            self.insert_beside(tab, pending.foreground);
        }
    }
    pub(super) fn new_home_tab(&mut self) {
        let tab = TabState {
            content: super::tab_content::TabContent::Home,
            ..Default::default()
        };
        if self.tab_count() == 0 {
            self.swap_tab(tab);
            self.save();
            return;
        }
        let old = self.swap_tab(tab);
        self.model.background_tabs.append_active(old);
        self.save();
    }
    pub(super) fn insert_beside(&mut self, tab: TabState, foreground: bool) {
        if self.tab_count() == 0 {
            self.swap_tab(tab);
            return;
        }
        let index = self.model.background_tabs.insert_beside(tab);
        if foreground {
            self.select_tab_with(index, false);
        } else {
            self.save();
        }
    }
}

#[cfg(test)]
mod tests;
