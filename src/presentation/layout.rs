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
}
