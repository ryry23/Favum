use super::super::harness::{FakeBackend, FakeStore, folder, setup};
use crate::{
    ports::BackgroundEvent,
    viewing::{ViewerCommand, ViewerService},
};
use favum_domain::navigation::Step;
use std::path::PathBuf;

#[test]
fn volume_is_shared_and_restored_after_restart() {
    let (mut s, io, saved) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    folder(&io, s.generation(), "root", 1);
    if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
        contents.media.push("root/clip.mp4".into());
    }
    s.poll();
    s.execute(ViewerCommand::OpenItem(0));
    s.poll();
    s.execute(ViewerCommand::SetVolume(0.35));
    assert_eq!(s.media().volume, 0.35);
    assert_eq!(saved.borrow().settings.volume, 0.35);
    let mut restored = ViewerService::new(
        Box::new(FakeBackend(io.clone())),
        Box::new(FakeStore(saved)),
    );
    assert_eq!(io.borrow().media.volume, 0.35);
    restored.execute(ViewerCommand::OpenRoot("root".into()));
    restored.poll();
    folder(&io, restored.generation(), "root", 1);
    if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
        contents.media.push("root/clip.mp4".into());
    }
    restored.poll();
    restored.execute(ViewerCommand::OpenItem(0));
    restored.poll();
    assert_eq!(restored.media().volume, 0.35);
}

#[test]
fn media_steps_keep_history_and_play_only_after_ready() {
    use favum_domain::viewing::Direction::{Next, Previous};
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("r".into()));
    s.poll();
    folder(&io, s.generation(), "r", 2);
    if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
        contents
            .media
            .extend([PathBuf::from("r/a.wav"), PathBuf::from("r/b.mp4")]);
    }
    s.poll();
    s.execute(ViewerCommand::OpenItem(0));
    s.poll();
    assert!(!s.can_step_media(Previous));
    assert!(s.can_step_media(Next));
    s.execute(ViewerCommand::StepMedia(Previous));
    s.poll();
    assert_eq!(io.borrow().media_opens.len(), 1);
    s.execute(ViewerCommand::StepMedia(Next));
    s.poll();
    assert!(!s.media().playing);
    assert!(!s.can_step_media(Next));
    assert_eq!(s.media_path(), Some(&PathBuf::from("r/b.mp4")));
    s.execute(ViewerCommand::SetVolume(0.35));
    s.execute(ViewerCommand::ToggleMute);
    assert_eq!(s.media().volume, 0.);
    s.execute(ViewerCommand::ToggleMute);
    assert_eq!(s.media().volume, 0.35);
    s.execute(ViewerCommand::ToggleMute);
    s.execute(ViewerCommand::SetVolume(0.25));
    s.execute(ViewerCommand::StepMedia(Previous));
    assert!(!io.borrow().media_playing);
    io.borrow_mut().delay_media = true;
    s.poll();
    assert!(!io.borrow().media_playing);
    io.borrow_mut().media.ready = true;
    io.borrow_mut().delay_media = false;
    s.poll();
    assert!(io.borrow().media_playing);
    assert!(s.media().playing);
    assert_eq!(s.media().volume, 0.25);
    assert_eq!(s.media().position, 0.);
    assert!(!s.can_navigate(Step::Back));
    assert!(s.can_navigate(Step::Forward));
    s.execute(ViewerCommand::ShowList);
    s.poll();
    assert!(!s.viewing_media());
    s.execute(ViewerCommand::BackgroundItem(0));
    s.execute(ViewerCommand::SelectTab(1));
    s.poll();
    s.execute(ViewerCommand::StepMedia(Next));
    s.poll();
    assert!(s.can_navigate(Step::Back));
    assert!(!s.can_navigate(Step::Forward));
}

#[test]
fn media_auto_next_on_natural_end_only() {
    let open_two_media = || {
        let (mut s, io, _) = setup();
        s.execute(ViewerCommand::OpenRoot("r".into()));
        s.poll();
        folder(&io, s.generation(), "r", 0);
        if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
            contents.media.push("r/a.mp4".into());
            contents.media.push("r/b.mp4".into());
        }
        s.poll();
        s.execute(ViewerCommand::OpenItem(0));
        s.poll();
        (s, io)
    };

    // 1. Playing file ends -> moves to next file and autoplays when ready.
    {
        let (mut s, io) = open_two_media();
        {
            let mut b = io.borrow_mut();
            b.media.generation = crate::ids::Generation::new(s.generation());
            b.media.path = "r/a.mp4".into();
            b.media.ready = true;
            b.media.duration = 10.;
            b.media.playing = true;
        }
        s.poll();
        assert_eq!(s.media_path(), Some(&PathBuf::from("r/a.mp4")));
        assert!(s.media().playing);

        {
            let mut b = io.borrow_mut();
            b.media.position = 10.;
            b.media.playing = false;
            b.media.ended = true;
        }
        s.poll();
        assert_eq!(s.media_path(), Some(&PathBuf::from("r/b.mp4")));

        {
            let mut b = io.borrow_mut();
            b.media.generation = crate::ids::Generation::new(s.generation());
            b.media.path = "r/b.mp4".into();
            b.media.ready = true;
            b.media.duration = 12.;
            b.media.position = 0.;
            b.media.playing = false;
            b.media.ended = false;
        }
        s.poll();
        assert!(s.media().playing);
    }

    // 2. Last file ends -> stays on last file and stops.
    {
        let (mut s, io) = open_two_media();
        s.execute(ViewerCommand::StepMedia(
            favum_domain::viewing::Direction::Next,
        ));
        s.poll();
        assert_eq!(s.media_path(), Some(&PathBuf::from("r/b.mp4")));
        {
            let mut b = io.borrow_mut();
            b.media.generation = crate::ids::Generation::new(s.generation());
            b.media.path = "r/b.mp4".into();
            b.media.ready = true;
            b.media.duration = 12.;
            b.media.playing = true;
        }
        s.poll();
        {
            let mut b = io.borrow_mut();
            b.media.position = 12.;
            b.media.playing = false;
            b.media.ended = true;
        }
        s.poll();
        assert_eq!(s.media_path(), Some(&PathBuf::from("r/b.mp4")));
        assert!(!s.media().playing);
    }

    // 3. Paused file reporting ended=true -> does not advance.
    {
        let (mut s, io) = open_two_media();
        {
            let mut b = io.borrow_mut();
            b.media.generation = crate::ids::Generation::new(s.generation());
            b.media.path = "r/a.mp4".into();
            b.media.ready = true;
            b.media.duration = 10.;
            b.media.playing = false;
            b.media.ended = true;
        }
        s.poll();
        assert_eq!(s.media_path(), Some(&PathBuf::from("r/a.mp4")));
        assert!(s.media().playing);
    }

    // 4. Error with ended=true -> does not advance.
    {
        let (mut s, io) = open_two_media();
        {
            let mut b = io.borrow_mut();
            b.media.generation = crate::ids::Generation::new(s.generation());
            b.media.path = "r/a.mp4".into();
            b.media.ready = true;
            b.media.duration = 10.;
            b.media.playing = true;
        }
        s.poll();
        {
            let mut b = io.borrow_mut();
            b.media.position = 10.;
            b.media.playing = false;
            b.media.ended = true;
            b.media.error = Some(crate::error::ViewerError::PlaybackUnavailable);
        }
        s.poll();
        assert_eq!(s.media_path(), Some(&PathBuf::from("r/a.mp4")));
        assert!(!s.media().playing);
        assert_eq!(s.error().as_deref(), Some("playback unavailable"));
    }
}

#[test]
fn opening_another_folder_records_current_media_position() {
    let (mut s, io, saved) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    folder(&io, s.generation(), "root", 0);
    if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
        contents.media.push("root/clip.mp4".into());
    }
    s.poll();
    s.execute(ViewerCommand::OpenItem(0));
    s.poll();
    {
        let mut b = io.borrow_mut();
        b.media.generation = crate::ids::Generation::new(s.generation());
        b.media.path = "root/clip.mp4".into();
        b.media.ready = true;
        b.media.duration = 120.;
        b.media.position = 42.5;
        b.media.playing = true;
    }
    s.poll();

    s.execute(ViewerCommand::OpenRoot("other".into()));
    s.poll();
    s.poll();

    assert_eq!(
        saved
            .borrow()
            .settings
            .media_positions
            .iter()
            .find(|(p, _)| p == &PathBuf::from("root/clip.mp4"))
            .map(|(_, pos)| *pos),
        Some(42.5)
    );
}

#[test]
fn media_forward_then_escape_then_forward_reopens_media() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("r".into()));
    s.poll();
    folder(&io, s.generation(), "r", 0);
    if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
        contents
            .media
            .extend([PathBuf::from("r/a.mp3"), PathBuf::from("r/b.mp3")]);
    }
    s.poll();
    s.execute(ViewerCommand::OpenItem(0));
    s.poll();
    assert_eq!(s.media_path(), Some(&PathBuf::from("r/a.mp3")));

    s.execute(ViewerCommand::Navigate(Step::Forward));
    s.poll();
    assert_eq!(s.media_path(), Some(&PathBuf::from("r/b.mp3")));

    s.execute(ViewerCommand::ShowList);
    s.poll();
    assert!(!s.viewing_media());
    assert_eq!(s.folder(), Some(&PathBuf::from("r")));
    assert!(s.can_navigate(Step::Forward));

    s.execute(ViewerCommand::Navigate(Step::Forward));
    s.poll();
    assert!(s.viewing_media());
    assert_eq!(s.media_path(), Some(&PathBuf::from("r/b.mp3")));
}

#[test]
fn new_tab_media_forward_then_escape_then_forward_clears_forward_history() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("r".into()));
    s.poll();
    folder(&io, s.generation(), "r", 0);
    if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
        contents
            .media
            .extend([PathBuf::from("r/a.mp3"), PathBuf::from("r/b.mp3")]);
    }
    s.poll();
    s.execute(ViewerCommand::BackgroundItem(0));
    s.execute(ViewerCommand::SelectTab(1));
    s.poll();
    s.execute(ViewerCommand::Navigate(Step::Forward));
    s.poll();
    assert_eq!(s.media_path(), Some(&PathBuf::from("r/b.mp3")));

    s.execute(ViewerCommand::ShowList);
    s.poll();
    assert!(!s.viewing_media());
    assert_eq!(s.folder(), Some(&PathBuf::from("r")));
    assert!(!s.can_navigate(Step::Forward));
}

#[test]
fn up_from_media_does_not_duplicate_folder_history_entry() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    folder(&io, s.generation(), "root", 0);
    if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
        contents.folders.push(PathBuf::from("root/b"));
    }
    s.poll();

    s.execute(ViewerCommand::OpenFolder("root/b".into()));
    s.poll();
    folder(&io, s.generation(), "root/b", 0);
    if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
        contents.media.push(PathBuf::from("root/b/song.mp3"));
    }
    s.poll();

    s.execute(ViewerCommand::OpenItem(0));
    s.poll();
    assert_eq!(s.media_path(), Some(&PathBuf::from("root/b/song.mp3")));

    s.execute(ViewerCommand::Navigate(Step::Up));
    s.poll();
    assert!(!s.viewing_media());
    assert_eq!(s.folder(), Some(&PathBuf::from("root/b")));
    assert!(s.can_navigate(Step::Back));

    // A single Back must return to folder A (root), not a duplicate folder B entry.
    s.execute(ViewerCommand::Navigate(Step::Back));
    s.poll();
    assert_eq!(s.folder(), Some(&PathBuf::from("root")));
}
