use super::{ViewerCommand, ViewerService};
use crate::{
    effect::{Effect, MediaEffect},
    loading::ImageRequest,
    settings::{AppSettings, NavGroup, thumbnail_edge, thumbnail_pitch},
};
use pixhive_domain::{
    navigation::{Step, contains},
    viewing::Direction,
};
use std::path::PathBuf;

impl ViewerService {
    pub fn request_cover(&mut self, folder: PathBuf) {
        if self.contents(&folder).is_some()
            || self.tab.browser.covers.contains_key(&folder)
            || !self.tab.browser.pending.is_empty()
            || !self.tree.pending.is_empty()
        {
            return;
        }
        let origin = self
            .library
            .favorites()
            .iter()
            .chain(self.library.opened().iter())
            .find(|favorite| *favorite == &folder)
            .cloned()
            .or_else(|| {
                self.tab
                    .root
                    .as_ref()
                    .filter(|root| contains(root, &folder))
                    .cloned()
            });
        let Some(origin) = origin else {
            return;
        };
        if self.tab.browser.pending.insert(folder.clone()) {
            let epoch = self.tab.browser.epoch;
            self.effects.push(Effect::ScanCover {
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
        if self.tab.browser.pending.insert(folder.clone()) {
            let scope = self.tab.root.clone().unwrap_or_default();
            let epoch = self.tab.browser.epoch;
            self.effects.push(Effect::ScanFolder {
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
        self.loading.replace(wanted);
        if self
            .posted
            .as_ref()
            .is_some_and(|(sent_display, sent_prefetch)| {
                sent_display == &display && sent_prefetch == &prefetch
            })
        {
            return;
        }
        self.posted = Some((display.clone(), prefetch.clone()));
        self.effects
            .push(Effect::ReplaceImages { display, prefetch });
        self.flush_effects();
    }
    pub fn save(&mut self) {
        if self.restoring.is_some() {
            return;
        }
        self.error = self
            .store
            .save(&AppSettings {
                tabs: Some(self.snapshot()),
                active: self.active,
                favorites: self.library.favorites().to_vec(),
                opened: self.library.opened().to_vec(),
                recent: self.library.recent().to_vec(),
                root: self.tab.root.clone(),
                folder: self.folder().cloned(),
                display_mode: self.display_mode,
                thumbnail_edge: self.thumbnail_edge,
                nav: self.nav.clone(),
                volume: self.volume,
            })
            .err()
            .map(|e| e.to_string());
    }
    pub fn remember_offset(&mut self, offset: f32) {
        self.tab.nav.offset = offset;
    }
    pub(super) fn move_selection(&mut self, delta: isize, count: usize) {
        if count > 0 {
            self.tab.browser.selection = Some(
                self.tab
                    .browser
                    .selection
                    .unwrap_or(0)
                    .saturating_add_signed(delta)
                    .min(count - 1),
            );
        }
    }
    pub(super) fn execute_command(&mut self, command: ViewerCommand) {
        match command {
            ViewerCommand::OpenRoot(path) => self.open_registered(path),
            ViewerCommand::OpenRecent(path) => {
                self.queue_own_root(path, true);
            }
            ViewerCommand::OpenFavorite(path) | ViewerCommand::OpenOpened(path) => {
                self.open_nav(path)
            }
            ViewerCommand::BackgroundFavorite(path) | ViewerCommand::BackgroundOpened(path) => {
                self.queue_own_root(path, false)
            }
            ViewerCommand::Navigate(step) if self.can_navigate(step) => {
                if step == Step::Back && self.tab.home_back && self.tab.content.is_root_list() {
                    self.suspend();
                    self.tab.home_back = false;
                    self.tab.content = super::tab_content::TabContent::Home;
                    self.tab.browser.selection = None;
                    self.activate();
                    self.save();
                } else if step == Step::Up && self.showing_image() {
                    self.show_image_folder();
                } else if let Some(path) = self
                    .tab
                    .root
                    .as_ref()
                    .and_then(|r| self.tab.nav.target(r, step))
                {
                    self.go_to(path.to_owned(), Some(step));
                }
            }
            ViewerCommand::OpenInExplorer(path) if self.can_explore(&path) => {
                let scope = self.tab.root.clone().unwrap_or_default();
                self.effects.push(Effect::OpenInExplorer { scope, path });
            }
            ViewerCommand::AddFavorite(path)
                if self.root().is_some_and(|root| contains(root, &path)) =>
            {
                self.add_favorite(path);
            }
            ViewerCommand::RemoveFavorite(path) => self.remove_favorite(path),
            ViewerCommand::RemoveOpened(path) => self.remove_opened(path),
            ViewerCommand::CollapseTree => {
                self.nav.collapse_root(NavGroup::Opened);
                self.save();
            }
            ViewerCommand::ToggleGroup(group) => {
                self.nav.toggle_group(group);
                self.save();
            }
            ViewerCommand::OpenFavoritesIndex => self.open_favorites_index(),
            ViewerCommand::OpenOpenedIndex => self.open_opened_index(),
            ViewerCommand::ToggleFavorite(path)
                if self
                    .library
                    .favorites()
                    .iter()
                    .any(|favorite| favorite == &path)
                    || self.root().is_some_and(|root| contains(root, &path))
                    || self
                        .library
                        .opened()
                        .iter()
                        .any(|opened| contains(opened, &path)) =>
            {
                if self
                    .library
                    .favorites()
                    .iter()
                    .any(|favorite| favorite == &path)
                {
                    self.remove_favorite(path);
                } else {
                    self.add_favorite(path);
                }
            }
            ViewerCommand::ToggleBranch { group, path } => {
                self.toggle_nav(group, path);
            }
            ViewerCommand::OpenFolder(path) => {
                if self.root().is_some_and(|root| contains(root, &path)) {
                    self.go_to(path, None);
                } else {
                    self.open_nav(path);
                }
            }
            ViewerCommand::MoveTab(from, to) => self.move_tab(from, to),
            ViewerCommand::SelectTab(i) => self.select_tab(i),
            ViewerCommand::CloseTab(i) => self.close_tab(i),
            ViewerCommand::NewHomeTab => self.new_home_tab(),
            ViewerCommand::PickFolder => {
                self.picking = true;
                self.effects.push(Effect::PickFolder);
            }
            ViewerCommand::BackgroundFolder(path) => self.queue_folder(path),
            ViewerCommand::BackgroundItem(i) if !self.state().viewing => self.open_item(i, true),
            ViewerCommand::OpenItem(i) if !self.state().viewing => self.open_item(i, false),

            ViewerCommand::ShowList if self.state().viewing => self.local_step(Step::Back),
            ViewerCommand::Next if !self.state().viewing => {
                let items = self.current_contents().map_or(0, |c| c.item_count());
                self.move_selection(1, items);
            }
            ViewerCommand::Previous if !self.state().viewing => {
                let items = self.current_contents().map_or(0, |c| c.item_count());
                self.move_selection(-1, items);
            }
            ViewerCommand::Next | ViewerCommand::Previous if !self.viewing_media() => {
                let direction = if command == ViewerCommand::Next {
                    Direction::Next
                } else {
                    Direction::Previous
                };
                let count = self.view_count();
                let mode = self.display_mode;
                if let Some(viewer) = self.tab.content.viewer_mut() {
                    viewer.navigate(mode, count, direction);
                }
                self.tab.record_image();
            }
            ViewerCommand::Seek(index) if self.state().viewing && !self.viewing_media() => {
                let count = self.view_count();
                let mode = self.display_mode;
                if self.state_mut().seek(mode, count, index) {
                    self.tab.record_image();
                }
            }
            ViewerCommand::StepMedia(direction) if self.viewing_media() => {
                if let Some(path) = self.media_neighbor(direction).cloned() {
                    let playing = self.media.playing || self.media_state.autoplay;
                    self.suspend();
                    self.tab.browser.selection = self.tab.current().and_then(|c| c.index_of(&path));
                    self.tab.show_media(path, false);
                    self.activate();
                    self.error = None;
                    self.media_state.autoplay = playing;
                    self.save();
                }
            }
            ViewerCommand::ToggleMute if self.viewing_media() => {
                self.change_volume(if self.volume > 0. {
                    0.
                } else {
                    self.media_state.volume_before_mute.unwrap_or(0.5)
                });
            }
            ViewerCommand::TogglePlayback if self.viewing_media() => {
                if !self.media.ready {
                    self.media_state.autoplay = !self.media_state.autoplay;
                    return;
                }
                if self.media.playing {
                    self.effects.push(Effect::Media(MediaEffect::Pause));
                    self.media.playing = false;
                } else {
                    self.effects.push(Effect::Media(MediaEffect::Play));
                    self.media.playing = true;
                }
            }
            ViewerCommand::SeekMedia(ratio) if self.viewing_media() => {
                let seconds = ratio.clamp(0., 1.) * self.media.duration.max(0.);
                self.effects.push(Effect::Media(MediaEffect::Seek(seconds)));
                self.media.position = seconds;
            }
            ViewerCommand::SetVolume(next) if self.viewing_media() => {
                self.change_volume(next);
            }
            ViewerCommand::MoveSelection(delta) => {
                let items = self.current_contents().map_or(0, |c| c.item_count());
                self.move_selection(delta, items);
            }
            ViewerCommand::RefreshFolder => self.refresh_folder(),
            ViewerCommand::SetDisplayMode(mode) if !self.viewing_media() => {
                self.display_mode = mode;
                self.save();
            }
            ViewerCommand::SetThumbnailEdge(edge) => {
                let edge = thumbnail_edge(edge);
                if edge != self.thumbnail_edge {
                    let factor = thumbnail_pitch(edge) / thumbnail_pitch(self.thumbnail_edge);
                    self.thumbnail_edge = edge;
                    self.tab.nav.scale_offsets(factor);
                    for tab in &mut self.background_tabs.tabs {
                        tab.nav.scale_offsets(factor);
                    }
                    if let Some(restoring) = &mut self.restoring {
                        restoring.scale_offsets(factor);
                    }
                    self.save();
                }
            }
            _ => {}
        }
    }
}
