use super::super::*;

pub(crate) struct Browser {
    columns: usize,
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
}
impl Browser {
    pub(crate) fn columns(&self) -> usize {
        self.columns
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
        }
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
            hovered: None,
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
    use super::visible;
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
