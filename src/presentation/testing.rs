//! Deterministic egui frames: no OS window, GPU, filesystem, or screenshots.
use eframe::egui::{self, Event, FullOutput, Key, Modifiers, PointerButton, Pos2, Rect};

#[derive(Default)]
pub(super) struct HeadlessUi {
    pub ctx: egui::Context,
    pub time: f64,
    pub maximized: bool,
}
impl HeadlessUi {
    pub fn frame<R>(
        &mut self,
        events: Vec<Event>,
        mut draw: impl FnMut(&egui::Context) -> R,
    ) -> (R, FullOutput) {
        self.time += 0.05;
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .maximized = Some(self.maximized);
        let mut result = None;
        let output = self.ctx.run(input, |ctx| result = Some(draw(ctx)));
        (result.unwrap(), output)
    }
    pub fn click<R>(
        &mut self,
        pos: Pos2,
        button: PointerButton,
        mut draw: impl FnMut(&egui::Context) -> R,
    ) -> (R, FullOutput) {
        self.frame(
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
            &mut draw,
        );
        self.frame(
            vec![Event::PointerButton {
                pos,
                button,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
            draw,
        )
    }
}

pub(super) fn key(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}
pub(super) fn wheel(y: f32) -> Event {
    Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0., y),
        modifiers: Modifiers::NONE,
    }
}
/// Locate rendered labels instead of hardcoding menu screen coordinates.
pub(super) fn label_rect(output: &FullOutput, label: &str) -> Rect {
    fn find(shape: &egui::Shape, label: &str) -> Option<Rect> {
        match shape {
            egui::Shape::Text(text) if text.galley.text() == label => {
                Some(Rect::from_min_size(text.pos, text.galley.size()))
            }
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| find(shape, label)),
            _ => None,
        }
    }
    output
        .shapes
        .iter()
        .find_map(|shape| find(&shape.shape, label))
        .unwrap_or_else(|| panic!("Rendered label missing: {label}"))
}
