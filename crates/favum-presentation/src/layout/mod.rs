pub(super) const ROOT_INDENT: f32 = 8.;
pub(super) const ROOT_LINE_LEFT: f32 = 19.;

/// Fixed single source-ratio rectangle centered in the frame without heap allocation.
pub(super) fn fit_rect(width: f32, height: f32, ratio: f32) -> Option<[f32; 4]> {
    if width <= 0. || height <= 0. || ratio <= 0. {
        return None;
    }
    let h = height.min(width / ratio);
    let w = ratio * h;
    Some([(width - w) / 2., (height - h) / 2., w, h])
}
/// Fixed source-ratio rectangles. The first ratio is the right image.
pub(super) fn rects(width: f32, height: f32, ratios: &[f32]) -> Vec<[f32; 4]> {
    let sum: f32 = ratios.iter().sum();
    if width <= 0. || height <= 0. || sum <= 0. {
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

/// Thumbnail decode edge. Use 512px for large tile steps above 320px and 256px otherwise.
pub(super) fn thumbnail_request(edge: f32, _scale: f32) -> u32 {
    if edge > 320. { 512 } else { 256 }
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
        y >= self.top && y < self.bottom && x >= self.left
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

pub(super) fn format_duration_secs(seconds: u64) -> String {
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

pub(super) fn format_duration(seconds: f64) -> String {
    let s = if seconds.is_finite() {
        seconds.max(0.) as u64
    } else {
        0
    };
    format_duration_secs(s)
}
pub(super) fn media_time_width(duration: f64) -> f32 {
    let digits = if duration >= 3600. {
        (duration as u64 / 3600).ilog10() + 7
    } else if duration >= 600. {
        5
    } else {
        4
    };
    let total_chars = digits * 2 + 3;
    total_chars as f32 * 7. + 4.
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
pub(super) const MEDIA_SEEK_TIME_GAP: f32 = 12.;
const MEDIA_RIGHT_PAD: f32 = 4.;
pub(super) fn media_layout(f: FooterRect, duration: f64) -> MediaLayout {
    let button = (f.width / 7.).min(32.);
    let speaker = f.left + f.width - button * 0.75 - MEDIA_RIGHT_PAD;
    let speaker_left = speaker - button * 0.5;
    let time = media_time_width(duration);
    let base = track_rect(f, 3. * button, 0.);
    let time_left_if_shown = speaker_left - MEDIA_TIME_SPEAKER_GAP - time;
    let track_right_if_shown = time_left_if_shown - MEDIA_SEEK_TIME_GAP;
    let show = duration.is_finite() && duration > 0. && track_right_if_shown - base.left >= 140.;
    let time_width = if show { time } else { 0. };
    let track_right = if show {
        track_right_if_shown
    } else {
        speaker_left - MEDIA_SEEK_TIME_GAP
    };
    let track = TrackRect {
        left: base.left,
        width: (track_right - base.left).max(0.),
        center: base.center,
    };
    MediaLayout {
        track,
        time_width,
        button,
        speaker,
        top: f.top,
        left: f.left + button * 0.75,
    }
}
impl MediaLayout {
    pub fn time_left(self) -> f32 {
        self.speaker - self.button * 0.5 - MEDIA_TIME_SPEAKER_GAP - self.time_width
    }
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
mod tests;
