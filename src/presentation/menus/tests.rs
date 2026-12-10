use super::*;
use crate::presentation::testing::{HeadlessUi, label_rect};
use egui::PointerButton;

#[test]
fn main_menu_opens_folder_and_requests_exit() {
    for (label, picking) in [
        ("フォルダを開く…", false),
        ("フォルダを開く…", true),
        ("終了", false),
    ] {
        let mut harness = HeadlessUi::default();
        let mut draw = |ctx: &egui::Context| main_menu(ctx, picking);
        let (_, output) = harness.frame(vec![], &mut draw);
        harness.click(
            label_rect(&output, "☰").center(),
            PointerButton::Primary,
            &mut draw,
        );
        let (_, output) = harness.frame(vec![], &mut draw);
        let (command, output) = harness.click(
            label_rect(&output, label).center(),
            PointerButton::Primary,
            &mut draw,
        );
        if label == "終了" {
            assert!(output.viewport_output.values().any(|v| {
                v.commands
                    .iter()
                    .any(|c| matches!(c, egui::ViewportCommand::Close))
            }));
        } else {
            assert_eq!(
                command,
                if picking {
                    None
                } else {
                    Some(ViewerCommand::PickFolder)
                }
            );
        }
    }
}

#[test]
fn context_submenu_selects_both_modes_and_closes() {
    for (mode, label, expected) in [
        (
            DisplayMode::Single,
            "見開き表示",
            Some(ViewerCommand::SetDisplayMode(DisplayMode::Spread)),
        ),
        (
            DisplayMode::Spread,
            "通常表示",
            Some(ViewerCommand::SetDisplayMode(DisplayMode::Single)),
        ),
        (DisplayMode::Single, "通常表示", None),
    ] {
        let mut harness = HeadlessUi::default();
        let mut draw = |ctx: &egui::Context| {
            egui::CentralPanel::default()
                .show(ctx, |ui| {
                    let response =
                        ui.interact(ui.max_rect(), ui.id().with("surface"), egui::Sense::click());
                    context_menu(&response, mode)
                })
                .inner
        };
        harness.frame(vec![], &mut draw);
        harness.click(egui::pos2(200., 200.), PointerButton::Secondary, &mut draw);
        let (_, output) = harness.frame(vec![], &mut draw);
        harness.frame(
            vec![egui::Event::PointerMoved(
                label_rect(&output, "表示モード").center(),
            )],
            &mut draw,
        );
        harness.time += 0.5;
        harness.frame(vec![], &mut draw);
        let (_, output) = harness.frame(vec![], &mut draw);
        let (command, _) = harness.click(
            label_rect(&output, label).center(),
            PointerButton::Primary,
            &mut draw,
        );
        assert_eq!(command, expected);
        assert!(!egui::Popup::is_any_open(&harness.ctx));
    }
}
