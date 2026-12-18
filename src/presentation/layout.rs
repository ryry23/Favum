/// Fixed source-ratio rectangles. The first ratio is the right image.
pub(super) fn rects(width: f32, height: f32, ratios: &[f32]) -> Vec<[f32; 4]> {
    let sum: f32 = ratios.iter().sum();
    if sum <= 0. {
        return vec![];
    }
    let h = height.min(width / sum);
    let mut right = (width + sum * h) / 2.;
    ratios
        .iter()
        .map(|ratio| {
            let w = ratio * h;
            right -= w;
            [right, (height - h) / 2., w, h]
        })
        .collect()
}
/// Place each ratio. `to_right` puts the first ratio on the left.
pub(super) fn placed(width: f32, height: f32, ratios: &[f32], to_right: bool) -> Vec<[f32; 4]> {
    if !to_right || ratios.len() < 2 {
        return rects(width, height, ratios);
    }
    let reversed: Vec<f32> = ratios.iter().copied().rev().collect();
    let mut out = rects(width, height, &reversed);
    out.reverse();
    out
}
/// Display size in pixels, rounded up to a 256px step and clamped to 256..=4096.
pub(super) fn view_bound(logical_px: f32, scale: f32) -> u32 {
    let px = (logical_px.max(0.0) * scale.max(0.0)).ceil() as u32;
    px.max(1).div_ceil(256).saturating_mul(256).clamp(256, 4096)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spread_is_centered_adjacent_and_right_to_left() {
        for (w, h) in [(1100., 720.), (3840., 2160.)] {
            let r = rects(w, h, &[4135. / 5845., 0.5]);
            assert!((r[0][0] - (r[1][0] + r[1][2])).abs() < 0.001);
            assert_eq!(r[0][3], r[1][3]);
            assert!((r[1][0] - (w - r[0][0] - r[0][2])).abs() < 0.001);
            assert!(r[0][3] <= h);
        }
    }
    #[test]
    fn left_to_right_puts_the_first_ratio_on_the_left() {
        let ratios = [4135. / 5845., 0.5];
        let rtl = placed(1100., 720., &ratios, false);
        let ltr = placed(1100., 720., &ratios, true);
        assert!(rtl[0][0] > rtl[1][0]);
        assert!(ltr[0][0] < ltr[1][0]);
        assert!((ltr[0][0] + ltr[0][2] - ltr[1][0]).abs() < 0.001);
        assert!((ltr[0][2] - rtl[0][2]).abs() < 0.001);
        assert!((ltr[1][2] - rtl[1][2]).abs() < 0.001);
        assert!((ltr[0][0] - (1100. - (ltr[1][0] + ltr[1][2]))).abs() < 0.001);
    }
    #[test]
    fn view_bound_rounds_each_side_up_to_256() {
        assert_eq!(view_bound(100.0, 1.0), 256);
        assert_eq!(view_bound(1080.0, 1.0), 1280);
        assert_eq!(view_bound(1920.0, 1.0), 2048);
        assert_eq!(view_bound(3840.0, 1.0), 3840);
        assert_eq!(view_bound(4000.0, 1.0), 4096);
        assert_eq!(view_bound(100.0, 2.0), 256);
    }
}
