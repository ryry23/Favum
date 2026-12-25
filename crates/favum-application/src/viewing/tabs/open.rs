use super::super::{model::Model, update::save_settings, visit};
use crate::{
    navigation::{Destination, Visit},
    ports::SettingsStore,
    viewing::tab::TabState,
};
use favum_domain::navigation::contains;
use std::path::PathBuf;

pub(in super::super) fn queue_folder(
    model: &mut Model,
    store: &mut dyn SettingsStore,
    path: PathBuf,
) {
    let Some(root) = model.root_for(&path) else {
        return;
    };
    enqueue(
        model,
        store,
        path.clone(),
        root.clone(),
        Destination::Folder(root, path),
        false,
        false,
    );
}

pub(in super::super) fn queue_bookmark(
    model: &mut Model,
    store: &mut dyn SettingsStore,
    path: PathBuf,
) {
    if let Some(origin) = model
        .shelf
        .root_origin(&path)
        .map(std::path::Path::to_path_buf)
        && origin != path
    {
        enqueue(
            model,
            store,
            path.clone(),
            origin.clone(),
            Destination::Folder(origin, path),
            false,
            false,
        );
    } else {
        queue_own_root(model, store, path, false);
    }
}

pub(in super::super) fn queue_own_root(
    model: &mut Model,
    store: &mut dyn SettingsStore,
    path: PathBuf,
    foreground: bool,
) {
    let requested = path.clone();
    enqueue(
        model,
        store,
        requested.clone(),
        requested,
        Destination::Root(path),
        foreground,
        true,
    );
}

fn enqueue(
    model: &mut Model,
    store: &mut dyn SettingsStore,
    requested: PathBuf,
    root: PathBuf,
    destination: Destination,
    foreground: bool,
    own_root: bool,
) {
    let id = model.background_tabs.enqueue(requested.clone(), own_root);
    insert_beside(
        model,
        store,
        TabState::placeholder(root, requested, id),
        foreground,
    );
    model
        .effects
        .push(crate::effect::Effect::OpenTab { id, destination });
}

pub(in super::super) fn background_visit(
    model: &mut Model,
    store: &mut dyn SettingsStore,
    id: crate::ids::OpenId,
    result: Result<Visit, crate::error::ViewerError>,
) {
    if !model.background_tabs.complete_pending(id, result) {
        return;
    }
    while let Some(pending) = model.background_tabs.take_ready() {
        finish_pending_open(model, store, pending);
    }
}

fn finish_pending_open(
    model: &mut Model,
    store: &mut dyn SettingsStore,
    mut pending: super::super::background_tabs::PendingOpen,
) {
    let Some(index) = placeholder_index(model, pending.id) else {
        return;
    };
    let visit = match pending.result.take().unwrap() {
        Ok(v) => v,
        Err(e) => {
            super::close_tab(model, store, index);
            model.error = Some(e);
            return;
        }
    };
    if !contains(&visit.root, &visit.folder) || !accepts_pending(model, &pending, &visit) {
        super::close_tab(model, store, index);
        return;
    }
    if pending.own_root {
        model.align_root(&pending.requested, &visit.root);
    }
    let opened = visit.folder.clone();
    let active = index == model.active_index();
    if let Some(tab) = model.tab_at_mut(index) {
        tab.pending_open = None;
        tab.reset_root(visit.root);
        tab.arrive(visit.folder, visit.contents);
    }
    model.remember_recent(opened);
    if active {
        if model.folder() != model.root() {
            model.reveal_current();
        }
        visit::activate(model);
    }
    save_settings(model, store);
}

fn accepts_pending(
    model: &Model,
    pending: &super::super::background_tabs::PendingOpen,
    visit: &Visit,
) -> bool {
    if pending.own_root {
        visit.root == visit.folder
    } else {
        let known_root = model.root() == Some(&visit.root)
            || model
                .background_tabs
                .iter_background()
                .any(|tab| tab.root.as_ref() == Some(&visit.root))
            || model.tab.root.as_ref() == Some(&visit.root)
            || model
                .shelf
                .root_origin(&visit.folder)
                .is_some_and(|origin| origin == visit.root.as_path());
        known_root && pending.requested == visit.folder
    }
}

fn placeholder_index(model: &Model, id: crate::ids::OpenId) -> Option<usize> {
    (0..model.tab_count()).find(|&i| model.tab_at(i).and_then(|tab| tab.pending_open) == Some(id))
}

pub(in super::super) fn insert_beside(
    model: &mut Model,
    store: &mut dyn SettingsStore,
    tab: TabState,
    foreground: bool,
) {
    if model.tab_count() == 0 {
        super::swap_tab(model, tab);
        return;
    }
    if foreground {
        model.background_tabs.reset_last_opened();
    }
    let index = model.background_tabs.insert_beside(tab);
    if foreground {
        super::select_tab_with(model, store, index, false);
    } else {
        save_settings(model, store);
    }
}
