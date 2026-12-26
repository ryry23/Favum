use super::super::*;

pub(crate) const MIN_WIDTH: f32 = 152.;
pub(crate) const MAX_AUTO_FIT_WIDTH: f32 = 360.;
pub(crate) const MAX_AUTO_FIT_RATIO: f32 = 0.30;
const DRAG_THRESHOLD: f32 = 5.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RootDrag {
    pub(crate) from: usize,
    pub(crate) start_y: f32,
    pub(crate) moving: bool,
    pub(crate) slot: Option<usize>,
}

impl RootDrag {
    pub(crate) fn update(&mut self, y: f32, list_top: f32, row_height: f32, count: usize) {
        self.moving |= (y - self.start_y).abs() >= DRAG_THRESHOLD;
        self.slot = if self.moving && row_height > 0. && count > 0 {
            Some((((y - list_top) / row_height).round() as isize).clamp(0, count as isize) as usize)
        } else {
            None
        };
    }

    pub(crate) fn destination(&self) -> Option<usize> {
        let slot = self.slot?;
        let target = slot - usize::from(slot > self.from);
        (target != self.from).then_some(target)
    }
}

pub(crate) fn auto_fit_max_width(window_width: f32) -> f32 {
    (window_width * MAX_AUTO_FIT_RATIO).clamp(MIN_WIDTH, MAX_AUTO_FIT_WIDTH)
}

pub(crate) struct Sidebar {
    pub(super) width: f32,
    pub(super) resizing: bool,
    pub(super) root_drag: Option<RootDrag>,
    suppress_click: bool,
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
    pub(crate) fn begin_root_drag(&mut self, from: usize, start_y: f32) {
        self.suppress_click = false;
        self.root_drag = Some(RootDrag {
            from,
            start_y,
            moving: false,
            slot: None,
        });
    }
    pub(crate) fn is_dragging_root(&self) -> bool {
        self.root_drag.is_some()
    }
    #[cfg(test)]
    pub(crate) fn root_drag_active(&self) -> bool {
        self.root_drag.is_some_and(|d| d.moving)
    }
    pub(crate) fn root_drag(&self) -> Option<RootDrag> {
        self.root_drag
    }
    pub(crate) fn update_root_drag(
        &mut self,
        y: f32,
        list_top: f32,
        row_height: f32,
        count: usize,
    ) -> bool {
        let Some(drag) = self.root_drag.as_mut() else {
            return false;
        };
        let prev = *drag;
        drag.update(y, list_top, row_height, count);
        *drag != prev
    }
    pub(crate) fn finish_root_drag(&mut self) -> Option<Option<ViewerCommand>> {
        let drag = self.root_drag.take()?;
        if drag.moving {
            self.suppress_click = true;
        }
        Some(
            drag.destination()
                .map(|to| ViewerCommand::MoveLibrary(drag.from, to)),
        )
    }
    pub(crate) fn cancel_root_drag(&mut self) -> bool {
        let cancelled = self.root_drag.take();
        if cancelled.is_some_and(|d| d.moving) {
            self.suppress_click = true;
        }
        cancelled.is_some()
    }
    pub(crate) fn take_suppress_click(&mut self) -> bool {
        std::mem::take(&mut self.suppress_click)
    }
}

impl Default for Sidebar {
    fn default() -> Self {
        Self {
            width: 220.,
            resizing: false,
            root_drag: None,
            suppress_click: false,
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

    #[test]
    fn root_drag_computes_destination_and_suppresses_click_after_move() {
        let mut s = Sidebar::default();
        s.begin_root_drag(0, 100.);
        // Below drag threshold: click should not be suppressed.
        assert!(!s.update_root_drag(103., 64., 28., 3));
        assert!(!s.root_drag_active());
        assert_eq!(s.finish_root_drag(), Some(None));
        assert!(!s.take_suppress_click());

        // Dragging root 0 down past row 2 emits MoveLibrary(0, 2) and suppresses click.
        s.begin_root_drag(0, 78.);
        assert!(s.update_root_drag(148., 64., 28., 3));
        assert!(s.root_drag_active());
        assert_eq!(
            s.finish_root_drag(),
            Some(Some(super::ViewerCommand::MoveLibrary(0, 2)))
        );
        assert!(s.take_suppress_click());
        assert!(!s.take_suppress_click());
    }
}
