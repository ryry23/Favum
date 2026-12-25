mod worker;
use worker::run;
#[cfg(test)]
use worker::video_frame_due;
#[cfg(windows)]
mod audio;
#[cfg(windows)]
mod audio_stream;
pub(super) mod cover;
#[cfg(windows)]
mod engine;
#[cfg(not(windows))]
#[path = "fallback.rs"]
mod engine;
#[cfg(windows)]
mod mf;
#[cfg(windows)]
mod reader;
mod state;
#[cfg(windows)]
mod sync;
#[cfg(windows)]
mod video_stream;

use favum_application::{error::ViewerError, ports::MediaSnapshot};
use std::{
    fmt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    thread,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum PlaybackError {
    OpenFailed,
    UnsupportedFile,
    Unavailable,
    #[cfg_attr(windows, expect(dead_code, reason = "used on non-Windows targets"))]
    UnsupportedEnvironment,
    AudioFailed,
    SeekFailed,
}

impl PlaybackError {
    fn as_str(&self) -> &'static str {
        match self {
            Self::OpenFailed => "ファイルを開けません",
            Self::UnsupportedFile => "このファイルは再生できません",
            Self::Unavailable => "再生できません",
            Self::UnsupportedEnvironment => "この環境では再生できません",
            Self::AudioFailed => "音声を再生できません",
            Self::SeekFailed => "再生位置を変更できません",
        }
    }

    pub(super) fn into_open_error(self) -> ViewerError {
        ViewerError::FileUnavailable(Some(self.as_str().into()))
    }

    pub(super) fn to_viewer_error(&self) -> ViewerError {
        match self {
            Self::AudioFailed => ViewerError::AudioUnavailable,
            Self::SeekFailed => ViewerError::SeekFailed,
            Self::UnsupportedEnvironment => ViewerError::PlaybackUnsupportedEnvironment,
            Self::OpenFailed => ViewerError::FileUnavailable(None),
            Self::UnsupportedFile | Self::Unavailable => ViewerError::PlaybackUnavailable,
        }
    }
}

impl fmt::Display for PlaybackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

type Wake = Arc<dyn Fn() + Send + Sync>;

enum Command {
    Open {
        generation: u64,
        root: PathBuf,
        path: PathBuf,
    },
    Play,
    Pause,
    Seek(f64),
    Volume(f32),
    Stop,
    Shutdown,
}

pub struct MediaPlayer {
    tx: mpsc::Sender<Command>,
    snapshot: Arc<Mutex<MediaSnapshot>>,
    thread: Option<thread::JoinHandle<()>>,
}

impl MediaPlayer {
    pub fn new(wake: Wake) -> Self {
        let (tx, rx) = mpsc::channel();
        let snapshot = Arc::new(Mutex::new(MediaSnapshot::default()));
        let shared = snapshot.clone();
        let thread = thread::spawn(move || run(rx, shared, wake));
        Self {
            tx,
            snapshot,
            thread: Some(thread),
        }
    }
    pub fn open(&self, generation: u64, root: PathBuf, path: PathBuf) {
        let _ = self.tx.send(Command::Open {
            generation,
            root,
            path,
        });
    }
    pub fn play(&self) {
        let _ = self.tx.send(Command::Play);
    }
    pub fn pause(&self) {
        let _ = self.tx.send(Command::Pause);
    }
    pub fn seek(&self, seconds: f64) {
        let _ = self.tx.send(Command::Seek(seconds));
    }
    pub fn stop(&self) {
        let _ = self.tx.send(Command::Stop);
    }
    pub fn set_volume(&self, volume: f32) {
        let _ = self.tx.send(Command::Volume(volume));
    }
    pub fn snapshot(&self) -> MediaSnapshot {
        let mut guard = self.snapshot.lock().unwrap();
        let bgra = guard.bgra.take();
        let mut snap = guard.clone();
        snap.bgra = bgra;
        snap
    }
}

impl Drop for MediaPlayer {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Shutdown);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

const VIDEO_EXT: &[&str] = &["mp4", "m4v", "mov", "wmv", "avi", "3gp", "mkv"];

pub(super) fn is_media(path: &Path) -> bool {
    cover::is_audio(path)
        || path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                VIDEO_EXT
                    .iter()
                    .any(|known| ext.eq_ignore_ascii_case(known))
            })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use std::time::Instant;

    #[test]
    fn supported_media_extensions_are_listed() {
        for name in [
            "a.MP3", "b.mp4", "c.wav", "d.WMA", "e.m4a", "f.aac", "g.m4v", "h.mov", "i.wmv",
            "j.avi", "k.3gp", "l.mkv", "m.MKV",
        ] {
            assert!(is_media(Path::new(name)), "{name}");
        }
        assert!(!is_media(Path::new("d.png")));
        assert!(!is_media(Path::new("e.webm")));
    }

    #[test]
    fn missing_media_fails_to_open() {
        let player = MediaPlayer::new(Arc::new(|| {}));
        player.open(
            1,
            PathBuf::from("missing-root"),
            PathBuf::from("missing.mp4"),
        );
        let started = Instant::now();
        loop {
            let snapshot = player.snapshot();
            if snapshot.ready {
                assert_eq!(
                    snapshot.error,
                    Some(ViewerError::FileUnavailable(Some(
                        "ファイルを開けません".into()
                    )))
                );
                break;
            }
            assert!(started.elapsed() < Duration::from_secs(3));
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[cfg(windows)]
    #[test]
    fn unstarted_or_corrupt_media_reports_playback_error_messages() {
        let dir = std::env::temp_dir().join(format!("favum-playerr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let canonical = std::fs::canonicalize(&dir).unwrap();
        let broken = canonical.join("broken.mp4");
        std::fs::write(&broken, b"not a valid mp4").unwrap();

        let player = MediaPlayer::new(Arc::new(|| {}));
        player.open(2, canonical.clone(), broken);
        let started = Instant::now();
        loop {
            let snapshot = player.snapshot();
            if snapshot.ready {
                assert_eq!(
                    snapshot.error,
                    Some(ViewerError::FileUnavailable(Some(
                        "ファイルを開けません".into()
                    )))
                );
                break;
            }
            assert!(started.elapsed() < Duration::from_secs(3));
            thread::sleep(Duration::from_millis(10));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn video_frames_wait_until_their_timestamp() {
        assert!(!video_frame_due(0.033, 0.010));
        assert!(video_frame_due(0.033, 0.033));
        assert!(video_frame_due(0.033, 0.040));
    }
}
