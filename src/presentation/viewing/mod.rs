mod spread_layout;
#[cfg(test)]
mod tests;
use crate::{
    application::{loading::ImageRequest, viewing::ViewerService},
    domain::image::ImageMetadata,
    presentation::{
        input::maximize_command,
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
    if let Some(command) = maximize_command(&response, popup || service.is_picking()) {
        ui.ctx().send_viewport_cmd(command);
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
                .clone()
                .map(|i| service.request(contents.images[i].path.clone(), edge))
                .collect();
            wanted.extend(requests.iter().cloned());
            let area = ui.max_rect();
            if requests.len() == 2 {
                if let Some(metadata) = service.state().metadata.get(unit.images) {
                    paint_spread(ui, area, &requests, metadata, textures);
                }
            } else {
                paint_result(ui, area, &requests[0], textures);
            }
        }
    }
    changed
}
// Layout depends on oriented source dimensions, never on which texture arrived first.
fn paint_spread(
    ui: &egui::Ui,
    area: Rect,
    requests: &[ImageRequest],
    metadata: &[ImageMetadata],
    textures: &TextureCache,
) {
    let size = |m: ImageMetadata| egui::vec2(m.width as f32, m.height as f32);
    let (right, left) = spread_layout::rects(area, size(metadata[0]), size(metadata[1]));
    paint_result(ui, left, &requests[1], textures);
    paint_result(ui, right, &requests[0], textures);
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
