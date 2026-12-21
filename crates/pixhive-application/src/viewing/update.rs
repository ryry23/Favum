use super::{ViewerCommand, ViewerService};
use crate::{
    effect::{Effect, MediaEffect},
    loading::ImageRequest,
    settings::{AppSettings, thumbnail_edge, thumbnail_pitch},
};
use pixhive_domain::{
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
            || self.model.tab.browser.pending.contains(&folder)
            || self.model.tab.browser.pending.len() >= MAX_PENDING_COVERS
            || !self.model.tree.pending.is_empty()
        {
            return;
        }
        let origin = self
            .model
            .library
            .favorites()
            .iter()
            .chain(self.model.library.opened().iter())
            .find(|favorite| *favorite == &folder)
            .cloned()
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
        if self.model.tab.browser.pending.insert(folder.clone()) {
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
                active: self.model.background_tabs.active(),
                favorites: self.model.library.favorites().to_vec(),
                opened: self.model.library.opened().to_vec(),
                recent: self.model.library.recent().to_vec(),
                root: self.model.tab.root.clone(),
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
    #[expect(
        clippy::too_many_lines,
        reason = "ViewerCommand を振り分けるだけの単一 match であり、分けると一覧性が下がる"
    )]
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
                if step == Step::Back
                    && self.model.tab.home_back
                    && self.model.tab.content.is_root_list()
                {
                    self.suspend();
                    self.model.tab.home_back = false;
                    self.model.tab.content = super::tab_content::TabContent::Home;
                    self.model.tab.browser.selection = None;
                    self.activate();
                    self.save();
                } else if step == Step::Up && self.showing_image() {
                    self.show_image_folder();
                } else if let Some(path) = self
                    .model
                    .tab
                    .root
                    .as_ref()
                    .and_then(|r| self.model.tab.nav.target(r, step))
                {
                    self.go_to(path.to_owned(), Some(step));
                }
            }
            ViewerCommand::OpenInExplorer(path) if self.can_explore(&path) => {
                let scope = self.model.tab.root.clone().unwrap_or_default();
                self.model
                    .effects
                    .push(Effect::OpenInExplorer { scope, path });
            }
            ViewerCommand::AddFavorite(path)
                if self.root().is_some_and(|root| contains(root, &path)) =>
            {
                self.add_favorite(path);
            }
            ViewerCommand::RemoveFavorite(path) => self.remove_favorite(path),
            ViewerCommand::RemoveOpened(path) => self.remove_opened(path),
            ViewerCommand::CollapseTree(group) => {
                self.model.nav.collapse_root(group);
                self.save();
            }
            ViewerCommand::CollapseAllBranches => {
                self.model.nav.collapse_root(super::NavGroup::Favorites);
                self.model.nav.collapse_root(super::NavGroup::Opened);
                self.save();
            }
            ViewerCommand::RevealCurrentFolder => {
                self.reveal_current();
                self.save();
            }
            ViewerCommand::ToggleGroup(group) => {
                self.model.nav.toggle_group(group);
                self.save();
            }
            ViewerCommand::OpenFavoritesIndex => self.open_favorites_index(),
            ViewerCommand::OpenOpenedIndex => self.open_opened_index(),
            ViewerCommand::ToggleFavorite(path)
                if self
                    .model
                    .library
                    .favorites()
                    .iter()
                    .any(|favorite| favorite == &path)
                    || self.root().is_some_and(|root| contains(root, &path))
                    || self
                        .model
                        .library
                        .opened()
                        .iter()
                        .any(|opened| contains(opened, &path)) =>
            {
                if self
                    .model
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
                self.model.picking = true;
                self.model.effects.push(Effect::PickFolder);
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
                let mode = self.model.display_mode;
                if let Some(viewer) = self.model.tab.content.viewer_mut() {
                    viewer.navigate(mode, count, direction);
                }
                self.model.tab.record_image();
            }
            ViewerCommand::Seek(index) if self.state().viewing && !self.viewing_media() => {
                let count = self.view_count();
                let mode = self.model.display_mode;
                if self.state_mut().seek(mode, count, index) {
                    self.model.tab.record_image();
                }
            }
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
            ViewerCommand::SeekMedia(ratio) if self.viewing_media() => {
                let seconds =
                    ratio.clamp(0., 1.) * self.model.media_state.snapshot().duration.max(0.);
                self.model
                    .effects
                    .push(Effect::Media(MediaEffect::Seek(seconds)));
                self.model.media_state.set_position(seconds);
                self.record_current_media_position();
                self.save();
            }
            ViewerCommand::SeekMediaBy(delta) if self.viewing_media() => {
                let snapshot = self.model.media_state.snapshot();
                let duration = snapshot.duration.max(0.);
                let seconds = (snapshot.position + delta).clamp(0., duration);
                self.model
                    .effects
                    .push(Effect::Media(MediaEffect::Seek(seconds)));
                self.model.media_state.set_position(seconds);
                self.record_current_media_position();
                self.save();
            }
            ViewerCommand::SetVolume(next) if self.viewing_media() => {
                self.change_volume(next);
            }
            ViewerCommand::StepVolume(delta) if self.viewing_media() => {
                self.change_volume(self.model.media_state.volume() + delta);
            }
            ViewerCommand::MoveSelection(delta) => {
                let items = self.current_contents().map_or(0, |c| c.item_count());
                self.move_selection(delta, items);
            }
            ViewerCommand::RefreshFolder => self.refresh_folder(),
            ViewerCommand::SetDisplayMode(mode) if !self.viewing_media() => {
                self.model.display_mode = mode;
                self.save();
            }
            ViewerCommand::SetSpreadCover(cover) if !self.viewing_media() => {
                self.model.spread_cover = cover;
                if let Some(viewer) = self.model.tab.content.viewer_mut() {
                    viewer.units = if viewer.metadata.is_empty() {
                        None
                    } else {
                        Some(display_units(DisplayMode::ToLeft, cover, &viewer.metadata))
                    };
                }
                for tab in self.model.background_tabs.iter_background_mut() {
                    if let Some(viewer) = tab.content.viewer_mut() {
                        viewer.units = if viewer.metadata.is_empty() {
                            None
                        } else {
                            Some(display_units(DisplayMode::ToLeft, cover, &viewer.metadata))
                        };
                    }
                }
                self.save();
            }
            ViewerCommand::SetThumbnailEdge(edge) => {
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
            _ => {}
        }
    }
}
