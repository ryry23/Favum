mod spread_layout;
use crate::{
    application::{loading::ImageRequest, viewing::ViewerService},
    presentation::{
        menus,
        rendering::{TextureCache, paint_image},
    },
};
use eframe::egui::{self, Color32, Rect, Sense};

pub(super) fn image_view(
    ui: &mut egui::Ui,
    service: &mut ViewerService,
    textures: &TextureCache,
    wanted: &mut Vec<ImageRequest>,
) -> bool {
    let popup = egui::Popup::is_any_open(ui.ctx());
    let response = ui.interact(ui.max_rect(), ui.id().with("image_surface"), Sense::click());
    let mut changed = false;
    if let Some(command) = menus::context_menu(&response, service.state().display_mode) {
        service.execute(command);
        ui.ctx().request_repaint();
        changed = true;
    }
    if response.double_clicked() && !popup {
        let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
    }
    if let Some(contents) = service.current_contents() {
        if let Some(unit) = service.state().current_unit(contents.images.len()) {
            let edge = ((ui.available_size().max_elem() * ui.ctx().pixels_per_point()).ceil()
                as u32)
                .div_ceil(256)
                * 256;
            let edge = edge
                .clamp(256, 4096)
                .min(ui.input(|i| i.max_texture_side) as u32);
            let requests: Vec<_> = unit
                .images
                .map(|i| service.request(contents.images[i].path.clone(), edge))
                .collect();
            wanted.extend(requests.iter().cloned());
            let area = ui.max_rect();
            if requests.len() == 2 {
                if let (Some(right), Some(left)) =
                    (textures.get(&requests[0]), textures.get(&requests[1]))
                {
                    let (right_rect, left_rect) =
                        spread_layout::rects(area, right.size_vec2(), left.size_vec2());
                    paint_image(ui, left_rect, left);
                    paint_image(ui, right_rect, right);
                } else {
                    for (i, request) in requests.iter().enumerate() {
                        let rect = if i == 0 {
                            Rect::from_min_max(egui::pos2(area.center().x, area.top()), area.max)
                        } else {
                            Rect::from_min_max(area.min, egui::pos2(area.center().x, area.bottom()))
                        };
                        paint_result(ui, rect, request, textures);
                    }
                }
            } else {
                paint_result(ui, area, &requests[0], textures);
            }
        }
    }
    changed
}
fn paint_result(ui: &egui::Ui, rect: Rect, request: &ImageRequest, textures: &TextureCache) {
    if let Some(texture) = textures.get(request) {
        paint_image(ui, rect, texture);
    } else if textures.failed(request) {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "画像を読み込めません — Escで戻る",
            egui::FontId::proportional(14.),
            Color32::GRAY,
        );
    }
}
