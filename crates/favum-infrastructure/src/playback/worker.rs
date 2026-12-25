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
                        publish(&snapshot, opened.take_snapshot(volume), &wake);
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
                    publish(&snapshot, playback.take_snapshot(volume), &wake);
                }
            }
            Some(Command::Pause) => {
                if let Some(playback) = playback.as_mut() {
                    playback.pause();
                    publish(&snapshot, playback.take_snapshot(volume), &wake);
                }
            }
            Some(Command::Seek(seconds)) => {
                if let Some(playback) = playback.as_mut()
                    && playback.error().is_none()
                {
                    if let Err(error) = playback.seek(seconds) {
                        playback.set_error(error);
                    }
                    publish(&snapshot, playback.take_snapshot(volume), &wake);
                }
            }
            Some(Command::Volume(next)) => {
                volume = favum_application::ports::clamp_volume(next);
                if let Some(playback) = playback.as_mut() {
                    playback.set_volume(volume);
                    publish(&snapshot, playback.take_snapshot(volume), &wake);
                } else {
                    snapshot.lock().unwrap().volume = volume;
                    wake();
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
                    if playback.snapshot_differs(&snapshot.lock().unwrap()) {
                        publish(&snapshot, playback.take_snapshot(volume), &wake);
                    }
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

pub(super) fn publish(snapshot: &Mutex<MediaSnapshot>, mut next: MediaSnapshot, wake: &Wake) {
    let mut guard = snapshot.lock().unwrap();
    if next.bgra.is_none() && guard.generation == next.generation && guard.frame_id == next.frame_id
    {
        next.bgra = guard.bgra.take();
    }
    *guard = next;
    drop(guard);
    wake();
}

pub(super) fn video_frame_due(time: f64, position: f64) -> bool {
    time <= position
}

#[cfg(test)]
mod tests {
    use super::publish;
    use favum_application::{ids::Generation, ports::MediaSnapshot};
    use std::sync::{Arc, Mutex};

    #[test]
    fn publish_preserves_unconsumed_frame_on_position_update() {
        let shared = Mutex::new(MediaSnapshot::default());
        let wake: super::Wake = Arc::new(|| {});
        let frame = Arc::new(vec![1u8, 2, 3, 4]);
        publish(
            &shared,
            MediaSnapshot {
                generation: Generation::new(1),
                frame_id: 7,
                position: 1.0,
                bgra: Some(frame),
                ..Default::default()
            },
            &wake,
        );
        publish(
            &shared,
            MediaSnapshot {
                generation: Generation::new(1),
                frame_id: 7,
                position: 1.02,
                bgra: None,
                ..Default::default()
            },
            &wake,
        );
        let taken = shared.lock().unwrap().bgra.take().unwrap();
        assert_eq!(Arc::try_unwrap(taken).unwrap(), vec![1u8, 2, 3, 4]);
    }
}
