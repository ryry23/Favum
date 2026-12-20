use super::ViewerService;
use crate::{
    effect::{Effect, MediaEffect},
    ports::MediaSnapshot,
    settings::volume,
};
use pixhive_domain::viewing::Direction;
use std::path::PathBuf;

/// Playback state and preferences owned by the viewing model.
#[allow(dead_code)]
#[derive(Clone, Default)]
pub(super) struct MediaState {
    pub(super) snapshot: MediaSnapshot,
    pub(super) volume: f32,
    pub(super) autoplay: bool,
    pub(super) volume_before_mute: Option<f32>,
    pub(super) request: Option<(u64, PathBuf)>,
}

#[allow(dead_code)]
impl MediaState {
    pub(super) fn new(volume: f32) -> Self {
        Self {
            snapshot: MediaSnapshot::default(),
            volume,
            autoplay: false,
            volume_before_mute: None,
            request: None,
        }
    }
}

impl ViewerService {
    pub(super) fn media_neighbor(&self, direction: Direction) -> Option<&PathBuf> {
        let media = &self.tab.current()?.media;
        let path = self.tab.content.media_path()?;
        let index = media.iter().position(|p| p == path)?;
        media.get(match direction {
            Direction::Previous => index.checked_sub(1)?,
            Direction::Next => index + 1,
        })
    }
    pub fn can_step_media(&self, direction: Direction) -> bool {
        self.viewing_media() && self.media_neighbor(direction).is_some()
    }
    pub(super) fn step_media(&mut self, direction: Direction, autoplay: bool) -> bool {
        let Some(path) = self.media_neighbor(direction).cloned() else {
            return false;
        };
        self.suspend();
        self.tab.browser.selection = self.tab.current().and_then(|c| c.index_of(&path));
        self.tab.show_media(path, false);
        self.activate();
        self.error = None;
        self.media_state.autoplay = autoplay;
        self.save();
        true
    }
    pub(super) fn change_volume(&mut self, next: f32) {
        let next = volume(next);
        if next == self.volume {
            return;
        }
        if next == 0. {
            self.media_state.volume_before_mute = Some(self.volume);
        }
        self.volume = next;
        self.effects
            .push(Effect::Media(MediaEffect::SetVolume(next)));
        self.media.volume = next;
        self.flush_effects();
        self.save();
    }
    pub(super) fn apply_media_snapshot(&mut self, snapshot: MediaSnapshot) {
        if !self.viewing_media() {
            return;
        }
        if snapshot.generation != self.loading.generation()
            || self.tab.content.media_path() != Some(&snapshot.path)
        {
            return;
        }
        if let Some(error) = snapshot.error.clone() {
            self.error = Some(error.to_string());
            self.media_state.autoplay = false;
        }
        let was_playing = self.media.playing;
        let ended = snapshot.error.is_none() && was_playing && snapshot.ended;
        self.media = snapshot;
        if ended && self.step_media(Direction::Next, true) {
            return;
        }
        if self.media.ready && self.media_state.autoplay {
            self.media_state.autoplay = false;
            self.effects.push(Effect::Media(MediaEffect::Play));
            self.media.playing = true;
        }
        self.media.volume = self.volume;
    }
}
