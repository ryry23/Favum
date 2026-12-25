use super::super::ViewerService;
use crate::{
    navigation::{Destination, Visit},
    viewing::tab::TabState,
};
use favum_domain::navigation::contains;
use std::path::PathBuf;

impl ViewerService {
    pub(in super::super) fn queue_folder(&mut self, path: PathBuf) {
        let Some(root) = self.root_for(&path) else {
            return;
        };
        self.enqueue(
            path.clone(),
            root.clone(),
            Destination::Folder(root, path),
            false,
            false,
        );
    }
    pub(in super::super) fn queue_bookmark(&mut self, path: PathBuf) {
        if let Some(origin) = self
            .model
            .shelf
            .root_origin(&path)
            .map(std::path::Path::to_path_buf)
            && origin != path
        {
            self.enqueue(
                path.clone(),
                origin.clone(),
                Destination::Folder(origin, path),
                false,
                false,
            );
        } else {
            self.queue_own_root(path, false);
        }
    }
    pub(in super::super) fn queue_own_root(&mut self, path: PathBuf, foreground: bool) {
        let requested = path.clone();
        self.enqueue(
            requested.clone(),
            requested,
            Destination::Root(path),
            foreground,
            true,
        );
    }
    fn enqueue(
        &mut self,
        requested: PathBuf,
        root: PathBuf,
        destination: Destination,
        foreground: bool,
        own_root: bool,
    ) {
        let id = self
            .model
            .background_tabs
            .enqueue(requested.clone(), own_root);
        self.insert_beside(TabState::placeholder(root, requested, id), foreground);
        self.model.effects.push(crate::effect::Effect::Visit {
            id: crate::ids::VisitId::new(id.get()),
            destination,
        });
        self.flush_effects();
    }
    pub(in super::super) fn background_visit(
        &mut self,
        id: crate::ids::OpenId,
        result: Result<Visit, crate::error::ViewerError>,
    ) {
        if !self.model.background_tabs.complete_pending(id, result) {
            return;
        }
        while let Some(pending) = self.model.background_tabs.take_ready() {
            self.finish_pending_open(pending);
        }
    }
    fn finish_pending_open(&mut self, mut pending: super::super::background_tabs::PendingOpen) {
        let Some(index) = self.placeholder_index(pending.id) else {
            return;
        };
        let visit = match pending.result.take().unwrap() {
            Ok(v) => v,
            Err(e) => {
                self.close_tab(index);
                self.model.error = Some(e);
                return;
            }
        };
        if !contains(&visit.root, &visit.folder) || !self.accepts_pending(&pending, &visit) {
            self.close_tab(index);
            return;
        }
        if pending.own_root {
            self.align_root(&pending.requested, &visit.root);
        }
        let opened = visit.folder.clone();
        let active = index == self.active_index();
        if let Some(tab) = self.tab_at_mut(index) {
            tab.pending_open = None;
            tab.reset_root(visit.root);
            tab.arrive(visit.folder, visit.contents);
        }
        self.remember_recent(opened);
        if active {
            if self.folder() != self.root() {
                self.reveal_current();
            }
            self.activate();
        }
        self.save();
    }
    fn accepts_pending(
        &self,
        pending: &super::super::background_tabs::PendingOpen,
        visit: &Visit,
    ) -> bool {
        if pending.own_root {
            visit.root == visit.folder
        } else {
            let known_root = self.root() == Some(&visit.root)
                || self
                    .model
                    .background_tabs
                    .iter_background()
                    .any(|tab| tab.root.as_ref() == Some(&visit.root))
                || self.model.tab.root.as_ref() == Some(&visit.root)
                || self
                    .model
                    .shelf
                    .root_origin(&visit.folder)
                    .is_some_and(|origin| origin == visit.root.as_path());
            known_root && pending.requested == visit.folder
        }
    }
    fn placeholder_index(&self, id: crate::ids::OpenId) -> Option<usize> {
        (0..self.tab_count()).find(|&i| self.tab_at(i).and_then(|tab| tab.pending_open) == Some(id))
    }
    pub(in super::super) fn insert_beside(&mut self, tab: TabState, foreground: bool) {
        if self.tab_count() == 0 {
            self.swap_tab(tab);
            return;
        }
        if foreground {
            self.model.background_tabs.reset_last_opened();
        }
        let index = self.model.background_tabs.insert_beside(tab);
        if foreground {
            self.select_tab_with(index, false);
        } else {
            self.save();
        }
    }
}
