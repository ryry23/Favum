use crate::application::viewing::{ViewerCommand, ViewerService};
use eframe::egui;
use std::path::PathBuf;

pub(crate) fn folder_tree(
    ui: &mut egui::Ui,
    service: &mut ViewerService,
    path: PathBuf,
    depth: usize,
) {
    if depth > 64 {
        return;
    }
    let name = path
        .file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .to_string();
    let id = ui.make_persistent_id((&path, "tree"));
    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, depth == 0)
        .show_header(ui, |ui| {
            if ui
                .selectable_label(service.settings().folder.as_ref() == Some(&path), name)
                .clicked()
            {
                service.execute(ViewerCommand::OpenFolder(path.clone()));
            }
        })
        .body(|ui| {
            service.ensure_folder(path.clone());
            if let Some(contents) = service.contents(&path) {
                if let Some(error) = &contents.error {
                    ui.label("読み取りできません").on_hover_text(error);
                }
                for folder in &contents.folders {
                    folder_tree(ui, service, folder.clone(), depth + 1);
                }
            } else {
                ui.label("…");
            }
        });
}
