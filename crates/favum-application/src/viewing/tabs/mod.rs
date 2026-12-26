// 閲覧タブの切り替え・開閉・並べ替え・引き継ぎの段取りを1ファイルにまとめている。
// 添字計算と背面待ち行列は background_tabs.rs の Tabs へ分離済み。
// フォルダ系の仮タブと背面オープンは open.rs。
mod open;

pub(super) use open::{background_visit, queue_bookmark, queue_folder, queue_own_root};

use super::{model::Model, update::save_settings, visit};
use crate::{
    browsing::FolderContents,
    ports::SettingsStore,
    viewing::{ViewerState, tab::TabState},
};
use favum_domain::navigation::Step;
use std::sync::Arc;

pub(super) fn swap_tab(model: &mut Model, next: TabState) -> TabState {
    visit::suspend(model);
    let mut old = std::mem::replace(&mut model.tab, next);
    // Share scanned tree nodes, retaining each background tab's own folder snapshot.
    let keep = old.folder().cloned();
    model
        .tab
        .browser
        .hand_over(&mut old.browser, keep.as_deref());
    visit::activate(model);
    old
}

pub(super) fn move_tab(model: &mut Model, store: &mut dyn SettingsStore, from: usize, to: usize) {
    let count = model.tab_count();
    if from >= count || to >= count {
        return;
    }
    if model.background_tabs.reorder(from, to) {
        save_settings(model, store);
    }
}

pub(super) fn select_tab(model: &mut Model, store: &mut dyn SettingsStore, index: usize) {
    select_tab_with(model, store, index, true);
}

pub(super) fn select_tab_with(
    model: &mut Model,
    store: &mut dyn SettingsStore,
    index: usize,
    reveal: bool,
) {
    if index >= model.tab_count() {
        return;
    }
    let Some(next) = model.background_tabs.take_for_select(index) else {
        return;
    };
    let old = swap_tab(model, next);
    model.background_tabs.put_back(old, index);
    if reveal {
        model.reveal_current();
    }
    save_settings(model, store);
}

pub(super) fn close_tab(model: &mut Model, store: &mut dyn SettingsStore, index: usize) {
    if index >= model.tab_count() {
        return;
    }
    if let Some(id) = model.tab_at(index).and_then(|tab| tab.pending_open) {
        model.background_tabs.cancel_pending(id);
    }
    match model.background_tabs.close(index) {
        super::background_tabs::Closed::OutOfRange => return,
        super::background_tabs::Closed::Background(closed) => {
            model.background_tabs.push_closed(*closed, index, false);
        }
        super::background_tabs::Closed::LastOne => {
            if model.tab.content.is_home() {
                return;
            }
            visit::suspend(model);
            let old = std::mem::take(&mut model.tab);
            model.background_tabs.push_closed(old, 0, true);
            model.background_tabs.clear_mru();
            model.tab.root = None;
            model.tab.nav = Default::default();
            model.tab.from_home = false;
            model.tab.pending_from_home = None;
            model.tab.home_trail = super::tab::HomeTrail::None;
            model.tab.content = super::tab_content::TabContent::Home;
            model.tab.browser.selection = None;
            visit::activate(model);
        }
        super::background_tabs::Closed::SwitchTo(next) => {
            let old = swap_tab(model, *next);
            model.background_tabs.push_closed(old, index, false);
            model.reveal_current();
        }
    }
    save_settings(model, store);
}

pub(super) fn close_other_tabs(model: &mut Model, store: &mut dyn SettingsStore, keep: usize) {
    let count = model.tab_count();
    if keep >= count || count <= 1 {
        return;
    }
    let active = model.active_index();
    if active != keep
        && let Some(next) = model.background_tabs.take_for_select(keep)
    {
        let old = swap_tab(model, next);
        model.background_tabs.put_back(old, keep);
        model.reveal_current();
    }
    let to_close: Vec<usize> = (0..count).filter(|&i| i != keep).rev().collect();
    close_background_indices(model, to_close);
    save_settings(model, store);
}

pub(super) fn close_tabs_to_right(model: &mut Model, store: &mut dyn SettingsStore, index: usize) {
    let count = model.tab_count();
    if index + 1 >= count {
        return;
    }
    let active = model.active_index();
    if active > index
        && let Some(next) = model.background_tabs.take_for_select(index)
    {
        let old = swap_tab(model, next);
        model.background_tabs.put_back(old, index);
        model.reveal_current();
    }
    let to_close: Vec<usize> = ((index + 1)..count).rev().collect();
    close_background_indices(model, to_close);
    save_settings(model, store);
}

fn close_background_indices(model: &mut Model, indices_desc: Vec<usize>) {
    for i in indices_desc {
        if let Some(id) = model.tab_at(i).and_then(|tab| tab.pending_open) {
            model.background_tabs.cancel_pending(id);
        }
        if let super::background_tabs::Closed::Background(closed) = model.background_tabs.close(i) {
            model.background_tabs.push_closed(*closed, i, false);
        }
    }
}

pub(super) fn restore_tab(model: &mut Model, store: &mut dyn SettingsStore) {
    let Some(closed) = model.background_tabs.pop_closed() else {
        return;
    };
    if closed.replaced_last_one && model.tab_count() == 1 && model.tab.content.is_home() {
        swap_tab(model, closed.tab);
        model.reveal_current();
        save_settings(model, store);
        return;
    }
    let index = model.background_tabs.insert_at(closed.index, closed.tab);
    select_tab_with(model, store, index, true);
}

pub(super) fn new_home_tab(model: &mut Model, store: &mut dyn SettingsStore) {
    let tab = super::tab::TabState {
        content: super::tab_content::TabContent::Home,
        ..Default::default()
    };
    if model.tab_count() == 0 {
        swap_tab(model, tab);
        save_settings(model, store);
        return;
    }
    let index = model.background_tabs.insert_at_end(tab);
    select_tab_with(model, store, index, false);
}

enum RestoreTarget {
    Image(usize),
    Document,
    Media,
}

fn find_restore_target(
    contents: &crate::browsing::FolderContents,
    path: &std::path::Path,
) -> Option<RestoreTarget> {
    if let Some(index) = contents.images.iter().position(|img| img.path == path) {
        return Some(RestoreTarget::Image(index));
    }
    if contents.documents.iter().any(|item| item == path) {
        return Some(RestoreTarget::Document);
    }
    if contents.media.iter().any(|item| item == path) {
        return Some(RestoreTarget::Media);
    }
    None
}

fn apply_restore_target(model: &mut Model, path: std::path::PathBuf, target: RestoreTarget) {
    match target {
        RestoreTarget::Image(index) => {
            model.tab.content = super::tab_content::TabContent::Image(ViewerState {
                viewing: true,
                selected: Some(index),
                ..Default::default()
            });
        }
        RestoreTarget::Document => {
            model.tab.content = super::tab_content::TabContent::Document {
                path,
                frames: 0,
                viewer: ViewerState {
                    viewing: true,
                    selected: Some(0),
                    ..Default::default()
                },
            };
        }
        RestoreTarget::Media => {
            model.tab.content = super::tab_content::TabContent::Media { path };
        }
    }
}

pub(super) fn restore_image(model: &mut Model) {
    let Some(path) = model
        .tab
        .nav
        .history
        .current()
        .and_then(|e| e.image.as_ref())
        .cloned()
    else {
        return;
    };
    let Some(target) = model
        .tab
        .current()
        .and_then(|contents| find_restore_target(contents, &path))
    else {
        return;
    };
    apply_restore_target(model, path, target);
}

pub(super) fn local_step(model: &mut Model, store: &mut dyn SettingsStore, step: Step) {
    let Some(c) = model.current_contents() else {
        return;
    };
    let Some(folder) = model.folder().cloned() else {
        return;
    };
    if model.tab.nav.history.target(step) != Some(folder.as_path()) {
        return;
    }
    let precomputed = if step == Step::Forward {
        if let Some(target_image) = model.tab.nav.history.target_image(step) {
            let Some(found) = find_restore_target(&c, target_image) else {
                model.tab.nav.history.skip(Step::Forward);
                return;
            };
            Some((target_image.to_path_buf(), found))
        } else {
            None
        }
    } else {
        None
    };
    let selected = model.tab.content.viewer().and_then(|v| v.selected);
    let was_document =
        model.tab.content.document_path().is_some() || model.tab.content.media_path().is_some();
    if !model.tab.content.is_viewing() {
        let path = model
            .tab
            .browser
            .selection
            .and_then(|i| c.path_at(i).map(std::path::Path::to_path_buf));
        model.tab.nav.history.remember(path, model.tab.nav.offset);
    }
    visit::suspend(model);
    model.tab.nav.step = Some(step);
    model.tab.browser.selection = model.tab.nav.arrived(folder, &c);
    model.tab.clear_open();
    if let Some((path, target)) = precomputed {
        apply_restore_target(model, path, target);
    } else {
        restore_image(model);
    }
    if !model.tab.content.is_viewing()
        && !was_document
        && let Some(i) = selected
    {
        model.tab.browser.selection = c.image_item(i);
    }
    visit::activate(model);
    save_settings(model, store);
}

pub(super) fn open_item(
    model: &mut Model,
    store: &mut dyn SettingsStore,
    i: usize,
    background: bool,
) {
    let Some(c) = model.current_contents() else {
        return;
    };
    if let Some(folder) = c.folders.get(i) {
        if background {
            queue_folder(model, store, folder.clone());
        } else {
            model.tab.browser.selection = Some(i);
            visit::go_to(model, store, folder.clone(), None);
        }
    } else if let Some(index) = c.document_index(i) {
        let path = c.documents[index].clone();
        if background {
            open_beside_tab(model, store, c, |tab| tab.show_document(path, false));
        } else {
            visit::suspend(model);
            model.tab.show_document(path, true);
            visit::activate(model);
        }
        save_settings(model, store);
    } else if let Some(index) = c.media_index(i) {
        let path = c.media[index].clone();
        if background {
            open_beside_tab(model, store, c, |tab| tab.show_media(path, false));
        } else {
            visit::suspend(model);
            model.tab.show_media(path, true);
            visit::activate(model);
            model.media_state.set_autoplay(true);
        }
        save_settings(model, store);
    } else if let Some(index) = c.image_index(i) {
        if background {
            open_image_tab(model, store, c, index, true);
        } else {
            visit::suspend(model);
            model.tab.view(index);
            visit::activate(model);
            save_settings(model, store);
        }
    }
}

fn open_beside_tab(
    model: &mut Model,
    store: &mut dyn SettingsStore,
    contents: Arc<FolderContents>,
    init: impl FnOnce(&mut TabState),
) {
    let Some(folder) = model.folder().cloned() else {
        return;
    };
    let mut tab = TabState {
        root: model.root().cloned(),
        ..Default::default()
    };
    tab.nav.history.commit(folder.clone(), None);
    tab.browser.contents.insert(folder, contents);
    init(&mut tab);
    open::insert_beside(model, store, tab, false);
}

fn open_image_tab(
    model: &mut Model,
    store: &mut dyn SettingsStore,
    contents: Arc<FolderContents>,
    index: usize,
    background: bool,
) {
    let Some(folder) = model.folder().cloned() else {
        return;
    };
    let mut tab = TabState {
        root: model.root().cloned(),
        ..Default::default()
    };
    tab.nav.history.commit(folder.clone(), None);
    // An image tab starts at the image, with no gallery entry to return to.
    tab.browser.contents.insert(folder, contents);
    tab.content = super::tab_content::TabContent::Image(ViewerState {
        viewing: true,
        selected: Some(index),
        ..Default::default()
    });
    tab.record_image();
    open::insert_beside(model, store, tab, !background);
}

pub(super) fn show_image_folder(model: &mut Model, store: &mut dyn SettingsStore) {
    if !model.tab.content.is_viewing() {
        return;
    }
    let same_folder_back = model
        .folder()
        .is_some_and(|f| model.tab.nav.history.target(Step::Back) == Some(f));
    if same_folder_back {
        local_step(model, store, Step::Back);
        return;
    }
    let image = model.tab.image().cloned();
    let contents = model.current_contents();
    visit::suspend(model);
    model.tab.clear_open();
    model.tab.nav.history.clear_image();
    if let (Some(contents), Some(image)) = (contents, image) {
        model.tab.browser.selection = contents.index_of(&image);
    }
    visit::activate(model);
    save_settings(model, store);
}

#[cfg(test)]
mod tests;
