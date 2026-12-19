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

/// Thumbnail decode edge. Stay at 256 until the physical edge exceeds 384.
pub(super) fn thumbnail_request(edge: f32, scale: f32) -> u32 {
    let physical = edge.max(0.) * scale.max(0.);
    if physical <= 384. {
        256
    } else {
        view_bound(edge, scale).min(1024)
    }
}

/// Keep the first visible item near the top after the cell pitch changes.
pub(super) fn anchored_offset(
    offset: f32,
    old_columns: usize,
    old_pitch: f32,
    new_pitch: f32,
    width: f32,
) -> f32 {
    if old_pitch <= 0. || new_pitch <= 0. {
        return offset.max(0.);
    }
    let old_columns = old_columns.max(1);
    let first = (offset.max(0.) / old_pitch).floor() as usize * old_columns;
    let new_columns = ((width.max(0.) / new_pitch).floor() as usize).max(1);
    (first / new_columns) as f32 * new_pitch
}

pub(super) const SEEK_HIT: f32 = 24.;
pub(super) const SEEK_BAR: f32 = 3.;
pub(super) const SEEK_BAR_ACTIVE: f32 = 6.;
pub(super) const SEEK_PREVIEW: f32 = 120.;
pub(super) const SEEK_THUMB: f32 = 10.;
pub(super) const SEEK_REVEAL: f32 = 32.;
pub(super) const VOLUME_BAR_W: f32 = 4.;
pub(super) const VOLUME_BAR_H: f32 = 96.;
pub(super) const VOLUME_INSET: f32 = 12.;
pub(super) const VOLUME_STEP: f32 = 0.05;
pub(super) const VOLUME_HIDE_MS: u64 = 1000;

pub(super) fn seek_t(x: f32, origin: f32, width: f32) -> f32 {
    if width <= 0. {
        0.
    } else {
        ((x - origin) / width).clamp(0., 1.)
    }
}
pub(super) fn seek_ratio(t: f32, to_left: bool) -> f32 {
    if to_left { 1. - t } else { t }
}
pub(super) fn seek_index(ratio: f32, count: usize) -> Option<usize> {
    match count {
        0 => None,
        1 => Some(0),
        n => Some((ratio.clamp(0., 1.) * (n - 1) as f32).round() as usize),
    }
}
pub(super) fn seek_progress(start: usize, count: usize, last: bool) -> f32 {
    if count < 2 {
        0.5
    } else if last {
        1.
    } else {
        start.min(count - 1) as f32 / (count - 1) as f32
    }
}
pub(super) fn preview_left(center: f32, width: f32, pane_left: f32, pane_width: f32) -> f32 {
    let max_left = (pane_left + pane_width - width).max(pane_left);
    (center - width / 2.).clamp(pane_left, max_left)
}
pub(super) fn in_seek_band(y: f32, height: f32, band: f32) -> bool {
    height > 0. && y >= height - band && y <= height
}

/// Right-edge volume track: `[left, top, width, height]`. Sits above the seek hit band.
pub(super) fn volume_track(pane_left: f32, width: f32, height: f32) -> [f32; 4] {
    let bar_h = VOLUME_BAR_H.min((height - SEEK_HIT - VOLUME_INSET * 2.).max(0.));
    let left = (width - VOLUME_INSET - VOLUME_BAR_W).max(pane_left);
    let top = (height - SEEK_HIT - VOLUME_INSET - bar_h).max(0.);
    [left, top, VOLUME_BAR_W, bar_h]
}

pub(super) fn volume_fill_h(track_h: f32, volume: f32) -> f32 {
    track_h.max(0.) * volume.clamp(0., 1.)
}

/// One notch is one step. Precise input steps after 40 logical points in one direction.
pub(super) fn thumbnail_scroll_steps(sum: &mut f32, y: f32, precise: bool) -> i32 {
    if y == 0. {
        return 0;
    }
    if !precise {
        *sum = 0.;
        return if y > 0. { 1 } else { -1 };
    }
    if *sum != 0. && sum.signum() != y.signum() {
        *sum = 0.;
    }
    *sum += y;
    let mut steps = 0;
    while sum.abs() >= 40. {
        let direction = if *sum > 0. { 1. } else { -1. };
        steps += direction as i32;
        *sum -= direction * 40.;
    }
    steps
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
    fn thumbnail_request_stays_small_until_the_physical_edge_passes_384() {
        assert_eq!(thumbnail_request(160., 1.), 256);
        assert_eq!(thumbnail_request(160., 2.), 256);
        assert_eq!(thumbnail_request(224., 2.), 512);
        assert_eq!(thumbnail_request(320., 2.), 768);
        assert_eq!(thumbnail_request(320., 4.), 1024);
    }
    #[test]
    fn anchored_offset_keeps_the_first_visible_item_near_the_top() {
        assert_eq!(anchored_offset(0., 4, 172., 332., 800.), 0.);
        assert_eq!(anchored_offset(172., 4, 172., 332., 688.), 664.);
        assert_eq!(anchored_offset(344., 4, 172., 172., 800.), 344.);
    }
    #[test]
    fn thumbnail_scroll_steps_once_per_notch_and_after_forty_points() {
        let mut sum = 0.;
        assert_eq!(thumbnail_scroll_steps(&mut sum, 30., true), 0);
        assert_eq!(sum, 30.);
        assert_eq!(thumbnail_scroll_steps(&mut sum, 20., true), 1);
        assert_eq!(sum, 10.);
        assert_eq!(thumbnail_scroll_steps(&mut sum, -5., true), 0);
        assert_eq!(sum, -5.);
        assert_eq!(thumbnail_scroll_steps(&mut sum, 1., false), 1);
        assert_eq!(sum, 0.);
        assert_eq!(thumbnail_scroll_steps(&mut sum, -2., false), -1);
    }
    #[test]
    fn seek_maps_edges_and_reverses_for_right_to_left() {
        assert_eq!(
            seek_index(seek_ratio(seek_t(0., 0., 100.), false), 70),
            Some(0)
        );
        assert_eq!(
            seek_index(seek_ratio(seek_t(100., 0., 100.), false), 70),
            Some(69)
        );
        assert_eq!(
            seek_index(seek_ratio(seek_t(100., 0., 100.), true), 70),
            Some(0)
        );
        assert_eq!(
            seek_index(seek_ratio(seek_t(0., 0., 100.), true), 70),
            Some(69)
        );
        assert_eq!(seek_index(0.4, 0), None);
        assert_eq!(seek_index(0.4, 1), Some(0));
        assert_eq!(seek_t(-10., 0., 100.), 0.);
        assert_eq!(seek_t(10., 0., 0.), 0.);
    }
    #[test]
    fn last_unit_snaps_progress_to_the_end() {
        assert_eq!(seek_progress(0, 70, false), 0.);
        assert!((seek_progress(22, 70, false) - 22. / 69.).abs() < 0.0001);
        assert_eq!(seek_progress(68, 70, true), 1.);
        assert_eq!(seek_progress(0, 1, true), 0.5);
        assert_eq!(seek_ratio(seek_progress(68, 70, true), true), 0.);
    }
    #[test]
    fn preview_stays_inside_the_image_pane() {
        assert_eq!(preview_left(10., 80., 200., 400.), 200.);
        assert_eq!(preview_left(590., 80., 200., 400.), 520.);
        assert_eq!(preview_left(400., 80., 200., 400.), 360.);
        assert!(in_seek_band(700., 720., SEEK_HIT));
        assert!(!in_seek_band(690., 720., SEEK_HIT));
    }
    #[test]
    fn volume_track_stays_on_the_right_above_the_seek_bar() {
        let [left, top, width, height] = volume_track(200., 800., 720.);
        assert_eq!(width, VOLUME_BAR_W);
        assert_eq!(height, VOLUME_BAR_H);
        assert_eq!(left, 800. - VOLUME_INSET - VOLUME_BAR_W);
        assert_eq!(top, 720. - SEEK_HIT - VOLUME_INSET - VOLUME_BAR_H);
        assert!(top + height <= 720. - SEEK_HIT);
        assert_eq!(volume_fill_h(height, 0.5), height * 0.5);
        assert_eq!(volume_fill_h(height, 2.), height);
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
