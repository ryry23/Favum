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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HomeMove {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
}

pub(crate) struct HomeLayout {
    pub max_scroll: f32,
    pub view_height: f32,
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
    pub view_height: f32,
    pub selection: Option<usize>,
    pub(super) drag: Option<BookmarkDrag>,
    pub suppressed_click: bool,
    pub bookmark_grid_origin: (f32, f32),
    pub bookmark_grid_top: f32,
    pub bookmark_cols: usize,
    pub bookmark_count: usize,
    pub library_grid_origin: (f32, f32),
    pub library_grid_top: f32,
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

    pub fn total_items(&self) -> usize {
        self.bookmark_count + self.library_count
    }

    pub fn clamp_selection(&mut self) {
        let total = self.total_items();
        if total == 0 {
            self.selection = None;
        } else if let Some(sel) = self.selection {
            self.selection = Some(sel.min(total - 1));
        }
    }

    pub fn is_selected(&self, is_bookmark: bool, index: usize) -> bool {
        self.selected_target() == Some((is_bookmark, index))
    }

    pub fn selected_target(&self) -> Option<(bool, usize)> {
        let sel = self.selection?;
        if sel < self.bookmark_count {
            Some((true, sel))
        } else if sel < self.total_items() {
            Some((false, sel - self.bookmark_count))
        } else {
            None
        }
    }

    pub fn default_or_selected_target(&self) -> Option<(bool, usize)> {
        self.selected_target().or({
            if self.bookmark_count > 0 {
                Some((true, 0))
            } else if self.library_count > 0 {
                Some((false, 0))
            } else {
                None
            }
        })
    }

    fn grid_coords(&self, flat_index: usize) -> Option<(bool, usize, usize, usize)> {
        if flat_index < self.bookmark_count {
            let cols = self.bookmark_cols.max(1);
            Some((true, flat_index, flat_index / cols, flat_index % cols))
        } else if flat_index < self.total_items() {
            let local = flat_index - self.bookmark_count;
            let cols = self.library_cols.max(1);
            Some((false, local, local / cols, local % cols))
        } else {
            None
        }
    }

    fn step_row(&self, cur: usize, delta_rows: isize) -> usize {
        let total = self.total_items();
        if total == 0 {
            return 0;
        }
        let bm_cols = self.bookmark_cols.max(1);
        let lib_cols = self.library_cols.max(1);
        let bm_rows = if self.bookmark_count == 0 {
            0
        } else {
            self.bookmark_count.div_ceil(bm_cols)
        };
        let lib_rows = if self.library_count == 0 {
            0
        } else {
            self.library_count.div_ceil(lib_cols)
        };
        let total_rows = bm_rows + lib_rows;
        if total_rows == 0 {
            return 0;
        }
        let Some((is_bm, _, local_row, col)) = self.grid_coords(cur) else {
            return 0;
        };
        let global_row = if is_bm {
            local_row
        } else {
            bm_rows + local_row
        };
        let next_global_row = global_row
            .saturating_add_signed(delta_rows)
            .min(total_rows - 1);
        if next_global_row < bm_rows {
            let row_start = next_global_row * bm_cols;
            let row_len = (self.bookmark_count - row_start).min(bm_cols);
            row_start + col.min(row_len - 1)
        } else {
            let lib_row = next_global_row - bm_rows;
            let row_start = lib_row * lib_cols;
            let row_len = (self.library_count - row_start).min(lib_cols);
            self.bookmark_count + row_start + col.min(row_len - 1)
        }
    }

    fn reveal_selection(&mut self) {
        let Some(sel) = self.selection else {
            return;
        };
        let Some((is_bm, _, row, _)) = self.grid_coords(sel) else {
            return;
        };
        let edge = if self.card_edge > 0. {
            self.card_edge
        } else {
            favum_application::settings::THUMBNAIL_EDGE as f32
        };
        let pitch = edge + CARD_GAP;
        let top = if is_bm {
            self.bookmark_grid_top
        } else {
            self.library_grid_top
        } + row as f32 * pitch;
        let bottom = top + edge;
        if self.view_height > 0. {
            if top < self.offset {
                self.offset = top;
            } else if bottom > self.offset + self.view_height {
                self.offset = bottom - self.view_height;
            }
        }
        self.clamp();
    }

    pub fn move_selection(&mut self, dir: HomeMove) -> bool {
        let total = self.total_items();
        if total == 0 {
            let changed = self.selection.take().is_some();
            return changed;
        }
        let pitch = (if self.card_edge > 0. {
            self.card_edge
        } else {
            favum_application::settings::THUMBNAIL_EDGE as f32
        } + CARD_GAP)
            .max(1.);
        let page_rows = (self.view_height / pitch).floor().max(1.) as isize;
        let prev = self.selection;
        let next = match (prev, dir) {
            (None, HomeMove::End) => total - 1,
            (None, _) => 0,
            (Some(cur), HomeMove::Left) => cur.saturating_sub(1),
            (Some(cur), HomeMove::Right) => (cur + 1).min(total - 1),
            (Some(cur), HomeMove::Up) => self.step_row(cur, -1),
            (Some(cur), HomeMove::Down) => self.step_row(cur, 1),
            (Some(_), HomeMove::Home) => 0,
            (Some(_), HomeMove::End) => total - 1,
            (Some(cur), HomeMove::PageUp) => self.step_row(cur, -page_rows),
            (Some(cur), HomeMove::PageDown) => self.step_row(cur, page_rows),
        };
        self.selection = Some(next);
        let prev_offset = self.offset;
        self.reveal_selection();
        prev != self.selection || (prev_offset - self.offset).abs() > f32::EPSILON
    }

    pub fn update_layout(&mut self, next: HomeLayout) -> f32 {
        self.max_scroll = next.max_scroll;
        self.view_height = next.view_height;
        self.clamp();
        self.bookmark_cols = next.bookmark_cols;
        self.bookmark_count = next.bookmark_count;
        self.library_cols = next.library_cols;
        self.library_count = next.library_count;
        self.card_edge = next.card_edge;
        self.bookmark_grid_top = next.top_pad + next.heading_h;
        self.library_grid_top = next.library_top + next.heading_h;
        self.clamp_selection();
        self.bookmark_grid_origin = (
            next.content_left,
            title_bar::HEIGHT + self.bookmark_grid_top - self.offset,
        );
        self.library_grid_origin = (
            next.content_left,
            title_bar::HEIGHT + self.library_grid_top - self.offset,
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
                let base = if drag.is_bookmark {
                    0
                } else {
                    self.bookmark_count
                };
                self.selection = Some(base + to);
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

    #[::core::prelude::v1::test]
    fn keyboard_navigation_crosses_sections_and_scrolls() {
        use super::HomeMove;
        let mut h = HomeState {
            bookmark_cols: 3,
            bookmark_count: 4, // rows: [0,1,2], [3]
            library_cols: 3,
            library_count: 5, // rows: [4,5,6], [7,8]
            card_edge: 100.,
            view_height: 150.,
            bookmark_grid_top: 0.,
            library_grid_top: 250.,
            max_scroll: 400.,
            ..Default::default()
        };
        assert_eq!(h.default_or_selected_target(), Some((true, 0)));
        assert!(h.move_selection(HomeMove::Right));
        assert_eq!(h.selection, Some(0));
        h.move_selection(HomeMove::Right);
        h.move_selection(HomeMove::Right);
        assert_eq!(h.selection, Some(2));
        // Down from row 0 col 2 into shorter row 1 (only col 0 exists -> index 3)
        h.move_selection(HomeMove::Down);
        assert_eq!(h.selection, Some(3));
        // Down from bookmark row 1 col 0 into library row 0 col 0 (index 4)
        h.move_selection(HomeMove::Down);
        assert_eq!(h.selection, Some(4));
        assert_eq!(h.selected_target(), Some((false, 0)));
        assert!(h.offset > 0.);
        // End jumps to last item (index 8)
        h.move_selection(HomeMove::End);
        assert_eq!(h.selection, Some(8));
        // Home jumps back to 0 and scrolls to top
        h.move_selection(HomeMove::Home);
        assert_eq!(h.selection, Some(0));
        assert_eq!(h.offset, 0.);
    }
}
