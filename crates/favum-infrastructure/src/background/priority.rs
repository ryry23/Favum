/// Lowers the calling background thread's OS scheduling priority so decoding,
/// scanning, and prefetching do not starve UI rendering on low-core CPUs.
pub(super) fn lower_current_thread() {
    #[cfg(windows)]
    {
        use windows::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
        };
        // SAFETY: GetCurrentThread returns the pseudo-handle for this worker thread,
        // and SetThreadPriority with a valid priority constant does not access memory.
        unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        }
    }
}
