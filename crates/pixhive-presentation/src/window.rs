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
