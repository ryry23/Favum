const DRAG_THRESHOLD: f32 = 5.;
const INERTIA_DECAY: f32 = 0.88;
const INERTIA_MIN_VEL: f32 = 0.35;
pub(super) const INERTIA_STEP: std::time::Duration = std::time::Duration::from_millis(16);

#[derive(Default)]
pub(crate) struct StripState {
    pub offset: f32,
    pub max_scroll: f32,
    pub velocity: f32,
    pub drag_start_x: Option<f32>,
    pub drag_start_offset: f32,
    pub last_x: f32,
    pub dragging: bool,
    pub suppressed_click: bool,
    pub indicator_drag: Option<(f32, f32)>,
    pub inertia_active: bool,
}

impl StripState {
    pub fn clamp(&mut self) {
        self.offset = self.offset.clamp(0., self.max_scroll.max(0.));
    }

    pub fn begin_drag(&mut self, x: f32) {
        self.drag_start_x = Some(x);
        self.drag_start_offset = self.offset;
        self.last_x = x;
        self.velocity = 0.;
        self.dragging = false;
        self.suppressed_click = false;
        self.inertia_active = false;
    }

    pub fn move_drag(&mut self, x: f32) -> bool {
        if let Some((track_left, track_w)) = self.indicator_drag {
            if track_w > 0. && self.max_scroll > 0. {
                let ratio = ((x - track_left) / track_w).clamp(0., 1.);
                self.offset = ratio * self.max_scroll;
            }
            return true;
        }
        let Some(start) = self.drag_start_x else {
            return false;
        };
        if !self.dragging && (x - start).abs() >= DRAG_THRESHOLD {
            self.dragging = true;
            self.suppressed_click = true;
        }
        if self.dragging {
            let delta = x - self.last_x;
            self.last_x = x;
            self.velocity = self.velocity * 0.4 + (-delta) * 0.6;
            self.offset = (self.drag_start_offset - (x - start)).clamp(0., self.max_scroll.max(0.));
            return true;
        }
        false
    }

    pub fn end_drag(&mut self) -> bool {
        if self.indicator_drag.take().is_some() {
            return false;
        }
        let was_dragging = self.dragging;
        self.drag_start_x = None;
        self.dragging = false;
        if was_dragging && self.velocity.abs() > INERTIA_MIN_VEL && self.max_scroll > 0. {
            self.inertia_active = true;
            return true;
        }
        self.velocity = 0.;
        false
    }

    pub fn step_inertia(&mut self) -> bool {
        if !self.inertia_active {
            return false;
        }
        self.offset += self.velocity;
        if self.offset <= 0. || self.offset >= self.max_scroll {
            self.clamp();
            self.velocity = 0.;
            self.inertia_active = false;
            return false;
        }
        self.velocity *= INERTIA_DECAY;
        if self.velocity.abs() < INERTIA_MIN_VEL {
            self.velocity = 0.;
            self.inertia_active = false;
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::StripState;

    #[test]
    fn drag_respects_threshold_and_clamps_offset() {
        let mut s = StripState {
            max_scroll: 200.,
            ..Default::default()
        };
        s.begin_drag(100.);
        assert!(!s.move_drag(97.));
        assert!(!s.dragging);
        assert!(!s.suppressed_click);

        assert!(s.move_drag(90.));
        assert!(s.dragging);
        assert!(s.suppressed_click);
        assert_eq!(s.offset, 10.);

        assert!(s.move_drag(-200.));
        assert_eq!(s.offset, 200.);
    }

    #[test]
    fn inertia_decays_and_stops_at_bounds() {
        let mut s = StripState {
            max_scroll: 500.,
            ..Default::default()
        };
        s.begin_drag(200.);
        assert!(s.move_drag(150.));
        assert!(s.end_drag());
        assert!(s.inertia_active);
        let initial_vel = s.velocity;
        assert!(s.step_inertia());
        assert!(s.velocity.abs() < initial_vel.abs());

        s.offset = 499.;
        s.velocity = 50.;
        assert!(!s.step_inertia());
        assert_eq!(s.offset, 500.);
        assert!(!s.inertia_active);
        assert_eq!(s.velocity, 0.);
    }
}
