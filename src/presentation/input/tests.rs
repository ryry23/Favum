use super::*;
use crate::presentation::testing::{HeadlessUi, key, wheel};
use egui::{Event, PointerButton, Pos2};

fn commands(events: Vec<Event>, viewing: bool, popup: bool, picking: bool) -> Vec<ViewerCommand> {
    let mut harness = HeadlessUi::default();
    let mut controller = InputController::default();
    let state = ViewerState {
        viewing,
        selected: Some(2),
        ..Default::default()
    };
    harness
        .frame(events, |ctx| {
            if popup {
                egui::Popup::open_id(ctx, egui::Id::new("test-menu"));
            }
            controller.commands(ctx, &state, picking, 4)
        })
        .0
}

#[test]
fn scroll_direction_matches_arrows_only_while_viewing() {
    assert_eq!(
        commands(vec![wheel(-3.)], true, false, false),
        vec![ViewerCommand::Next]
    );
    assert_eq!(
        commands(vec![wheel(3.)], true, false, false),
        vec![ViewerCommand::Previous]
    );
    assert_eq!(
        commands(vec![key(Key::ArrowRight)], true, false, false),
        vec![ViewerCommand::Next]
    );
    assert_eq!(
        commands(vec![key(Key::ArrowLeft)], true, false, false),
        vec![ViewerCommand::Previous]
    );
    assert!(commands(vec![wheel(-3.)], false, false, false).is_empty());
}
#[test]
fn popup_and_picker_block_image_navigation_and_opening() {
    for (popup, picking) in [(true, false), (false, true)] {
        assert!(
            commands(
                vec![
                    key(Key::ArrowRight),
                    key(Key::Enter),
                    key(Key::Escape),
                    wheel(-3.)
                ],
                true,
                popup,
                picking
            )
            .is_empty()
        );
    }
    assert_eq!(
        commands(vec![key(Key::Escape)], true, false, false),
        vec![ViewerCommand::ShowList]
    );
}
#[test]
fn list_rows_enter_and_simultaneous_wheel_have_one_meaning() {
    assert_eq!(
        commands(vec![key(Key::ArrowDown)], false, false, false),
        vec![ViewerCommand::MoveSelection(4)]
    );
    assert_eq!(
        commands(vec![key(Key::ArrowUp)], false, false, false),
        vec![ViewerCommand::MoveSelection(-4)]
    );
    assert_eq!(
        commands(vec![key(Key::Enter)], false, false, false),
        vec![ViewerCommand::OpenImage(2)]
    );
    assert_eq!(
        commands(vec![key(Key::ArrowRight), wheel(-3.)], true, false, false),
        vec![ViewerCommand::Next]
    );
}
#[test]
fn horizontal_and_modified_scroll_do_not_navigate() {
    for (delta, modifiers) in [
        (egui::vec2(3., 0.), egui::Modifiers::NONE),
        (egui::vec2(0., -3.), egui::Modifiers::CTRL),
    ] {
        assert!(
            commands(
                vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta,
                    modifiers
                }],
                true,
                false,
                false
            )
            .is_empty()
        );
    }
}

#[test]
fn actual_double_click_emits_maximize_or_restore_not_fullscreen() {
    for maximized in [false, true] {
        let mut harness = HeadlessUi {
            maximized,
            ..Default::default()
        };
        let mut draw = |ctx: &egui::Context| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let response =
                    ui.interact(ui.max_rect(), ui.id().with("surface"), egui::Sense::click());
                if let Some(command) = maximize_command(&response, false) {
                    ctx.send_viewport_cmd(command);
                }
            });
        };
        harness.frame(vec![], &mut draw);
        let (_, first) = harness.click(Pos2::new(200., 200.), PointerButton::Primary, &mut draw);
        assert!(
            first
                .viewport_output
                .values()
                .all(|v| v.commands.is_empty()),
            "Single click must not maximize"
        );
        let (_, second) = harness.click(Pos2::new(200., 200.), PointerButton::Primary, &mut draw);
        let requests: Vec<_> = second
            .viewport_output
            .values()
            .flat_map(|v| &v.commands)
            .collect();
        assert_eq!(requests.len(), 1);
        assert!(
            matches!(requests[0], egui::ViewportCommand::Maximized(value) if *value != maximized)
        );
    }
}
#[test]
fn blocked_surface_and_right_double_click_do_not_maximize() {
    for (blocked, button) in [
        (true, PointerButton::Primary),
        (false, PointerButton::Secondary),
    ] {
        let mut harness = HeadlessUi::default();
        let mut draw = |ctx: &egui::Context| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let response =
                    ui.interact(ui.max_rect(), ui.id().with("surface"), egui::Sense::click());
                if let Some(command) = maximize_command(&response, blocked) {
                    ctx.send_viewport_cmd(command);
                }
            });
        };
        harness.frame(vec![], &mut draw);
        harness.click(Pos2::new(200., 200.), button, &mut draw);
        let (_, output) = harness.click(Pos2::new(200., 200.), button, &mut draw);
        assert!(
            output
                .viewport_output
                .values()
                .all(|v| v.commands.is_empty())
        );
    }
}
