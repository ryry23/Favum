#[cfg(windows)]
mod audio;
mod cover;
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

use favum_application::{error::ViewerError, ports::MediaSnapshot};
use state::Playback;
use std::{
    fmt,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::Duration,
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
        self.snapshot.lock().unwrap().clone()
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

fn run(rx: mpsc::Receiver<Command>, snapshot: Arc<Mutex<MediaSnapshot>>, wake: Wake) {
    let mut engine = engine::Engine::start();
    let mut playback: Option<Playback> = None;
    let mut volume = 1.0f32;
    let mut pending = std::collections::VecDeque::new();
    loop {
        let playing = playback.as_ref().is_some_and(Playback::is_playing);
        let command = if let Some(cmd) = pending.pop_front() {
            Some(cmd)
        } else if playing {
            match rx.recv_timeout(Duration::from_millis(8)) {
                Ok(command) => Some(command),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match rx.recv() {
                Ok(command) => Some(command),
                Err(_) => break,
            }
        };
        let command = coalesce_command(command, &rx, &mut pending);
        match command {
            Some(Command::Shutdown) => break,
            Some(Command::Open {
                generation,
                root,
                path,
            }) => {
                playback = None;
                publish(
                    &snapshot,
                    MediaSnapshot {
                        generation: favum_application::ids::Generation::new(generation),
                        path: path.clone(),
                        volume,
                        ..Default::default()
                    },
                    &wake,
                );
                match state::open_playback(&mut engine, generation, &root, &path) {
                    Ok(mut opened) => {
                        opened.set_volume(volume);
                        publish(&snapshot, opened.snapshot(volume), &wake);
                        playback = Some(opened);
                    }
                    Err(error) => publish(
                        &snapshot,
                        MediaSnapshot {
                            generation: favum_application::ids::Generation::new(generation),
                            path,
                            ready: true,
                            error: Some(error.into_open_error()),
                            volume,
                            ..Default::default()
                        },
                        &wake,
                    ),
                }
            }
            Some(Command::Play) => {
                if let Some(playback) = playback.as_mut()
                    && playback.error().is_none()
                {
                    let seek_err = playback.ended().then(|| playback.seek(0.).err()).flatten();
                    if let Some(error) = seek_err.or_else(|| playback.play().err()) {
                        playback.set_error(error);
                    }
                    publish(&snapshot, playback.snapshot(volume), &wake);
                }
            }
            Some(Command::Pause) => {
                if let Some(playback) = playback.as_mut() {
                    playback.pause();
                    publish(&snapshot, playback.snapshot(volume), &wake);
                }
            }
            Some(Command::Seek(seconds)) => {
                if let Some(playback) = playback.as_mut()
                    && playback.error().is_none()
                {
                    if let Err(error) = playback.seek(seconds) {
                        playback.set_error(error);
                    }
                    publish(&snapshot, playback.snapshot(volume), &wake);
                }
            }
            Some(Command::Volume(next)) => {
                volume = favum_application::ports::clamp_volume(next);
                if let Some(playback) = playback.as_mut() {
                    playback.set_volume(volume);
                    publish(&snapshot, playback.snapshot(volume), &wake);
                } else {
                    let mut current = snapshot.lock().unwrap().clone();
                    current.volume = volume;
                    publish(&snapshot, current, &wake);
                }
            }
            Some(Command::Stop) => {
                playback = None;
                publish(
                    &snapshot,
                    MediaSnapshot {
                        volume,
                        ..Default::default()
                    },
                    &wake,
                );
            }
            None => {
                if let Some(playback) = playback.as_mut() {
                    if let Err(error) = playback.advance() {
                        playback.pause();
                        playback.set_error(error);
                    }
                    publish_if_changed(&snapshot, playback.snapshot(volume), &wake);
                }
            }
        }
    }
}

fn coalesce_command(
    initial: Option<Command>,
    rx: &mpsc::Receiver<Command>,
    pending: &mut std::collections::VecDeque<Command>,
) -> Option<Command> {
    let mut current = initial?;
    while matches!(current, Command::Open { .. } | Command::Stop) {
        match rx.try_recv() {
            Ok(next @ (Command::Open { .. } | Command::Stop | Command::Shutdown)) => {
                // Earlier Play/Pause/Seek targeted the superseded Open/Stop.
                pending.retain(|cmd| matches!(cmd, Command::Volume(_)));
                current = next;
            }
            Ok(other) => {
                pending.push_back(other);
            }
            Err(_) => break,
        }
    }
    Some(current)
}

fn publish(snapshot: &Mutex<MediaSnapshot>, next: MediaSnapshot, wake: &Wake) {
    *snapshot.lock().unwrap() = next;
    wake();
}

fn publish_if_changed(snapshot: &Mutex<MediaSnapshot>, next: MediaSnapshot, wake: &Wake) {
    let mut guard = snapshot.lock().unwrap();
    let changed = guard.playing != next.playing
        || guard.ended != next.ended
        || guard.frame_id != next.frame_id
        || guard.error != next.error
        || (guard.position - next.position).abs() >= 0.016;
    if changed {
        *guard = next;
        drop(guard);
        wake();
    }
}

pub(super) fn video_frame_due(time: f64, position: f64) -> bool {
    time <= position
}

#[cfg(test)]
mod tests {
    use super::*;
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
