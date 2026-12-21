use super::{ViewerCommand, ViewerService};
use crate::{
    ids::Epoch,
    navigation::{Destination, Visit},
    ports::BackgroundEvent,
};
use pixhive_domain::{
    navigation::{Step, contains},
    viewing::{DisplayMode, display_units},
};
use std::path::PathBuf;

impl ViewerService {
    pub(super) fn start(&mut self, destination: Destination, step: Option<Step>) {
        if !matches!(destination, Destination::Restore(..)) {
            self.model.restoring = None;
        }
        self.model.visit_id = self.model.visit_id.next();
        self.model.tab.nav.pending = Some(destination.clone());
        self.model.tab.nav.step = step;
        let id = self.model.visit_id;
        self.model
            .effects
            .push(crate::effect::Effect::Visit { id, destination });
        self.flush_effects();
    }
    pub(super) fn go_to(&mut self, path: PathBuf, step: Option<Step>) {
        let Some(root) = self.model.tab.root.clone() else {
            return;
        };
        if self.model.picking || !contains(&root, &path) {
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
                self.model.tab.nav.history.commit(path, None);
                self.model.tab.nav.offset = 0.;
                self.model.tab.clear_open();
                self.model.tab.browser.selection = None;
                self.activate();
            }
            return;
        }
        if step.is_none() && self.folder() == Some(&path) {
            return;
        }
        self.start(Destination::Folder(root, path), step);
    }
    pub(super) fn finish_visit(&mut self, result: Result<Visit, crate::error::ViewerError>) {
        let Some(destination) = self.model.tab.nav.pending.take() else {
            return;
        };
        let visit = match result {
            Ok(v) => v,
            Err(e) => {
                self.model.error = Some(e);
                match self.model.tab.nav.step.take() {
                    Some(step @ (Step::Back | Step::Forward)) => {
                        self.model.tab.nav.history.skip(step);
                        self.execute(ViewerCommand::Navigate(step));
                    }
                    Some(Step::Up) => self.model.tab.nav.up_failed = true,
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
        if let Destination::Folder(expected, path) = &destination
            && (expected != &root
                || path != &folder
                || (self.model.tab.nav.step.is_none() && self.folder() == Some(&folder)))
        {
            return;
        }
        let record = match &destination {
            Destination::Root(_) => true,
            Destination::Folder(..) => self.model.tab.nav.step.is_none(),
            Destination::Restore(..) => false,
        };
        if matches!(destination, Destination::Folder(..)) {
            let selected = self.model.tab.browser.selection.and_then(|i| {
                self.current_contents()?
                    .path_at(i)
                    .map(std::path::Path::to_path_buf)
            });
            let nav = &mut self.model.tab.nav;
            nav.history.remember(selected, nav.offset);
        } else if let Destination::Root(requested) = &destination {
            self.align_opened(requested, &root);
            self.model.tab.reset_root(root);
        } else {
            self.model.tab.reset_root(root);
        }
        if record {
            self.remember_recent(folder.clone());
        }
        self.model.tab.arrive(folder, contents);
        if self.folder() != self.root() {
            self.reveal_current();
        }
        self.restore_image();
        self.activate();
        self.save();
    }
    pub(super) fn suspend(&mut self) {
        let tab = &mut self.model.tab;
        tab.nav.pending = None;
        tab.nav.step = None;
        tab.nav.reveal = false;
        tab.browser.pending.clear();
        if let Some(viewer) = self.model.tab.content.viewer_mut() {
            viewer.metadata_pending = false;
        }
        self.model.visit_id = self.model.visit_id.next();
    }
    // One backend serves the active tab. Never reuse generations across tabs.
    pub(super) fn activate(&mut self) {
        self.model.loading.invalidate();
        let generation = self.model.loading.generation();
        self.model.tab.browser.epoch = Epoch::following(generation);
        self.model.tab.browser.pending.clear();
        let scope = self.model.tab.root.clone().unwrap_or_default();
        self.model
            .effects
            .push(crate::effect::Effect::Activate { generation, scope });
        self.model.media_state.reset();
        self.flush_effects();
        if matches!(
            self.model.tab.content,
            super::tab_content::TabContent::Document { frames: 0, .. }
        ) && let Some(viewer) = self.model.tab.content.viewer_mut()
        {
            viewer.metadata_pending = false;
        }
    }
    pub fn ensure_folder(&mut self, folder: PathBuf) {
        if !self
            .model
            .tab
            .root
            .as_ref()
            .is_some_and(|r| contains(r, &folder))
        {
            return;
        }
        if !self.model.tab.browser.contents.contains_key(&folder)
            && self.model.tab.browser.pending.insert(folder.clone())
        {
            let scope = self.model.tab.root.clone().unwrap_or_default();
            let epoch = self.model.tab.browser.epoch;
            self.model.effects.push(crate::effect::Effect::ScanFolder {
                epoch,
                scope,
                path: folder,
            });
            self.flush_effects();
        }
    }
    /// Child names for an expanded tree node. A folder that already has contents is reused.
    pub fn ensure_tree(&mut self, folder: PathBuf) {
        let origin = self
            .origin_in(crate::settings::NavGroup::Favorites, &folder)
            .or_else(|| self.origin_in(crate::settings::NavGroup::Opened, &folder))
            .or_else(|| {
                self.model
                    .tab
                    .root
                    .as_ref()
                    .filter(|root| contains(root, &folder))
                    .cloned()
            });
        let Some(origin) = origin else {
            return;
        };
        if self.model.tab.browser.contents.contains_key(&folder)
            || self.model.tree.contains(&folder)
            || self.model.tab.browser.branches.contains_key(&folder)
        {
            return;
        }
        if self.model.tree.pending.insert(folder.clone()) {
            let epoch = self.model.tab.browser.epoch;
            self.model.effects.push(crate::effect::Effect::ScanTree {
                epoch,
                scope: origin,
                path: folder,
            });
            self.flush_effects();
        }
    }
    pub(super) fn adopt(&mut self, event: BackgroundEvent) {
        match event {
            BackgroundEvent::Visited { id, result } if id == self.model.visit_id => {
                if self.model.restoring.is_some() {
                    self.restore_next(result)
                } else {
                    self.finish_visit(result)
                }
            }
            BackgroundEvent::Visited { id, result } => {
                self.background_visit(crate::ids::OpenId::new(id.get()), result)
            }
            BackgroundEvent::Cover { epoch, path, image } => {
                self.model.tab.browser.accept_cover(epoch, path, image);
            }
            BackgroundEvent::Tree {
                epoch,
                path,
                folders,
            } => {
                self.model.tree.pending.remove(&path);
                if epoch == self.model.tab.browser.epoch {
                    self.model
                        .tree
                        .branches
                        .insert(path.clone(), folders.clone());
                    self.model.tab.browser.accept_branch(epoch, path, folders);
                }
            }
            BackgroundEvent::Folder {
                epoch,
                path,
                contents,
            } => {
                let current = self.folder() == Some(&path);
                let selected = current
                    .then(|| {
                        self.model.tab.browser.selection.and_then(|i| {
                            self.current_contents()?.path_at(i).map(|p| p.to_path_buf())
                        })
                    })
                    .flatten();
                let viewing = current && self.state().viewing;
                let image = viewing.then(|| self.model.tab.image().cloned()).flatten();
                self.model.tab.browser.accept(epoch, path, contents);
                if current {
                    self.retarget(selected, image, viewing);
                }
            }
            BackgroundEvent::Frames {
                generation,
                path,
                result,
            } if self.state().viewing
                && generation == self.model.loading.generation()
                && self.model.tab.content.document_path() == Some(&path) =>
            {
                if let Some(viewer) = self.model.tab.content.viewer_mut() {
                    viewer.metadata_pending = false;
                }
                match result {
                    Ok(metadata) => {
                        let count = metadata.len();
                        if let super::tab_content::TabContent::Document { frames, .. } =
                            &mut self.model.tab.content
                        {
                            *frames = count;
                        }
                        if self.model.display_mode.is_spread() {
                            self.state_mut().units = Some(display_units(
                                DisplayMode::ToLeft,
                                self.model.spread_cover,
                                &metadata,
                            ));
                        }
                        self.state_mut().metadata = metadata;
                        if count == 0 {
                            self.model.error = Some(crate::error::ViewerError::NoImages);
                        }
                    }
                    Err(error) => self.model.error = Some(error),
                }
            }
            BackgroundEvent::Metadata { generation, images }
                if self.state().viewing && generation == self.model.loading.generation() =>
            {
                self.state_mut().units = Some(display_units(
                    DisplayMode::ToLeft,
                    self.model.spread_cover,
                    &images,
                ));
                self.state_mut().metadata = images;
                if let Some(viewer) = self.model.tab.content.viewer_mut() {
                    viewer.metadata_pending = false;
                }
            }
            _ => {}
        }
    }
    fn retarget(&mut self, selected: Option<PathBuf>, image: Option<PathBuf>, viewing: bool) {
        let Some(contents) = self.current_contents() else {
            return;
        };
        if viewing {
            let Some(path) = image else {
                return;
            };
            if let Some(index) = contents.images.iter().position(|img| img.path == path) {
                if let Some(viewer) = self.model.tab.content.viewer_mut() {
                    viewer.selected = Some(index);
                }
                self.model.tab.browser.selection = contents.image_item(index);
            } else if contents.media.iter().any(|item| item == &path) {
                self.model.tab.browser.selection = contents.index_of(&path);
            } else if let Some(index) = contents.index_of(&path) {
                self.model.tab.browser.selection = Some(index);
            } else {
                self.model.tab.clear_open();
                self.model.tab.browser.selection = None;
                self.model.tab.nav.history.clear_image();
            }
            return;
        }
        if let Some(path) = selected {
            self.model.tab.browser.selection = contents.index_of(&path);
        }
    }
    pub(super) fn settle(&mut self) {
        if let Some(folder) = self.folder().cloned() {
            self.ensure_folder(folder);
        }
        if self.viewing_media()
            && let Some(path) = self.model.tab.content.media_path().cloned()
        {
            let generation = self.model.loading.generation();
            if self.model.media_state.needs_open(generation.get(), &path) {
                self.model.effects.push(crate::effect::Effect::Media(
                    crate::effect::MediaEffect::Open {
                        generation,
                        path: path.clone(),
                    },
                ));
                self.flush_effects();
                self.model.media_state.mark_opened(generation.get(), path);
            }
        }
        if let super::tab_content::TabContent::Document {
            path,
            frames: 0,
            viewer,
        } = &self.model.tab.content
            && !viewer.metadata_pending
        {
            let path = path.clone();
            self.state_mut().metadata_pending = true;
            let generation = self.model.loading.generation();
            let scope = self.model.tab.root.clone().unwrap_or_default();
            self.model.effects.push(crate::effect::Effect::ReadFrames {
                generation,
                scope,
                path,
            });
            self.flush_effects();
        } else if matches!(
            self.model.tab.content,
            super::tab_content::TabContent::Document { .. }
        ) && self.model.display_mode.is_spread()
            && self.state().units.is_none()
            && !self.state().metadata.is_empty()
        {
            let metadata = self.state().metadata.clone();
            self.state_mut().units = Some(display_units(
                DisplayMode::ToLeft,
                self.model.spread_cover,
                &metadata,
            ));
        }
        if matches!(
            self.model.tab.content,
            super::tab_content::TabContent::Image(_)
        ) && self.model.display_mode.is_spread()
            && self.state_mut().units.is_none()
            && !self.state_mut().metadata_pending
            && let Some(contents) = self.current_contents().filter(|c| !c.images.is_empty())
        {
            self.state_mut().metadata_pending = true;
            let generation = self.model.loading.generation();
            let images = contents.images.clone();
            self.model
                .effects
                .push(crate::effect::Effect::ReadMetadata { generation, images });
            self.flush_effects();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::harness::{folder, setup};
    use crate::{
        browsing::FolderContents, ids::Epoch, ports::BackgroundEvent, viewing::ViewerCommand,
    };
    use pixhive_domain::{image::ImageMetadata, navigation::Step};
    use std::path::{Path, PathBuf};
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
            generation: crate::ids::Generation::new(old),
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
    fn refresh_keeps_history_offset_and_existing_selection() {
        use pixhive_domain::image::Image;
        let (mut s, io, _) = setup();
        s.execute(ViewerCommand::OpenRoot("r".into()));
        s.poll();
        folder(&io, s.generation(), "r", 3);
        s.poll();
        s.remember_offset(80.);
        s.execute(ViewerCommand::Next);
        assert_eq!(s.list_selection(), Some(1));
        let before = io.borrow().scans.len();
        s.execute(ViewerCommand::RefreshFolder);
        s.execute(ViewerCommand::RefreshFolder);
        assert_eq!(io.borrow().scans.len(), before + 1);
        let epoch = Epoch::new(io.borrow().scans.last().unwrap().0);
        io.borrow_mut().events.push(BackgroundEvent::Folder {
            epoch,
            path: "r".into(),
            contents: FolderContents {
                images: vec![
                    Image {
                        path: "r/9.png".into(),
                    },
                    Image {
                        path: "r/1.png".into(),
                    },
                ],
                ..Default::default()
            },
        });
        s.poll();
        assert_eq!(s.restore_position().0, 80.);
        assert_eq!(s.list_selection(), Some(1));
        assert_eq!(s.folder().cloned(), Some(PathBuf::from("r")));
        assert!(!s.state().viewing);
    }

    #[test]
    fn cover_scan_runs_up_to_four_in_flight_without_duplicates() {
        let (mut s, io, _) = setup();
        s.execute(ViewerCommand::OpenRoot("r".into()));
        s.poll();
        folder(&io, s.generation(), "r", 1);
        s.poll();
        let scans = io.borrow().scans.len();
        s.request_cover("r/a".into());
        s.request_cover("r/a".into());
        s.request_cover("r/b".into());
        s.request_cover("r/c".into());
        s.request_cover("r/d".into());
        s.request_cover("r/e".into());
        assert_eq!(io.borrow().scans.len(), scans);
        assert_eq!(io.borrow().cover_scans.len(), 4);
        assert_eq!(io.borrow().cover_scans[0].1, PathBuf::from("r/a"));
        assert_eq!(io.borrow().cover_scans[1].1, PathBuf::from("r/b"));
        let epoch = Epoch::new(io.borrow().cover_scans[0].0);
        io.borrow_mut().events.push(BackgroundEvent::Cover {
            epoch,
            path: "r/a".into(),
            image: Some("r/a/2.png".into()),
        });
        s.poll();
        assert!(s.contents(&PathBuf::from("r/a")).is_none());
        assert_eq!(
            s.cover_image(&PathBuf::from("r/a")),
            Some(PathBuf::from("r/a/2.png"))
        );
        s.request_cover("r/a".into());
        s.request_cover("r/e".into());
        assert_eq!(io.borrow().cover_scans.len(), 5);
        assert_eq!(io.borrow().cover_scans[4].1, PathBuf::from("r/e"));
        let epoch = Epoch::new(io.borrow().cover_scans[1].0);
        io.borrow_mut().events.push(BackgroundEvent::Cover {
            epoch,
            path: "r/b".into(),
            image: None,
        });
        s.poll();
        assert_eq!(s.cover_image(&PathBuf::from("r/b")), None);
        let covers = io.borrow().cover_scans.len();
        s.request_cover("r/b".into());
        assert_eq!(io.borrow().cover_scans.len(), covers);
    }

    #[test]
    fn full_folder_contents_still_supply_the_cover_and_tree() {
        use pixhive_domain::image::Image;
        let (mut s, io, _) = setup();
        s.execute(ViewerCommand::OpenRoot("r".into()));
        s.poll();
        let epoch = Epoch::new(s.generation());
        io.borrow_mut().events.push(BackgroundEvent::Folder {
            epoch,
            path: "r/a".into(),
            contents: FolderContents {
                folders: vec!["r/a/child".into()],
                images: vec![Image {
                    path: "r/a/z.png".into(),
                }],
                ..Default::default()
            },
        });
        s.poll();
        s.ensure_tree("r/a".into());
        s.request_cover("r/a".into());
        assert!(io.borrow().tree_scans.is_empty());
        assert!(io.borrow().cover_scans.is_empty());
        assert_eq!(
            s.tree_folders(&PathBuf::from("r/a")),
            vec![PathBuf::from("r/a/child")]
        );
        assert_eq!(
            s.cover_image(&PathBuf::from("r/a")),
            Some(PathBuf::from("r/a/z.png"))
        );
    }

    #[test]
    fn tree_expansion_keeps_folder_names_without_a_full_scan() {
        let (mut s, io, _) = setup();
        s.execute(ViewerCommand::OpenRoot("r".into()));
        s.poll();
        folder(&io, s.generation(), "r", 1);
        s.poll();
        let scans = io.borrow().scans.len();
        s.ensure_tree("r/a".into());
        s.request_cover("r/b".into());
        s.ensure_tree("r/c".into());
        assert_eq!(io.borrow().scans.len(), scans);
        assert!(io.borrow().cover_scans.is_empty());
        assert_eq!(io.borrow().tree_scans.len(), 2);
        assert_eq!(io.borrow().tree_scans[0].1, PathBuf::from("r/a"));
        assert_eq!(io.borrow().tree_scans[1].1, PathBuf::from("r/c"));
        let epoch = Epoch::new(io.borrow().tree_scans[0].0);
        io.borrow_mut().events.push(BackgroundEvent::Tree {
            epoch,
            path: "r/a".into(),
            folders: vec!["r/a/m".into(), "r/a/n".into()],
        });
        s.poll();
        assert!(s.contents(&PathBuf::from("r/a")).is_none());
        assert_eq!(
            s.tree_folders(&PathBuf::from("r/a")),
            vec![PathBuf::from("r/a/m"), PathBuf::from("r/a/n")]
        );
        let trees = io.borrow().tree_scans.len();
        s.ensure_tree("r/a".into());
        assert_eq!(io.borrow().tree_scans.len(), trees);
    }

    #[test]
    fn bounded_history_and_branching() {
        let (mut s, _, _) = setup();
        s.execute(ViewerCommand::OpenRoot("root".into()));
        s.poll();
        assert!(!s.can_navigate(Step::Up));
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
            *result = Err(crate::error::ViewerError::FolderUnavailable);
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
    fn tree_parent_click_selects_without_collapsing() {
        use crate::settings::NavGroup;
        let (mut s, _, saved) = setup();
        let parent = PathBuf::from("root/a");
        s.execute(ViewerCommand::OpenRoot("root".into()));
        s.poll();
        s.execute(ViewerCommand::OpenFolder("root/a/b".into()));
        s.poll();
        assert!(s.is_expanded(NavGroup::Opened, Path::new("root"), &parent));
        s.execute(ViewerCommand::OpenFolder(parent.clone()));
        s.poll();
        assert!(s.is_expanded(NavGroup::Opened, Path::new("root"), &parent));
        assert_eq!(saved.borrow().settings.folder.as_ref(), Some(&parent));
        s.execute(ViewerCommand::ToggleBranch {
            group: NavGroup::Opened,
            path: parent.clone(),
        });
        assert!(!s.is_expanded(NavGroup::Opened, Path::new("root"), &parent));
        s.execute(ViewerCommand::Navigate(Step::Back));
        s.poll();
        assert!(s.is_expanded(NavGroup::Opened, Path::new("root"), &parent));
        s.execute(ViewerCommand::Navigate(Step::Up));
        s.poll();
        assert_eq!(s.folder(), Some(&parent));
        assert!(s.is_expanded(NavGroup::Opened, Path::new("root"), &parent));
    }
    #[test]
    fn stale_tree_results_are_discarded_after_the_epoch_changes() {
        let (mut s, io, _) = setup();
        s.execute(ViewerCommand::OpenRoot("r".into()));
        s.poll();
        s.ensure_tree("r/a".into());
        let stale = Epoch::new(io.borrow().tree_scans[0].0);
        s.execute(ViewerCommand::OpenRoot("other".into()));
        s.poll();
        io.borrow_mut().events.push(BackgroundEvent::Tree {
            epoch: stale,
            path: "r/a".into(),
            folders: vec!["r/a/old".into()],
        });
        s.poll();
        assert!(s.tree_folders(&PathBuf::from("r/a")).is_empty());
        s.ensure_tree("r/a".into());
        let current = Epoch::new(io.borrow().tree_scans.last().unwrap().0);
        io.borrow_mut().events.push(BackgroundEvent::Tree {
            epoch: current,
            path: "r/a".into(),
            folders: vec!["r/a/new".into()],
        });
        s.poll();
        assert_eq!(
            s.tree_folders(&PathBuf::from("r/a")),
            vec![PathBuf::from("r/a/new")]
        );
    }
    #[test]
    fn set_spread_cover_recomputes_units_without_reloading_metadata() {
        let (mut s, io, _) = setup();
        s.execute(ViewerCommand::OpenRoot("book".into()));
        s.poll();
        folder(&io, 1, "book", 6);
        s.poll();
        s.execute(ViewerCommand::OpenItem(0));
        s.execute(ViewerCommand::SetDisplayMode(
            pixhive_domain::viewing::DisplayMode::ToLeft,
        ));
        let generation = s.generation();
        io.borrow_mut().events.push(BackgroundEvent::Metadata {
            generation: crate::ids::Generation::new(generation),
            images: vec![
                ImageMetadata {
                    width: 400,
                    height: 600,
                };
                6
            ],
        });
        s.poll();
        assert_eq!(
            s.state()
                .units
                .as_ref()
                .unwrap()
                .iter()
                .map(|u| u.images.clone())
                .collect::<Vec<_>>(),
            vec![0..1, 1..3, 3..5, 5..6]
        );
        s.execute(ViewerCommand::SetSpreadCover(false));
        assert!(!s.spread_cover());
        assert_eq!(
            s.state()
                .units
                .as_ref()
                .unwrap()
                .iter()
                .map(|u| u.images.clone())
                .collect::<Vec<_>>(),
            vec![0..2, 2..4, 4..6]
        );
        s.execute(ViewerCommand::SetSpreadCover(true));
        assert!(s.spread_cover());
        assert_eq!(
            s.state()
                .units
                .as_ref()
                .unwrap()
                .iter()
                .map(|u| u.images.clone())
                .collect::<Vec<_>>(),
            vec![0..1, 1..3, 3..5, 5..6]
        );
    }
}
