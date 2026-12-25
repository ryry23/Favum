use super::{
    Command, Wake, engine,
    state::{self, Playback},
};
use favum_application::ports::MediaSnapshot;
use std::{
    sync::{
        Arc, Mutex,
        mpsc::{self, RecvTimeoutError},
    },
    time::Duration,
};
pub(super) fn run(rx: mpsc::Receiver<Command>, snapshot: Arc<Mutex<MediaSnapshot>>, wake: Wake) {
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

pub(super) fn coalesce_command(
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

pub(super) fn publish(snapshot: &Mutex<MediaSnapshot>, next: MediaSnapshot, wake: &Wake) {
    *snapshot.lock().unwrap() = next;
    wake();
}

pub(super) fn publish_if_changed(
    snapshot: &Mutex<MediaSnapshot>,
    next: MediaSnapshot,
    wake: &Wake,
) {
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
