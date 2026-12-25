use super::super::*;

pub(super) const CARD_GAP: f32 = favum_application::settings::THUMBNAIL_GAP as f32;
pub(super) const MAX_CONTENT_W: f32 = 1200.;
pub(super) const SIDE_PAD: f32 = 32.;
pub(super) const DRAG_THRESHOLD: f32 = 5.;

#[derive(Clone, Debug)]
pub(super) struct BookmarkDrag {
    pub is_bookmark: bool,
    pub from: usize,
    pub start_x: f32,
    pub start_y: f32,
    pub moving: bool,
    pub target: Option<usize>,
    pub grid_left: f32,
    pub grid_top: f32,
    pub cols: usize,
    pub count: usize,
    pub card_edge: f32,
}

impl BookmarkDrag {
    pub(super) fn slot_at(&self, x: f32, y: f32) -> Option<usize> {
        if self.count == 0 || self.cols == 0 {
            return None;
        }
        let step = self.card_edge + CARD_GAP;
        let rel_x = (x - self.grid_left).max(0.);
        let rel_y = (y - self.grid_top).max(0.);
        let col = ((rel_x / step).floor() as usize).min(self.cols - 1);
        let row = (rel_y / step).floor() as usize;
        let idx = row * self.cols + col;
        Some(idx.min(self.count - 1))
    }

    pub(super) fn update(&mut self, x: f32, y: f32) -> bool {
        let dx = x - self.start_x;
        let dy = y - self.start_y;
        if !self.moving && dx * dx + dy * dy >= DRAG_THRESHOLD * DRAG_THRESHOLD {
            self.moving = true;
        }
        if self.moving {
            let next = self.slot_at(x, y);
            let changed = self.target != next;
            self.target = next;
            return changed;
        }
        false
    }
}

pub(crate) struct HomeLayout {
    pub max_scroll: f32,
    pub bookmark_cols: usize,
    pub bookmark_count: usize,
    pub library_cols: usize,
    pub library_count: usize,
    pub card_edge: f32,
    pub content_left: f32,
    pub top_pad: f32,
    pub library_top: f32,
    pub heading_h: f32,
}

#[derive(Default)]
pub(crate) struct HomeState {
    pub offset: f32,
    pub max_scroll: f32,
    pub(super) drag: Option<BookmarkDrag>,
    pub suppressed_click: bool,
    pub bookmark_grid_origin: (f32, f32),
    pub bookmark_cols: usize,
    pub bookmark_count: usize,
    pub library_grid_origin: (f32, f32),
    pub library_cols: usize,
    pub library_count: usize,
    pub card_edge: f32,
}

impl HomeState {
    pub fn scroll(&mut self, delta: f32) -> bool {
        let next = (self.offset - delta).clamp(0., self.max_scroll.max(0.));
        let changed = (next - self.offset).abs() > f32::EPSILON;
        self.offset = next;
        changed
    }

    pub fn clamp(&mut self) {
        self.offset = self.offset.clamp(0., self.max_scroll.max(0.));
    }

    pub fn update_layout(&mut self, next: HomeLayout) -> f32 {
        self.max_scroll = next.max_scroll;
        self.clamp();
        self.bookmark_cols = next.bookmark_cols;
        self.bookmark_count = next.bookmark_count;
        self.library_cols = next.library_cols;
        self.library_count = next.library_count;
        self.card_edge = next.card_edge;
        self.bookmark_grid_origin = (
            next.content_left,
            title_bar::HEIGHT + next.top_pad + next.heading_h - self.offset,
        );
        self.library_grid_origin = (
            next.content_left,
            title_bar::HEIGHT + next.library_top + next.heading_h - self.offset,
        );
        self.offset
    }

    pub fn begin_drag(&mut self, is_bookmark: bool, index: usize, x: f32, y: f32) {
        self.suppressed_click = false;
        let (grid_origin, cols, count) = if is_bookmark {
            (
                self.bookmark_grid_origin,
                self.bookmark_cols,
                self.bookmark_count,
            )
        } else {
            (
                self.library_grid_origin,
                self.library_cols,
                self.library_count,
            )
        };
        self.drag = Some(BookmarkDrag {
            is_bookmark,
            from: index,
            start_x: x,
            start_y: y,
            moving: false,
            target: None,
            grid_left: grid_origin.0,
            grid_top: grid_origin.1,
            cols,
            count,
            card_edge: if self.card_edge > 0. {
                self.card_edge
            } else {
                favum_application::settings::THUMBNAIL_EDGE as f32
            },
        });
    }

    #[cfg(test)]
    pub fn begin_bookmark_drag(&mut self, index: usize, x: f32, y: f32) {
        self.begin_drag(true, index, x, y);
    }

    pub fn handle_mouse_move(&mut self, x: f32, y: f32) -> bool {
        if let Some(drag) = &mut self.drag {
            return drag.update(x, y);
        }
        false
    }

    pub fn cancel_drag(&mut self) -> bool {
        self.drag.take().is_some()
    }

    pub fn handle_mouse_up(&mut self) -> Option<(bool, usize, usize)> {
        let drag = self.drag.take()?;
        if drag.moving {
            self.suppressed_click = true;
            if let Some(to) = drag.target
                && to != drag.from
            {
                return Some((drag.is_bookmark, drag.from, to));
            }
        }
        None
    }

    pub fn take_suppressed_click(&mut self) -> bool {
        std::mem::take(&mut self.suppressed_click)
    }
}

pub(super) const SECTION_HEADING_H: f32 = 32.;

pub(super) fn section_heading(title: &'static str) -> Div {
    div()
        .h(px(SECTION_HEADING_H))
        .flex()
        .items_start()
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(theme::text_home_heading()))
        .child(title)
}

#[cfg(test)]
mod tests {
    use super::HomeState;

    #[::core::prelude::v1::test]
    fn bookmark_drag_reorders_after_threshold() {
        let mut h = HomeState {
            bookmark_grid_origin: (100., 80.),
            bookmark_cols: 3,
            bookmark_count: 5,
            card_edge: 224.,
            ..Default::default()
        };
        h.begin_bookmark_drag(0, 150., 120.);
        assert!(!h.handle_mouse_move(152., 121.));
        assert_eq!(h.handle_mouse_up(), None);
        assert!(!h.take_suppressed_click());

        h.begin_bookmark_drag(0, 150., 120.);
        assert!(h.handle_mouse_move(360., 120.));
        assert_eq!(h.handle_mouse_up(), Some((true, 0, 1)));
        assert!(h.take_suppressed_click());
    }

    #[::core::prelude::v1::test]
    fn bookmark_drag_cancel_clears_active_drag() {
        let mut h = HomeState::default();
        assert!(!h.cancel_drag());
        h.begin_bookmark_drag(0, 10., 10.);
        assert!(h.cancel_drag());
        assert!(!h.cancel_drag());
        assert_eq!(h.handle_mouse_up(), None);
    }
}
