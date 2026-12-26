use super::super::*;
use crate::title_bar::{CONTROLS, DRAG, HEIGHT};
use std::time::Duration;

pub(super) const TAB_PAD: f32 = 9.;
pub(super) const TAB_ICON: f32 = 14.;
pub(super) const TAB_GAP: f32 = 6.;
pub(super) const TAB_CLOSE: f32 = 22.;
pub(super) const TAB_CLOSE_COMPACT: f32 = 16.;
pub(super) const TAB_CLOSE_RIGHT: f32 = 3.;
pub(super) const TAB_CLOSE_RIGHT_COMPACT: f32 = 1.;
const TAB_MARGIN: f32 = 4.;
pub(crate) const TAB_NEW: f32 = 28.;

pub(super) fn tab_close_right(compact: bool) -> f32 {
    if compact {
        TAB_CLOSE_RIGHT_COMPACT
    } else {
        TAB_CLOSE_RIGHT
    }
}

pub(super) fn tab_close_width(compact: bool) -> f32 {
    if compact {
        TAB_CLOSE_COMPACT
    } else {
        TAB_CLOSE
    }
}

pub(super) fn tab_close_slot(compact: bool) -> f32 {
    tab_close_width(compact) + tab_close_right(compact)
}

pub(super) const PREVIEW_WIDTH: f32 = 200.;
pub(super) const PREVIEW_HEIGHT: f32 = 150.;
pub(super) const TAB_TIP_DELAY: Duration = Duration::from_millis(400);
pub(crate) const TAB_HIGHLIGHT: Duration = Duration::from_millis(600);

#[derive(Default)]
pub(crate) struct TabPreview {
    pub(crate) id: Option<favum_application::ids::PreviewId>,
    pub(crate) image: Option<Arc<RenderImage>>,
}

impl TabPreview {
    pub fn clear(&mut self, window: &mut Window) {
        if let Some(image) = self.image.take() {
            let _ = window.drop_image(image);
        }
        self.id = None;
    }
}

pub(super) fn tip_bounds(width: f32, origin: f32) -> (f32, f32) {
    let limit = (width - 12.).clamp(1., 640.);
    (origin.min(width - limit - 6.).max(0.), limit)
}

pub(crate) fn tab_tip_ready(since: Option<Instant>, now: Instant) -> bool {
    since.is_some_and(|start| now.saturating_duration_since(start) >= TAB_TIP_DELAY)
}

pub(crate) fn tab_highlight_active(since: Option<Instant>, now: Instant) -> bool {
    since.is_some_and(|start| now.saturating_duration_since(start) < TAB_HIGHLIGHT)
}

pub(crate) fn added_tab_index(
    before_count: usize,
    before_active: usize,
    after_count: usize,
    after_active: usize,
    last_opened: Option<usize>,
) -> Option<usize> {
    if after_count <= before_count {
        return None;
    }
    if after_active != before_active {
        Some(after_active)
    } else if let Some(index) = last_opened {
        Some(index)
    } else if before_count == 0 {
        Some(0)
    } else {
        Some(before_active + 1)
    }
}

pub(crate) fn highlight_after_move(highlight: usize, from: usize, to: usize) -> usize {
    if highlight == from {
        to
    } else if from < highlight && highlight <= to {
        highlight - 1
    } else if to <= highlight && highlight < from {
        highlight + 1
    } else {
        highlight
    }
}

pub(crate) fn highlight_after_close(highlight: usize, closed: usize) -> Option<usize> {
    if highlight == closed {
        None
    } else if highlight > closed {
        Some(highlight - 1)
    } else {
        Some(highlight)
    }
}

pub(crate) fn tab_margin(width: f32, split: f32, count: usize) -> f32 {
    let n = count.max(1) as f32;
    let available = (width - split - CONTROLS - DRAG - TAB_NEW).max(0.);
    if available / n >= TAB_MARGIN + 4. {
        TAB_MARGIN
    } else {
        0.
    }
}

pub(crate) fn tab_width(width: f32, split: f32, count: usize) -> f32 {
    let n = count.max(1) as f32;
    let margin = tab_margin(width, split, count);
    ((width - split - CONTROLS - DRAG - TAB_NEW - margin * n).max(0.) / n).min(180.)
}

#[cfg(test)]
pub(super) fn tab_step(width: f32, split: f32, count: usize) -> f32 {
    tab_width(width, split, count) + tab_margin(width, split, count)
}

pub(super) fn should_show_tab_tip(
    has_preview: bool,
    has_progress: bool,
    width: f32,
    label: &str,
) -> bool {
    let _ = (has_preview, has_progress, width, label);
    true
}

pub(crate) struct TabDrag {
    pub(crate) from: usize,
    pub(crate) start: f32,
    pub(crate) moving: bool,
    pub(crate) slot: Option<usize>,
}

impl TabDrag {
    pub(crate) fn update(&mut self, x: f32, y: f32, width: f32, split: f32, count: usize) {
        self.moving |= (x - self.start).abs() >= 5.;
        let step = tab_width(width, split, count) + tab_margin(width, split, count);
        self.slot = if self.moving
            && step > 0.
            && (0.0..HEIGHT).contains(&y)
            && x >= split
            && x < width - CONTROLS - TAB_NEW
        {
            Some((((x - split) / step).round() as usize).clamp(0, count))
        } else {
            None
        };
    }
    pub(crate) fn clamp_home_pinned(&mut self, home_pinned: bool) {
        if home_pinned
            && let Some(slot) = self.slot.as_mut()
            && *slot == 0
        {
            *slot = 1;
        }
    }
    pub(crate) fn destination(&self) -> Option<usize> {
        let slot = self.slot?;
        let target = slot - usize::from(slot > self.from);
        (target != self.from).then_some(target)
    }
}

pub(crate) fn visual_tab_order(count: usize, drag: Option<&TabDrag>) -> Vec<usize> {
    let mut order: Vec<usize> = (0..count).collect();
    if let Some(drag) = drag
        && drag.moving
        && let Some(to) = drag.destination()
        && drag.from < count
        && to < count
    {
        let item = order.remove(drag.from);
        order.insert(to, item);
    }
    order
}

#[cfg(test)]
mod tests {
    use super::{
        CONTROLS, DRAG, TAB_NEW, TabDrag, added_tab_index, highlight_after_close,
        highlight_after_move, should_show_tab_tip, tab_highlight_active, tab_margin, tab_step,
        tab_tip_ready, tab_width, visual_tab_order,
    };
    use crate::title_bar::split_width;
    use std::time::{Duration, Instant};
    #[test]
    fn tab_tip_fits_narrow_windows_and_the_last_tab() {
        assert_eq!(super::tip_bounds(480., 400.), (6., 468.));
        assert_eq!(super::tip_bounds(1100., 900.), (454., 640.));
    }
    #[test]
    fn tab_path_waits_before_it_appears() {
        let start = Instant::now();
        assert!(!tab_tip_ready(None, start));
        assert!(!tab_tip_ready(Some(start), start));
        assert!(tab_tip_ready(
            Some(start),
            start + Duration::from_millis(400)
        ));
    }
    #[test]
    fn new_tab_highlight_lasts_until_the_deadline() {
        let start = Instant::now();
        assert!(!tab_highlight_active(None, start));
        assert!(tab_highlight_active(Some(start), start));
        assert!(tab_highlight_active(
            Some(start),
            start + Duration::from_millis(599)
        ));
        assert!(!tab_highlight_active(
            Some(start),
            start + Duration::from_millis(600)
        ));
        assert_eq!(added_tab_index(1, 0, 2, 1, None), Some(1));
        assert_eq!(added_tab_index(2, 0, 3, 0, None), Some(1));
        assert_eq!(added_tab_index(2, 0, 3, 0, Some(2)), Some(2));
        assert_eq!(added_tab_index(2, 1, 2, 1, None), None);
        assert_eq!(highlight_after_move(1, 1, 3), 3);
        assert_eq!(highlight_after_move(2, 0, 3), 1);
        assert_eq!(highlight_after_close(2, 1), Some(1));
        assert_eq!(highlight_after_close(1, 1), None);
    }
    #[test]
    fn tab_tip_shows_card_for_non_home_tabs() {
        assert!(should_show_tab_tip(false, false, 180., "folder"));
        assert!(should_show_tab_tip(true, false, 180., "folder"));
        assert!(should_show_tab_tip(false, true, 180., "folder"));
        assert!(should_show_tab_tip(
            false,
            false,
            80.,
            "very_long_folder_name"
        ));
    }
    #[test]
    fn drag_snaps_to_boundaries_and_cancels_outside() {
        let mut d = super::TabDrag {
            from: 1,
            start: 420.,
            moving: false,
            slot: None,
        };
        d.update(424., 10., 1100., 220., 3);
        assert!(!d.moving);
        d.update(240., 10., 1100., 220., 3);
        assert_eq!(d.destination(), Some(0));
        d.update(730., 10., 1100., 220., 3);
        assert_eq!(d.destination(), Some(2));
        d.update(730., 48., 1100., 220., 3);
        assert_eq!(d.destination(), None);
        d.update(1050., 10., 1100., 220., 3);
        assert_eq!(d.destination(), None);
        let step = tab_step(1100., 220., 3);
        d.update(220. + step * 2., 10., 1100., 220., 3);
        assert_eq!(d.slot, Some(2));
    }
    #[test]
    fn tabs_shrink_and_keep_drag_space() {
        for w in [360., 640., 1080.] {
            for n in [1, 3, 15] {
                let split = split_width(w, 200.);
                let margin = tab_margin(w, split, n);
                let tw = tab_width(w, split, n);
                assert!(split >= 152. && tw > 0. && tw <= 180.);
                assert!(split + (tw + margin) * n as f32 + TAB_NEW + CONTROLS + DRAG <= w + 0.01);
            }
        }
        assert_eq!(split_width(900., 280.), 280.);
    }
    #[test]
    fn close_slot_covers_button_and_the_right_inset() {
        assert_eq!(super::tab_close_slot(false), 25.);
        assert_eq!(super::tab_close_slot(true), 17.);
    }
    #[test]
    fn destination_returns_none_when_dragging_onto_self() {
        let d = super::TabDrag {
            from: 1,
            start: 420.,
            moving: true,
            slot: Some(1),
        };
        assert_eq!(d.destination(), None);
        let d2 = super::TabDrag {
            from: 1,
            start: 420.,
            moving: true,
            slot: Some(2),
        };
        assert_eq!(d2.destination(), None);
    }

    #[test]
    fn visual_tab_order_shifts_dragged_tab_live() {
        let moving_right = TabDrag {
            from: 1,
            start: 0.,
            moving: true,
            slot: Some(4),
        };
        assert_eq!(visual_tab_order(4, Some(&moving_right)), vec![0, 2, 3, 1]);

        let moving_left = TabDrag {
            from: 3,
            start: 0.,
            moving: true,
            slot: Some(1),
        };
        assert_eq!(visual_tab_order(4, Some(&moving_left)), vec![0, 3, 1, 2]);

        let idle = TabDrag {
            from: 1,
            start: 0.,
            moving: false,
            slot: Some(3),
        };
        assert_eq!(visual_tab_order(4, Some(&idle)), vec![0, 1, 2, 3]);
    }
}
