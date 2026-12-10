#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod loader;
mod navigation;
use eframe::egui::{self, Color32, Key, Rect, Sense, Stroke, StrokeKind, TextureHandle, Vec2};
use loader::{Loader, Request};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, mpsc},
};

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Settings {
    root: Option<PathBuf>,
    folder: Option<PathBuf>,
}
#[derive(Clone, Default)]
struct Listing {
    dirs: Vec<PathBuf>,
    files: Vec<PathBuf>,
    error: Option<String>,
}
struct Scan {
    path: PathBuf,
    listing: Listing,
}
struct App {
    settings: Settings,
    listings: HashMap<PathBuf, Arc<Listing>>,
    scanning: HashSet<PathBuf>,
    scans_tx: mpsc::Sender<Scan>,
    scans_rx: mpsc::Receiver<Scan>,
    picker_tx: mpsc::Sender<PathBuf>,
    picker_rx: mpsc::Receiver<PathBuf>,
    picking: bool,
    loader: Loader,
    textures: HashMap<Request, TextureHandle>,
    errors: HashMap<Request, String>,
    generation: u64,
    selected: Option<usize>,
    viewing: bool,
    columns: usize,
    wheel_navigation: navigation::WheelNavigation,
}
impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        // Use the installed Windows font for Japanese paths without bundling a large font.
        if let Ok(bytes) = std::fs::read("C:/Windows/Fonts/meiryo.ttc") {
            let mut fonts = egui::FontDefinitions::default();
            fonts
                .font_data
                .insert("jp".into(), egui::FontData::from_owned(bytes).into());
            fonts
                .families
                .get_mut(&egui::FontFamily::Proportional)
                .unwrap()
                .push("jp".into());
            cc.egui_ctx.set_fonts(fonts);
        }
        let settings = cc
            .storage
            .and_then(|s| eframe::get_value(s, "settings"))
            .unwrap_or_default();
        let (scans_tx, scans_rx) = mpsc::channel();
        let (picker_tx, picker_rx) = mpsc::channel();
        let mut app = Self {
            settings,
            listings: HashMap::new(),
            scanning: HashSet::new(),
            scans_tx,
            scans_rx,
            picker_tx,
            picker_rx,
            picking: false,
            loader: Loader::new(cc.egui_ctx.clone()),
            textures: HashMap::new(),
            errors: HashMap::new(),
            generation: 0,
            selected: None,
            viewing: false,
            columns: 1,
            wheel_navigation: Default::default(),
        };
        if let Some(path) = std::env::args_os().nth(1).map(PathBuf::from) {
            app.set_root(path);
        }
        app
    }
    fn set_root(&mut self, path: PathBuf) {
        let path = if path.is_file() {
            path.parent().unwrap_or(&path).to_owned()
        } else {
            path
        };
        self.settings.root = Some(path.clone());
        self.listings.clear();
        self.change_folder(path);
    }
    fn change_folder(&mut self, path: PathBuf) {
        self.settings.folder = Some(path);
        self.selected = None;
        self.viewing = false;
        self.generation += 1;
        self.textures.clear();
        self.errors.clear();
    }
    fn pick(&mut self, ctx: &egui::Context) {
        if self.picking {
            return;
        }
        self.picking = true;
        let tx = self.picker_tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let path = rfd::FileDialog::new().pick_folder().unwrap_or_default();
            let _ = tx.send(path);
            ctx.request_repaint();
        });
    }
    fn scan(&mut self, path: &PathBuf, ctx: &egui::Context) {
        if self.listings.contains_key(path) || !self.scanning.insert(path.clone()) {
            return;
        }
        let path = path.clone();
        let tx = self.scans_tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut listing = Listing::default();
            match std::fs::read_dir(&path) {
                Err(e) => listing.error = Some(e.to_string()),
                Ok(entries) => {
                    for entry in entries.flatten() {
                        if let Ok(kind) = entry.file_type() {
                            // Do not follow symlink directories (cycles / unexpectedly large trees).
                            if kind.is_dir() {
                                listing.dirs.push(entry.path());
                            } else if kind.is_file() && loader::supported(&entry.path()) {
                                listing.files.push(entry.path());
                            }
                        }
                    }
                }
            }
            listing
                .dirs
                .sort_by_cached_key(|p| p.to_string_lossy().to_lowercase());
            listing
                .files
                .sort_by_cached_key(|p| p.to_string_lossy().to_lowercase());
            let _ = tx.send(Scan { path, listing });
            ctx.request_repaint();
        });
    }
    fn tree(&mut self, ui: &mut egui::Ui, path: PathBuf, depth: usize) {
        if depth > 64 {
            return;
        }
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .to_string();
        let id = ui.make_persistent_id((&path, "tree"));
        let state = egui::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            id,
            depth == 0,
        );
        state
            .show_header(ui, |ui| {
                if ui
                    .selectable_label(self.settings.folder.as_ref() == Some(&path), name)
                    .clicked()
                {
                    self.change_folder(path.clone());
                }
            })
            .body(|ui| {
                self.scan(&path, ui.ctx());
                if let Some(listing) = self.listings.get(&path).cloned() {
                    if let Some(error) = &listing.error {
                        ui.label("読み取りできません").on_hover_text(error);
                    }
                    for child in &listing.dirs {
                        self.tree(ui, child.clone(), depth + 1);
                    }
                } else {
                    ui.label("…");
                }
            });
    }
    fn request(&self, path: PathBuf, edge: u32) -> Request {
        Request {
            path,
            edge,
            generation: self.generation,
        }
    }
    fn paint_image(ui: &egui::Ui, rect: Rect, texture: &TextureHandle) {
        let size = texture.size_vec2();
        let scale = (rect.width() / size.x).min(rect.height() / size.y);
        let target = Rect::from_center_size(rect.center(), size * scale);
        ui.painter().image(
            texture.id(),
            target,
            Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
            Color32::WHITE,
        );
    }
}
impl eframe::App for App {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, "settings", &self.settings);
    }
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        while let Ok(path) = self.picker_rx.try_recv() {
            self.picking = false;
            if !path.as_os_str().is_empty() {
                self.set_root(path);
            }
        }
        while let Ok(scan) = self.scans_rx.try_recv() {
            self.scanning.remove(&scan.path);
            self.listings.insert(scan.path, Arc::new(scan.listing));
        }
        while let Ok(loaded) = self.loader.results.try_recv() {
            if loaded.request.generation != self.generation {
                continue;
            }
            match loaded.result {
                Ok(image) => {
                    self.textures.insert(
                        loaded.request,
                        ctx.load_texture("image", image, egui::TextureOptions::LINEAR),
                    );
                }
                Err(error) => {
                    self.errors.insert(loaded.request, error);
                }
            }
        }
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(Key::O)) {
            self.pick(ctx);
        }
        if let Some(path) = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()))
        {
            self.set_root(path);
        }
        if let Some(folder) = self.settings.folder.clone() {
            self.scan(&folder, ctx);
        }
        let listing = self
            .settings
            .folder
            .as_ref()
            .and_then(|p| self.listings.get(p))
            .cloned();
        let files = listing.as_ref().map(|l| l.files.as_slice()).unwrap_or(&[]);
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.viewing = false;
        }
        if !files.is_empty() && !egui::Popup::is_any_open(ctx) && !self.picking {
            let step = if self.viewing { 1 } else { self.columns };
            let mut delta = ctx.input(|i| {
                if i.key_pressed(Key::ArrowRight) {
                    1
                } else if i.key_pressed(Key::ArrowLeft) {
                    -1
                } else if !self.viewing && i.key_pressed(Key::ArrowDown) {
                    step as isize
                } else if !self.viewing && i.key_pressed(Key::ArrowUp) {
                    -(step as isize)
                } else {
                    0
                }
            });
            if self.viewing {
                let wheel_delta = ctx.input(|i| {
                    let mut step = 0;
                    for event in &i.events {
                        if let egui::Event::MouseWheel {
                            unit,
                            delta,
                            modifiers,
                        } = event
                        {
                            if modifiers.is_none() {
                                step += self.wheel_navigation.step(*unit, delta.y, i.time);
                            }
                        }
                    }
                    step.clamp(-1, 1)
                });
                if delta == 0 {
                    delta = wheel_delta;
                }
            } else {
                self.wheel_navigation = Default::default();
            }
            if delta != 0 {
                self.selected = Some(
                    self.selected
                        .unwrap_or(0)
                        .saturating_add_signed(delta)
                        .min(files.len() - 1),
                );
            }
            if ctx.input(|i| i.key_pressed(Key::Enter)) && self.selected.is_some() {
                self.viewing = true;
            }
        }
        let mut wanted = Vec::new();
        if self.viewing {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(Color32::BLACK))
                .show(ctx, |ui| {
                    let response =
                        ui.interact(ui.max_rect(), ui.id().with("image_surface"), Sense::click());
                    if response.double_clicked() {
                        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                    }
                    if let Some(path) = self.selected.and_then(|i| files.get(i)) {
                        let edge = ((ui.available_size().max_elem() * ctx.pixels_per_point()).ceil()
                            as u32)
                            .div_ceil(256) * 256;
                        let edge = edge
                            .clamp(256, 4096)
                            .min(ctx.input(|i| i.max_texture_side) as u32);
                        let request = self.request(path.clone(), edge);
                        wanted.push(request.clone());
                        if let Some(texture) = self.textures.get(&request) {
                            Self::paint_image(ui, ui.max_rect(), texture);
                        } else if let Some(error) = self.errors.get(&request) {
                            ui.centered_and_justified(|ui| {
                                ui.label("画像を読み込めません — Escで戻る")
                                    .on_hover_text(error);
                            });
                        }
                    }
                });
        } else {
            egui::TopBottomPanel::top("menu_bar").show(ctx, |ui| {
                egui::MenuBar::new().ui(ui, |ui| {
                    ui.menu_button(egui::RichText::new("☰").size(20.), |ui| {
                        ui.set_min_width(220.);
                        if ui
                            .add_enabled(
                                !self.picking,
                                egui::Button::new("フォルダーを開く…").shortcut_text("Ctrl+O"),
                            )
                            .clicked()
                        {
                            ui.close();
                            self.pick(ctx);
                        }
                        ui.separator();
                        if ui.button("終了").clicked() {
                            ui.close();
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    })
                    .response
                    .on_hover_text("メニュー");
                });
            });
            if let Some(root) = self.settings.root.clone() {
                egui::SidePanel::left("folders")
                    .default_width(200.)
                    .min_width(100.)
                    .show(ctx, |ui| {
                        ui.spacing_mut().interact_size.y = 28.;
                        egui::ScrollArea::both().show(ui, |ui| self.tree(ui, root, 0));
                    });
            }
            egui::CentralPanel::default().show(ctx, |ui| {
                if self.settings.root.is_none() {
                    return;
                }
                if files.is_empty() {
                    let message = if listing.is_none() {
                        "読み込み中…"
                    } else if listing.as_ref().is_some_and(|l| l.error.is_some()) {
                        "フォルダーを読み取れません（Ctrl+Oで変更）"
                    } else {
                        "画像がありません"
                    };
                    ui.centered_and_justified(|ui| {
                        ui.label(message);
                    });
                    return;
                }
                let gap = 12.;
                let cell = 160_f32.min(ui.available_width().max(1.));
                let columns = ((ui.available_width() + gap) / (cell + gap))
                    .floor()
                    .max(1.) as usize;
                self.columns = columns;
                ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                egui::ScrollArea::vertical()
                    .id_salt((&self.settings.folder, "grid"))
                    .show_rows(ui, cell, files.len().div_ceil(columns), |ui, rows| {
                        for row in rows {
                            ui.horizontal(|ui| {
                                for index in row * columns..((row + 1) * columns).min(files.len()) {
                                    let (rect, response) =
                                        ui.allocate_exact_size(Vec2::splat(cell), Sense::click());
                                    let request = self.request(files[index].clone(), 256);
                                    wanted.push(request.clone());
                                    ui.painter().rect_filled(rect, 2., Color32::from_gray(25));
                                    if let Some(texture) = self.textures.get(&request) {
                                        Self::paint_image(ui, rect.shrink(3.), texture);
                                    } else if self.errors.contains_key(&request) {
                                        ui.painter().text(
                                            rect.center(),
                                            egui::Align2::CENTER_CENTER,
                                            "×",
                                            egui::FontId::proportional(24.),
                                            Color32::GRAY,
                                        );
                                    }
                                    if self.selected == Some(index) || response.hovered() {
                                        let color = if self.selected == Some(index) {
                                            Color32::from_rgb(100, 160, 230)
                                        } else {
                                            Color32::GRAY
                                        };
                                        ui.painter().rect_stroke(
                                            rect,
                                            2.,
                                            Stroke::new(1.5_f32, color),
                                            StrokeKind::Inside,
                                        );
                                    }
                                    if response.clicked() {
                                        self.selected = Some(index);
                                    }
                                    if response.double_clicked() {
                                        self.selected = Some(index);
                                        self.viewing = true;
                                    }
                                }
                            });
                        }
                    });
            });
        }
        // Only retain visible textures; bound error bookkeeping as well as GPU memory.
        let keep: HashSet<_> = wanted.iter().cloned().collect();
        self.textures.retain(|k, _| keep.contains(k));
        self.errors.retain(|k, _| keep.contains(k));
        self.loader.set_requests(
            wanted
                .into_iter()
                .filter(|r| !self.textures.contains_key(r) && !self.errors.contains_key(r))
                .collect(),
        );
    }
}
fn main() -> eframe::Result {
    eframe::run_native(
        "Minimal Viewer",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([1100., 720.])
                .with_min_inner_size([360., 240.]),
            persistence_path: Some(loader::data_dir().join("settings.ron")),
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
