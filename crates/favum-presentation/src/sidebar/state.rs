use super::super::*;

pub(crate) const MIN_WIDTH: f32 = 152.;
pub(crate) const MAX_AUTO_FIT_WIDTH: f32 = 360.;
pub(crate) const MAX_AUTO_FIT_RATIO: f32 = 0.30;

pub(crate) fn auto_fit_max_width(window_width: f32) -> f32 {
    (window_width * MAX_AUTO_FIT_RATIO).clamp(MIN_WIDTH, MAX_AUTO_FIT_WIDTH)
}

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
            self.width = x.max(MIN_WIDTH);
        }
        still_resizing
    }
    pub(crate) fn set_auto_fit_width(&mut self, desired: f32, window_width: f32) -> bool {
        let next = desired.clamp(MIN_WIDTH, auto_fit_max_width(window_width));
        if (self.width - next).abs() < 0.5 {
            return false;
        }
        self.width = next;
        true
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
        crate::ui::tooltip().px_2().py_1().child(self.0.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_AUTO_FIT_WIDTH, MIN_WIDTH, Sidebar};

    #[test]
    fn auto_fit_clamps_to_min_and_window_ratio() {
        let mut s = Sidebar::default();
        assert!(s.set_auto_fit_width(80., 1280.));
        assert_eq!(s.width(), MIN_WIDTH);

        assert!(s.set_auto_fit_width(500., 1000.));
        assert_eq!(s.width(), 300.);

        assert!(s.set_auto_fit_width(500., 1600.));
        assert_eq!(s.width(), MAX_AUTO_FIT_WIDTH);
    }

    #[test]
    fn auto_fit_uses_min_width_on_tiny_window() {
        let mut s = Sidebar::default();
        assert!(s.set_auto_fit_width(400., 400.));
        assert_eq!(s.width(), MIN_WIDTH);
    }
}
