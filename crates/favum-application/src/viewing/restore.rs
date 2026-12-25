use super::ViewerService;
use crate::{
    browsing::FolderContents,
    navigation::{Destination, Visit},
    settings::SavedTab,
    viewing::{ViewerState, tab::TabState},
};
use favum_domain::navigation::{Step, contains};
use std::{path::PathBuf, sync::Arc};

pub(super) struct Restore {
    tabs: Vec<SavedTab>,
    active: usize,
    root: Option<PathBuf>,
    pending: Vec<(PathBuf, PathBuf)>,
    contents: std::collections::HashMap<PathBuf, Arc<FolderContents>>,
}
impl Restore {
    pub(super) fn new(tabs: Vec<SavedTab>, active: usize) -> Self {
        Self {
            tabs,
            active,
            root: None,
            pending: vec![],
            contents: Default::default(),
        }
    }
    pub(super) fn scale_offsets(&mut self, factor: f32) {
        for tab in &mut self.tabs {
            tab.offset = (tab.offset as f32 * factor).round() as u32;
        }
    }
    pub(super) fn first_root_target(&self) -> Option<(PathBuf, PathBuf)> {
        self.tabs.iter().find_map(|tab| {
            if tab.home {
                return None;
            }
            let root = tab.root.as_ref()?;
            contains(root, &tab.folder).then(|| (root.clone(), tab.folder.clone()))
        })
    }
}
impl ViewerService {
    pub(super) fn snapshot(&self) -> Vec<SavedTab> {
        (0..self.tab_count())
            .filter_map(|i| {
                let tab = self.tab_at(i)?;
                if tab.is_placeholder() {
                    return None;
                }
                if tab.content.is_home() {
                    return Some(SavedTab {
                        home: true,
                        ..Default::default()
                    });
                }
                let folder = tab.folder()?.clone();
                let selection = tab
                    .browser
                    .selection
                    .and_then(|j| tab.current()?.path_at(j).map(std::path::Path::to_path_buf));
                Some(SavedTab {
                    from_list: tab.content.viewer().is_some_and(|v| v.viewing)
                        && tab.nav.history.target(Step::Back) == Some(folder.as_path()),
                    folder,
                    image: tab
                        .content
                        .media_path()
                        .is_none()
                        .then(|| tab.image().cloned())
                        .flatten(),
                    selection,
                    offset: tab.nav.offset.round() as u32,
                    root: tab.root.clone(),
                    home: false,
                })
            })
            .collect()
    }
    pub(super) fn snapshot_active(&self) -> usize {
        let persistable = |i: usize| self.tab_at(i).is_some_and(|tab| !tab.is_placeholder());
        let chosen = if persistable(self.active_index()) {
            self.active_index()
        } else {
            self.model
                .background_tabs
                .mru()
                .iter()
                .rev()
                .copied()
                .find(|&i| persistable(i))
                .or_else(|| (0..self.tab_count()).rev().find(|&i| persistable(i)))
                .unwrap_or(0)
        };
        (0..chosen).filter(|&i| persistable(i)).count()
    }
    // Reuse the validated folder visitor. Scan each distinct directory once,
    // with just one outstanding request even for many saved tabs.
    pub(super) fn restore_next(&mut self, result: Result<Visit, crate::error::ViewerError>) {
        let Some(mut state) = self.model.restoring.take() else {
            return;
        };
        if state.root.is_none() {
            let first = match result {
                Ok(v) => v,
                Err(e) => {
                    self.finish_visit(Err(e));
                    return;
                }
            };
            let mut seen = std::collections::HashSet::new();
            seen.insert((first.root.clone(), first.folder.clone()));
            for t in &state.tabs {
                if t.home {
                    continue;
                }
                let root = t
                    .root
                    .clone()
                    .filter(|root| contains(root, &t.folder))
                    .unwrap_or_else(|| first.root.clone());
                if contains(&root, &t.folder) && seen.insert((root.clone(), t.folder.clone())) {
                    state.pending.push((root, t.folder.clone()));
                }
            }
            state.root = Some(first.root);
            state
                .contents
                .insert(first.folder, Arc::new(first.contents));
        } else if let Ok(v) = result
            && contains(&v.root, &v.folder)
        {
            state.contents.insert(v.folder, Arc::new(v.contents));
        }
        if let Some((scan_root, path)) = state.pending.pop() {
            self.model.restoring = Some(state);
            let id = self.model.visit_id;
            self.model.effects.push(crate::effect::Effect::Visit {
                id,
                destination: Destination::Folder(scan_root, path),
            });
            self.flush_effects();
            return;
        }
        let mut tabs = Vec::new();
        let mut active = 0;
        for (i, saved) in state.tabs.into_iter().enumerate() {
            if saved.home {
                if i <= state.active {
                    active = tabs.len();
                }
                tabs.push(TabState {
                    content: super::tab_content::TabContent::Home,
                    ..Default::default()
                });
                continue;
            }
            let root = saved
                .root
                .clone()
                .filter(|root| contains(root, &saved.folder))
                .unwrap_or_else(|| state.root.clone().unwrap());
            if !contains(&root, &saved.folder) {
                continue;
            }
            let Some(c) = state.contents.get(&saved.folder) else {
                continue;
            };
            if i <= state.active {
                active = tabs.len();
            }
            let mut tab = TabState::default();
            tab.reset_root(root);
            tab.nav.history.commit(saved.folder.clone(), None);
            tab.nav.offset = saved.offset as f32;
            tab.browser.contents.insert(saved.folder.clone(), c.clone());
            tab.browser.selection = saved.selection.as_ref().and_then(|p| c.index_of(p));
            if let Some(path) = saved.image.clone() {
                if let Some(index) = c.images.iter().position(|img| img.path == path) {
                    if saved.from_list {
                        tab.view(index);
                    } else {
                        tab.content = super::tab_content::TabContent::Image(ViewerState {
                            viewing: true,
                            selected: Some(index),
                            ..Default::default()
                        });
                        tab.record_image();
                    }
                } else if c.documents.iter().any(|item| item == &path) {
                    tab.show_document(path, saved.from_list);
                }
            }
            tabs.push(tab);
        }
        self.model.tab = if tabs.is_empty() {
            TabState {
                content: super::tab_content::TabContent::Home,
                ..Default::default()
            }
        } else {
            tabs.remove(active)
        };
        self.model.nav.retain_known(self.model.shelf.roots());
        self.model.background_tabs.replace_restored(tabs, active);
        self.activate();
    }
}

#[cfg(test)]
mod tests {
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
        assert_eq!(again.tab_folder(2), Some(&PathBuf::from("r/b")));
        assert_eq!(again.tab_progress(0), Some((2, 5)));
        assert_eq!(again.tab_progress(1), Some((4, 5)));
        assert!(again.can_navigate(Step::Back));
        again.execute(SelectTab(1));
        assert_eq!(again.restore_position().0, 120.);
        again.execute(SelectTab(0));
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
}
