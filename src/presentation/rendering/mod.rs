mod textures;
use eframe::egui::{self, Color32, Rect, TextureHandle};
pub(super) use textures::TextureCache;
pub(super) fn paint_image(ui: &egui::Ui, rect: Rect, texture: &TextureHandle) {
    ui.painter().image(
        texture.id(),
        fit_rect(rect, texture.size_vec2()),
        Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
        Color32::WHITE,
    );
}

fn fit_rect(area: Rect, size: egui::Vec2) -> Rect {
    let scale = (area.width() / size.x).min(area.height() / size.y);
    Rect::from_center_size(area.center(), size * scale)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fit_preserves_aspect_and_centers_without_cropping() {
        for viewport in [egui::vec2(800., 600.), egui::vec2(300., 900.)] {
            let area = Rect::from_min_size(egui::pos2(20., 40.), viewport);
            for size in [
                egui::vec2(100., 200.),
                egui::vec2(4000., 1000.),
                egui::vec2(500., 500.),
            ] {
                let rect = fit_rect(area, size);
                assert!(rect.center().distance(area.center()) < 0.001);
                assert!((rect.aspect_ratio() - size.x / size.y).abs() < 0.001);
                assert!(
                    rect.width() <= area.width() + 0.001 && rect.height() <= area.height() + 0.001
                );
                assert!(
                    (rect.width() - area.width()).abs() < 0.001
                        || (rect.height() - area.height()).abs() < 0.001
                );
            }
        }
    }
}
