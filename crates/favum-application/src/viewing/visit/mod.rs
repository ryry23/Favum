use super::{media, model::Model, restore, tabs, update::save_settings};
use crate::{
    ids::Epoch,
    navigation::{Destination, Visit},
    ports::{BackgroundEvent, SettingsStore},
};
use favum_domain::{
    navigation::{Step, contains},
    viewing::{DisplayMode, display_units},
};
use std::path::PathBuf;

pub(super) fn start(model: &mut Model, destination: Destination, step: Option<Step>) {
    if !matches!(destination, Destination::Restore(..)) {
        model.restoring = None;
    }
    model.background_tabs.reset_last_opened();
    model.visit_id = model.visit_id.next();
    model.tab.nav.pending = Some(destination.clone());
    model.tab.nav.step = step;
    let id = model.visit_id;
    model
        .effects
        .push(crate::effect::Effect::Visit { id, destination });
}

pub(super) fn go_to(
    model: &mut Model,
    store: &mut dyn SettingsStore,
    path: PathBuf,
    step: Option<Step>,
) {
    let Some(root) = model.tab.root.clone() else {
        return;
    };
    if model.picking || !contains(&root, &path) {
        return;
    }
    if model.folder() == Some(&path) && matches!(step, Some(Step::Back | Step::Forward)) {
        tabs::local_step(model, store, step.unwrap());
        return;
    }
    if model.state().viewing && model.folder() == Some(&path) && step.is_none() {
        if !model.viewing_media() && model.can_navigate(Step::Back) {
            tabs::local_step(model, store, Step::Back);
        } else {
            // Explicitly selecting the folder is a new visit, not Back.
            suspend(model);
            model.tab.nav.history.commit(path, None);
            model.tab.clear_home_trail();
            model.tab.nav.offset = 0.;
            model.tab.clear_open();
            model.tab.browser.selection = None;
            activate(model);
        }
        return;
    }
    if step.is_none() && model.folder() == Some(&path) {
        return;
    }
    start(model, Destination::Folder(root, path), step);
}

pub(super) fn finish_visit(
    model: &mut Model,
    runner: &mut dyn crate::ports::EffectRunner,
    store: &mut dyn SettingsStore,
    result: Result<Visit, crate::error::ViewerError>,
) {
    let Some(destination) = model.tab.nav.pending.take() else {
        return;
    };
    let visit = match result {
        Ok(v) => v,
        Err(e) => {
            model.tab.pending_from_home = None;
            model.error = Some(e);
            match model.tab.nav.step.take() {
                Some(step @ (Step::Back | Step::Forward)) => {
                    model.tab.nav.history.skip(step);
                    if model.can_navigate(step) {
                        super::update::execute_navigate(model, store, step);
                    }
                }
                Some(Step::Up) => model.tab.nav.up_failed = true,
                None => {}
            }
            return;
        }
    };
    let Visit {
        root,
        folder,
        contents,
    } = visit;
    if !contains(&root, &folder) {
        model.tab.pending_from_home = None;
        model.tab.nav.step = None;
        return;
    }
    if let Destination::Folder(expected, path) = &destination
        && (expected != &root
            || path != &folder
            || (model.tab.nav.step.is_none() && model.folder() == Some(&folder)))
    {
        model.tab.pending_from_home = None;
        model.tab.nav.step = None;
        return;
    }
    if let Some(from_home) = model.tab.pending_from_home.take() {
        model.tab.from_home = from_home;
    }
    let from_home_tab = model.tab.content.is_home();
    let stepping = model.tab.nav.step;
    let record = match &destination {
        Destination::Root(_) => true,
        Destination::Folder(..) => model.tab.nav.step.is_none(),
        Destination::Restore(..) => false,
    };
    if model.viewing_media() {
        media::record_current_media_position(model);
    }
    if matches!(destination, Destination::Folder(..)) {
        if from_home_tab || model.tab.root.as_ref() != Some(&root) {
            model.tab.reset_root(root);
        } else {
            let selected = model.tab.browser.selection.and_then(|i| {
                model
                    .current_contents()?
                    .path_at(i)
                    .map(std::path::Path::to_path_buf)
            });
            let nav = &mut model.tab.nav;
            nav.history.remember(selected, nav.offset);
        }
    } else if let Destination::Root(requested) = &destination {
        model.align_root(requested, &root);
        model.tab.reset_root(root);
    } else {
        model.tab.reset_root(root);
    }
    if record {
        model.remember_recent(folder.clone());
    }
    model.tab.arrive(folder, contents);
    if stepping.is_none() {
        model.tab.clear_home_trail();
    }
    if model.folder() != model.root() {
        model.reveal_current();
    }
    tabs::restore_image(model);
    activate(model);
    let effects = std::mem::take(&mut model.effects).into_vec();
    if !effects.is_empty() {
        runner.run(effects);
    }
    save_settings(model, store);
}

pub(super) fn suspend(model: &mut Model) {
    if model.viewing_media() {
        media::record_current_media_position(model);
    }
    suspend_inner(model);
}

pub(super) fn suspend_without_recording(model: &mut Model) {
    suspend_inner(model);
}

fn suspend_inner(model: &mut Model) {
    let tab = &mut model.tab;
    tab.nav.pending = None;
    tab.nav.step = None;
    tab.nav.reveal = false;
    tab.browser.pending.clear();
    tab.browser.pending_covers.clear();
    if let Some(viewer) = model.tab.content.viewer_mut() {
        viewer.metadata_pending = false;
    }
    model.visit_id = model.visit_id.next();
}

// One backend serves the active tab. Never reuse generations across tabs.
pub(super) fn activate(model: &mut Model) {
    model.loading.invalidate();
    let generation = model.loading.generation();
    model.tab.browser.epoch = Epoch::following(generation);
    model.tab.browser.pending.clear();
    model.tab.browser.pending_covers.clear();
    let scope = if model.tab.content.is_home() {
        PathBuf::new()
    } else {
        model.tab.root.clone().unwrap_or_default()
    };
    model
        .effects
        .push(crate::effect::Effect::Activate { generation, scope });
    model.media_state.reset();
    if matches!(
        model.tab.content,
        super::tab_content::TabContent::Document { frames: 0, .. }
    ) && let Some(viewer) = model.tab.content.viewer_mut()
    {
        viewer.metadata_pending = false;
    }
}

pub(super) fn ensure_folder(model: &mut Model, folder: PathBuf) -> bool {
    if !model
        .tab
        .root
        .as_ref()
        .is_some_and(|r| contains(r, &folder))
    {
        return false;
    }
    if !model.tab.browser.contents.contains_key(&folder)
        && model.tab.browser.pending.insert(folder.clone())
    {
        let scope = model.tab.root.clone().unwrap_or_default();
        let epoch = model.tab.browser.epoch;
        model.effects.push(crate::effect::Effect::ScanFolder {
            epoch,
            scope,
            path: folder,
        });
        return true;
    }
    false
}

/// Child names for an expanded tree node. A folder that already has contents is reused.
pub(super) fn ensure_tree(model: &mut Model, folder: PathBuf) -> bool {
    let origin = model.origin_in(&folder).or_else(|| {
        model
            .tab
            .root
            .as_ref()
            .filter(|root| contains(root, &folder))
            .cloned()
    });
    let Some(origin) = origin else {
        return false;
    };
    if model.tab.browser.contents.contains_key(&folder) || model.tree.contains(&folder) {
        return false;
    }
    if model.tree.pending.insert(folder.clone()) {
        let epoch = model.tab.browser.epoch;
        model.effects.push(crate::effect::Effect::ScanTree {
            epoch,
            scope: origin,
            path: folder,
        });
        return true;
    }
    false
}

pub(super) fn adopt(
    model: &mut Model,
    runner: &mut dyn crate::ports::EffectRunner,
    store: &mut dyn SettingsStore,
    event: BackgroundEvent,
) {
    match event {
        BackgroundEvent::Visited { id, result } => {
            if id == model.visit_id {
                if model.restoring.is_some() {
                    restore::restore_next(model, runner, store, result)
                } else {
                    finish_visit(model, runner, store, result)
                }
            }
        }
        BackgroundEvent::TabOpened { id, result } => {
            tabs::background_visit(model, store, id, result)
        }
        BackgroundEvent::Cover { epoch, path, image } => {
            model.tab.browser.accept_cover(epoch, path, image);
        }
        BackgroundEvent::ItemMeta { epoch, path, meta } => {
            model.tab.browser.accept_item_meta(epoch, path, meta);
        }
        BackgroundEvent::Tree {
            epoch,
            path,
            folders,
        } => {
            model.tree.pending.remove(&path);
            if epoch == model.tab.browser.epoch {
                model.tree.branches.insert(path, folders);
            }
        }
        BackgroundEvent::Folder {
            epoch,
            path,
            contents,
        } => adopt_folder(model, epoch, path, contents),
        BackgroundEvent::Frames {
            generation,
            path,
            result,
        } => adopt_frames(model, generation, path, result),
        BackgroundEvent::Metadata { generation, images } => {
            adopt_metadata(model, generation, images);
        }
        _ => {}
    }
}

fn adopt_folder(
    model: &mut Model,
    epoch: crate::ids::Epoch,
    path: PathBuf,
    contents: crate::browsing::FolderContents,
) {
    if epoch != model.tab.browser.epoch {
        return;
    }
    let current = model.folder() == Some(&path);
    let selected = current
        .then(|| {
            model.tab.browser.selection.and_then(|i| {
                model
                    .current_contents()?
                    .path_at(i)
                    .map(|p| p.to_path_buf())
            })
        })
        .flatten();
    let viewing = current && model.state().viewing;
    let image = viewing.then(|| model.tab.image().cloned()).flatten();
    model.tab.browser.accept(epoch, path, contents);
    if current {
        retarget(model, selected, image, viewing);
    }
}

fn adopt_frames(
    model: &mut Model,
    generation: crate::ids::Generation,
    path: PathBuf,
    result: Result<Vec<favum_domain::image::ImageMetadata>, crate::error::ViewerError>,
) {
    if !(model.state().viewing
        && generation == model.loading.generation()
        && model.tab.content.document_path() == Some(&path))
    {
        return;
    }
    if let Some(viewer) = model.tab.content.viewer_mut() {
        viewer.metadata_pending = false;
        viewer.frames_settled = true;
    }
    match result {
        Ok(metadata) => {
            let count = metadata.len();
            if let super::tab_content::TabContent::Document { frames, .. } = &mut model.tab.content
            {
                *frames = count;
            }
            if model.display_mode.is_spread() {
                model.state_mut().units = Some(display_units(
                    DisplayMode::ToLeft,
                    model.spread_cover,
                    &metadata,
                ));
            }
            model.state_mut().metadata = metadata;
            if count == 0 {
                model.error = Some(crate::error::ViewerError::NoImages);
            }
        }
        Err(error) => model.error = Some(error),
    }
}

fn adopt_metadata(
    model: &mut Model,
    generation: crate::ids::Generation,
    images: Vec<favum_domain::image::ImageMetadata>,
) {
    if !(matches!(model.tab.content, super::tab_content::TabContent::Image(_))
        && model.state().viewing
        && generation == model.loading.generation())
    {
        return;
    }
    model.state_mut().units = Some(display_units(
        DisplayMode::ToLeft,
        model.spread_cover,
        &images,
    ));
    model.state_mut().metadata = images;
    if let Some(viewer) = model.tab.content.viewer_mut() {
        viewer.metadata_pending = false;
    }
}

fn retarget(model: &mut Model, selected: Option<PathBuf>, image: Option<PathBuf>, viewing: bool) {
    let Some(contents) = model.current_contents() else {
        return;
    };
    if viewing {
        let Some(path) = image else {
            return;
        };
        if let Some(index) = contents.images.iter().position(|img| img.path == path) {
            if let Some(viewer) = model.tab.content.viewer_mut() {
                viewer.selected = Some(index);
                viewer.units = None;
                viewer.metadata.clear();
                viewer.metadata_pending = false;
            }
            model.tab.browser.selection = contents.image_item(index);
            if matches!(model.tab.content, super::tab_content::TabContent::Image(_)) {
                // Reject any in-flight ReadMetadata computed for the pre-refresh image list.
                model.loading.invalidate();
                let generation = model.loading.generation();
                let scope = model.tab.root.clone().unwrap_or_default();
                model
                    .effects
                    .push(crate::effect::Effect::Activate { generation, scope });
            }
        } else if contents.media.iter().any(|item| item == &path) {
            if !matches!(
                model.tab.content,
                super::tab_content::TabContent::Media { .. }
            ) {
                model.tab.clear_open();
            }
            model.tab.browser.selection = contents.index_of(&path);
        } else if let Some(index) = contents.index_of(&path) {
            if !matches!(
                model.tab.content,
                super::tab_content::TabContent::Document { .. }
            ) {
                model.tab.clear_open();
            }
            model.tab.browser.selection = Some(index);
        } else {
            model.tab.clear_open();
            model.tab.browser.selection = None;
            model.tab.nav.history.clear_image();
        }
        return;
    }
    if let Some(path) = selected {
        model.tab.browser.selection = contents.index_of(&path);
    }
}

pub(super) fn settle(model: &mut Model) {
    if let Some(folder) = model.folder()
        && !model.tab.browser.contents.contains_key(folder)
        && !model.tab.browser.pending.contains(folder)
    {
        let folder = folder.clone();
        ensure_folder(model, folder);
    }
    if model.viewing_media() {
        let generation = model.loading.generation();
        if let Some(path) = model
            .tab
            .content
            .media_path()
            .filter(|p| model.media_state.needs_open(generation, p))
            .cloned()
        {
            model.effects.push(crate::effect::Effect::Media(
                crate::effect::MediaEffect::Open {
                    generation,
                    path: path.clone(),
                },
            ));
            model.media_state.mark_opened(generation, path);
        }
    }
    if let super::tab_content::TabContent::Document {
        path,
        frames: 0,
        viewer,
    } = &model.tab.content
        && !viewer.metadata_pending
        && !viewer.frames_settled
    {
        let path = path.clone();
        model.state_mut().metadata_pending = true;
        let generation = model.loading.generation();
        let scope = model.tab.root.clone().unwrap_or_default();
        model.effects.push(crate::effect::Effect::ReadFrames {
            generation,
            scope,
            path,
        });
    } else if matches!(
        model.tab.content,
        super::tab_content::TabContent::Document { .. }
    ) && model.display_mode.is_spread()
        && model.state().units.is_none()
        && !model.state().metadata.is_empty()
    {
        let spread_cover = model.spread_cover;
        let viewer = model.state_mut();
        viewer.units = Some(display_units(
            DisplayMode::ToLeft,
            spread_cover,
            &viewer.metadata,
        ));
    }
    if matches!(model.tab.content, super::tab_content::TabContent::Image(_))
        && model.display_mode.is_spread()
        && model.state().units.is_none()
        && !model.state().metadata_pending
        && let Some(contents) = model.current_contents().filter(|c| !c.images.is_empty())
    {
        model.state_mut().metadata_pending = true;
        let generation = model.loading.generation();
        model.effects.push(crate::effect::Effect::ReadMetadata {
            generation,
            contents,
        });
    }
}

#[cfg(test)]
mod tests;
