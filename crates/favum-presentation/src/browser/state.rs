use super::super::*;

pub(crate) struct Browser {
    pub(super) columns: usize,
    pub(super) reveal: bool,
    pub(super) tree_offset: f32,
    pub(super) reveal_tree: bool,
    pub(super) offset: f32,
    pub(super) list_width: f32,
    pub(super) thumbnail_wheel: f32,
    pub(super) generation: Option<u64>,
    pub(super) scroll_active: bool,
    pub(super) scroll_token: u64,
    pub(super) suppress_second_click: bool,
}
impl Browser {
    pub(crate) fn columns(&self) -> usize {
        self.columns
    }
    pub(crate) fn scroll_active(&self) -> bool {
        self.scroll_active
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
    pub(crate) fn scroll_tree(&mut self, delta: f32) {
        self.tree_offset -= delta;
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
    pub(crate) fn should_open_tile_click(&mut self, click_count: usize) -> bool {
        if click_count <= 1 {
            self.suppress_second_click = false;
            return true;
        }
        if self.suppress_second_click {
            self.suppress_second_click = false;
            return false;
        }
        true
    }
}
impl Default for Browser {
    fn default() -> Self {
        Self {
            columns: 1,
            reveal: false,
            tree_offset: 0.,
            reveal_tree: false,
            offset: 0.,
            list_width: 0.,
            thumbnail_wheel: 0.,
            generation: None,
            scroll_active: false,
            scroll_token: 0,
            suppress_second_click: false,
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
    let message = if let Some(error) = error {
        div()
            .text_sm()
            .text_color(rgb(theme::text_warm()))
            .child(error)
    } else {
        div()
            .text_sm()
            .text_color(rgb(theme::text_muted()))
            .child("空のフォルダ")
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
    use super::{Browser, visible};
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
    #[test]
    fn suppresses_only_one_rapid_click_after_folder_change() {
        let mut b = Browser::default();
        assert!(b.should_open_tile_click(1));
        b.suppress_second_click = true;
        assert!(!b.should_open_tile_click(2));
        assert!(b.should_open_tile_click(3));
        b.suppress_second_click = true;
        assert!(b.should_open_tile_click(1));
        assert!(b.should_open_tile_click(2));
    }
}
