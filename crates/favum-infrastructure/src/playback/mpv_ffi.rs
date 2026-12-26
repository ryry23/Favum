//! Dynamic loader and C ABI bindings for optional `libmpv-2.dll`.

use std::{
    ffi::{c_char, c_int, c_void},
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::{FreeLibrary, HMODULE},
        System::LibraryLoader::{GetProcAddress, LoadLibraryW},
    },
    core::{HSTRING, s},
};

const LIBMPV_DLL_NAME: &str = "libmpv-2.dll";

pub(super) const MPV_FORMAT_FLAG: c_int = 3;
pub(super) const MPV_FORMAT_INT64: c_int = 4;
pub(super) const MPV_FORMAT_DOUBLE: c_int = 5;

pub(super) const MPV_RENDER_API_TYPE_SW: &[u8] = b"sw\0";
pub(super) const MPV_SW_FORMAT_BGR0: &[u8] = b"bgr0\0";

pub(super) const MPV_RENDER_PARAM_INVALID: c_int = 0;
pub(super) const MPV_RENDER_PARAM_API_TYPE: c_int = 1;
pub(super) const MPV_RENDER_PARAM_SW_SIZE: c_int = 17;
pub(super) const MPV_RENDER_PARAM_SW_FORMAT: c_int = 18;
pub(super) const MPV_RENDER_PARAM_SW_STRIDE: c_int = 19;
pub(super) const MPV_RENDER_PARAM_SW_POINTER: c_int = 20;

pub(super) const MPV_RENDER_UPDATE_FRAME: u64 = 1;

#[repr(C)]
pub(super) struct MpvHandle {
    _private: [u8; 0],
}

#[repr(C)]
pub(super) struct MpvRenderContext {
    _private: [u8; 0],
}

#[repr(C)]
pub(super) struct MpvRenderParam {
    pub(super) kind: c_int,
    pub(super) data: *mut c_void,
}

type FnCreate = unsafe extern "C" fn() -> *mut MpvHandle;
type FnInitialize = unsafe extern "C" fn(*mut MpvHandle) -> c_int;
type FnTerminateDestroy = unsafe extern "C" fn(*mut MpvHandle);
type FnSetOptionString =
    unsafe extern "C" fn(*mut MpvHandle, *const c_char, *const c_char) -> c_int;
type FnCommand = unsafe extern "C" fn(*mut MpvHandle, *const *const c_char) -> c_int;
type FnGetProperty =
    unsafe extern "C" fn(*mut MpvHandle, *const c_char, c_int, *mut c_void) -> c_int;
type FnErrorString = unsafe extern "C" fn(c_int) -> *const c_char;
type FnSetProperty =
    unsafe extern "C" fn(*mut MpvHandle, *const c_char, c_int, *mut c_void) -> c_int;
type FnRenderContextCreate =
    unsafe extern "C" fn(*mut *mut MpvRenderContext, *mut MpvHandle, *mut MpvRenderParam) -> c_int;
type FnRenderContextFree = unsafe extern "C" fn(*mut MpvRenderContext);
type FnRenderContextUpdate = unsafe extern "C" fn(*mut MpvRenderContext) -> u64;
type FnRenderContextRender =
    unsafe extern "C" fn(*mut MpvRenderContext, *mut MpvRenderParam) -> c_int;

pub(super) struct MpvApi {
    pub(super) create: FnCreate,
    pub(super) initialize: FnInitialize,
    pub(super) terminate_destroy: FnTerminateDestroy,
    pub(super) set_option_string: FnSetOptionString,
    pub(super) command: FnCommand,
    pub(super) get_property: FnGetProperty,
    pub(super) error_string: Option<FnErrorString>,
    pub(super) set_property: FnSetProperty,
    pub(super) render_context_create: FnRenderContextCreate,
    pub(super) render_context_free: FnRenderContextFree,
    pub(super) render_context_update: FnRenderContextUpdate,
    pub(super) render_context_render: FnRenderContextRender,
}

pub(super) struct MpvLibrary {
    module: HMODULE,
    pub(super) api: MpvApi,
}

// SAFETY: `libmpv-2.dll` function pointers remain valid until `FreeLibrary`
// runs when the final `Arc<MpvLibrary>` drops. Each `MpvOpened` owns its
// handle exclusively on the playback worker thread.
unsafe impl Send for MpvLibrary {}
// SAFETY: `MpvApi` only holds immutable function pointers loaded once.
unsafe impl Sync for MpvLibrary {}

impl Drop for MpvLibrary {
    fn drop(&mut self) {
        if !self.module.is_invalid() {
            // SAFETY: `self.module` was returned by `LoadLibraryW` and all
            // `MpvOpened` instances holding this `Arc` have already dropped.
            unsafe {
                let _ = FreeLibrary(self.module);
            }
        }
    }
}

/// SAFETY: Caller must ensure `name` matches the exact C ABI signature of `T`.
unsafe fn load_symbol<T: Copy>(
    module: HMODULE,
    name: windows::core::PCSTR,
    label: &str,
) -> Option<T> {
    // SAFETY: `module` is a live DLL handle returned by `LoadLibraryW`.
    let Some(proc) = (unsafe { GetProcAddress(module, name) }) else {
        eprintln!("[playback][mpv] missing symbol: {label}");
        return None;
    };
    // SAFETY: Function pointers share the same size on Windows; caller verifies ABI.
    Some(unsafe { transmute_copy_fn(proc) })
}

unsafe fn transmute_copy_fn<T: Copy>(proc: unsafe extern "system" fn() -> isize) -> T {
    debug_assert_eq!(size_of::<T>(), size_of_val(&proc));
    // SAFETY: Windows `FARPROC` is converted to the matching `extern "C"` pointer.
    unsafe { std::mem::transmute_copy(&proc) }
}

impl MpvLibrary {
    pub(super) fn load(dll_path: &Path) -> Option<Self> {
        let wide = HSTRING::from(dll_path.as_os_str());
        // SAFETY: `wide` is a valid UTF-16 DLL path next to the executable.
        let module = match unsafe { LoadLibraryW(&wide) } {
            Ok(module) => module,
            Err(err) => {
                eprintln!(
                    "[playback][mpv] LoadLibraryW failed for {}: {err}",
                    dll_path.display()
                );
                return None;
            }
        };
        let api = (|| -> Option<MpvApi> {
            // SAFETY: Each symbol name and signature matches libmpv client.h / render.h.
            unsafe {
                Some(MpvApi {
                    create: load_symbol(module, s!("mpv_create"), "mpv_create")?,
                    initialize: load_symbol(module, s!("mpv_initialize"), "mpv_initialize")?,
                    terminate_destroy: load_symbol(
                        module,
                        s!("mpv_terminate_destroy"),
                        "mpv_terminate_destroy",
                    )?,
                    set_option_string: load_symbol(
                        module,
                        s!("mpv_set_option_string"),
                        "mpv_set_option_string",
                    )?,
                    command: load_symbol(module, s!("mpv_command"), "mpv_command")?,
                    get_property: load_symbol(module, s!("mpv_get_property"), "mpv_get_property")?,
                    error_string: load_symbol(module, s!("mpv_error_string"), "mpv_error_string"),
                    set_property: load_symbol(module, s!("mpv_set_property"), "mpv_set_property")?,
                    render_context_create: load_symbol(
                        module,
                        s!("mpv_render_context_create"),
                        "mpv_render_context_create",
                    )?,
                    render_context_free: load_symbol(
                        module,
                        s!("mpv_render_context_free"),
                        "mpv_render_context_free",
                    )?,
                    render_context_update: load_symbol(
                        module,
                        s!("mpv_render_context_update"),
                        "mpv_render_context_update",
                    )?,
                    render_context_render: load_symbol(
                        module,
                        s!("mpv_render_context_render"),
                        "mpv_render_context_render",
                    )?,
                })
            }
        })();
        match api {
            Some(api) => Some(Self { module, api }),
            None => {
                // SAFETY: `module` was loaded above and will not be used again.
                unsafe {
                    let _ = FreeLibrary(module);
                }
                None
            }
        }
    }
}

pub(super) fn dll_path_beside_exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    Some(dir.join(LIBMPV_DLL_NAME))
}
