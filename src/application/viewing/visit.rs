use super::{ViewerCommand, ViewerService};
use crate::{
    application::{
        navigation::{Destination, Visit},
        ports::BackgroundEvent,
    },
    domain::navigation::{Step, contains},
    domain::viewing::{DisplayMode, display_units},
};
use std::path::PathBuf;

impl ViewerService {
    pub(super) fn start(&mut self, destination: Destination, step: Option<Step>) {
        if !matches!(destination, Destination::Restore(..)) {
            self.restoring = None;
        }
        self.tab.collapse_on_arrival = false;
        self.visit_id += 1;
        self.tab.nav.pending = Some(destination.clone());
        self.tab.nav.step = step;
        self.backend.visit(self.visit_id, destination);
    }
    pub(super) fn go_to(&mut self, path: PathBuf, step: Option<Step>) {
        let Some(root) = self.tab.root.clone() else {
            return;
        };
        if self.picking || !contains(&root, &path) {
            return;
        }
        if self.folder() == Some(&path) && matches!(step, Some(Step::Back | Step::Forward)) {
            self.local_step(step.unwrap());
            return;
        }
        if self.state().viewing && self.folder() == Some(&path) && step.is_none() {
            if self.can_navigate(Step::Back) {
                self.local_step(Step::Back);
            } else {
                // Explicitly selecting the folder is a new visit, not Back.
                self.suspend();
                self.tab.nav.history.commit(path, None);
                self.tab.nav.offset = 0.;
                self.tab.viewer = Default::default();
                self.tab.browser.selection = None;
                self.activate();
            }
            return;
        }
        if step.is_none() && self.folder() == Some(&path) {
            return;
        }
        self.start(Destination::Folder(root, path), step);
    }
    pub(super) fn finish_visit(&mut self, result: Result<Visit, String>) {
        let Some(destination) = self.tab.nav.pending.take() else {
            return;
        };
        let visit = match result {
            Ok(v) => v,
            Err(e) => {
                self.error = Some(e);
                match self.tab.nav.step.take() {
                    Some(step @ (Step::Back | Step::Forward)) => {
                        self.tab.nav.history.skip(step);
                        self.execute(ViewerCommand::Navigate(step));
                    }
                    Some(Step::Up) => self.tab.nav.up_failed = true,
                    None => {}
                }
                return;
            }
        };
        let Visit {
            root,
            folder,
            contents,
        } = visit;
        if !contains(&root, &folder) {
            return;
        }
        if let Destination::Folder(expected, _) | Destination::External(expected, _) = &destination
        {
            if expected != &root
                || matches!(&destination,Destination::Folder(_,path) if path!=&folder)
                || (self.tab.nav.step.is_none() && self.folder() == Some(&folder))
            {
                return;
            }
        }
        if self.root() != Some(&root) {
            {
                self.background_tabs.clear();
                self.active = 0;
            }
        }

        if matches!(
            destination,
            Destination::Folder(..) | Destination::External(..)
        ) {
            let selected = self.tab.browser.selection.and_then(|i| {
                let c = self.current_contents()?;
                c.folders
                    .get(i)
                    .cloned()
                    .or_else(|| c.image_index(i).map(|index| c.images[index].path.clone()))
            });
            let nav = &mut self.tab.nav;
            nav.history.remember(selected, nav.offset);
        } else {
            self.tab.reset_root(root);
        }
        self.tab.arrive(folder, contents);
        self.restore_image();
        self.activate();
        self.save();
        if matches!(destination, Destination::Restore(..))
            && let Some(path) = self.tab.nav.after_restore.take()
        {
            self.execute(ViewerCommand::ExternalFolder(path));
        }
    }
    pub(super) fn suspend(&mut self) {
        let tab = &mut self.tab;
        tab.nav.pending = None;
        tab.nav.step = None;
        tab.nav.after_restore = None;
        tab.nav.reveal = false;
        tab.browser.pending.clear();
        self.state_mut().metadata_pending = false;
        self.visit_id += 1;
    }
    // One backend serves the active tab. Never reuse generations across tabs.
    pub(super) fn activate(&mut self) {
        self.loading.invalidate();
        let generation = self.loading.generation();
        self.tab.browser.epoch = generation;
        self.tab.browser.pending.clear();
        self.backend.set_generation(generation);
        self.backend.replace_images(Vec::new(), Vec::new());
        self.backend
            .set_scope(self.tab.root.clone().unwrap_or_default());
    }
    pub fn ensure_folder(&mut self, folder: PathBuf) {
        if !self.tab.root.as_ref().is_some_and(|r| contains(r, &folder)) {
            return;
        }
        if !self.tab.browser.contents.contains_key(&folder)
            && self.tab.browser.pending.insert(folder.clone())
        {
            self.backend.scan_folder(self.tab.browser.epoch, folder);
        }
    }
    pub(super) fn adopt(&mut self, event: BackgroundEvent) {
        match event {
            BackgroundEvent::Visited { id, result } if id == self.visit_id => {
                if self.restoring.is_some() {
                    self.restore_next(result)
                } else {
                    self.finish_visit(result)
                }
            }
            BackgroundEvent::Visited { id, result } => self.background_visit(id, result),
            BackgroundEvent::Folder {
                epoch,
                path,
                contents,
            } => self.tab.browser.accept(epoch, path, contents),
            BackgroundEvent::Metadata { generation, images }
                if self.state().viewing && generation == self.loading.generation() =>
            {
                self.state_mut().units = Some(display_units(DisplayMode::Spread, &images));
                self.state_mut().metadata = images;
                self.state_mut().metadata_pending = false;
            }
            _ => {}
        }
    }
    pub(super) fn settle(&mut self) {
        if let Some(folder) = self.folder().cloned() {
            self.ensure_folder(folder);
        }
        if self.state().viewing
            && self.display_mode == DisplayMode::Spread
            && self.state_mut().units.is_none()
            && !self.state_mut().metadata_pending
        {
            if let Some(contents) = self.current_contents().filter(|c| !c.images.is_empty()) {
                self.state_mut().metadata_pending = true;
                self.backend
                    .read_metadata(self.loading.generation(), contents.images.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::harness::{folder, setup};
    use crate::{
        application::{ports::BackgroundEvent, viewing::ViewerCommand},
        domain::{image::ImageMetadata, navigation::Step},
    };
    use std::path::PathBuf;
    #[test]
    fn old_metadata_and_root_scans_cannot_replace_current_folder() {
        let (mut s, io, _) = setup();
        s.execute(ViewerCommand::OpenRoot("old".into()));
        s.poll();
        let old = s.generation();
        s.execute(ViewerCommand::OpenRoot("new".into()));
        s.poll();
        folder(&io, 1, "new", 99);
        folder(&io, 2, "new", 2);
        io.borrow_mut().events.push(BackgroundEvent::Metadata {
            generation: old,
            images: vec![ImageMetadata::default(); 99],
        });
        s.poll();
        assert_eq!(s.current_contents().unwrap().images.len(), 2);
        assert!(s.state().units.is_none());
        assert!(s.state().metadata.is_empty());
        s.execute(ViewerCommand::PickFolder);
        assert!(s.is_picking());
        io.borrow_mut().events.push(BackgroundEvent::Picked(None));
        s.poll();
        assert!(!s.is_picking());
        assert_eq!(s.folder().cloned(), Some(PathBuf::from("new")));
    }

    #[test]
    fn bounded_history_and_branching() {
        let (mut s, _, _) = setup();
        s.execute(ViewerCommand::OpenRoot("root".into()));
        s.poll();
        assert!(!s.can_navigate(Step::Up));
        s.execute(ViewerCommand::OpenFolder("root/../out".into()));
        s.poll();
        assert!(!s.can_navigate(Step::Back));
        s.remember_offset(355.);
        s.execute(ViewerCommand::OpenFolder("root/a".into()));
        s.poll();
        assert!(s.can_navigate(Step::Up));
        s.execute(ViewerCommand::Navigate(Step::Back));
        s.poll();
        assert_eq!(s.restore_position(), (355., false));
        assert!(s.can_navigate(Step::Forward));
        s.execute(ViewerCommand::Navigate(Step::Forward));
        s.poll();
        s.execute(ViewerCommand::Navigate(Step::Up));
        s.poll();
        assert_eq!(s.folder().cloned(), Some("root".into()));
        assert!(s.can_navigate(Step::Back));
        s.execute(ViewerCommand::Navigate(Step::Back));
        s.poll();
        s.execute(ViewerCommand::OpenFolder("root/b".into()));
        s.poll();
        assert!(!s.can_navigate(Step::Forward));
        s.execute(ViewerCommand::OpenRoot("replacement".into()));
        s.poll();
        assert!(!s.can_navigate(Step::Back));
    }
    #[test]
    fn invalid_history_is_skipped_and_stale_visits_are_ignored() {
        let (mut s, io, _) = setup();
        s.execute(ViewerCommand::OpenRoot("r".into()));
        s.poll();
        s.execute(ViewerCommand::OpenFolder("r/old".into()));
        s.execute(ViewerCommand::OpenFolder("r/a".into()));
        s.poll();
        s.execute(ViewerCommand::OpenFolder("r/b".into()));
        s.poll();
        s.execute(ViewerCommand::Navigate(Step::Back));
        if let BackgroundEvent::Visited { result, .. } = &mut io.borrow_mut().events[0] {
            *result = Err("deleted".into());
        }
        s.poll();
        assert_eq!(s.folder().cloned(), Some("r/b".into()));
        s.poll();
        assert_eq!(s.folder().cloned(), Some("r".into()));
        assert!(!s.can_navigate(Step::Back));
        s.execute(ViewerCommand::PickFolder);
        assert!(!s.can_navigate(Step::Forward));
    }
    #[test]
    fn up_and_back_select_by_path_after_reordering() {
        let (mut s, io, _) = setup();
        s.execute(ViewerCommand::OpenRoot("r".into()));
        if let BackgroundEvent::Visited { result: Ok(v), .. } = &mut io.borrow_mut().events[0] {
            v.contents.folders.push("r/b".into());
        }
        s.poll();
        s.execute(ViewerCommand::OpenItem(0));
        s.poll();
        for step in [Step::Back, Step::Up] {
            s.execute(ViewerCommand::Navigate(step));
            if let BackgroundEvent::Visited { result: Ok(v), .. } = &mut io.borrow_mut().events[0] {
                v.contents.folders = vec!["r/a".into(), "r/b".into()];
            }
            s.poll();
            assert_eq!(s.list_selection(), Some(1));
            assert_eq!(s.restore_position().1, step == Step::Up);
            s.execute(ViewerCommand::Navigate(Step::Forward));
            s.poll();
        }
    }
    #[test]
    fn tree_parent_click_collapses_but_history_and_up_expand() {
        let (mut s, _, saved) = setup();
        let parent = PathBuf::from("root/a");
        s.execute(ViewerCommand::OpenRoot("root".into()));
        s.poll();
        s.execute(ViewerCommand::OpenFolder("root/a/b".into()));
        s.poll();
        assert!(s.is_expanded(&parent));
        s.execute(ViewerCommand::OpenFolder(parent.clone()));
        assert!(s.is_expanded(&parent));
        s.poll();
        assert!(!s.is_expanded(&parent));
        assert_eq!(saved.borrow().settings.folder.as_ref(), Some(&parent));
        s.execute(ViewerCommand::Navigate(Step::Back));
        s.poll();
        assert!(s.is_expanded(&parent));
        s.execute(ViewerCommand::Navigate(Step::Up));
        s.poll();
        assert_eq!(s.folder(), Some(&parent));
        assert!(s.is_expanded(&parent));
    }
}
