use eframe::egui::MouseWheelUnit;

/// Collapse touchpad bursts; never queue navigation for a later frame.
#[derive(Default)]
pub struct WheelNavigation {
    accumulated: f32,
    last_input: Option<f64>,
    last_step: Option<f64>,
}

impl WheelNavigation {
    pub fn step(&mut self, unit: MouseWheelUnit, y: f32, now: f64) -> isize {
        if y == 0.0 {
            return 0;
        }
        if self.last_input.is_none_or(|t| now - t > 0.25) || self.accumulated.signum() != y.signum()
        {
            self.accumulated = 0.0;
        }
        self.last_input = Some(now);
        if self.last_step.is_some_and(|t| now - t < 0.18) {
            self.accumulated = 0.0;
            return 0;
        }
        let ready = match unit {
            MouseWheelUnit::Point => {
                self.accumulated += y;
                self.accumulated.abs() >= 40.0
            }
            MouseWheelUnit::Line | MouseWheelUnit::Page => true,
        };
        if !ready {
            return 0;
        }
        self.accumulated = 0.0;
        self.last_step = Some(now);
        // egui scroll delta is content motion: scrolling down produces negative Y.
        if y < 0.0 { 1 } else { -1 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wheel_direction_and_bursts() {
        let mut wheel = WheelNavigation::default();
        assert_eq!(wheel.step(MouseWheelUnit::Line, -3.0, 0.0), 1);
        assert_eq!(wheel.step(MouseWheelUnit::Line, -30.0, 0.05), 0);
        assert_eq!(wheel.step(MouseWheelUnit::Line, 3.0, 0.3), -1);
    }
    #[test]
    fn touchpad_accumulates_without_stale_or_reversed_motion() {
        let mut wheel = WheelNavigation::default();
        assert_eq!(wheel.step(MouseWheelUnit::Point, -20.0, 0.0), 0);
        assert_eq!(wheel.step(MouseWheelUnit::Point, -20.0, 0.1), 1);
        assert_eq!(wheel.step(MouseWheelUnit::Point, -500.0, 0.12), 0);
        assert_eq!(wheel.step(MouseWheelUnit::Point, -20.0, 0.5), 0);
        assert_eq!(wheel.step(MouseWheelUnit::Point, 20.0, 0.6), 0);
        assert_eq!(wheel.step(MouseWheelUnit::Point, 20.0, 0.7), -1);
        assert_eq!(wheel.step(MouseWheelUnit::Point, -20.0, 1.0), 0);
        assert_eq!(wheel.step(MouseWheelUnit::Point, -20.0, 1.4), 0);
    }
}
