#[cfg(windows)]
use super::cover;
use super::{PlaybackError, engine, is_media};
use favum_application::{ids::Generation, ports::MediaSnapshot};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

pub(super) struct Playback {
    generation: u64,
    path: PathBuf,
    duration: f64,
    position: f64,
    playing: bool,
    has_video: bool,
    width: u32,
    height: u32,
    bgra: Option<Arc<Vec<u8>>>,
    frame_id: u64,
    error: Option<PlaybackError>,
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    #[cfg(windows)]
    inner: engine::OpenedSession,
    clock: Option<Instant>,
    clock_origin: f64,
    #[cfg(windows)]
    audio_clock_origin: Option<f64>,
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
            || current.frame_id != self.frame_id
            || (current.position - position).abs() >= 0.016
            || current.error.is_some() != self.error.is_some()
            || (self.error.is_some()
                && current.error != self.error.as_ref().map(PlaybackError::to_viewer_error))
    }

    pub(super) fn take_snapshot(&mut self, volume: f32) -> MediaSnapshot {
        MediaSnapshot {
            generation: Generation::new(self.generation),
            path: self.path.clone(),
            duration: self.duration,
            position: self.position.min(self.duration.max(0.)),
            playing: self.playing,
            ended: self.ended(),
            has_video: self.has_video,
            width: self.width,
            height: self.height,
            bgra: self.bgra.take(),
            frame_id: self.frame_id,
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
            self.audio_clock_origin = self.inner.audio_clock_seconds();
        }
        Ok(())
    }

    pub(super) fn pause(&mut self) {
        self.sync_clock();
        self.playing = false;
        self.clock = None;
        #[cfg(windows)]
        {
            self.audio_clock_origin = None;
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
        self.inner.seek(
            target,
            &mut self.bgra,
            &mut self.frame_id,
            &mut self.width,
            &mut self.height,
        )?;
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
            self.inner.pump(
                self.position,
                &mut self.bgra,
                &mut self.frame_id,
                &mut self.width,
                &mut self.height,
            )?;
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
            let elapsed_opt = self
                .audio_clock_origin
                .zip(self.inner.audio_clock_seconds())
                .map(|(origin, current)| (current - origin).max(0.));
            #[cfg(not(windows))]
            let elapsed_opt: Option<f64> = None;
            let elapsed =
                self.clock_origin + elapsed_opt.unwrap_or_else(|| start.elapsed().as_secs_f64());
            self.position = if self.duration > 0. {
                elapsed.min(self.duration)
            } else {
                elapsed
            };
        }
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
    generation: u64,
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
            if !has_video && cover::is_audio(path) {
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
        let frame_id = u64::from(first_frame.is_some());
        let mut playback = Playback {
            generation,
            path: path.to_path_buf(),
            duration: opened.duration(),
            position: 0.,
            playing: false,
            has_video,
            width,
            height,
            bgra: first_frame,
            frame_id,
            error: None,
            title,
            artist,
            album,
            inner: opened,
            clock: None,
            clock_origin: 0.,
            #[cfg(windows)]
            audio_clock_origin: None,
        };
        playback.position = 0.;
        Ok(playback)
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
}
