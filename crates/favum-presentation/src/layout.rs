pub(super) const ROOT_INDENT: f32 = 8.;
pub(super) const ROOT_LINE_LEFT: f32 = 19.;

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

/// Thumbnail decode edge. Always decode at 256px and let the GPU scale larger cells.
pub(super) fn thumbnail_request(_edge: f32, _scale: f32) -> u32 {
    256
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
pub(super) const SEEK_BAR: f32 = 4.;
pub(super) const SEEK_BAR_ACTIVE: f32 = 5.;
pub(super) const SEEK_PREVIEW: f32 = 120.;
pub(super) const SEEK_THUMB: f32 = 8.;
pub(super) const SEEK_THUMB_ACTIVE: f32 = 12.;
const FOOTER_HEIGHT: f32 = 38.;
const FOOTER_INSET_X: f32 = 18.;
const FOOTER_BOTTOM_SAFE: f32 = 10.;
const FS_FOOTER_BOTTOM: f32 = 18.;
const FS_FOOTER_INSET_X: f32 = 20.;

#[derive(Clone, Copy)]
pub(super) struct FooterRect {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub floating: bool,
}
impl FooterRect {
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.left && x < self.left + self.width && y >= self.top && y < self.top + self.height
    }
    pub fn revealed(self, x: f32, y: f32, height: f32, was_visible: bool) -> bool {
        !self.floating
            || in_seek_band(y, height, SEEK_REVEAL)
            || (was_visible && self.contains(x, y))
    }
}
#[derive(Clone, Copy)]
pub(super) struct TrackRect {
    pub left: f32,
    pub width: f32,
    pub center: f32,
}
impl TrackRect {
    pub fn ratio(self, x: f32) -> f32 {
        seek_t(x, self.left, self.width)
    }
}
pub(super) fn footer_rect(left: f32, width: f32, height: f32, fullscreen: bool) -> FooterRect {
    let pane = (width - left).max(0.);
    let inset = if fullscreen {
        FS_FOOTER_INSET_X.min(pane / 2.)
    } else {
        0.
    };
    let bottom = (height - if fullscreen { FS_FOOTER_BOTTOM } else { 0. }).max(0.);
    let h = FOOTER_HEIGHT.min(bottom);
    FooterRect {
        left: left + inset,
        top: bottom - h,
        width: pane - 2. * inset,
        height: h,
        floating: fullscreen,
    }
}
pub(super) fn content_bottom(height: f32, fullscreen: bool, shown: bool) -> f32 {
    if shown && !fullscreen {
        (height - FOOTER_HEIGHT).max(0.)
    } else {
        height
    }
}
#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub top: f32,
    pub left: f32,
    pub bottom: f32,
    pub footer: FooterRect,
    pub shown: bool,
}
impl Frame {
    pub fn contains_content(self, x: f32, y: f32) -> bool {
        y >= self.top && x >= self.left
    }
}
pub(super) fn compute_frame(
    width: f32,
    height: f32,
    title_height: f32,
    sidebar_split: f32,
    fullscreen: bool,
    footer_shown: bool,
) -> Frame {
    let top = if fullscreen { 0. } else { title_height };
    let left = if !fullscreen { sidebar_split + 5. } else { 0. };
    let footer = footer_rect(left, width, height, fullscreen);
    let bottom = content_bottom(height, fullscreen, footer_shown).max(top);
    Frame {
        top,
        left,
        bottom,
        footer,
        shown: footer_shown,
    }
}
pub(super) fn track_rect(footer: FooterRect, left_slot: f32, right_slot: f32) -> TrackRect {
    let start = (FOOTER_INSET_X + left_slot.max(0.)).min(footer.width);
    let center = if footer.floating {
        footer.height / 2.
    } else {
        (footer.height - FOOTER_BOTTOM_SAFE - SEEK_HIT / 2.).max(0.)
    };
    TrackRect {
        left: footer.left + start,
        width: (footer.width - start - FOOTER_INSET_X - right_slot.max(0.)).max(0.),
        center: footer.top + center,
    }
}
pub(super) fn in_seek_hit(x: f32, y: f32, footer: FooterRect, track: TrackRect) -> bool {
    footer.contains(x, y)
        && track.width > 0.
        && x >= track.left
        && x <= track.left + track.width
        && y >= track.center - SEEK_HIT / 2.
        && y < track.center + SEEK_HIT / 2.
}
pub(super) const SEEK_REVEAL: f32 = 32.;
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

pub(super) fn format_duration(seconds: f64) -> String {
    let s = if seconds.is_finite() {
        seconds.max(0.) as u64
    } else {
        0
    };
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}
pub(super) fn media_time_width(duration: f64) -> f32 {
    let digits = if duration >= 3600. {
        (duration as u64 / 3600).ilog10() + 7
    } else if duration >= 600. {
        5
    } else {
        4
    };
    digits as f32 * 8. + 20.
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Control {
    Previous,
    Play,
    Next,
    Speaker,
}
#[derive(Clone, Copy)]
pub(super) struct MediaLayout {
    pub track: TrackRect,
    pub time_width: f32,
    pub button: f32,
    pub speaker: f32,
    pub top: f32,
    pub left: f32,
}
pub(super) const MEDIA_TIME_SPEAKER_GAP: f32 = 12.;
const MEDIA_RIGHT_PAD: f32 = 4.;
pub(super) fn media_layout(f: FooterRect, duration: f64) -> MediaLayout {
    let button = (f.width / 7.).min(32.);
    let time = media_time_width(duration);
    let right_extra = button + MEDIA_RIGHT_PAD + MEDIA_TIME_SPEAKER_GAP;
    let show = duration.is_finite()
        && duration > 0.
        && track_rect(f, 3. * button, right_extra + time).width >= 140.;
    let time_width = if show { time } else { 0. };
    let track = track_rect(
        f,
        3. * button,
        button
            + MEDIA_RIGHT_PAD
            + if show {
                MEDIA_TIME_SPEAKER_GAP + time_width
            } else {
                0.
            },
    );
    MediaLayout {
        track,
        time_width,
        button,
        speaker: f.left + f.width - button * 0.75 - MEDIA_RIGHT_PAD,
        top: f.top,
        left: f.left + button * 0.75,
    }
}
impl MediaLayout {
    pub fn center(self, control: Control) -> f32 {
        match control {
            Control::Previous => self.left,
            Control::Play => self.left + self.button,
            Control::Next => self.left + 2. * self.button,
            Control::Speaker => self.speaker,
        }
    }
    pub fn hit(self, x: f32, y: f32) -> Option<Control> {
        if (y - self.track.center).abs() > self.button.min(28.) / 2. {
            return None;
        }
        [
            Control::Previous,
            Control::Play,
            Control::Next,
            Control::Speaker,
        ]
        .into_iter()
        .find(|c| (x - self.center(*c)).abs() < self.button / 2.)
    }
    pub fn popup_top(self) -> f32 {
        (self.top - 96.).max(0.)
    }
    pub fn in_popup(self, x: f32, y: f32) -> bool {
        (x - self.speaker).abs() <= 14. && y >= self.popup_top() && y <= self.track.center
    }
    pub fn slider(self) -> (f32, f32) {
        (
            self.popup_top() + 10.,
            (self.top - self.popup_top() - 20.).max(1.),
        )
    }
    pub fn volume_at(self, y: f32) -> f32 {
        let (top, h) = self.slider();
        1. - ((y - top) / h).clamp(0., 1.)
    }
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
    fn thumbnail_request_stays_at_256() {
        assert_eq!(thumbnail_request(160., 1.), 256);
        assert_eq!(thumbnail_request(160., 2.), 256);
        assert_eq!(thumbnail_request(224., 2.), 256);
        assert_eq!(thumbnail_request(320., 2.), 256);
        assert_eq!(thumbnail_request(320., 4.), 256);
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
    fn footer_hit_excludes_edges_and_reserves_content() {
        for (w, h) in [(800., 720.), (1920., 1080.)] {
            let f = footer_rect(200., w, h, false);
            let t = track_rect(f, 0., 0.);
            assert_eq!(
                (f.top, t.left, t.left + t.width, t.center),
                (h - 38., 218., w - 18., h - 22.)
            );
            assert_eq!(content_bottom(h, false, true), f.top);
            assert_eq!(content_bottom(h, false, false), h);
            assert!(in_seek_hit(218., h - 34., f, t));
            assert!(in_seek_hit(w - 18., h - 10.1, f, t));
            assert!(!in_seek_hit(217., t.center, f, t));
            for offset in 0..=10 {
                assert!(!in_seek_hit(300., h - offset as f32, f, t));
            }
        }
    }
    #[test]
    fn floating_footer_stays_visible_over_track_without_resizing() {
        let f = footer_rect(0., 800., 720., true);
        let t = track_rect(f, 0., 0.);
        assert_eq!((f.left, f.top, f.width, t.center), (20., 664., 760., 683.));
        assert_eq!(content_bottom(720., true, true), 720.);
        assert!(f.revealed(100., 700., 720., false));
        assert!(f.revealed(100., 670., 720., true));
        assert!(!f.revealed(100., 660., 720., true));
        assert!(in_seek_hit(100., 683., f, t));
        assert!(!in_seek_hit(100., 711., f, t));
    }
    #[test]
    fn slots_and_narrow_track_clamp() {
        let f = footer_rect(200., 800., 720., false);
        let t = track_rect(f, 80., 120.);
        assert_eq!((t.left, t.width), (298., 364.));
        assert_eq!(t.ratio(480.), 0.5);
        assert_eq!(t.ratio(0.), 0.);
        assert_eq!(t.ratio(800.), 1.);
        let f = footer_rect(200., 230., 720., false);
        let t = track_rect(f, 80., 120.);
        assert_eq!(t.width, 0.);
        assert!(!in_seek_hit(t.left, t.center, f, t));
    }
    #[test]
    fn media_clock_floors_and_sanitizes() {
        for (secs, expected) in [
            (0., "0:00"),
            (-2., "0:00"),
            (f64::NAN, "0:00"),
            (59.9, "0:59"),
            (90., "1:30"),
            (3599.99, "59:59"),
            (3661., "1:01:01"),
        ] {
            assert_eq!(format_duration(secs), expected);
        }
    }
    #[test]
    fn media_controls_reserve_space_without_hitting_seek() {
        for floating in [false, true] {
            let f = footer_rect(0., 800., 720., floating);
            let m = media_layout(f, 3661.);
            assert!(m.time_width > 0.);
            for c in [
                Control::Previous,
                Control::Play,
                Control::Next,
                Control::Speaker,
            ] {
                let x = m.center(c);
                assert!(m.hit(x, m.track.center) == Some(c));
                assert!(!in_seek_hit(x, m.track.center, f, m.track));
            }
            assert!(m.in_popup(m.speaker, f.top - 1.));
            assert!(!m.in_popup(m.speaker - 16., f.top - 1.));
            assert_eq!(m.volume_at(f.top), 0.);
            assert_eq!(m.volume_at(f.top - 48.), 0.5);
            assert_eq!(m.volume_at(0.), 1.);
        }
        let m = media_layout(footer_rect(100., 390., 720., false), 90.);
        assert_eq!(m.time_width, 0.);
        assert!(m.track.width > 0.);
        assert_eq!(
            media_layout(footer_rect(0., 800., 720., false), 0.).time_width,
            0.
        );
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
    #[test]
    fn compute_frame_handles_normal_and_fullscreen() {
        let normal = compute_frame(1200., 800., 36., 220., false, true);
        assert_eq!(normal.top, 36.);
        assert_eq!(normal.left, 225.);
        assert_eq!(normal.bottom, 762.);
        assert!(normal.shown);
        assert!(!normal.contains_content(224., 50.));
        assert!(!normal.contains_content(300., 35.));
        assert!(normal.contains_content(225., 36.));

        let hidden_footer = compute_frame(1200., 800., 36., 220., false, false);
        assert_eq!(hidden_footer.bottom, 800.);
        assert!(!hidden_footer.shown);

        let full = compute_frame(1200., 800., 36., 220., true, true);
        assert_eq!(full.top, 0.);
        assert_eq!(full.left, 0.);
        assert_eq!(full.bottom, 800.);
        assert!(full.contains_content(0., 0.));
    }
}
