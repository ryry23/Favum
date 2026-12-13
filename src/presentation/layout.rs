/// Fixed source-ratio rectangles, in reading order (right image first).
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
}
