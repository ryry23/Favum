use eframe::egui::{self, Rect, Vec2};
/// Returns right (earlier image) and left (later image) rectangles.
pub(super) fn rects(area: Rect, right: Vec2, left: Vec2) -> (Rect, Rect) {
    let ratio_r = right.x / right.y;
    let ratio_l = left.x / left.y;
    let height = area.height().min(area.width() / (ratio_r + ratio_l));
    let start = area.center() - egui::vec2(height * (ratio_r + ratio_l), height) / 2.;
    (
        Rect::from_min_size(
            start + egui::vec2(height * ratio_l, 0.),
            egui::vec2(height * ratio_r, height),
        ),
        Rect::from_min_size(start, egui::vec2(height * ratio_l, height)),
    )
}
