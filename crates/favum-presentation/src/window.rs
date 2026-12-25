use gpui::Window;

pub(super) fn toggle_maximized(window: &Window) {
    // GPUI 0.3 on Windows only issues SW_MAXIMIZE from zoom_window().
    #[cfg(windows)]
    if window.is_maximized() {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::UI::WindowsAndMessaging::{SW_RESTORE, ShowWindowAsync};
        if let Ok(handle) = HasWindowHandle::window_handle(window)
            && let RawWindowHandle::Win32(native) = handle.as_raw()
        {
            // SAFETY: the handle is borrowed from this live GPUI window on its UI thread.
            unsafe {
                ShowWindowAsync(native.hwnd.get() as _, SW_RESTORE);
            }
        }
        return;
    }
    window.zoom_window();
}

pub(super) const MOVE_THRESHOLD: f32 = 5.;

pub(super) fn in_window_move_area(x: f32, y: f32, left: f32, top: f32, bottom: f32) -> bool {
    x >= left && y >= top && y < bottom
}

pub(super) fn moved_enough_for_window_move(dx: f32, dy: f32) -> bool {
    dx * dx + dy * dy >= MOVE_THRESHOLD * MOVE_THRESHOLD
}

pub(super) fn window_move_enabled(
    viewing: bool,
    picking: bool,
    menu_open: bool,
    fullscreen: bool,
) -> bool {
    viewing && !picking && !menu_open && !fullscreen
}

pub(super) fn start_caption_move(window: &Window) {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::Foundation::{LPARAM, POINT};
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetCursorPos, HTCAPTION, PostMessageW, WM_NCLBUTTONDOWN,
        };
        if let Ok(handle) = HasWindowHandle::window_handle(window)
            && let RawWindowHandle::Win32(native) = handle.as_raw()
        {
            let mut point = POINT { x: 0, y: 0 };
            // SAFETY: the handle is borrowed from this live GPUI window on its UI thread.
            // Use PostMessageW instead of SendMessageW so the modal move/restore loop does not
            // re-enter GPUI while on_mouse_move still holds App/Window borrows.
            unsafe {
                ReleaseCapture();
                if GetCursorPos(&mut point) != 0 {
                    let lparam =
                        (((point.y as u16 as u32) << 16) | (point.x as u16 as u32)) as LPARAM;
                    PostMessageW(
                        native.hwnd.get() as _,
                        WM_NCLBUTTONDOWN,
                        HTCAPTION as _,
                        lparam,
                    );
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = window;
    }
}

#[derive(Default)]
pub(super) struct ImageClicks {
    started_in_image: bool,
}
impl ImageClicks {
    pub(super) fn should_toggle(&mut self, in_image: bool, count: usize) -> bool {
        let toggle = in_image && count == 2 && self.started_in_image;
        self.started_in_image = in_image && count == 1;
        toggle
    }
}

#[test]
fn only_double_clicks_started_in_image_toggle_maximization() {
    let mut clicks = ImageClicks::default();
    assert!(!clicks.should_toggle(false, 1));
    assert!(!clicks.should_toggle(true, 2));
    assert!(!clicks.should_toggle(true, 1));
    assert!(clicks.should_toggle(true, 2));
    assert!(!clicks.should_toggle(true, 3));
    assert!(!clicks.should_toggle(true, 1));
    assert!(!clicks.should_toggle(false, 2));
}

#[test]
fn window_move_area_excludes_sidebar_title_and_footer() {
    let left = 225.;
    let top = 36.;
    let bottom = 762.;
    assert!(!in_window_move_area(224., 50., left, top, bottom));
    assert!(!in_window_move_area(300., 35., left, top, bottom));
    assert!(!in_window_move_area(300., 762., left, top, bottom));
    assert!(!in_window_move_area(300., 780., left, top, bottom));
    assert!(in_window_move_area(225., 36., left, top, bottom));
    assert!(in_window_move_area(400., 100., left, top, bottom));
    assert!(in_window_move_area(400., 761., left, top, bottom));
}

#[test]
fn window_move_starts_at_five_logical_pixels() {
    assert!(!moved_enough_for_window_move(4.9, 0.));
    assert!(!moved_enough_for_window_move(0., -4.9));
    assert!(!moved_enough_for_window_move(3., 3.));
    assert!(moved_enough_for_window_move(5., 0.));
    assert!(moved_enough_for_window_move(0., 5.));
    assert!(moved_enough_for_window_move(3., 4.));
    assert!(moved_enough_for_window_move(-5., 0.));
}

#[test]
fn fullscreen_and_blocked_states_disable_window_move() {
    assert!(window_move_enabled(true, false, false, false));
    assert!(!window_move_enabled(true, false, false, true));
    assert!(!window_move_enabled(false, false, false, false));
    assert!(!window_move_enabled(true, true, false, false));
    assert!(!window_move_enabled(true, false, true, false));
}
