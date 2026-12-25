use super::{ViewerCommand, ViewerService};
use crate::{
    ids::Epoch,
    navigation::{Destination, Visit},
    ports::BackgroundEvent,
};
use favum_domain::{
    navigation::{Step, contains},
    viewing::{DisplayMode, display_units},
};
use std::path::PathBuf;

impl ViewerService {
    pub(super) fn start(&mut self, destination: Destination, step: Option<Step>) {
        if !matches!(destination, Destination::Restore(..)) {
            self.model.restoring = None;
        }
        self.model.background_tabs.reset_last_opened();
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
            if !self.viewing_media() && self.can_navigate(Step::Back) {
                self.local_step(Step::Back);
            } else {
                // Explicitly selecting the folder is a new visit, not Back.
                self.suspend();
                self.model.tab.nav.history.commit(path, None);
                self.model.tab.clear_home_trail();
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
                self.model.tab.pending_from_home = None;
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
            self.model.tab.pending_from_home = None;
            self.model.tab.nav.step = None;
            return;
        }
        if let Destination::Folder(expected, path) = &destination
            && (expected != &root
                || path != &folder
                || (self.model.tab.nav.step.is_none() && self.folder() == Some(&folder)))
        {
            self.model.tab.pending_from_home = None;
            self.model.tab.nav.step = None;
            return;
        }
        if let Some(from_home) = self.model.tab.pending_from_home.take() {
            self.model.tab.from_home = from_home;
        }
        let from_home_tab = self.model.tab.content.is_home();
        let stepping = self.model.tab.nav.step;
        let record = match &destination {
            Destination::Root(_) => true,
            Destination::Folder(..) => self.model.tab.nav.step.is_none(),
            Destination::Restore(..) => false,
        };
        if matches!(destination, Destination::Folder(..)) {
            if from_home_tab || self.model.tab.root.as_ref() != Some(&root) {
                self.model.tab.reset_root(root);
            } else {
                let selected = self.model.tab.browser.selection.and_then(|i| {
                    self.current_contents()?
                        .path_at(i)
                        .map(std::path::Path::to_path_buf)
                });
                let nav = &mut self.model.tab.nav;
                nav.history.remember(selected, nav.offset);
            }
        } else if let Destination::Root(requested) = &destination {
            self.align_root(requested, &root);
            self.model.tab.reset_root(root);
        } else {
            self.model.tab.reset_root(root);
        }
        if record {
            self.remember_recent(folder.clone());
        }
        self.model.tab.arrive(folder, contents);
        if stepping.is_none() {
            self.model.tab.clear_home_trail();
        }
        if self.folder() != self.root() {
            self.reveal_current();
        }
        self.restore_image();
        self.activate();
        self.save();
    }
    pub(super) fn suspend(&mut self) {
        if self.viewing_media() {
            self.record_current_media_position();
        }
        self.suspend_inner();
    }
    pub(super) fn suspend_without_recording(&mut self) {
        self.suspend_inner();
    }
    fn suspend_inner(&mut self) {
        let tab = &mut self.model.tab;
        tab.nav.pending = None;
        tab.nav.step = None;
        tab.nav.reveal = false;
        tab.browser.pending.clear();
        tab.browser.pending_covers.clear();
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
        self.model.tab.browser.pending_covers.clear();
        let scope = if self.model.tab.content.is_home() {
            PathBuf::new()
        } else {
            self.model.tab.root.clone().unwrap_or_default()
        };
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
        let origin = self.origin_in(&folder).or_else(|| {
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
            BackgroundEvent::Visited { id, result } => {
                if id == self.model.visit_id {
                    if self.model.restoring.is_some() {
                        self.restore_next(result)
                    } else {
                        self.finish_visit(result)
                    }
                }
            }
            BackgroundEvent::TabOpened { id, result } => self.background_visit(id, result),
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
                    self.model.tree.branches.insert(path, folders);
                }
            }
            BackgroundEvent::Folder {
                epoch,
                path,
                contents,
            } => self.adopt_folder(epoch, path, contents),
            BackgroundEvent::Frames {
                generation,
                path,
                result,
            } => self.adopt_frames(generation, path, result),
            BackgroundEvent::Metadata { generation, images } => {
                self.adopt_metadata(generation, images);
            }
            _ => {}
        }
    }

    fn adopt_folder(
        &mut self,
        epoch: crate::ids::Epoch,
        path: PathBuf,
        contents: crate::browsing::FolderContents,
    ) {
        if epoch != self.model.tab.browser.epoch {
            return;
        }
        let current = self.folder() == Some(&path);
        let selected = current
            .then(|| {
                self.model
                    .tab
                    .browser
                    .selection
                    .and_then(|i| self.current_contents()?.path_at(i).map(|p| p.to_path_buf()))
            })
            .flatten();
        let viewing = current && self.state().viewing;
        let image = viewing.then(|| self.model.tab.image().cloned()).flatten();
        self.model.tab.browser.accept(epoch, path, contents);
        if current {
            self.retarget(selected, image, viewing);
        }
    }

    fn adopt_frames(
        &mut self,
        generation: crate::ids::Generation,
        path: PathBuf,
        result: Result<Vec<favum_domain::image::ImageMetadata>, crate::error::ViewerError>,
    ) {
        if !(self.state().viewing
            && generation == self.model.loading.generation()
            && self.model.tab.content.document_path() == Some(&path))
        {
            return;
        }
        if let Some(viewer) = self.model.tab.content.viewer_mut() {
            viewer.metadata_pending = false;
            viewer.frames_settled = true;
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

    fn adopt_metadata(
        &mut self,
        generation: crate::ids::Generation,
        images: Vec<favum_domain::image::ImageMetadata>,
    ) {
        if !(matches!(
            self.model.tab.content,
            super::tab_content::TabContent::Image(_)
        ) && self.state().viewing
            && generation == self.model.loading.generation())
        {
            return;
        }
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
                    viewer.units = None;
                    viewer.metadata.clear();
                    viewer.metadata_pending = false;
                }
                self.model.tab.browser.selection = contents.image_item(index);
                if matches!(
                    self.model.tab.content,
                    super::tab_content::TabContent::Image(_)
                ) {
                    // Reject any in-flight ReadMetadata computed for the pre-refresh image list.
                    self.model.loading.invalidate();
                    self.model.posted = None;
                    let generation = self.model.loading.generation();
                    let scope = self.model.tab.root.clone().unwrap_or_default();
                    self.model
                        .effects
                        .push(crate::effect::Effect::Activate { generation, scope });
                }
            } else if contents.media.iter().any(|item| item == &path) {
                if !matches!(
                    self.model.tab.content,
                    super::tab_content::TabContent::Media { .. }
                ) {
                    self.model.tab.clear_open();
                }
                self.model.tab.browser.selection = contents.index_of(&path);
            } else if let Some(index) = contents.index_of(&path) {
                if !matches!(
                    self.model.tab.content,
                    super::tab_content::TabContent::Document { .. }
                ) {
                    self.model.tab.clear_open();
                }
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
            if self.model.media_state.needs_open(generation, &path) {
                self.model.effects.push(crate::effect::Effect::Media(
                    crate::effect::MediaEffect::Open {
                        generation,
                        path: path.clone(),
                    },
                ));
                self.model.media_state.mark_opened(generation, path);
                self.flush_effects();
            }
        }
        if let super::tab_content::TabContent::Document {
            path,
            frames: 0,
            viewer,
        } = &self.model.tab.content
            && !viewer.metadata_pending
            && !viewer.frames_settled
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
            && self.state().units.is_none()
            && !self.state().metadata_pending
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
mod tests;
