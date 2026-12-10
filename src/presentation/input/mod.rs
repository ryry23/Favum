mod wheel;
mod window;
pub(super) use window::maximize_command;

#[cfg(test)]
mod tests;
use crate::application::viewing::{ViewerCommand, ViewerState};
use eframe::egui::{self, Key};
use wheel::WheelNavigation;

#[derive(Default)]
pub(crate) struct InputController {
    wheel: WheelNavigation,
}
impl InputController {
    pub fn reset(&mut self) {
        self.wheel = Default::default();
    }
    pub fn commands(
        &mut self,
        ctx: &egui::Context,
        state: &ViewerState,
        picking: bool,
        columns: usize,
    ) -> Vec<ViewerCommand> {
        let mut commands = Vec::new();
        let popup = egui::Popup::is_any_open(ctx);
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(Key::O)) {
            commands.push(ViewerCommand::PickFolder);
        }
        if let Some(path) = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()))
        {
            commands.push(ViewerCommand::OpenRoot(path));
        }
        if !state.viewing {
            self.reset();
        }
        if popup || picking {
            return commands;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            commands.push(ViewerCommand::ShowList);
            return commands;
        }
        let mut delta = ctx.input(|i| {
            if i.key_pressed(Key::ArrowRight) {
                1
            } else if i.key_pressed(Key::ArrowLeft) {
                -1
            } else {
                0
            }
        });
        if state.viewing {
            let wheel = ctx.input(|i| {
                let mut step = 0;
                for event in &i.events {
                    if let egui::Event::MouseWheel {
                        unit,
                        delta,
                        modifiers,
                    } = event
                    {
                        if modifiers.is_none() {
                            step += self.wheel.step(*unit, delta.y, i.time);
                        }
                    }
                }
                step.clamp(-1, 1)
            });
            if delta == 0 {
                delta = wheel;
            }
        } else {
            if ctx.input(|i| i.key_pressed(Key::ArrowDown)) {
                commands.push(ViewerCommand::MoveSelection(columns as isize));
            }
            if ctx.input(|i| i.key_pressed(Key::ArrowUp)) {
                commands.push(ViewerCommand::MoveSelection(-(columns as isize)));
            }
        }
        if delta > 0 {
            commands.push(ViewerCommand::Next);
        } else if delta < 0 {
            commands.push(ViewerCommand::Previous);
        }
        if ctx.input(|i| i.key_pressed(Key::Enter)) {
            if let Some(i) = state.selected {
                commands.push(ViewerCommand::OpenImage(i));
            }
        }
        commands
    }
}
