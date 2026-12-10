#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod application;
mod domain;
mod infrastructure;
mod presentation;

use application::viewing::{ViewerCommand, ViewerService};
use infrastructure::{
    background::WorkerBackend,
    persistence::{FileSettingsStore, data_dir},
};
use presentation::ViewerApp;
use std::sync::Arc;

fn main() -> eframe::Result {
    let data = data_dir();
    let persistence_path = data.join("settings.ron");
    let font = std::fs::read("C:/Windows/Fonts/meiryo.ttc").ok();
    let initial = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    eframe::run_native(
        "Minimal Viewer",
        eframe::NativeOptions {
            viewport: eframe::egui::ViewportBuilder::default()
                .with_inner_size([1100., 720.])
                .with_min_inner_size([360., 240.]),
            persistence_path: Some(persistence_path),
            ..Default::default()
        },
        Box::new(move |cc| {
            let ctx = cc.egui_ctx.clone();
            let backend = WorkerBackend::new(
                data.join("thumbnails"),
                Arc::new(move || ctx.request_repaint()),
            );
            let mut service =
                ViewerService::new(Box::new(backend), Box::new(FileSettingsStore::new(data)));
            if let Some(path) = initial {
                service.execute(ViewerCommand::OpenRoot(path));
            }
            Ok(Box::new(ViewerApp::new(cc, service, font)))
        }),
    )
}
