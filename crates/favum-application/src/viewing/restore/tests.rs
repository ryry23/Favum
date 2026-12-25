use super::super::harness::{FakeBackend, FakeStore, folder, setup};
use crate::{
    ports::BackgroundEvent,
    viewing::{ViewerCommand, ViewerService},
};
use favum_domain::{image::Image, navigation::Step};
use std::path::PathBuf;
#[test]
fn restart_keeps_tab_order_active_image_and_back_behavior() {
    use ViewerCommand::*;
    let (mut s, io, saved) = setup();
    s.execute(OpenRoot("r".into()));
    s.poll();
    folder(&io, s.generation(), "r", 5);
    s.poll();
    s.remember_offset(120.);
    s.execute(BackgroundItem(1));
    s.execute(BackgroundFolder("r/b".into()));
    s.poll();
    s.execute(MoveTab(2, 0));
    s.execute(OpenItem(2));
    s.execute(Next);
    drop(s);
    let mut again = ViewerService::new(
        Box::new(FakeBackend(io.clone())),
        Box::new(FakeStore(saved.clone())),
    );
    if let BackgroundEvent::Visited { result: Ok(v), .. } = &mut io.borrow_mut().events[0] {
        v.contents.images = (0..5)
            .map(|i| Image {
                path: format!("r/{i}.png").into(),
            })
            .collect();
    }
    again.poll();
    again.poll();
    assert_eq!(again.tab_count(), 3);
    assert_eq!(again.active_index(), 1);
    assert_eq!(again.tab_folder(0), Some(&PathBuf::from("r/b")));
    assert_eq!(again.tab_progress(2), Some((2, 5)));
    assert_eq!(again.tab_progress(1), Some((4, 5)));
    assert!(again.can_navigate(Step::Back));
    again.execute(SelectTab(1));
    assert_eq!(again.restore_position().0, 120.);
    again.execute(SelectTab(2));
    assert!(!again.can_navigate(Step::Back));
    for i in (0..4).rev() {
        again.execute(CloseTab(i));
    }
    drop(again);
    let mut empty = ViewerService::new(Box::new(FakeBackend(io)), Box::new(FakeStore(saved)));
    empty.poll();
    assert_eq!(empty.tab_count(), 1);
    assert_eq!(empty.tab_kind(0), crate::viewing::TabKind::Home);
}
#[test]
fn restore_skips_invalid_folders_and_missing_image() {
    use crate::settings::SavedTab;
    let (_, io, saved) = setup();
    {
        let mut st = saved.borrow_mut();
        st.settings.root = Some("r".into());
        st.settings.tabs = Some(
            ["r/../outside", "r/missing", "r"]
                .into_iter()
                .map(|p| SavedTab {
                    folder: p.into(),
                    image: Some("r/gone.png".into()),
                    ..Default::default()
                })
                .collect(),
        );
        st.settings.active = 2;
    }
    let mut s = ViewerService::new(
        Box::new(FakeBackend(io.clone())),
        Box::new(FakeStore(saved)),
    );
    s.poll();
    if let BackgroundEvent::Visited { result, .. } = &mut io.borrow_mut().events[0] {
        *result = Err(crate::error::ViewerError::FolderUnavailable);
    }
    s.poll();
    assert!(io.borrow().events.is_empty());
    assert_eq!(s.tab_count(), 1);
    assert!(!s.state().viewing);
    assert_eq!(s.active_index(), 0);
}
#[test]
fn restore_keeps_the_media_tab_on_the_list() {
    use crate::{browsing::FolderContents, settings::SavedTab};
    let (_, io, saved) = setup();
    {
        let mut st = saved.borrow_mut();
        st.settings.root = Some("r".into());
        st.settings.tabs = Some(vec![SavedTab {
            folder: "r".into(),
            image: Some("r/clip.mp4".into()),
            selection: Some("r/clip.mp4".into()),
            from_list: true,
            ..Default::default()
        }]);
    }
    let mut s = ViewerService::new(
        Box::new(FakeBackend(io.clone())),
        Box::new(FakeStore(saved)),
    );
    if let BackgroundEvent::Visited { result: Ok(v), .. } = &mut io.borrow_mut().events[0] {
        v.contents = FolderContents {
            media: vec!["r/clip.mp4".into()],
            ..Default::default()
        };
    }
    s.poll();
    assert_eq!(s.tab_count(), 1);
    assert!(!s.state().viewing);
    assert!(s.media_path().is_none());
    assert_eq!(s.list_selection(), Some(0));
}
#[test]
fn restart_on_home_only_clears_restoring_and_saves_changes() {
    use crate::settings::SavedTab;
    let (_, io, saved) = setup();
    {
        let mut st = saved.borrow_mut();
        st.settings.root = None;
        st.settings.tabs = Some(vec![SavedTab {
            home: true,
            ..Default::default()
        }]);
        st.settings.active = 0;
    }
    let mut s = ViewerService::new(
        Box::new(FakeBackend(io)),
        Box::new(FakeStore(saved.clone())),
    );
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.tab_kind(0), crate::viewing::TabKind::Home);
    s.execute(ViewerCommand::SetThumbnailEdge(224));
    assert_eq!(saved.borrow().settings.thumbnail_edge, 224);
}
#[test]
fn restart_on_home_with_background_tab_restores_all_tabs_and_saves() {
    use crate::settings::SavedTab;
    let (_, io, saved) = setup();
    {
        let mut st = saved.borrow_mut();
        st.settings.root = None;
        st.settings.tabs = Some(vec![
            SavedTab {
                root: Some("r".into()),
                folder: "r/a".into(),
                ..Default::default()
            },
            SavedTab {
                home: true,
                ..Default::default()
            },
        ]);
        st.settings.active = 1;
    }
    let mut s = ViewerService::new(
        Box::new(FakeBackend(io)),
        Box::new(FakeStore(saved.clone())),
    );
    s.poll();
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.active_index(), 1);
    assert_eq!(s.tab_kind(1), crate::viewing::TabKind::Home);
    assert_eq!(s.tab_folder(0), Some(&PathBuf::from("r/a")));
    s.execute(ViewerCommand::SetThumbnailEdge(224));
    assert_eq!(saved.borrow().settings.thumbnail_edge, 224);
}
#[test]
fn startup_without_saved_tabs_opens_one_home_tab() {
    let (s, _, _) = setup();
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.active_index(), 0);
    assert_eq!(s.tab_kind(0), crate::viewing::TabKind::Home);
    assert!(s.is_home());
}
