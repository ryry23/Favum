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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unequal_images_share_height_and_meet_in_reading_order() {
        for size in [egui::vec2(1200., 600.), egui::vec2(300., 900.)] {
            let area = Rect::from_min_size(egui::pos2(10., 30.), size);
            let (right, left) = rects(area, egui::vec2(600., 900.), egui::vec2(400., 1000.));
            assert!((left.right() - right.left()).abs() < 0.001);
            assert_eq!(right.height(), left.height());
            assert!((right.aspect_ratio() - 2. / 3.).abs() < 0.001);
            assert!((left.aspect_ratio() - 0.4).abs() < 0.001);
            let union = right.union(left);
            assert!(union.center().distance(area.center()) < 0.001);
            assert!(
                union.width() <= area.width() + 0.001 && union.height() <= area.height() + 0.001
            );
            assert!(
                (union.width() - area.width()).abs() < 0.001
                    || (union.height() - area.height()).abs() < 0.001
            );
        }
    }
}
