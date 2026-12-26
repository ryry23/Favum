use super::{ViewerCommand, ViewerService, media, model::Model, restore, tabs, visit};
use crate::{
    effect::{Effect, MediaEffect},
    loading::{DecodedImage, ImageRequest},
    ports::SettingsStore,
    settings::{AppSettings, thumbnail_edge, thumbnail_pitch},
};
use favum_domain::{
    navigation::{Step, contains},
    viewing::{Direction, DisplayMode, display_units},
};
use std::path::PathBuf;

const MAX_PENDING_COVERS: usize = 8;
const MAX_PENDING_ITEM_META: usize = 24;

pub(super) fn save_settings(model: &mut Model, store: &mut dyn SettingsStore) {
    if model.restoring.is_some() {
        return;
    }
    model.error = store
        .save(&AppSettings {
            tabs: Some(restore::snapshot(model)),
            active: restore::snapshot_active(model),
            bookmarks: model.shelf.bookmarks().to_vec(),
            roots: model.shelf.roots().to_vec(),
            recent: model.shelf.recent().to_vec(),
            root: model.root().cloned(),
            folder: model.folder().cloned(),
            display_mode: model.display_mode,
            list_view_style: model.list_view_style,
            spread_cover: model.spread_cover,
            sidebar_visible: model.sidebar_visible,
            thumbnail_edge: model.thumbnail_edge,
            list_row_edge: model.list_row_edge,
            nav: model.nav.clone(),
            volume: model.media_state.volume(),
            media_positions: model.media_state.positions().to_vec(),
        })
        .err();
}

pub(super) fn execute_navigate(model: &mut Model, store: &mut dyn SettingsStore, step: Step) {
    if model.tab.content.is_home() {
        if step == Step::Back {
            let super::tab::HomeTrail::Resume(resume) =
                std::mem::replace(&mut model.tab.home_trail, super::tab::HomeTrail::Ahead)
            else {
                model.tab.home_trail = super::tab::HomeTrail::None;
                return;
            };
            visit::suspend(model);
            model.tab.content = resume;
            visit::activate(model);
            save_settings(model, store);
        }
    } else if step == Step::Up && model.tab.content.is_viewing() {
        tabs::show_image_folder(model, store);
    } else if model.viewing_media() && matches!(step, Step::Back | Step::Forward) {
        let direction = if step == Step::Back {
            Direction::Previous
        } else {
            Direction::Next
        };
        let playing = model.media_state.snapshot().playing || model.media_state.autoplay();
        media::step_media(model, store, direction, playing);
    } else if let Some(path) = model
        .tab
        .root
        .as_ref()
        .and_then(|r| model.tab.nav.target(r, step))
    {
        visit::go_to(model, store, path.to_owned(), Some(step));
    } else if step == Step::Forward && matches!(model.tab.home_trail, super::tab::HomeTrail::Ahead)
    {
        visit::suspend(model);
        model.tab.nav.history.discard_forward();
        let resume =
            std::mem::replace(&mut model.tab.content, super::tab_content::TabContent::Home);
        model.tab.home_trail = super::tab::HomeTrail::Resume(resume);
        visit::activate(model);
        save_settings(model, store);
    } else if step == Step::Back && model.tab.from_home {
        if model.picking {
            return;
        }
        if model.tab_count() == 0 {
            model.tab = super::tab::TabState {
                content: super::tab_content::TabContent::Home,
                ..Default::default()
            };
            visit::activate(model);
            save_settings(model, store);
            return;
        }
        if model.tab.content.is_home() {
            return;
        }
        visit::suspend(model);
        model.tab.nav.history.discard_forward();
        let resume =
            std::mem::replace(&mut model.tab.content, super::tab_content::TabContent::Home);
        model.tab.home_trail = super::tab::HomeTrail::Resume(resume);
        visit::activate(model);
        save_settings(model, store);
    }
}

impl ViewerService {
    pub fn ensure_folder(&mut self, folder: PathBuf) {
        if visit::ensure_folder(&mut self.model, folder) {
            self.flush_effects();
        }
    }
    /// Child names for an expanded tree node. A folder that already has contents is reused.
    pub fn ensure_tree(&mut self, folder: PathBuf) {
        if visit::ensure_tree(&mut self.model, folder) {
            self.flush_effects();
        }
    }
    pub fn update_tab_preview(
        &mut self,
        index: Option<usize>,
        edge: u32,
    ) -> Option<crate::ids::PreviewId> {
        let tab_count = self.model.tab_count();
        let target = index.filter(|&i| i < tab_count).and_then(|i| {
            let tab = if i == self.model.background_tabs.active() {
                &self.model.tab
            } else {
                self.model.background_tabs.get(i)?
            };
            tab.preview_target_ref()
        });
        let update = self.model.preview.update_ref(target, edge);
        if let Some(request) = update.effect {
            self.model.effects.push(Effect::TabPreview(request));
            self.flush_effects();
        }
        update.id
    }
    pub fn take_tab_preview(&mut self) -> Option<DecodedImage> {
        self.model.preview.take_result()
    }
    pub fn take_media_frame(&mut self) -> Option<std::sync::Arc<Vec<u8>>> {
        self.model.media_state.take_frame()
    }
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
    pub fn request_item_meta(&mut self, path: PathBuf) {
        if self.is_home()
            || self.model.tab.browser.item_meta.contains_key(&path)
            || self.model.tab.browser.pending_item_meta.contains(&path)
            || self.model.tab.browser.pending_item_meta.len() >= MAX_PENDING_ITEM_META
        {
            return;
        }
        let Some(origin) = self
            .model
            .tab
            .root
            .as_ref()
            .filter(|root| contains(root, &path))
            .cloned()
        else {
            return;
        };
        if self
            .model
            .tab
            .browser
            .pending_item_meta
            .insert(path.clone())
        {
            let epoch = self.model.tab.browser.epoch;
            self.model.effects.push(Effect::ScanItemMeta {
                epoch,
                scope: origin,
                path,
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
        let (display, prefetch): (Vec<_>, Vec<_>) = if missing.is_empty() {
            (Vec::new(), Vec::new())
        } else {
            let current_set: std::collections::HashSet<&ImageRequest> = current.iter().collect();
            missing.into_iter().partition(|r| current_set.contains(r))
        };
        self.model.loading.replace(wanted);
        if !self.model.loading.record_posted(&display, &prefetch) {
            return;
        }
        self.model
            .effects
            .push(Effect::ReplaceImages { display, prefetch });
        self.flush_effects();
    }
    pub fn save(&mut self) {
        save_settings(&mut self.model, &mut *self.store);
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
        media::record_current_media_position(&mut self.model);
        self.save();
    }
    fn recompute_units(&mut self, cover: bool) {
        self.model.spread_cover = cover;
        if let Some(viewer) = self.model.tab.content.viewer_mut() {
            viewer.units = (!viewer.metadata.is_empty())
                .then(|| display_units(DisplayMode::ToLeft, cover, &viewer.metadata));
        }
        for tab in self.model.background_tabs.iter_background_mut() {
            if let Some(viewer) = tab.content.viewer_mut() {
                viewer.units = None;
            }
        }
        self.save();
    }
    fn execute_media_command(&mut self, command: ViewerCommand) {
        match command {
            ViewerCommand::StepMedia(direction) if self.viewing_media() => {
                let playing =
                    self.model.media_state.snapshot().playing || self.model.media_state.autoplay();
                media::step_media(&mut self.model, &mut *self.store, direction, playing);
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
                    media::record_current_media_position(&mut self.model);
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
                media::change_volume(&mut self.model, &mut *self.store, next);
            }
            ViewerCommand::StepVolume(delta) if self.viewing_media() && delta.is_finite() => {
                let next = self.model.media_state.volume() + delta;
                media::change_volume(&mut self.model, &mut *self.store, next);
            }
            _ => {}
        }
    }
    fn execute_navigate(&mut self, step: Step) {
        execute_navigate(&mut self.model, &mut *self.store, step);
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
        let Some(command) = self.execute_shelf_or_tab_command(command) else {
            return;
        };
        match command {
            ViewerCommand::OpenFolder(path) => {
                if self.root().is_some_and(|root| contains(root, &path)) {
                    visit::go_to(&mut self.model, &mut *self.store, path, None);
                } else {
                    self.open_nav(path);
                }
            }
            ViewerCommand::Navigate(step) if self.can_navigate(step) => self.execute_navigate(step),
            ViewerCommand::OpenInExplorer(path) if self.can_explore(&path) => {
                let scope = self.model.root_for(&path).unwrap_or_default();
                self.model
                    .effects
                    .push(Effect::OpenInExplorer { scope, path });
            }
            ViewerCommand::LaunchExecutable(path) if self.can_explore(&path) => {
                let scope = self.model.root_for(&path).unwrap_or_default();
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
            ViewerCommand::OpenItem(i) if !self.state().viewing => {
                tabs::open_item(&mut self.model, &mut *self.store, i, false);
            }
            ViewerCommand::ShowList if self.state().viewing => {
                let same_folder_back = self
                    .folder()
                    .is_some_and(|f| self.model.tab.nav.history.target(Step::Back) == Some(f));
                if same_folder_back {
                    tabs::local_step(&mut self.model, &mut *self.store, Step::Back);
                } else {
                    tabs::show_image_folder(&mut self.model, &mut *self.store);
                }
            }
            ViewerCommand::Next | ViewerCommand::Previous => self.execute_step_command(command),
            ViewerCommand::Seek(index) if self.state().viewing && !self.viewing_media() => {
                let count = self.view_count();
                let mode = self.model.display_mode;
                if self.model.state_mut().seek(mode, count, index) {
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
            ViewerCommand::SetListViewStyle(style) => {
                if self.model.list_view_style != style {
                    self.model.list_view_style = style;
                    self.save();
                }
            }
            ViewerCommand::SetSpreadCover(cover) if !self.viewing_media() => {
                self.recompute_units(cover);
            }
            ViewerCommand::ToggleSidebar => {
                self.model.sidebar_visible = !self.model.sidebar_visible;
                self.save();
            }
            ViewerCommand::SetThumbnailEdge(edge) => self.set_thumbnail_edge(edge),
            ViewerCommand::SetListRowEdge(edge) => {
                let edge = thumbnail_edge(edge);
                if self.model.list_row_edge != edge {
                    self.model.list_row_edge = edge;
                    self.save();
                }
            }
            other => self.execute_media_command(other),
        }
    }

    fn execute_shelf_or_tab_command(&mut self, command: ViewerCommand) -> Option<ViewerCommand> {
        match command {
            ViewerCommand::OpenRoot(path) => self.open_registered(path),
            ViewerCommand::OpenRecent(path) => {
                tabs::queue_own_root(&mut self.model, &mut *self.store, path, true);
            }
            ViewerCommand::OpenBookmark(path) => self.open_bookmark(path),
            ViewerCommand::OpenLibrary(path) => self.open_nav(path),
            ViewerCommand::BackgroundBookmark(path) => {
                tabs::queue_bookmark(&mut self.model, &mut *self.store, path);
            }
            ViewerCommand::BackgroundLibrary(path) => {
                tabs::queue_own_root(&mut self.model, &mut *self.store, path, false);
            }
            ViewerCommand::BackgroundFolder(path) => {
                tabs::queue_folder(&mut self.model, &mut *self.store, path);
            }
            ViewerCommand::BackgroundItem(i) if !self.state().viewing => {
                tabs::open_item(&mut self.model, &mut *self.store, i, true);
            }
            ViewerCommand::AddBookmark(path) if self.can_bookmark(&path) => {
                self.add_bookmark(path);
            }
            ViewerCommand::RemoveBookmark(path) => self.remove_bookmark(path),
            ViewerCommand::MoveBookmark(from, to) => self.move_bookmark(from, to),
            ViewerCommand::MoveLibrary(from, to) => self.move_library(from, to),
            ViewerCommand::RemoveLibrary(path) => self.remove_library(path),
            ViewerCommand::ToggleBookmark(path)
                if self.is_bookmarked(&path) || self.can_bookmark(&path) =>
            {
                if self.is_bookmarked(&path) {
                    self.remove_bookmark(path);
                } else {
                    self.add_bookmark(path);
                }
            }
            ViewerCommand::ToggleBranch(path) => self.toggle_nav(path),
            ViewerCommand::CollapseTree => {
                self.model.nav.collapse_root();
                self.save();
            }
            ViewerCommand::CollapseAllBranches => {
                self.model.nav.collapse_all();
                self.save();
            }
            ViewerCommand::RevealCurrentFolder => {
                if self.model.reveal_current() {
                    self.save();
                }
            }
            ViewerCommand::NewHomeTab => tabs::new_home_tab(&mut self.model, &mut *self.store),
            ViewerCommand::MoveTab(from, to) => {
                tabs::move_tab(&mut self.model, &mut *self.store, from, to);
            }
            ViewerCommand::SelectTab(i) => tabs::select_tab(&mut self.model, &mut *self.store, i),
            ViewerCommand::CloseTab(i) => tabs::close_tab(&mut self.model, &mut *self.store, i),
            ViewerCommand::CloseOtherTabs(i) => {
                tabs::close_other_tabs(&mut self.model, &mut *self.store, i);
            }
            ViewerCommand::CloseTabsToRight(i) => {
                tabs::close_tabs_to_right(&mut self.model, &mut *self.store, i);
            }
            ViewerCommand::RestoreTab => tabs::restore_tab(&mut self.model, &mut *self.store),
            ViewerCommand::DismissError => {
                self.model.error = None;
            }
            other => return Some(other),
        }
        None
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
