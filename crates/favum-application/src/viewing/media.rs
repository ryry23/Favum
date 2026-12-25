use super::{model::Model, update::save_settings, visit};
use crate::{
    effect::{Effect, MediaEffect},
    error::ViewerError,
    ids::Generation,
    ports::{MediaSnapshot, SettingsStore},
    settings::{trim_media_positions, volume},
};
use favum_domain::viewing::Direction;
use std::path::{Path, PathBuf};

/// Playback state and preferences owned by the viewing model.
#[derive(Clone, Default)]
pub(super) struct MediaState {
    snapshot: MediaSnapshot,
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
            if self.positions.len() > crate::settings::MEDIA_POSITION_LIMIT {
                let extra = self.positions.len() - crate::settings::MEDIA_POSITION_LIMIT;
                self.positions.drain(0..extra);
            }
        }
    }

    pub(super) fn remove_position(&mut self, path: &Path) {
        self.positions.retain(|(p, _)| p != path);
    }

    pub(super) fn volume(&self) -> f32 {
        self.snapshot.volume
    }

    pub(super) fn snapshot(&self) -> &MediaSnapshot {
        &self.snapshot
    }

    pub(super) fn take_frame(&mut self) -> Option<std::sync::Arc<Vec<u8>>> {
        self.snapshot.bgra.take()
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
            volume: self.snapshot.volume,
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
        if next == self.snapshot.volume {
            return None;
        }
        if next == 0. {
            self.volume_before_mute = Some(self.snapshot.volume);
        }
        self.snapshot.volume = next;
        Some(next)
    }

    pub(super) fn toggle_mute(&mut self) -> Option<f32> {
        let next = if self.snapshot.volume > 0. {
            0.
        } else {
            self.volume_before_mute.unwrap_or(0.5)
        };
        self.set_volume(next)
    }

    pub(super) fn accept(&mut self, mut snapshot: MediaSnapshot) -> Accepted {
        let was_playing = self.snapshot.playing;
        let has_error = snapshot.error.is_some();
        if has_error {
            self.autoplay = false;
        }
        let ended = !has_error && was_playing && snapshot.ended;
        snapshot.volume = self.snapshot.volume;
        if snapshot.bgra.is_none()
            && snapshot.generation == self.snapshot.generation
            && snapshot.frame_id == self.snapshot.frame_id
        {
            snapshot.bgra = self.snapshot.bgra.take();
        }
        self.snapshot = snapshot;
        if let Some(err) = self.snapshot.error.clone() {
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

pub(super) fn media_neighbor(model: &Model, direction: Direction) -> Option<&PathBuf> {
    let media = &model.tab.current()?.media;
    let path = model.tab.content.media_path()?;
    let index = media.iter().position(|p| p == path)?;
    media.get(match direction {
        Direction::Previous => index.checked_sub(1)?,
        Direction::Next => index + 1,
    })
}

pub(super) fn step_media(
    model: &mut Model,
    store: &mut dyn SettingsStore,
    direction: Direction,
    autoplay: bool,
) -> bool {
    step_media_inner(model, store, direction, autoplay, true)
}

fn step_media_inner(
    model: &mut Model,
    store: &mut dyn SettingsStore,
    direction: Direction,
    autoplay: bool,
    record_current: bool,
) -> bool {
    let Some(path) = media_neighbor(model, direction).cloned() else {
        return false;
    };
    if record_current && let Some(current) = model.tab.content.media_path().cloned() {
        let pos = model.media_state.snapshot().position;
        model.media_state.record_position(current, pos);
    }
    if record_current {
        visit::suspend(model);
    } else {
        visit::suspend_without_recording(model);
    }
    model.tab.browser.selection = model.tab.current().and_then(|c| c.index_of(&path));
    model.tab.show_media(path, false);
    visit::activate(model);
    model.error = None;
    model.media_state.start_from_beginning();
    model.media_state.set_autoplay(autoplay);
    save_settings(model, store);
    true
}

pub(super) fn record_current_media_position(model: &mut Model) {
    if let Some(path) = model.tab.content.media_path().cloned() {
        let pos = model.media_state.snapshot().position;
        model.media_state.record_position(path, pos);
    }
}

pub(super) fn change_volume(model: &mut Model, store: &mut dyn SettingsStore, next: f32) {
    let Some(next) = model.media_state.set_volume(next) else {
        return;
    };
    model
        .effects
        .push(Effect::Media(MediaEffect::SetVolume(next)));
    save_settings(model, store);
}

pub(super) fn apply_media_snapshot(
    model: &mut Model,
    store: &mut dyn SettingsStore,
    snapshot: MediaSnapshot,
) {
    if !model.viewing_media() {
        return;
    }
    if snapshot.generation != model.loading.generation()
        || model.tab.content.media_path() != Some(&snapshot.path)
    {
        return;
    }
    match model.media_state.accept(snapshot) {
        Accepted::Error(error) => {
            model.error = Some(error);
        }
        Accepted::Ended => {
            let ended_path = model.media_state.snapshot().path.clone();
            model.media_state.remove_position(&ended_path);
            if !step_media_inner(model, store, Direction::Next, true, false) {
                save_settings(model, store);
            }
        }
        Accepted::Ready { seek, play } => {
            if let Some(pos) = seek {
                model.effects.push(Effect::Media(MediaEffect::Seek(pos)));
            }
            if play {
                model.effects.push(Effect::Media(MediaEffect::Play));
            }
        }
        Accepted::None => {}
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
    fn media_state_preserves_unconsumed_frame_and_allows_unique_take() {
        use std::sync::Arc;

        let mut state = MediaState::new(1.0, Vec::new());
        let frame = Arc::new(vec![9u8, 8, 7, 6]);
        state.accept(MediaSnapshot {
            generation: Generation::new(3),
            frame_id: 2,
            position: 0.5,
            bgra: Some(frame),
            ..Default::default()
        });
        state.accept(MediaSnapshot {
            generation: Generation::new(3),
            frame_id: 2,
            position: 0.6,
            bgra: None,
            ..Default::default()
        });
        let taken = state.take_frame().unwrap();
        assert_eq!(Arc::try_unwrap(taken).unwrap(), vec![9u8, 8, 7, 6]);
        assert!(state.take_frame().is_none());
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
