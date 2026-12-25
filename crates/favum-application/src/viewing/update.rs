use super::{ViewerCommand, ViewerService};
use crate::{
    effect::{Effect, MediaEffect},
    loading::ImageRequest,
    settings::{AppSettings, thumbnail_edge, thumbnail_pitch},
};
use favum_domain::{
    navigation::{Step, contains},
    viewing::{Direction, DisplayMode, display_units},
};
use std::path::PathBuf;

const MAX_PENDING_COVERS: usize = 8;

impl ViewerService {
    pub fn request_cover(&mut self, folder: PathBuf) {
        if self
            .contents(&folder)
            .is_some_and(|contents| !contents.images.is_empty())
            || self.model.tab.browser.covers.contains_key(&folder)
            || self.model.tab.browser.pending_covers.contains(&folder)
            || self.model.tab.browser.pending_covers.len() >= MAX_PENDING_COVERS
            || !self.model.tree.pending.is_empty()
        {
            return;
        }
        let origin = self
            .model
            .shelf
            .bookmarks()
            .iter()
            .chain(self.model.shelf.roots().iter())
            .find(|entry| *entry == &folder)
            .cloned()
            .or_else(|| {
                self.model
                    .tab
                    .root
                    .as_ref()
                    .filter(|root| !self.is_home() && contains(root, &folder))
                    .cloned()
            });
        let Some(origin) = origin else {
            return;
        };
        if self.model.tab.browser.pending_covers.insert(folder.clone()) {
            let epoch = self.model.tab.browser.epoch;
            self.model.effects.push(Effect::ScanCover {
                epoch,
                scope: origin,
                path: folder,
            });
            self.flush_effects();
        }
    }
    pub(super) fn refresh_folder(&mut self) {
        let Some(folder) = self.folder().cloned() else {
            return;
        };
        if self.model.tab.browser.pending.insert(folder.clone()) {
            let scope = self.model.tab.root.clone().unwrap_or_default();
            let epoch = self.model.tab.browser.epoch;
            self.model.effects.push(Effect::ScanFolder {
                epoch,
                scope,
                path: folder,
            });
            self.flush_effects();
        }
    }
    pub fn request_images(
        &mut self,
        wanted: &[ImageRequest],
        current: &[ImageRequest],
        missing: Vec<ImageRequest>,
    ) {
        let (display, prefetch): (Vec<_>, Vec<_>) =
            missing.into_iter().partition(|r| current.contains(r));
        self.model.loading.replace(wanted);
        if self
            .model
            .posted
            .as_ref()
            .is_some_and(|(sent_display, sent_prefetch)| {
                sent_display == &display && sent_prefetch == &prefetch
            })
        {
            return;
        }
        self.model.posted = Some((display.clone(), prefetch.clone()));
        self.model
            .effects
            .push(Effect::ReplaceImages { display, prefetch });
        self.flush_effects();
    }
    pub fn save(&mut self) {
        if self.model.restoring.is_some() {
            return;
        }
        self.model.error = self
            .store
            .save(&AppSettings {
                tabs: Some(self.snapshot()),
                active: self.snapshot_active(),
                bookmarks: self.model.shelf.bookmarks().to_vec(),
                roots: self.model.shelf.roots().to_vec(),
                recent: self.model.shelf.recent().to_vec(),
                root: self.root().cloned(),
                folder: self.folder().cloned(),
                display_mode: self.model.display_mode,
                spread_cover: self.model.spread_cover,
                thumbnail_edge: self.model.thumbnail_edge,
                nav: self.model.nav.clone(),
                volume: self.model.media_state.volume(),
                media_positions: self.model.media_state.positions().to_vec(),
            })
            .err();
    }
    pub fn remember_offset(&mut self, offset: f32) {
        self.model.tab.nav.offset = offset;
    }
    pub(super) fn move_selection(&mut self, delta: isize, count: usize) {
        if count > 0 {
            self.model.tab.browser.selection = Some(
                self.model
                    .tab
                    .browser
                    .selection
                    .unwrap_or(0)
                    .saturating_add_signed(delta)
                    .min(count - 1),
            );
        }
    }
    fn can_bookmark(&self, path: &std::path::Path) -> bool {
        self.root().is_some_and(|root| contains(root, path))
            || self
                .model
                .shelf
                .roots()
                .iter()
                .any(|root| contains(root, path))
    }
    fn seek_media_to(&mut self, seconds: f64) {
        self.model
            .effects
            .push(Effect::Media(MediaEffect::Seek(seconds)));
        self.model.media_state.set_position(seconds);
        self.record_current_media_position();
        self.save();
    }
    fn recompute_units(&mut self, cover: bool) {
        self.model.spread_cover = cover;
        for tab in std::iter::once(&mut self.model.tab)
            .chain(self.model.background_tabs.iter_background_mut())
        {
            if let Some(viewer) = tab.content.viewer_mut() {
                viewer.units = (!viewer.metadata.is_empty())
                    .then(|| display_units(DisplayMode::ToLeft, cover, &viewer.metadata));
            }
        }
        self.save();
    }
    fn execute_media_command(&mut self, command: ViewerCommand) {
        match command {
            ViewerCommand::StepMedia(direction) if self.viewing_media() => {
                let playing =
                    self.model.media_state.snapshot().playing || self.model.media_state.autoplay();
                self.step_media(direction, playing);
            }
            ViewerCommand::ToggleMute if self.viewing_media() => {
                if let Some(next) = self.model.media_state.toggle_mute() {
                    self.model
                        .effects
                        .push(Effect::Media(MediaEffect::SetVolume(next)));
                    self.save();
                }
            }
            ViewerCommand::TogglePlayback if self.viewing_media() => {
                if !self.model.media_state.snapshot().ready {
                    self.model.media_state.toggle_autoplay();
                    return;
                }
                if self.model.media_state.snapshot().playing {
                    self.model.effects.push(Effect::Media(MediaEffect::Pause));
                    self.model.media_state.set_playing(false);
                    self.record_current_media_position();
                    self.save();
                } else {
                    self.model.effects.push(Effect::Media(MediaEffect::Play));
                    self.model.media_state.set_playing(true);
                }
            }
            ViewerCommand::SeekMedia(ratio) if self.viewing_media() && ratio.is_finite() => {
                let seconds =
                    ratio.clamp(0., 1.) * self.model.media_state.snapshot().duration.max(0.);
                self.seek_media_to(seconds);
            }
            ViewerCommand::SeekMediaBy(delta) if self.viewing_media() && delta.is_finite() => {
                let snapshot = self.model.media_state.snapshot();
                let duration = snapshot.duration.max(0.);
                let seconds = (snapshot.position + delta).clamp(0., duration);
                self.seek_media_to(seconds);
            }
            ViewerCommand::SetVolume(next) if self.viewing_media() && next.is_finite() => {
                self.change_volume(next);
            }
            ViewerCommand::StepVolume(delta) if self.viewing_media() && delta.is_finite() => {
                self.change_volume(self.model.media_state.volume() + delta);
            }
            _ => {}
        }
    }
    fn execute_navigate(&mut self, step: Step) {
        if self.model.tab.content.is_home() {
            if step == Step::Back {
                self.leave_home();
            }
        } else if step == Step::Up && self.model.tab.content.is_viewing() {
            self.show_image_folder();
        } else if self.viewing_media() && matches!(step, Step::Back | Step::Forward) {
            let direction = if step == Step::Back {
                Direction::Previous
            } else {
                Direction::Next
            };
            let playing =
                self.model.media_state.snapshot().playing || self.model.media_state.autoplay();
            self.step_media(direction, playing);
        } else if let Some(path) = self
            .model
            .tab
            .root
            .as_ref()
            .and_then(|r| self.model.tab.nav.target(r, step))
        {
            self.go_to(path.to_owned(), Some(step));
        } else if step == Step::Forward
            && matches!(self.model.tab.home_trail, super::tab::HomeTrail::Ahead)
        {
            self.show_home();
            self.save();
        } else if step == Step::Back && self.model.tab.from_home {
            self.open_home();
        }
    }
    fn set_thumbnail_edge(&mut self, edge: u32) {
        let edge = thumbnail_edge(edge);
        if edge != self.model.thumbnail_edge {
            let factor = thumbnail_pitch(edge) / thumbnail_pitch(self.model.thumbnail_edge);
            self.model.thumbnail_edge = edge;
            self.model.tab.nav.scale_offsets(factor);
            for tab in self.model.background_tabs.iter_background_mut() {
                tab.nav.scale_offsets(factor);
            }
            if let Some(restoring) = &mut self.model.restoring {
                restoring.scale_offsets(factor);
            }
            self.save();
        }
    }
    pub(super) fn execute_command(&mut self, command: ViewerCommand) {
        if self.execute_shelf_or_tab_command(&command) {
            return;
        }
        match command {
            ViewerCommand::OpenFolder(path) => {
                if self.root().is_some_and(|root| contains(root, &path)) {
                    self.go_to(path, None);
                } else {
                    self.open_nav(path);
                }
            }
            ViewerCommand::Navigate(step) if self.can_navigate(step) => self.execute_navigate(step),
            ViewerCommand::OpenInExplorer(path) if self.can_explore(&path) => {
                let scope = self.root_for(&path).unwrap_or_default();
                self.model
                    .effects
                    .push(Effect::OpenInExplorer { scope, path });
            }
            ViewerCommand::LaunchExecutable(path) if self.can_explore(&path) => {
                let scope = self.root_for(&path).unwrap_or_default();
                self.model
                    .effects
                    .push(Effect::LaunchExecutable { scope, path });
            }
            ViewerCommand::PickFolder => {
                self.model.picking = true;
                self.model.effects.push(Effect::PickFolder);
            }
            ViewerCommand::SelectItem(i) if !self.state().viewing => {
                if self.current_contents().is_some_and(|c| i < c.item_count()) {
                    self.model.tab.browser.selection = Some(i);
                }
            }
            ViewerCommand::OpenItem(i) if !self.state().viewing => self.open_item(i, false),
            ViewerCommand::ShowList if self.state().viewing => self.local_step(Step::Back),
            ViewerCommand::Next | ViewerCommand::Previous => self.execute_step_command(command),
            ViewerCommand::Seek(index) if self.state().viewing && !self.viewing_media() => {
                let count = self.view_count();
                let mode = self.model.display_mode;
                if self.state_mut().seek(mode, count, index) {
                    self.model.tab.record_image();
                }
            }
            ViewerCommand::MoveSelection(delta) if !self.state().viewing => {
                let items = self.current_contents().map_or(0, |c| c.item_count());
                self.move_selection(delta, items);
            }
            ViewerCommand::RefreshFolder => self.refresh_folder(),
            ViewerCommand::SetDisplayMode(mode) if !self.viewing_media() => {
                self.model.display_mode = mode;
                self.save();
            }
            ViewerCommand::SetSpreadCover(cover) if !self.viewing_media() => {
                self.recompute_units(cover);
            }
            ViewerCommand::SetThumbnailEdge(edge) => self.set_thumbnail_edge(edge),
            other => self.execute_media_command(other),
        }
    }

    fn execute_shelf_or_tab_command(&mut self, command: &ViewerCommand) -> bool {
        match command {
            ViewerCommand::OpenRoot(path) => self.open_registered(path.clone()),
            ViewerCommand::OpenRecent(path) => self.queue_own_root(path.clone(), true),
            ViewerCommand::OpenBookmark(path) => self.open_bookmark(path.clone()),
            ViewerCommand::OpenLibrary(path) => self.open_nav(path.clone()),
            ViewerCommand::BackgroundBookmark(path) => self.queue_bookmark(path.clone()),
            ViewerCommand::BackgroundLibrary(path) => self.queue_own_root(path.clone(), false),
            ViewerCommand::BackgroundFolder(path) => self.queue_folder(path.clone()),
            ViewerCommand::BackgroundItem(i) if !self.state().viewing => self.open_item(*i, true),
            ViewerCommand::AddBookmark(path) if self.can_bookmark(path) => {
                self.add_bookmark(path.clone());
            }
            ViewerCommand::RemoveBookmark(path) => self.remove_bookmark(path.clone()),
            ViewerCommand::MoveBookmark(from, to) => self.move_bookmark(*from, *to),
            ViewerCommand::MoveLibrary(from, to) => self.move_library(*from, *to),
            ViewerCommand::RemoveLibrary(path) => self.remove_library(path.clone()),
            ViewerCommand::ToggleBookmark(path)
                if self.is_bookmarked(path) || self.can_bookmark(path) =>
            {
                if self.is_bookmarked(path) {
                    self.remove_bookmark(path.clone());
                } else {
                    self.add_bookmark(path.clone());
                }
            }
            ViewerCommand::ToggleBranch(path) => self.toggle_nav(path.clone()),
            ViewerCommand::CollapseTree => {
                self.model.nav.collapse_root();
                self.save();
            }
            ViewerCommand::CollapseAllBranches => {
                self.model.nav.collapse_all();
                self.save();
            }
            ViewerCommand::RevealCurrentFolder => {
                if self.reveal_current() {
                    self.save();
                }
            }
            ViewerCommand::NewHomeTab => self.new_home_tab(),
            ViewerCommand::MoveTab(from, to) => self.move_tab(*from, *to),
            ViewerCommand::SelectTab(i) => self.select_tab(*i),
            ViewerCommand::CloseTab(i) => self.close_tab(*i),
            ViewerCommand::RestoreTab => self.restore_tab(),
            _ => return false,
        }
        true
    }

    fn execute_step_command(&mut self, command: ViewerCommand) {
        if !self.state().viewing {
            let items = self.current_contents().map_or(0, |c| c.item_count());
            let delta = if command == ViewerCommand::Next {
                1
            } else {
                -1
            };
            self.move_selection(delta, items);
        } else if !self.viewing_media() {
            let direction = if command == ViewerCommand::Next {
                Direction::Next
            } else {
                Direction::Previous
            };
            let count = self.view_count();
            let mode = self.model.display_mode;
            if let Some(viewer) = self.model.tab.content.viewer_mut() {
                viewer.navigate(mode, count, direction);
            }
            self.model.tab.record_image();
        } else {
            self.execute_media_command(command);
        }
    }
}
