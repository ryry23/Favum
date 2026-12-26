use super::super::*;

pub(super) const SCROLLBAR_WIDTH: f32 = 8.;
pub(super) const SCROLLBAR_MARGIN: f32 = 2.;
pub(super) const SCROLLBAR_MIN_THUMB: f32 = 28.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScrollbarMetrics {
    pub(crate) track_y: f32,
    pub(crate) track_h: f32,
    pub(crate) thumb_y: f32,
    pub(crate) thumb_h: f32,
    pub(crate) max_offset: f32,
}

impl ScrollbarMetrics {
    pub(crate) fn compute(
        total_height: f32,
        view_height: f32,
        offset: f32,
        track_y: f32,
    ) -> Option<Self> {
        if view_height <= 0. || total_height <= view_height {
            return None;
        }
        let max_offset = (total_height - view_height).max(0.);
        let clamped_offset = offset.clamp(0., max_offset);
        let track_h = (view_height - SCROLLBAR_MARGIN * 2.).max(0.);
        if track_h <= 0. {
            return None;
        }
        let raw_thumb = track_h * (view_height / total_height);
        let thumb_h = raw_thumb.clamp(SCROLLBAR_MIN_THUMB.min(track_h), track_h);
        let travel = (track_h - thumb_h).max(0.);
        let thumb_y = track_y
            + SCROLLBAR_MARGIN
            + if max_offset > 0. {
                (clamped_offset / max_offset) * travel
            } else {
                0.
            };
        Some(Self {
            track_y: track_y + SCROLLBAR_MARGIN,
            track_h,
            thumb_y,
            thumb_h,
            max_offset,
        })
    }

    pub(crate) fn offset_for_thumb_top(self, thumb_top: f32) -> f32 {
        let travel = (self.track_h - self.thumb_h).max(0.);
        if travel <= 0. {
            return 0.;
        }
        let ratio = ((thumb_top - self.track_y) / travel).clamp(0., 1.);
        ratio * self.max_offset
    }

    pub(crate) fn offset_for_track_y(self, pointer_y: f32) -> f32 {
        self.offset_for_thumb_top(pointer_y - self.thumb_h / 2.)
    }
}

pub(crate) const MIN_COL_WIDTH: f32 = 56.;
pub(crate) const MAX_COL_WIDTH: f32 = 260.;

const EXTRA_COL_RATIO: f32 = 1. / 9.;
const SIZE_COL_RATIO: f32 = 1. / 9.;
const DATE_COL_RATIO: f32 = 1. / 9.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ListColWidths {
    pub(crate) extra: f32,
    pub(crate) size: f32,
    pub(crate) date: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ListColOverrides {
    extra: Option<f32>,
    size: Option<f32>,
}

impl ListColOverrides {
    /// Resolve right-side column widths from the pane's content width using
    /// the default 6 : 1 : 1 : 1 split (Name / Extra / Size / Date),
    /// keeping any user-dragged overrides.
    pub(crate) fn resolve(self, content_width: f32) -> ListColWidths {
        let content_width = content_width.max(0.);
        let extra = self
            .extra
            .unwrap_or((content_width * EXTRA_COL_RATIO).clamp(80., MAX_COL_WIDTH));
        let size = self
            .size
            .unwrap_or((content_width * SIZE_COL_RATIO).clamp(72., MAX_COL_WIDTH));
        let date = (content_width * DATE_COL_RATIO).clamp(96., MAX_COL_WIDTH);
        ListColWidths { extra, size, date }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ListColKind {
    Extra,
    Size,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ColDrag {
    kind: ListColKind,
    start_x: f32,
    start_width: f32,
}

pub(crate) struct Browser {
    columns: usize,
    page_rows: usize,
    reveal: bool,
    tree_offset: f32,
    reveal_tree: bool,
    offset: f32,
    list_width: f32,
    thumbnail_wheel: f32,
    generation: Option<u64>,
    scroll_active: bool,
    scroll_token: u64,
    hovered: Option<usize>,
    scrollbar: Option<ScrollbarMetrics>,
    scrollbar_drag: Option<f32>,
    col_widths: ListColOverrides,
    col_drag: Option<ColDrag>,
}
impl Browser {
    pub(crate) fn columns(&self) -> usize {
        self.columns
    }
    pub(crate) fn page_rows(&self) -> usize {
        self.page_rows
    }
    pub(crate) fn offset(&self) -> f32 {
        self.offset
    }
    pub(crate) fn scroll_offset(&mut self, delta: f32) -> f32 {
        let prev = self.offset;
        self.offset -= delta;
        prev
    }
    pub(crate) fn generation(&self) -> u64 {
        self.generation.unwrap_or(0)
    }
    pub(crate) fn scroll_active(&self) -> bool {
        self.scroll_active
    }
    pub(crate) fn is_hovered(&self, index: usize) -> bool {
        self.hovered == Some(index)
    }
    pub(crate) fn set_hovered(&mut self, index: usize, over: bool) -> bool {
        let next = if over {
            Some(index)
        } else if self.hovered == Some(index) {
            None
        } else {
            return false;
        };
        if self.hovered == next {
            false
        } else {
            self.hovered = next;
            true
        }
    }
    pub(crate) fn sync_generation(&mut self, generation: u64, restore_offset: f32, reveal: bool) {
        if self.generation != Some(generation) {
            self.generation = Some(generation);
            (self.offset, self.reveal) = (restore_offset, reveal);
            self.reveal_tree = true;
            self.scroll_active = false;
            self.scroll_token = self.scroll_token.wrapping_add(1);
            self.hovered = None;
            self.scrollbar = None;
            self.scrollbar_drag = None;
        }
    }
    pub(crate) fn update_scrollbar(
        &mut self,
        total_height: f32,
        view_height: f32,
        track_y: f32,
    ) -> Option<ScrollbarMetrics> {
        let metrics = ScrollbarMetrics::compute(total_height, view_height, self.offset, track_y);
        self.scrollbar = metrics;
        if metrics.is_none() {
            self.scrollbar_drag = None;
        }
        metrics
    }
    pub(crate) fn is_dragging_scrollbar(&self) -> bool {
        self.scrollbar_drag.is_some()
    }
    pub(crate) fn start_scrollbar_drag(&mut self, pointer_y: f32, on_thumb: bool) -> bool {
        let Some(metrics) = self.scrollbar else {
            return false;
        };
        if on_thumb {
            self.scrollbar_drag = Some(pointer_y - metrics.thumb_y);
            true
        } else {
            self.offset = metrics.offset_for_track_y(pointer_y);
            self.scrollbar_drag = Some(metrics.thumb_h / 2.);
            true
        }
    }
    pub(crate) fn drag_scrollbar(&mut self, pointer_y: f32) -> bool {
        let (Some(metrics), Some(grab_offset)) = (self.scrollbar, self.scrollbar_drag) else {
            return false;
        };
        let next = metrics.offset_for_thumb_top(pointer_y - grab_offset);
        if (next - self.offset).abs() < 0.01 {
            return false;
        }
        self.offset = next;
        true
    }
    pub(crate) fn stop_scrollbar_drag(&mut self) -> bool {
        self.scrollbar_drag.take().is_some()
    }
    pub(crate) fn begin_scroll(&mut self) -> u64 {
        self.scroll_active = true;
        self.scroll_token = self.scroll_token.wrapping_add(1);
        self.scroll_token
    }
    pub(crate) fn settle_scroll(&mut self, token: u64) -> bool {
        if self.scroll_token == token && self.scroll_active {
            self.scroll_active = false;
            true
        } else {
            false
        }
    }
    pub(crate) fn prepare_visible(
        &mut self,
        width: f32,
        height: f32,
        columns: usize,
        pitch: f32,
        count: usize,
        selected: Option<usize>,
    ) -> std::ops::Range<usize> {
        self.list_width = width;
        self.columns = columns;
        self.page_rows = (height / pitch.max(1.)).floor().max(1.) as usize;
        if self.reveal {
            self.reveal = false;
            let y = (selected.unwrap_or(0) / columns) as f32 * pitch;
            self.offset = self.offset.min(y).max(y + pitch - height);
        }
        visible(count, columns, height, pitch, &mut self.offset)
    }
    pub(crate) fn set_reveal(&mut self, reveal: bool) {
        self.reveal = reveal;
    }
    pub(crate) fn tree_offset(&self) -> f32 {
        self.tree_offset
    }
    pub(crate) fn set_tree_offset(&mut self, offset: f32) {
        self.tree_offset = offset;
    }
    pub(crate) fn reveal_tree(&self) -> bool {
        self.reveal_tree
    }
    pub(crate) fn set_reveal_tree(&mut self, reveal: bool) {
        self.reveal_tree = reveal;
    }
    pub(crate) fn scroll_tree(&mut self, delta: f32) -> bool {
        if delta.abs() <= f32::EPSILON {
            return false;
        }
        self.tree_offset -= delta;
        true
    }
    pub(crate) fn anchor_offset(&mut self, old_pitch: f32, new_pitch: f32) {
        self.offset = layout::anchored_offset(
            self.offset,
            self.columns,
            old_pitch,
            new_pitch,
            self.list_width,
        );
    }
    pub(crate) fn thumbnail_wheel_steps(&mut self, y: f32, precise: bool) -> i32 {
        layout::thumbnail_scroll_steps(&mut self.thumbnail_wheel, y, precise)
    }
    pub(crate) fn col_widths(&self, content_width: f32) -> ListColWidths {
        self.col_widths.resolve(content_width)
    }
    pub(crate) fn is_dragging_col(&self) -> bool {
        self.col_drag.is_some()
    }
    pub(crate) fn start_col_drag(&mut self, kind: ListColKind, x: f32, content_width: f32) {
        let resolved = self.col_widths.resolve(content_width);
        let start_width = match kind {
            ListColKind::Extra => resolved.extra,
            ListColKind::Size => resolved.size,
        };
        self.col_drag = Some(ColDrag {
            kind,
            start_x: x,
            start_width,
        });
    }
    pub(crate) fn drag_col(&mut self, x: f32) -> bool {
        let Some(drag) = self.col_drag else {
            return false;
        };
        // Right-aligned columns widen when dragged left and narrow when dragged right.
        let next = (drag.start_width - (x - drag.start_x)).clamp(MIN_COL_WIDTH, MAX_COL_WIDTH);
        match drag.kind {
            ListColKind::Extra => {
                if self
                    .col_widths
                    .extra
                    .is_some_and(|w| (w - next).abs() < 0.5)
                {
                    return false;
                }
                self.col_widths.extra = Some(next);
            }
            ListColKind::Size => {
                if self.col_widths.size.is_some_and(|w| (w - next).abs() < 0.5) {
                    return false;
                }
                self.col_widths.size = Some(next);
            }
        }
        true
    }
    pub(crate) fn stop_col_drag(&mut self) -> bool {
        self.col_drag.take().is_some()
    }
}
impl Default for Browser {
    fn default() -> Self {
        Self {
            columns: 1,
            page_rows: 1,
            reveal: false,
            tree_offset: 0.,
            reveal_tree: false,
            offset: 0.,
            list_width: 0.,
            thumbnail_wheel: 0.,
            generation: None,
            scroll_active: false,
            scroll_token: 0,
            hovered: None,
            scrollbar: None,
            scrollbar_drag: None,
            col_widths: ListColOverrides::default(),
            col_drag: None,
        }
    }
}
impl EventEmitter<ViewerCommand> for Browser {}

pub(super) fn visible(
    count: usize,
    columns: usize,
    height: f32,
    pitch: f32,
    offset: &mut f32,
) -> std::ops::Range<usize> {
    let pitch = pitch.max(1.);
    *offset = offset.clamp(
        0.,
        (count.div_ceil(columns) as f32 * pitch - height).max(0.),
    );
    ((*offset / pitch).floor() as usize * columns).min(count)
        ..(((height + *offset) / pitch).ceil() as usize * columns).min(count)
}

pub(super) struct GridLayout {
    pub(super) columns: usize,
    pub(super) pitch: f32,
    pub(super) drawn: f32,
    pub(super) request_edge: u32,
    pub(super) gutter: f32,
    pub(super) inset: f32,
    pub(super) offset: f32,
}

pub(super) fn empty_list_message(error: Option<String>) -> Div {
    let message = if error.is_some() {
        div()
            .text_sm()
            .text_color(rgb(theme::text_warm()))
            .child(super::super::text::FOLDER_OPEN_FAILED)
    } else {
        div()
            .text_sm()
            .text_color(rgb(theme::text_muted()))
            .child(super::super::text::EMPTY_FOLDER)
    };
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(message)
}

#[cfg(test)]
mod tests {
    use super::{ListColOverrides, SCROLLBAR_MIN_THUMB, ScrollbarMetrics, visible};
    #[test]
    fn list_col_overrides_resolve_to_6_1_1_1_ratio() {
        let cols = ListColOverrides::default().resolve(900.);
        assert!((cols.extra - 100.).abs() < 0.01);
        assert!((cols.size - 100.).abs() < 0.01);
        assert!((cols.date - 100.).abs() < 0.01);
        // Remaining space for Name is 900 - (100 + 100 + 100) = 600 (6/9).
        assert!((900. - cols.extra - cols.size - cols.date - 600.).abs() < 0.01);

        let custom = ListColOverrides {
            extra: Some(120.),
            size: Some(90.),
        }
        .resolve(900.);
        assert_eq!(custom.extra, 120.);
        assert_eq!(custom.size, 90.);
        assert!((custom.date - 100.).abs() < 0.01);
    }
    #[test]
    fn scrollbar_hidden_when_content_fits_and_clamps_thumb_and_drag() {
        assert_eq!(ScrollbarMetrics::compute(400., 400., 0., 36.), None);
        assert_eq!(ScrollbarMetrics::compute(200., 400., 0., 36.), None);
        assert_eq!(ScrollbarMetrics::compute(800., 0., 0., 36.), None);

        let top = ScrollbarMetrics::compute(1000., 500., 0., 40.).expect("visible scrollbar");
        assert_eq!(top.max_offset, 500.);
        assert_eq!(top.thumb_y, top.track_y);
        assert!((top.thumb_h - top.track_h * 0.5).abs() < 0.001);

        let bottom = ScrollbarMetrics::compute(1000., 500., 500., 40.).expect("visible scrollbar");
        assert!((bottom.thumb_y + bottom.thumb_h - (bottom.track_y + bottom.track_h)).abs() < 0.01);

        let tiny = ScrollbarMetrics::compute(100_000., 200., 0., 0.).expect("visible scrollbar");
        assert_eq!(tiny.thumb_h, SCROLLBAR_MIN_THUMB);
        assert_eq!(tiny.offset_for_thumb_top(-100.), 0.);
        assert_eq!(tiny.offset_for_thumb_top(10_000.), tiny.max_offset);
        assert_eq!(tiny.offset_for_track_y(-100.), 0.);
        assert_eq!(tiny.offset_for_track_y(10_000.), tiny.max_offset);

        let mid = tiny.offset_for_thumb_top(tiny.track_y + (tiny.track_h - tiny.thumb_h) / 2.);
        assert!((mid - tiny.max_offset / 2.).abs() < 1.);
    }
    #[test]
    fn visible_rows_include_partial_edges_and_clamp_after_resize() {
        let mut y = 170.;
        assert_eq!(visible(100, 4, 180., 172., &mut y), 0..12);
        y = 9999.;
        assert_eq!(visible(10, 4, 172., 172., &mut y), 8..10);
        assert_eq!(visible(10, 6, 400., 172., &mut y), 0..10);
        assert_eq!(y, 0.);
        y = 332.;
        assert_eq!(visible(10, 2, 332., 332., &mut y), 2..4);
    }
}
