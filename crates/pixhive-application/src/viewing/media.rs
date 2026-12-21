use super::ViewerService;
use crate::{
    effect::{Effect, MediaEffect},
    error::ViewerError,
    ids::Generation,
    ports::MediaSnapshot,
    settings::{trim_media_positions, volume},
};
use pixhive_domain::viewing::Direction;
use std::path::{Path, PathBuf};

/// Playback state and preferences owned by the viewing model.
#[derive(Clone, Default)]
pub(super) struct MediaState {
    snapshot: MediaSnapshot,
    volume: f32,
    autoplay: bool,
    volume_before_mute: Option<f32>,
    request: Option<(Generation, PathBuf)>,
    positions: Vec<(PathBuf, f64)>,
    pending_seek: Option<f64>,
    skip_resume: bool,
}

pub(super) enum Accepted {
    None,
    Ended,
    Ready { seek: Option<f64>, play: bool },
    Error(ViewerError),
}

impl MediaState {
    pub(super) fn new(volume: f32, mut positions: Vec<(PathBuf, f64)>) -> Self {
        trim_media_positions(&mut positions);
        Self {
            snapshot: MediaSnapshot {
                volume,
                ..Default::default()
            },
            volume,
            autoplay: false,
            volume_before_mute: None,
            request: None,
            positions,
            pending_seek: None,
            skip_resume: false,
        }
    }

    pub(super) fn positions(&self) -> &[(PathBuf, f64)] {
        &self.positions
    }

    pub(super) fn media_position(&self, path: &Path) -> Option<f64> {
        self.positions
            .iter()
            .find(|(p, _)| p == path)
            .map(|(_, pos)| *pos)
    }

    pub(super) fn record_position(&mut self, path: PathBuf, position: f64) {
        self.positions.retain(|(p, _)| p != &path);
        if position.is_finite() && position > 0.0 {
            self.positions.push((path, position));
            trim_media_positions(&mut self.positions);
        }
    }

    pub(super) fn remove_position(&mut self, path: &Path) {
        self.positions.retain(|(p, _)| p != path);
    }

    pub(super) fn volume(&self) -> f32 {
        self.volume
    }

    pub(super) fn snapshot(&self) -> &MediaSnapshot {
        &self.snapshot
    }

    pub(super) fn autoplay(&self) -> bool {
        self.autoplay
    }

    pub(super) fn set_autoplay(&mut self, autoplay: bool) {
        self.autoplay = autoplay;
    }

    pub(super) fn toggle_autoplay(&mut self) {
        self.autoplay = !self.autoplay;
    }

    pub(super) fn set_playing(&mut self, playing: bool) {
        self.snapshot.playing = playing;
    }

    pub(super) fn set_position(&mut self, position: f64) {
        self.pending_seek = None;
        self.snapshot.position = position;
    }

    pub(super) fn reset(&mut self) {
        self.snapshot = MediaSnapshot {
            volume: self.volume,
            ..Default::default()
        };
        self.autoplay = false;
        self.request = None;
        self.pending_seek = None;
        self.skip_resume = false;
    }

    pub(super) fn start_from_beginning(&mut self) {
        self.skip_resume = true;
    }

    pub(super) fn set_volume(&mut self, next: f32) -> Option<f32> {
        let next = volume(next);
        if next == self.volume {
            return None;
        }
        if next == 0. {
            self.volume_before_mute = Some(self.volume);
        }
        self.volume = next;
        self.snapshot.volume = next;
        Some(next)
    }

    pub(super) fn toggle_mute(&mut self) -> Option<f32> {
        let next = if self.volume > 0. {
            0.
        } else {
            self.volume_before_mute.unwrap_or(0.5)
        };
        self.set_volume(next)
    }

    pub(super) fn accept(&mut self, mut snapshot: MediaSnapshot) -> Accepted {
        let was_playing = self.snapshot.playing;
        let error = snapshot.error.clone();
        if error.is_some() {
            self.autoplay = false;
        }
        let ended = error.is_none() && was_playing && snapshot.ended;
        snapshot.volume = self.volume;
        self.snapshot = snapshot;
        if let Some(err) = error {
            return Accepted::Error(err);
        }
        if ended {
            return Accepted::Ended;
        }
        if self.snapshot.ready {
            let seek = self.pending_seek.take().filter(|pos| {
                let duration = self.snapshot.duration;
                duration <= 0.0 || *pos < duration
            });
            let play = if self.autoplay {
                self.autoplay = false;
                self.snapshot.playing = true;
                true
            } else {
                false
            };
            if seek.is_some() || play {
                if let Some(pos) = seek {
                    self.snapshot.position = pos;
                }
                return Accepted::Ready { seek, play };
            }
        }
        Accepted::None
    }

    pub(super) fn needs_open(&self, generation: Generation, path: &Path) -> bool {
        self.request
            .as_ref()
            .is_none_or(|(g, p)| *g != generation || p.as_path() != path)
    }

    pub(super) fn mark_opened(&mut self, generation: Generation, path: PathBuf) {
        self.pending_seek = if std::mem::take(&mut self.skip_resume) {
            None
        } else {
            self.media_position(&path)
        };
        self.request = Some((generation, path));
    }
}

impl ViewerService {
    pub(super) fn media_neighbor(&self, direction: Direction) -> Option<&PathBuf> {
        let media = &self.model.tab.current()?.media;
        let path = self.model.tab.content.media_path()?;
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
        self.step_media_inner(direction, autoplay, true)
    }
    fn step_media_inner(
        &mut self,
        direction: Direction,
        autoplay: bool,
        record_current: bool,
    ) -> bool {
        let Some(path) = self.media_neighbor(direction).cloned() else {
            return false;
        };
        if record_current && let Some(current) = self.model.tab.content.media_path().cloned() {
            let pos = self.model.media_state.snapshot().position;
            self.model.media_state.record_position(current, pos);
        }
        if record_current {
            self.suspend();
        } else {
            self.suspend_without_recording();
        }
        self.model.tab.browser.selection = self.model.tab.current().and_then(|c| c.index_of(&path));
        self.model.tab.show_media(path, false);
        self.activate();
        self.model.error = None;
        self.model.media_state.start_from_beginning();
        self.model.media_state.set_autoplay(autoplay);
        self.save();
        true
    }
    pub(super) fn record_current_media_position(&mut self) {
        if let Some(path) = self.model.tab.content.media_path().cloned() {
            let pos = self.model.media_state.snapshot().position;
            self.model.media_state.record_position(path, pos);
        }
    }
    pub(super) fn change_volume(&mut self, next: f32) {
        let Some(next) = self.model.media_state.set_volume(next) else {
            return;
        };
        self.model
            .effects
            .push(Effect::Media(MediaEffect::SetVolume(next)));
        self.save();
    }
    pub(super) fn apply_media_snapshot(&mut self, snapshot: MediaSnapshot) {
        if !self.viewing_media() {
            return;
        }
        if snapshot.generation != self.model.loading.generation()
            || self.model.tab.content.media_path() != Some(&snapshot.path)
        {
            return;
        }
        let ended_path = snapshot.path.clone();
        match self.model.media_state.accept(snapshot) {
            Accepted::Error(error) => {
                self.model.error = Some(error);
            }
            Accepted::Ended => {
                self.model.media_state.remove_position(&ended_path);
                if !self.step_media_inner(Direction::Next, true, false) {
                    self.save();
                }
            }
            Accepted::Ready { seek, play } => {
                if let Some(pos) = seek {
                    self.model
                        .effects
                        .push(Effect::Media(MediaEffect::Seek(pos)));
                }
                if play {
                    self.model.effects.push(Effect::Media(MediaEffect::Play));
                }
            }
            Accepted::None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_state_volume_and_mute_keep_snapshot_in_sync() {
        let mut state = MediaState::new(0.8, Vec::new());
        assert_eq!(state.volume(), 0.8);
        assert_eq!(state.snapshot().volume, 0.8);

        assert_eq!(state.set_volume(0.8), None);
        assert_eq!(state.set_volume(0.4), Some(0.4));
        assert_eq!(state.volume(), 0.4);
        assert_eq!(state.snapshot().volume, 0.4);

        assert_eq!(state.toggle_mute(), Some(0.0));
        assert_eq!(state.volume(), 0.0);
        assert_eq!(state.snapshot().volume, 0.0);

        assert_eq!(state.toggle_mute(), Some(0.4));
        assert_eq!(state.volume(), 0.4);
        assert_eq!(state.snapshot().volume, 0.4);
    }

    #[test]
    fn media_state_accept_reports_ended_ready_and_error() {
        let mut state = MediaState::new(0.6, Vec::new());
        let mut s = MediaSnapshot {
            ready: true,
            playing: true,
            ..Default::default()
        };
        assert!(matches!(state.accept(s.clone()), Accepted::None));
        assert_eq!(state.snapshot().volume, 0.6);

        s.ended = true;
        assert!(matches!(state.accept(s.clone()), Accepted::Ended));

        let mut err = MediaSnapshot {
            error: Some(ViewerError::PlaybackUnavailable),
            ..Default::default()
        };
        state.set_autoplay(true);
        assert!(matches!(state.accept(err.clone()), Accepted::Error(_)));
        assert!(!state.autoplay());

        err.error = None;
        err.ready = true;
        state.set_autoplay(true);
        assert!(matches!(
            state.accept(err),
            Accepted::Ready {
                seek: None,
                play: true
            }
        ));
        assert!(!state.autoplay());
        assert!(state.snapshot().playing);
    }

    #[test]
    fn start_from_beginning_skips_saved_position_once() {
        let mut state = MediaState::new(1.0, vec![("a.mp4".into(), 42.0)]);
        state.start_from_beginning();
        state.mark_opened(Generation::new(1), "a.mp4".into());
        let ready = MediaSnapshot {
            ready: true,
            duration: 120.0,
            ..Default::default()
        };
        assert!(matches!(state.accept(ready.clone()), Accepted::None));

        state.reset();
        state.mark_opened(Generation::new(2), "a.mp4".into());
        assert!(matches!(
            state.accept(ready),
            Accepted::Ready {
                seek: Some(pos),
                play: false
            } if (pos - 42.0).abs() < f64::EPSILON
        ));
    }
}
