use crate::{application::viewing::ViewerCommand, domain::viewing::DisplayMode};
use eframe::egui;

#[cfg(test)]
mod tests;

pub(super) fn main_menu(ctx: &egui::Context, picking: bool) -> Option<ViewerCommand> {
    let mut command = None;
    egui::TopBottomPanel::top("menu_bar").show(ctx, |ui| {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button(egui::RichText::new("☰").size(20.), |ui| {
                ui.set_min_width(220.);
                if ui
                    .add_enabled(
                        !picking,
                        egui::Button::new("フォルダを開く…").shortcut_text("Ctrl+O"),
                    )
                    .clicked()
                {
                    ui.close();
                    command = Some(ViewerCommand::PickFolder);
                }
                ui.separator();
                if ui.button("終了").clicked() {
                    ui.close();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            })
            .response
            .on_hover_text("メニュー");
        });
    });
    command
}
pub(super) fn context_menu(response: &egui::Response, mode: DisplayMode) -> Option<ViewerCommand> {
    let mut command = None;
    response.context_menu(|ui| {
        ui.menu_button("表示モード", |ui| {
            let mut selected = mode;
            let single = ui
                .radio_value(&mut selected, DisplayMode::Single, "通常表示")
                .clicked();
            let spread = ui
                .radio_value(&mut selected, DisplayMode::Spread, "見開き表示")
                .clicked();
            if single || spread {
                if selected != mode {
                    command = Some(ViewerCommand::SetDisplayMode(selected));
                }
                egui::Popup::close_all(ui.ctx());
            }
        });
        ui.separator();
        if ui
            .add(egui::Button::new("画像を閉じる").shortcut_text("Esc"))
            .clicked()
        {
            command = Some(ViewerCommand::ShowList);
            egui::Popup::close_all(ui.ctx());
        }
        ui.separator();
        if ui.button("終了").clicked() {
            egui::Popup::close_all(ui.ctx());
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    });
    command
}
