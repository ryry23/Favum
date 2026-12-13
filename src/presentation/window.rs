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
