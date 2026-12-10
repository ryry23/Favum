use eframe::egui::{Response, ViewportCommand};

/// Decide the native-window request; the OS executes it outside this function.
pub(in crate::presentation) fn maximize_command(
    response: &Response,
    blocked: bool,
) -> Option<ViewportCommand> {
    if blocked || !response.double_clicked() {
        return None;
    }
    let maximized = response
        .ctx
        .input(|i| i.viewport().maximized.unwrap_or(false));
    Some(ViewportCommand::Maximized(!maximized))
}
