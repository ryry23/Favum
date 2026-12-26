#[cfg(windows)]
use super::cover;
#[cfg(windows)]
use super::engine::SessionClock;
use super::{PlaybackError, engine, is_media};
use favum_application::{ids::Generation, ports::MediaSnapshot};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

#[derive(Default)]
pub(super) struct FrameSlot {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) bgra: Option<Arc<Vec<u8>>>,
    pub(super) frame_id: u64,
}

impl FrameSlot {
    #[cfg(windows)]
    pub(super) fn from_initial(width: u32, height: u32, bgra: Option<Arc<Vec<u8>>>) -> Self {
        let frame_id = u64::from(bgra.is_some());
        Self {
            width,
            height,
            bgra,
            frame_id,
        }
    }

    #[cfg(windows)]
    pub(super) fn push(&mut self, width: u32, height: u32, pixels: Vec<u8>) {
        self.bgra = Some(Arc::new(pixels));
        self.frame_id = self.frame_id.saturating_add(1);
        self.width = width;
        self.height = height;
    }

    #[cfg(windows)]
    pub(super) fn clear_frame(&mut self) {
        if self.bgra.take().is_some() {
            self.frame_id = self.frame_id.saturating_add(1);
        }
    }

    #[cfg(windows)]
    pub(super) fn set_dimensions(&mut self, width: u32, height: u32) {
        self.width = width;
        self.height = height;
    }

    pub(super) fn take_bgra(&mut self) -> Option<Arc<Vec<u8>>> {
        self.bgra.take()
    }
}

pub(super) struct Playback {
    generation: Generation,
    path: PathBuf,
    duration: f64,
    position: f64,
    playing: bool,
    has_video: bool,
    frame: FrameSlot,
    error: Option<PlaybackError>,
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    #[cfg(windows)]
    inner: engine::OpenedSession,
    clock: Option<Instant>,
    clock_origin: f64,
    #[cfg(windows)]
    relative_clock_origin: Option<f64>,
}

impl Playback {
    pub(super) fn is_playing(&self) -> bool {
        self.playing
    }

    pub(super) fn error(&self) -> Option<&PlaybackError> {
        self.error.as_ref()
    }

    pub(super) fn set_error(&mut self, error: PlaybackError) {
        self.error = Some(error);
    }

    pub(super) fn snapshot_differs(&self, current: &MediaSnapshot) -> bool {
        let position = self.position.min(self.duration.max(0.));
        current.playing != self.playing
            || current.ended != self.ended()
            || current.frame_id != self.frame.frame_id
            || (current.position - position).abs() >= 0.016
            || current.error.is_some() != self.error.is_some()
            || (self.error.is_some()
                && current.error != self.error.as_ref().map(PlaybackError::to_viewer_error))
    }

    pub(super) fn take_snapshot(&mut self, volume: f32) -> MediaSnapshot {
        MediaSnapshot {
            generation: self.generation,
            path: self.path.clone(),
            duration: self.duration,
            position: self.position.min(self.duration.max(0.)),
            playing: self.playing,
            ended: self.ended(),
            has_video: self.has_video,
            width: self.frame.width,
            height: self.frame.height,
            bgra: self.frame.take_bgra(),
            frame_id: self.frame.frame_id,
            error: self.error.as_ref().map(PlaybackError::to_viewer_error),
            ready: true,
            volume,
            title: self.title.clone(),
            artist: self.artist.clone(),
            album: self.album.clone(),
        }
    }

    pub(super) fn set_volume(&mut self, volume: f32) {
        #[cfg(windows)]
        self.inner.set_volume(volume);
        #[cfg(not(windows))]
        let _ = volume;
    }

    pub(super) fn ended(&self) -> bool {
        #[cfg(windows)]
        {
            self.inner.ended()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    pub(super) fn play(&mut self) -> Result<(), PlaybackError> {
        #[cfg(windows)]
        self.inner.start()?;
        self.playing = true;
        self.clock = Some(Instant::now());
        self.clock_origin = self.position;
        #[cfg(windows)]
        {
            self.relative_clock_origin = match self.inner.clock() {
                Some(SessionClock::Relative(seconds)) => Some(seconds),
                _ => None,
            };
        }
        Ok(())
    }

    pub(super) fn pause(&mut self) {
        self.sync_clock();
        self.playing = false;
        self.clock = None;
        #[cfg(windows)]
        {
            self.relative_clock_origin = None;
            self.inner.pause();
        }
    }

    pub(super) fn seek(&mut self, seconds: f64) -> Result<(), PlaybackError> {
        let Some(target) = sanitize_seek_target(seconds, self.duration) else {
            return Ok(());
        };
        let playing = self.playing;
        self.pause();
        #[cfg(windows)]
        self.inner.seek(target, &mut self.frame)?;
        self.position = target;
        if playing {
            self.play()?;
        }
        Ok(())
    }

    pub(super) fn advance(&mut self) -> Result<(), PlaybackError> {
        self.sync_clock();
        #[cfg(windows)]
        {
            self.inner.pump(self.position, &mut self.frame)?;
            let d = self.inner.duration();
            if d > 0. {
                self.duration = d;
            }
            if self.inner.ended() {
                if self.duration > 0. {
                    self.position = self.duration;
                }
                self.pause();
            }
        }
        #[cfg(not(windows))]
        {
            self.pause();
        }
        Ok(())
    }

    fn sync_clock(&mut self) {
        if let Some(start) = self.clock {
            #[cfg(windows)]
            let session_clock = self.inner.clock();
            #[cfg(not(windows))]
            let session_clock = None;
            #[cfg(windows)]
            let relative_origin = self.relative_clock_origin;
            #[cfg(not(windows))]
            let relative_origin = None;
            self.position = resolve_clock_position(
                self.clock_origin,
                start.elapsed().as_secs_f64(),
                relative_origin,
                session_clock,
                self.duration,
            );
        }
    }
}

#[cfg(windows)]
fn resolve_clock_position(
    clock_origin: f64,
    wall_elapsed: f64,
    relative_origin: Option<f64>,
    session_clock: Option<SessionClock>,
    duration: f64,
) -> f64 {
    let raw = match session_clock {
        Some(SessionClock::Absolute(pos)) => pos.max(0.),
        Some(SessionClock::Relative(current)) => {
            let elapsed = relative_origin
                .map(|origin| (current - origin).max(0.))
                .unwrap_or(wall_elapsed);
            clock_origin + elapsed
        }
        None => clock_origin + wall_elapsed,
    };
    if duration > 0. {
        raw.min(duration)
    } else {
        raw
    }
}

#[cfg(not(windows))]
fn resolve_clock_position(
    clock_origin: f64,
    wall_elapsed: f64,
    _relative_origin: Option<f64>,
    _session_clock: Option<()>,
    duration: f64,
) -> f64 {
    let raw = clock_origin + wall_elapsed;
    if duration > 0. {
        raw.min(duration)
    } else {
        raw
    }
}

fn sanitize_seek_target(seconds: f64, duration: f64) -> Option<f64> {
    if !seconds.is_finite() {
        return None;
    }
    let max = if duration.is_finite() {
        duration.max(0.)
    } else {
        0.
    };
    Some(seconds.clamp(0., max))
}

pub(super) fn open_playback(
    engine: &mut engine::Engine,
    generation: Generation,
    root: &Path,
    path: &Path,
) -> Result<Playback, PlaybackError> {
    if !crate::filesystem::valid(root, path) || !is_media(path) {
        return Err(PlaybackError::OpenFailed);
    }
    #[cfg(windows)]
    {
        let mut opened = engine.open(path)?;
        let has_video = opened.has_video();
        let (width, height, first_frame, title, artist, album) =
            if !has_video && favum_domain::media::is_audio(path) {
                let details = cover::extract_audio_details(path);
                let (w, h, frame) = match details.cover {
                    Some((w, h, bgra)) => (w, h, Some(Arc::new(bgra))),
                    None => (0, 0, None),
                };
                (w, h, frame, details.title, details.artist, details.album)
            } else {
                let (w, h, frame) = opened.take_video_info();
                (w, h, frame, None, None, None)
            };
        Ok(Playback {
            generation,
            path: path.to_path_buf(),
            duration: opened.duration(),
            position: 0.,
            playing: false,
            has_video,
            frame: FrameSlot::from_initial(width, height, first_frame),
            error: None,
            title,
            artist,
            album,
            inner: opened,
            clock: None,
            clock_origin: 0.,
            #[cfg(windows)]
            relative_clock_origin: None,
        })
    }
    #[cfg(not(windows))]
    {
        let _ = (engine, generation);
        Err(PlaybackError::UnsupportedEnvironment)
    }
}

#[cfg(test)]
mod tests {
    use super::sanitize_seek_target;

    #[test]
    fn sanitize_seek_target_rejects_non_finite_and_clamps() {
        assert_eq!(sanitize_seek_target(f64::NAN, 10.), None);
        assert_eq!(sanitize_seek_target(f64::INFINITY, 10.), None);
        assert_eq!(sanitize_seek_target(-2., 10.), Some(0.));
        assert_eq!(sanitize_seek_target(12., 10.), Some(10.));
        assert_eq!(sanitize_seek_target(5., f64::NAN), Some(0.));
    }

    #[cfg(windows)]
    #[test]
    fn resolve_clock_position_distinguishes_relative_and_absolute_clocks() {
        use super::{SessionClock, resolve_clock_position};

        // Relative WASAPI clock adds delta to clock_origin and clamps to duration.
        assert_eq!(
            resolve_clock_position(10., 0.5, Some(2.0), Some(SessionClock::Relative(3.25)), 20.),
            11.25
        );
        // Absolute mpv clock uses reported position directly without double-counting origin.
        assert_eq!(
            resolve_clock_position(10., 0.5, None, Some(SessionClock::Absolute(14.5)), 20.),
            14.5
        );
        assert_eq!(
            resolve_clock_position(10., 0.5, None, Some(SessionClock::Absolute(25.0)), 20.),
            20.
        );
        // Falls back to wall clock when backend clock is unavailable.
        assert_eq!(resolve_clock_position(10., 0.5, None, None, 20.), 10.5);
    }
}
