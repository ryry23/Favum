use super::{browsing, input::InputController, menus, rendering::TextureCache, viewing};
use crate::application::viewing::ViewerService;
use eframe::egui::{self, Color32};

pub(crate) struct ViewerApp {
    service: ViewerService,
    textures: TextureCache,
    input: InputController,
    columns: usize,
}
impl ViewerApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        service: ViewerService,
        font: Option<Vec<u8>>,
    ) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        if let Some(bytes) = font {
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
        Self {
            service,
            textures: Default::default(),
            input: Default::default(),
            columns: 1,
        }
    }
}
impl eframe::App for ViewerApp {
    fn save(&mut self, _: &mut dyn eframe::Storage) {
        self.service.save();
    }
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let results = self.service.poll();
        self.textures.sync_generation(self.service.generation());
        for result in results {
            self.textures.accept(ctx, result);
        }
        for command in self.input.commands(
            ctx,
            &self.service.state(),
            self.service.is_picking(),
            self.columns,
        ) {
            self.service.execute(command);
        }
        let mut wanted = Vec::new();
        if self.service.state().viewing {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(Color32::BLACK))
                .show(ctx, |ui| {
                    if viewing::image_view(ui, &mut self.service, &self.textures, &mut wanted) {
                        self.input.reset();
                    }
                });
        } else {
            if let Some(command) = menus::main_menu(ctx, self.service.is_picking()) {
                self.service.execute(command);
            }
            if let Some(root) = self.service.settings().root.clone() {
                egui::SidePanel::left("folders")
                    .default_width(200.)
                    .min_width(100.)
                    .show(ctx, |ui| {
                        ui.spacing_mut().interact_size.y = 28.;
                        egui::ScrollArea::both().show(ui, |ui| {
                            browsing::folder_tree(ui, &mut self.service, root, 0)
                        });
                    });
            }
            egui::CentralPanel::default().show(ctx, |ui| {
                if let Some(error) = self.service.error() {
                    ui.colored_label(Color32::LIGHT_RED, error);
                }
                browsing::thumbnail_grid(
                    ui,
                    &mut self.service,
                    &self.textures,
                    &mut self.columns,
                    &mut wanted,
                );
            });
        }
        let prefetch = self.service.prefetch_requests(&wanted);
        let (retained, missing) = self.textures.prepare_requests(&wanted, &prefetch);
        self.service.request_images(&retained, missing);
    }
}
