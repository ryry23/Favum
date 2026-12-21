use super::super::*;

pub(crate) struct Sidebar {
    pub(super) width: f32,
    pub(super) resizing: bool,
}

impl Sidebar {
    pub(crate) fn width(&self) -> f32 {
        self.width
    }
    pub(crate) fn is_resizing(&self) -> bool {
        self.resizing
    }
    pub(crate) fn start_resizing(&mut self) {
        self.resizing = true;
    }
    pub(crate) fn stop_resizing(&mut self) {
        self.resizing = false;
    }
    pub(crate) fn drag_width(&mut self, x: f32, still_resizing: bool) -> bool {
        self.resizing = still_resizing;
        if still_resizing {
            self.width = x;
        }
        still_resizing
    }
}

impl Default for Sidebar {
    fn default() -> Self {
        Self {
            width: 220.,
            resizing: false,
        }
    }
}

impl EventEmitter<ViewerCommand> for Sidebar {}

pub(super) struct FullPathTip(pub(super) String);

impl Render for FullPathTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .rounded(px(4.))
            .bg(rgb(theme::BG_TOOLTIP))
            .border_1()
            .border_color(rgb(theme::BORDER_TOOLTIP))
            .text_size(px(12.))
            .text_color(rgb(theme::TEXT_PRIMARY))
            .child(self.0.clone())
    }
}
