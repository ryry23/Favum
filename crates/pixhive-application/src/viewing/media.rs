use crate::ports::MediaSnapshot;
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
