use super::{
    ViewerCommand, ViewerService,
    harness::{FakeBackend, FakeStore, folder, setup},
};
use crate::{
    application::ports::BackgroundEvent,
    domain::{image::ImageMetadata, navigation::Step, viewing::DisplayMode},
};
use std::path::PathBuf;
#[test]
fn mode_survives_folder_changes_and_restart() {
    let (mut s, io, saved) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    folder(&io, 1, "root", 6);
    s.poll();
    s.execute(ViewerCommand::OpenItem(2));
    s.execute(ViewerCommand::SetDisplayMode(DisplayMode::ToLeft));
    s.poll();
    assert_eq!(io.borrow().metadata_requests, vec![s.generation()]);
    io.borrow_mut().events.push(BackgroundEvent::Metadata {
        generation: s.generation(),
        images: vec![
            ImageMetadata {
                width: 400,
                height: 600
            };
            6
        ],
    });
    s.poll();
    assert_eq!(
        s.state().current_unit(s.display_mode(), 6).unwrap().images,
        1..3
    );
    assert_eq!(s.state().metadata[1].width, 400);
    assert_eq!(s.state().metadata[1].height, 600);
    s.execute(ViewerCommand::Next);
    assert_eq!(s.state().selected, Some(3));
    s.execute(ViewerCommand::Previous);
    assert_eq!(s.state().selected, Some(1));
    s.execute(ViewerCommand::SetDisplayMode(DisplayMode::Single));
    assert_eq!(
        s.state().current_unit(s.display_mode(), 6).unwrap().images,
        1..2
    );
    s.execute(ViewerCommand::SetDisplayMode(DisplayMode::ToLeft));
    s.execute(ViewerCommand::ShowList);
    s.execute(ViewerCommand::OpenFolder("root/photos".into()));
    s.poll();
    assert!(s.state().metadata.is_empty());
    assert_eq!(s.display_mode(), DisplayMode::ToLeft);
    assert!(!s.state().viewing);
    s.execute(ViewerCommand::OpenFolder("root".into()));
    s.poll();
    assert_eq!(s.display_mode(), DisplayMode::ToLeft);
    assert!(saved.borrow().writes >= 4);
    let restored = ViewerService::new(Box::new(FakeBackend(io)), Box::new(FakeStore(saved)));
    assert_eq!(restored.display_mode(), DisplayMode::ToLeft);
    let mut restored = restored;
    restored.execute(ViewerCommand::OpenFolder("new".into()));
    assert_eq!(restored.display_mode(), DisplayMode::ToLeft);
    restored.execute(ViewerCommand::SetDisplayMode(DisplayMode::Single));
    restored.execute(ViewerCommand::OpenFolder("root".into()));
    assert_eq!(restored.display_mode(), DisplayMode::Single);
}
#[test]
fn missing_images_are_split_into_display_and_prefetch_in_order() {
    let (mut s, io, _) = setup();
    let [a, b, c, d] =
        ["a", "b", "c", "d"].map(|n| s.request(format!("{n}.png").into(), 1024, 1024));
    let wanted = [a.clone(), b.clone(), c.clone(), d.clone()];
    s.request_images(
        &wanted,
        &[b.clone(), a.clone()],
        vec![d.clone(), a.clone(), c.clone(), b.clone()],
    );
    assert_eq!(io.borrow().image_requests, (vec![a, b], vec![d, c]));
    s.execute(ViewerCommand::OpenRoot("other".into()));
    s.poll();
    assert_eq!(io.borrow().image_requests, (vec![], vec![]));
}

#[test]
fn prefetch_results_are_accepted_only_while_retained() {
    use crate::application::loading::{DecodedImage, ImageResult};
    let (mut s, io, _) = setup();
    let current = s.request("current.png".into(), 1024, 1024);
    let next = s.request("next.png".into(), 1024, 1024);
    let event = || {
        BackgroundEvent::Image(ImageResult {
            request: next.clone(),
            result: Ok(DecodedImage::rgba([1, 1], vec![255; 4])),
        })
    };
    let pair = [current.clone(), next.clone()];
    s.request_images(&pair, &pair[..1], vec![next.clone()]);
    let replacements = io.borrow().replacements;
    s.request_images(&pair, &pair[..1], vec![next.clone()]);
    assert_eq!(io.borrow().replacements, replacements);
    io.borrow_mut().events.push(event());
    assert_eq!(s.poll().len(), 1);
    s.request_images(&pair[..1], &pair[..1], vec![]);
    io.borrow_mut().events.push(event());
    assert!(s.poll().is_empty());
    s.request_images(std::slice::from_ref(&next), &[], vec![]);
    s.execute(ViewerCommand::OpenRoot("other".into()));
    io.borrow_mut().events.push(event());
    assert!(s.poll().is_empty());
}

#[test]
fn single_image_navigation_wraps_only_while_viewing() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    folder(&io, 1, "root", 6);
    s.poll();
    s.execute(ViewerCommand::OpenItem(0));
    assert_eq!(s.tab_count(), 2);
    s.execute(ViewerCommand::Previous);
    assert_eq!(s.state().selected, Some(5));
    s.execute(ViewerCommand::Next);
    assert_eq!(s.state().selected, Some(0));
    s.execute(ViewerCommand::SelectTab(0));
    assert!(!s.state().viewing);
    s.execute(ViewerCommand::Previous);
    assert_eq!(s.list_selection(), Some(0));
}
#[test]
fn mixed_grid_keeps_image_navigation_separate() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    folder(&io, 1, "root", 2);
    if let BackgroundEvent::Folder { contents, .. } = &mut io.borrow_mut().events[0] {
        contents.folders.push("root/sub".into());
    }
    s.poll();
    s.execute(ViewerCommand::Previous);
    assert_eq!(s.folder().cloned(), Some("root".into()));
    s.execute(ViewerCommand::Next);
    assert_eq!(s.list_selection(), Some(1));
    s.execute(ViewerCommand::OpenItem(1));
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.state().selected, Some(0));
    s.execute(ViewerCommand::Previous);
    assert_eq!(s.state().selected, Some(1));
    s.execute(ViewerCommand::SelectTab(0));
    assert!(!s.state().viewing);
    assert_eq!(s.list_selection(), Some(1));
    s.execute(ViewerCommand::MoveSelection(-1));
    assert_eq!(s.list_selection(), Some(0));
    s.execute(ViewerCommand::OpenItem(0));
    s.poll();
    assert_eq!(s.folder().cloned(), Some("root/sub".into()));
    assert_eq!(s.list_selection(), None);
    assert!(!s.state().viewing);
}
#[test]
fn explorer_opens_only_the_target_without_navigating() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    let generation = s.generation();
    for path in ["root/sub", "root/../outside", "other"] {
        s.execute(ViewerCommand::OpenInExplorer(path.into()));
    }
    assert_eq!(io.borrow().explorer, vec![PathBuf::from("root/sub")]);
    assert_eq!(s.folder().cloned(), Some("root".into()));
    assert!(!s.can_navigate(Step::Back));
    assert_eq!(s.generation(), generation);
}

#[test]
fn favorites_stay_separate_from_opened_folders() {
    let (mut s, io, saved) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    for path in ["root/a", "other", "root/../outside"] {
        s.execute(ViewerCommand::ToggleFavorite(path.into()));
    }
    assert_eq!(saved.borrow().settings.opened, vec![PathBuf::from("root")]);
    assert_eq!(
        saved.borrow().settings.favorites,
        vec![PathBuf::from("root/a")]
    );
    s.execute(ViewerCommand::OpenFavorite("root/a".into()));
    s.poll();
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.active_index(), 0);
    assert_eq!(s.folder().cloned(), Some("root/a".into()));
    assert_eq!(s.root().cloned(), Some("root".into()));
    assert_eq!(s.tree_open().map(PathBuf::from), Some("root".into()));
    assert_eq!(
        s.opened().cloned().collect::<Vec<_>>(),
        vec![PathBuf::from("root")]
    );
    assert_eq!(s.favorites().count(), 1);
    s.execute(ViewerCommand::OpenFavorite("root/a".into()));
    s.poll();
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.active_index(), 0);
    assert_eq!(s.folder().cloned(), Some("root/a".into()));
    s.execute(ViewerCommand::BackgroundFavorite("root/a".into()));
    s.poll();
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.active_index(), 0);
    assert_eq!(s.folder().cloned(), Some("root/a".into()));
    s.execute(ViewerCommand::OpenRoot("other".into()));
    s.poll();
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.folder().cloned(), Some("other".into()));
    assert_eq!(
        s.opened().cloned().collect::<Vec<_>>(),
        vec![PathBuf::from("root"), PathBuf::from("other")]
    );
    assert_eq!(s.tree_open().map(PathBuf::from), Some("other".into()));
    s.execute(ViewerCommand::CollapseTree);
    assert!(s.tree_open().is_none());
    assert_eq!(s.folder().cloned(), Some("other".into()));
    s.execute(ViewerCommand::SelectTab(1));
    assert_eq!(s.folder().cloned(), Some("root/a".into()));
    assert!(s.tree_open().is_none());
    s.execute(ViewerCommand::RemoveFavorite("root/a".into()));
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.favorites().count(), 0);
    s.execute(ViewerCommand::RemoveOpened("other".into()));
    assert_eq!(s.tab_count(), 1);
    assert_eq!(
        s.opened().cloned().collect::<Vec<_>>(),
        vec![PathBuf::from("root")]
    );
    s.execute(ViewerCommand::AddFavorite("root/a".into()));
    assert_eq!(s.favorites().count(), 1);
    let mut restored = ViewerService::new(Box::new(FakeBackend(io)), Box::new(FakeStore(saved)));
    restored.poll();
    assert_eq!(restored.opened().count(), 1);
    assert_eq!(restored.favorites().count(), 1);
}
#[test]
fn recent_folders_keep_ten_opened_paths_and_skip_history() {
    let (mut s, io, saved) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    folder(&io, s.generation(), "root", 1);
    s.poll();
    s.execute(ViewerCommand::OpenItem(0));
    assert_eq!(
        s.recent().cloned().collect::<Vec<_>>(),
        vec![PathBuf::from("root")]
    );
    s.execute(ViewerCommand::OpenFolder("root/a".into()));
    s.poll();
    s.execute(ViewerCommand::Navigate(Step::Back));
    s.poll();
    s.execute(ViewerCommand::Navigate(Step::Up));
    s.poll();
    assert_eq!(
        s.recent().cloned().collect::<Vec<_>>(),
        vec![PathBuf::from("root/a"), PathBuf::from("root")]
    );
    s.execute(ViewerCommand::BackgroundFolder("root/a".into()));
    s.poll();
    assert_eq!(s.recent().next().map(PathBuf::from), Some("root/a".into()));
    for n in 0..12 {
        s.execute(ViewerCommand::OpenFolder(format!("root/{n}").into()));
        s.poll();
    }
    let recent: Vec<_> = s.recent().cloned().collect();
    assert_eq!(recent.len(), 10);
    assert_eq!(recent[0], PathBuf::from("root/11"));
    assert!(!recent.iter().any(|path| path == &PathBuf::from("root")));
    s.execute(ViewerCommand::OpenFolder("root/5".into()));
    s.poll();
    assert_eq!(s.recent().next().map(PathBuf::from), Some("root/5".into()));
    assert_eq!(s.recent().count(), 10);
    let kept: Vec<_> = s.recent().cloned().collect();
    let mut restored = ViewerService::new(Box::new(FakeBackend(io)), Box::new(FakeStore(saved)));
    assert_eq!(restored.recent().cloned().collect::<Vec<_>>(), kept);
    restored.poll();
    assert_eq!(restored.recent().cloned().collect::<Vec<_>>(), kept);
}
#[test]
fn only_the_folder_menu_adds_a_designated_folder() {
    let (mut s, _, _) = setup();
    s.execute(ViewerCommand::OpenRecent("loose".into()));
    s.poll();
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.active_index(), 0);
    assert_eq!(s.folder().cloned(), Some("loose".into()));
    assert_eq!(s.root().cloned(), Some("loose".into()));
    assert!(s.tree_open().is_none());
    assert_eq!(s.opened().count(), 0);
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    assert_eq!(
        s.opened().cloned().collect::<Vec<_>>(),
        vec![PathBuf::from("root")]
    );
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.folder().cloned(), Some("root".into()));
    assert_eq!(s.tree_open().map(PathBuf::from), Some("root".into()));
    s.execute(ViewerCommand::OpenOpened("root".into()));
    s.poll();
    assert_eq!(s.opened().count(), 1);
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.active_index(), 0);
    assert_eq!(s.folder().cloned(), Some("root".into()));
    assert_eq!(s.tree_open().map(PathBuf::from), Some("root".into()));
    s.execute(ViewerCommand::OpenRecent("root/recent".into()));
    s.poll();
    assert_eq!(s.opened().count(), 1);
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.active_index(), 1);
    assert_eq!(s.folder().cloned(), Some("root/recent".into()));
    assert_eq!(s.root().cloned(), Some("root/recent".into()));
    assert!(s.tree_open().is_none());
    s.execute(ViewerCommand::OpenOpened("root".into()));
    s.poll();
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.active_index(), 0);
    assert_eq!(s.folder().cloned(), Some("root".into()));
    s.execute(ViewerCommand::OpenRecent("root".into()));
    s.poll();
    assert_eq!(s.tab_count(), 3);
    assert_eq!(s.active_index(), 1);
    assert_eq!(s.tree_open().map(PathBuf::from), Some("root".into()));
    assert_eq!(s.opened().count(), 1);
    s.execute(ViewerCommand::OpenFavorite("root/fav".into()));
    s.poll();
    assert_eq!(s.opened().count(), 1);
    assert_eq!(s.root().cloned(), Some("root".into()));
    assert_eq!(s.folder().cloned(), Some("root/fav".into()));
    assert_eq!(s.tree_open().map(PathBuf::from), Some("root".into()));
    assert_eq!(s.tab_count(), 3);
    assert_eq!(s.active_index(), 1);
    s.execute(ViewerCommand::BackgroundFavorite("other".into()));
    s.poll();
    assert_eq!(s.tab_count(), 4);
    assert_eq!(s.active_index(), 1);
    assert_eq!(s.folder().cloned(), Some("root/fav".into()));
    assert_eq!(s.opened().count(), 1);
    s.execute(ViewerCommand::SelectTab(2));
    assert_eq!(s.folder().cloned(), Some("other".into()));
    assert_eq!(s.root().cloned(), Some("other".into()));
    assert!(s.tree_open().is_none());
    assert_eq!(s.opened().count(), 1);
}
fn replace_visit_root(io: &std::rc::Rc<std::cell::RefCell<super::harness::FakeIo>>, root: &str) {
    let mut io = io.borrow_mut();
    let BackgroundEvent::Visited { result, .. } = io.events.last_mut().expect("visit") else {
        panic!("visit");
    };
    let visit = result.as_mut().expect("opened");
    visit.root = root.into();
    visit.folder = root.into();
}
#[test]
fn registered_folder_adopts_the_visited_root() {
    let (mut s, io, _) = setup();
    let canonical = r"\\?\plain";
    s.execute(ViewerCommand::OpenRoot("plain".into()));
    replace_visit_root(&io, canonical);
    s.poll();
    assert_eq!(
        s.opened().cloned().collect::<Vec<_>>(),
        vec![PathBuf::from(canonical)]
    );
    assert_eq!(s.tree_open().cloned(), Some(canonical.into()));
    assert_eq!(s.root().cloned(), Some(canonical.into()));
    s.execute(ViewerCommand::OpenRoot("plain".into()));
    replace_visit_root(&io, canonical);
    s.poll();
    assert_eq!(
        s.opened().cloned().collect::<Vec<_>>(),
        vec![PathBuf::from(canonical)]
    );
    assert_eq!(s.tree_open().cloned(), Some(canonical.into()));
}
#[test]
fn nav_click_adopts_the_visited_root() {
    let (mut s, io, _) = setup();
    let canonical = r"\\?\plain";
    s.execute(ViewerCommand::OpenRoot("plain".into()));
    s.poll();
    s.execute(ViewerCommand::OpenRoot("other".into()));
    s.poll();
    s.execute(ViewerCommand::OpenOpened("plain".into()));
    replace_visit_root(&io, canonical);
    s.poll();
    assert_eq!(
        s.opened().cloned().collect::<Vec<_>>(),
        vec![PathBuf::from(canonical), PathBuf::from("other")]
    );
    assert_eq!(s.tree_open().cloned(), Some(canonical.into()));
    assert_eq!(s.root().cloned(), Some(canonical.into()));
    assert_eq!(s.favorites().count(), 0);
}
#[test]
fn left_click_reuses_a_folder_tab_and_skips_images() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    s.remember_offset(40.);
    s.execute(ViewerCommand::OpenOpened("root".into()));
    assert!(io.borrow().events.is_empty());
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.restore_position().0, 40.);
    s.execute(ViewerCommand::OpenFolder("root/child".into()));
    s.poll();
    assert_eq!(s.folder().cloned(), Some("root/child".into()));
    assert_eq!(s.root().cloned(), Some("root".into()));
    s.execute(ViewerCommand::OpenOpened("root".into()));
    s.poll();
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.folder().cloned(), Some("root".into()));
    assert_eq!(s.root().cloned(), Some("root".into()));
    s.execute(ViewerCommand::OpenOpened("root/child".into()));
    s.poll();
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.folder().cloned(), Some("root/child".into()));
    assert_eq!(s.root().cloned(), Some("root".into()));
    s.execute(ViewerCommand::OpenOpened("root/other".into()));
    s.poll();
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.active_index(), 0);
    assert_eq!(s.folder().cloned(), Some("root/other".into()));
    assert_eq!(s.root().cloned(), Some("root/other".into()));
    s.execute(ViewerCommand::BackgroundOpened("root/child".into()));
    s.poll();
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.active_index(), 0);
    assert_eq!(s.folder().cloned(), Some("root/other".into()));
    s.execute(ViewerCommand::SelectTab(1));
    assert_eq!(s.folder().cloned(), Some("root/child".into()));
    assert_eq!(s.root().cloned(), Some("root/child".into()));
}
#[test]
fn image_tab_does_not_take_a_folder_click() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    folder(&io, s.generation(), "root", 1);
    s.poll();
    s.execute(ViewerCommand::OpenItem(0));
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.active_index(), 1);
    assert!(s.state().viewing);
    s.execute(ViewerCommand::OpenOpened("root".into()));
    assert_eq!(s.tab_count(), 2);
    assert_eq!(s.active_index(), 0);
    assert!(!s.state().viewing);
    assert_eq!(s.folder().cloned(), Some("root".into()));
    s.execute(ViewerCommand::SelectTab(1));
    assert!(s.state().viewing);
    s.execute(ViewerCommand::OpenFolder("other".into()));
    s.poll();
    assert_eq!(s.tab_count(), 3);
    assert_eq!(s.active_index(), 2);
    assert_eq!(s.folder().cloned(), Some("other".into()));
    s.execute(ViewerCommand::SelectTab(1));
    assert!(s.state().viewing);
    assert_eq!(s.folder().cloned(), Some("root".into()));
}
#[test]
fn up_from_an_image_opens_its_folder() {
    let (mut s, io, _) = setup();
    s.execute(ViewerCommand::OpenRoot("root".into()));
    s.poll();
    s.execute(ViewerCommand::OpenFolder("root/child".into()));
    s.poll();
    folder(&io, s.generation(), "root/child", 3);
    s.poll();
    s.execute(ViewerCommand::OpenItem(1));
    assert_eq!(s.tab_count(), 2);
    assert!(s.state().viewing);
    assert!(s.can_navigate(Step::Up));
    s.execute(ViewerCommand::Navigate(Step::Up));
    assert_eq!(s.tab_count(), 2);
    assert!(!s.state().viewing);
    assert_eq!(s.folder().cloned(), Some("root/child".into()));
    assert_eq!(s.root().cloned(), Some("root".into()));
    assert_eq!(s.list_selection(), Some(1));
    s.execute(ViewerCommand::Navigate(Step::Up));
    s.poll();
    assert_eq!(s.folder().cloned(), Some("root".into()));
}
#[test]
fn left_click_picks_the_nearest_folder_tab() {
    let (mut s, _, _) = setup();
    s.execute(ViewerCommand::OpenRoot("shared".into()));
    s.poll();
    s.execute(ViewerCommand::BackgroundFavorite("shared".into()));
    s.poll();
    s.execute(ViewerCommand::BackgroundFavorite("other".into()));
    s.poll();
    s.execute(ViewerCommand::SelectTab(1));
    assert_eq!(s.tab_count(), 3);
    assert_eq!(s.active_index(), 1);
    s.execute(ViewerCommand::OpenFavorite("shared".into()));
    assert_eq!(s.tab_count(), 3);
    assert_eq!(s.active_index(), 0);
    assert_eq!(s.folder().cloned(), Some("shared".into()));
    for index in (0..3).rev() {
        s.execute(ViewerCommand::CloseTab(index));
    }
    s.execute(ViewerCommand::OpenRoot("shared".into()));
    s.poll();
    s.execute(ViewerCommand::BackgroundFavorite("shared".into()));
    s.poll();
    s.execute(ViewerCommand::SelectTab(1));
    s.execute(ViewerCommand::BackgroundFavorite("other".into()));
    s.poll();
    s.execute(ViewerCommand::SelectTab(2));
    s.execute(ViewerCommand::OpenFavorite("shared".into()));
    assert_eq!(s.tab_count(), 3);
    assert_eq!(s.active_index(), 1);
    assert_eq!(s.folder().cloned(), Some("shared".into()));
}
#[test]
fn different_group_replaces_the_current_folder_tab() {
    let (mut s, _, _) = setup();
    s.execute(ViewerCommand::OpenFavorite("root/child".into()));
    s.poll();
    s.execute(ViewerCommand::AddFavorite("root/child".into()));
    s.execute(ViewerCommand::OpenOpened("root".into()));
    s.poll();
    assert_eq!(s.tab_count(), 1);
    assert_eq!(s.active_index(), 0);
    assert_eq!(s.root().cloned(), Some("root".into()));
    assert_eq!(s.folder().cloned(), Some("root".into()));
    assert_eq!(s.opened().count(), 0);
    assert_eq!(s.favorites().count(), 1);
}
