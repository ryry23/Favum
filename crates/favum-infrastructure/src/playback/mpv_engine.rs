//! Optional runtime loader for `libmpv-2.dll` placed next to `favum.exe`.
//!
//! When Media Foundation cannot open or decode a media file (for example MKV
//! with unsupported codecs), playback falls back to `libmpv` using its
//! software render API (`sw` / `bgr0`). No compile-time link or bundling is
//! required; when the DLL is absent this module is a no-op.

use super::PlaybackError;
use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    path::{Path, PathBuf},
    ptr,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{FreeLibrary, HMODULE},
        System::LibraryLoader::{GetProcAddress, LoadLibraryW},
    },
    core::{HSTRING, s},
};

const LIBMPV_DLL_NAME: &str = "libmpv-2.dll";
const MAX_RENDER_WIDTH: u32 = 1920;
const MAX_RENDER_HEIGHT: u32 = 1080;
const OPEN_TIMEOUT: Duration = Duration::from_secs(3);

const MPV_FORMAT_FLAG: c_int = 3;
const MPV_FORMAT_INT64: c_int = 4;
const MPV_FORMAT_DOUBLE: c_int = 5;

const MPV_RENDER_API_TYPE_SW: &[u8] = b"sw\0";
const MPV_SW_FORMAT_BGR0: &[u8] = b"bgr0\0";

const MPV_RENDER_PARAM_INVALID: c_int = 0;
const MPV_RENDER_PARAM_API_TYPE: c_int = 1;
const MPV_RENDER_PARAM_SW_SIZE: c_int = 17;
const MPV_RENDER_PARAM_SW_FORMAT: c_int = 18;
const MPV_RENDER_PARAM_SW_STRIDE: c_int = 19;
const MPV_RENDER_PARAM_SW_POINTER: c_int = 20;

const MPV_RENDER_UPDATE_FRAME: u64 = 1;

#[repr(C)]
struct MpvHandle {
    _private: [u8; 0],
}

#[repr(C)]
struct MpvRenderContext {
    _private: [u8; 0],
}

#[repr(C)]
struct MpvRenderParam {
    kind: c_int,
    data: *mut c_void,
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

struct MpvApi {
    create: FnCreate,
    initialize: FnInitialize,
    terminate_destroy: FnTerminateDestroy,
    set_option_string: FnSetOptionString,
    command: FnCommand,
    get_property: FnGetProperty,
    error_string: Option<FnErrorString>,
    set_property: FnSetProperty,
    render_context_create: FnRenderContextCreate,
    render_context_free: FnRenderContextFree,
    render_context_update: FnRenderContextUpdate,
    render_context_render: FnRenderContextRender,
}

struct MpvLibrary {
    module: HMODULE,
    api: MpvApi,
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

/// SAFETY: Caller must ensure `$name` matches the exact C ABI signature of `$ty`.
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
    fn load(dll_path: &Path) -> Option<Self> {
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

pub(super) struct MpvEngine {
    lib: Option<Arc<MpvLibrary>>,
    attempted: bool,
}

impl MpvEngine {
    pub(super) fn new() -> Self {
        Self {
            lib: None,
            attempted: false,
        }
    }

    fn ensure_loaded(&mut self) -> Option<Arc<MpvLibrary>> {
        if !self.attempted {
            self.attempted = true;
            if let Some(path) = dll_path_beside_exe()
                && path.is_file()
            {
                self.lib = MpvLibrary::load(&path).map(Arc::new);
            }
        }
        self.lib.clone()
    }

    pub(super) fn open(&mut self, path: &Path) -> Option<Result<MpvOpened, PlaybackError>> {
        let lib = self.ensure_loaded()?;
        Some(MpvOpened::open(lib, path))
    }
}

pub(super) struct MpvOpened {
    lib: Arc<MpvLibrary>,
    handle: *mut MpvHandle,
    render_ctx: *mut MpvRenderContext,
    pub(super) duration: f64,
    pub(super) ended: bool,
    has_video: bool,
    width: u32,
    height: u32,
    first_frame: Option<Arc<Vec<u8>>>,
    volume: f32,
}

impl Drop for MpvOpened {
    fn drop(&mut self) {
        // SAFETY: Always free render context before destroying the mpv handle
        // on the playback worker thread that owns both pointers.
        unsafe {
            if !self.render_ctx.is_null() {
                (self.lib.api.render_context_free)(self.render_ctx);
                self.render_ctx = ptr::null_mut();
            }
            if !self.handle.is_null() {
                (self.lib.api.terminate_destroy)(self.handle);
                self.handle = ptr::null_mut();
            }
        }
    }
}

impl MpvOpened {
    fn open(lib: Arc<MpvLibrary>, path: &Path) -> Result<Self, PlaybackError> {
        let simplified = dunce::simplified(path);
        let Some(path_utf8) = simplified.to_str() else {
            eprintln!(
                "[playback][mpv] non-UTF-8 path unsupported: {}",
                simplified.display()
            );
            return Err(PlaybackError::OpenFailed);
        };
        // SAFETY: `mpv_create` is called on the playback worker thread.
        let handle = unsafe { (lib.api.create)() };
        if handle.is_null() {
            eprintln!("[playback][mpv] mpv_create returned null");
            return Err(PlaybackError::Unavailable);
        }
        let mut opened = Self {
            lib,
            handle,
            render_ctx: ptr::null_mut(),
            duration: 0.,
            ended: false,
            has_video: false,
            width: 0,
            height: 0,
            first_frame: None,
            volume: 1.,
        };
        opened.set_option(c"vo", c"libmpv");
        opened.set_option(c"hwdec", c"auto-safe");
        opened.set_option(c"keep-open", c"yes");
        opened.set_option(c"pause", c"yes");
        opened.set_option(c"audio-display", c"no");
        opened.set_option(c"idle", c"yes");
        // SAFETY: `opened.handle` is valid and configured before initialize.
        let init_status = unsafe { (opened.lib.api.initialize)(opened.handle) };
        if init_status < 0 {
            eprintln!(
                "[playback][mpv] mpv_initialize failed: {}",
                opened.format_error(init_status)
            );
            return Err(PlaybackError::Unavailable);
        }
        opened.create_render_context()?;
        opened.load_file(path_utf8)?;
        opened.wait_until_loaded()?;
        if opened.has_video {
            let (w, h) = clamp_render_size(opened.width, opened.height);
            opened.width = w;
            opened.height = h;
            if let Some(frame) = opened.render_frame(w, h) {
                opened.first_frame = Some(Arc::new(frame));
            }
        }
        Ok(opened)
    }

    fn format_error(&self, status: c_int) -> String {
        if let Some(err_fn) = self.lib.api.error_string {
            // SAFETY: `mpv_error_string` returns a static NUL-terminated string.
            let ptr = unsafe { err_fn(status) };
            if !ptr.is_null() {
                // SAFETY: `ptr` was verified non-null and points to a static C string.
                let text = unsafe { CStr::from_ptr(ptr) }.to_string_lossy();
                return format!("{status} ({text})");
            }
        }
        format!("{status}")
    }

    fn set_option(&self, name: &CStr, value: &CStr) {
        // SAFETY: `self.handle` is valid and both C strings are NUL-terminated.
        let status =
            unsafe { (self.lib.api.set_option_string)(self.handle, name.as_ptr(), value.as_ptr()) };
        if status < 0 {
            eprintln!(
                "[playback][mpv] set_option {:?}={:?} failed: {}",
                name,
                value,
                self.format_error(status)
            );
        }
    }

    fn create_render_context(&mut self) -> Result<(), PlaybackError> {
        let mut params = [
            MpvRenderParam {
                kind: MPV_RENDER_PARAM_API_TYPE,
                data: MPV_RENDER_API_TYPE_SW.as_ptr() as *mut c_void,
            },
            MpvRenderParam {
                kind: MPV_RENDER_PARAM_INVALID,
                data: ptr::null_mut(),
            },
        ];
        // SAFETY: `self.handle` is initialized and `params` is properly terminated.
        let status = unsafe {
            (self.lib.api.render_context_create)(
                &mut self.render_ctx,
                self.handle,
                params.as_mut_ptr(),
            )
        };
        if status < 0 || self.render_ctx.is_null() {
            eprintln!(
                "[playback][mpv] render_context_create failed: {}",
                self.format_error(status)
            );
            return Err(PlaybackError::Unavailable);
        }
        Ok(())
    }

    fn load_file(&self, path: &str) -> Result<(), PlaybackError> {
        let path_c = CString::new(path).map_err(|_| PlaybackError::OpenFailed)?;
        let args = [c"loadfile".as_ptr(), path_c.as_ptr(), ptr::null()];
        // SAFETY: `self.handle` is valid and `args` is a NULL-terminated array of C strings.
        let status = unsafe { (self.lib.api.command)(self.handle, args.as_ptr()) };
        if status < 0 {
            eprintln!(
                "[playback][mpv] loadfile failed for '{path}': {}",
                self.format_error(status)
            );
            return Err(PlaybackError::OpenFailed);
        }
        Ok(())
    }

    fn wait_until_loaded(&mut self) -> Result<(), PlaybackError> {
        let started = Instant::now();
        while started.elapsed() < OPEN_TIMEOUT {
            let duration = self.get_double(c"duration");
            let width = self.get_i64(c"width").unwrap_or(0);
            let height = self.get_i64(c"height").unwrap_or(0);
            let eof = self.get_flag(c"eof-reached").unwrap_or(false);
            if let Some(d) = duration
                && d.is_finite()
                && d >= 0.
            {
                self.duration = d;
                if width > 0 && height > 0 {
                    self.has_video = true;
                    self.width = width as u32;
                    self.height = height as u32;
                }
                return Ok(());
            }
            if eof {
                eprintln!("[playback][mpv] wait_until_loaded saw eof-reached before duration");
                return Err(PlaybackError::OpenFailed);
            }
            thread::sleep(Duration::from_millis(10));
        }
        eprintln!(
            "[playback][mpv] wait_until_loaded timed out after {:?}",
            OPEN_TIMEOUT
        );
        Err(PlaybackError::OpenFailed)
    }

    fn get_double(&self, name: &CStr) -> Option<f64> {
        let mut value = 0f64;
        // SAFETY: `self.handle` is valid and `value` matches `MPV_FORMAT_DOUBLE`.
        let status = unsafe {
            (self.lib.api.get_property)(
                self.handle,
                name.as_ptr(),
                MPV_FORMAT_DOUBLE,
                (&mut value as *mut f64).cast(),
            )
        };
        (status >= 0).then_some(value)
    }

    fn get_i64(&self, name: &CStr) -> Option<i64> {
        let mut value = 0i64;
        // SAFETY: `self.handle` is valid and `value` matches `MPV_FORMAT_INT64`.
        let status = unsafe {
            (self.lib.api.get_property)(
                self.handle,
                name.as_ptr(),
                MPV_FORMAT_INT64,
                (&mut value as *mut i64).cast(),
            )
        };
        (status >= 0).then_some(value)
    }

    fn get_flag(&self, name: &CStr) -> Option<bool> {
        let mut value: c_int = 0;
        // SAFETY: `self.handle` is valid and `value` matches `MPV_FORMAT_FLAG`.
        let status = unsafe {
            (self.lib.api.get_property)(
                self.handle,
                name.as_ptr(),
                MPV_FORMAT_FLAG,
                (&mut value as *mut c_int).cast(),
            )
        };
        (status >= 0).then_some(value != 0)
    }

    fn set_flag(&self, name: &CStr, flag: bool) {
        let mut value: c_int = c_int::from(flag);
        // SAFETY: `self.handle` is valid and `value` matches `MPV_FORMAT_FLAG`.
        unsafe {
            let _ = (self.lib.api.set_property)(
                self.handle,
                name.as_ptr(),
                MPV_FORMAT_FLAG,
                (&mut value as *mut c_int).cast(),
            );
        }
    }

    fn render_frame(&self, width: u32, height: u32) -> Option<Vec<u8>> {
        if self.render_ctx.is_null() || width == 0 || height == 0 {
            return None;
        }
        let stride = (width as usize).checked_mul(4)?;
        let len = stride.checked_mul(height as usize)?;
        let mut buf = vec![0u8; len];
        let mut size = [width as c_int, height as c_int];
        let mut stride_val = stride;
        let mut params = [
            MpvRenderParam {
                kind: MPV_RENDER_PARAM_SW_SIZE,
                data: size.as_mut_ptr().cast(),
            },
            MpvRenderParam {
                kind: MPV_RENDER_PARAM_SW_FORMAT,
                data: MPV_SW_FORMAT_BGR0.as_ptr() as *mut c_void,
            },
            MpvRenderParam {
                kind: MPV_RENDER_PARAM_SW_STRIDE,
                data: (&mut stride_val as *mut usize).cast(),
            },
            MpvRenderParam {
                kind: MPV_RENDER_PARAM_SW_POINTER,
                data: buf.as_mut_ptr().cast(),
            },
            MpvRenderParam {
                kind: MPV_RENDER_PARAM_INVALID,
                data: ptr::null_mut(),
            },
        ];
        // SAFETY: `self.render_ctx` is valid, `buf` has exact size `stride * height`,
        // and all parameter pointers outlive the call.
        let status =
            unsafe { (self.lib.api.render_context_render)(self.render_ctx, params.as_mut_ptr()) };
        if status < 0 {
            eprintln!(
                "[playback][mpv] render_context_render failed ({width}x{height}): {}",
                self.format_error(status)
            );
            return None;
        }
        // `bgr0` leaves alpha undefined/zero; force opaque alpha for GPUI.
        for px in buf.as_chunks_mut::<4>().0.iter_mut() {
            px[3] = 255;
        }
        Some(buf)
    }

    pub(super) fn has_video(&self) -> bool {
        self.has_video
    }

    pub(super) fn take_video_info(&mut self) -> (u32, u32, Option<Arc<Vec<u8>>>) {
        (self.width, self.height, self.first_frame.take())
    }

    pub(super) fn set_volume(&mut self, volume: f32) {
        self.volume = favum_application::ports::clamp_volume(volume);
        let mut pct = f64::from(self.volume) * 100.0;
        // SAFETY: `self.handle` is valid and `pct` matches `MPV_FORMAT_DOUBLE`.
        unsafe {
            let _ = (self.lib.api.set_property)(
                self.handle,
                c"volume".as_ptr(),
                MPV_FORMAT_DOUBLE,
                (&mut pct as *mut f64).cast(),
            );
        }
    }

    pub(super) fn play(&mut self) {
        self.ended = false;
        self.set_flag(c"pause", false);
    }

    pub(super) fn pause(&mut self) {
        self.set_flag(c"pause", true);
    }

    pub(super) fn time_pos(&self) -> Option<f64> {
        self.get_double(c"time-pos").filter(|t| t.is_finite())
    }

    pub(super) fn seek(
        &mut self,
        seconds: f64,
        bgra: &mut Option<Arc<Vec<u8>>>,
        frame_id: &mut u64,
        width: &mut u32,
        height: &mut u32,
    ) -> Result<(), PlaybackError> {
        let secs_c =
            CString::new(format!("{seconds:.3}")).map_err(|_| PlaybackError::SeekFailed)?;
        let args = [
            c"seek".as_ptr(),
            secs_c.as_ptr(),
            c"absolute".as_ptr(),
            ptr::null(),
        ];
        // SAFETY: `self.handle` is valid and `args` is NULL-terminated.
        let status = unsafe { (self.lib.api.command)(self.handle, args.as_ptr()) };
        if status < 0 {
            eprintln!(
                "[playback][mpv] seek({seconds:.3}) failed: {}",
                self.format_error(status)
            );
            return Err(PlaybackError::SeekFailed);
        }
        self.ended = false;
        if self.has_video {
            thread::sleep(Duration::from_millis(15));
            if let Some(frame) = self.render_frame(self.width, self.height) {
                *bgra = Some(Arc::new(frame));
                *frame_id += 1;
                *width = self.width;
                *height = self.height;
            }
        }
        Ok(())
    }

    pub(super) fn pump(
        &mut self,
        bgra: &mut Option<Arc<Vec<u8>>>,
        frame_id: &mut u64,
        width: &mut u32,
        height: &mut u32,
    ) {
        if let Some(d) = self.get_double(c"duration")
            && d.is_finite()
            && d > 0.
        {
            self.duration = d;
        }
        if self.get_flag(c"eof-reached").unwrap_or(false) {
            self.ended = true;
        }
        if self.has_video && !self.render_ctx.is_null() {
            // SAFETY: `self.render_ctx` is valid on the playback worker thread.
            let flags = unsafe { (self.lib.api.render_context_update)(self.render_ctx) };
            if (flags & MPV_RENDER_UPDATE_FRAME) != 0
                && let Some(frame) = self.render_frame(self.width, self.height)
            {
                *bgra = Some(Arc::new(frame));
                *frame_id += 1;
                *width = self.width;
                *height = self.height;
            }
        }
    }
}

fn clamp_render_size(width: u32, height: u32) -> (u32, u32) {
    if width == 0 || height == 0 {
        return (0, 0);
    }
    let scale_w = f64::from(MAX_RENDER_WIDTH) / f64::from(width);
    let scale_h = f64::from(MAX_RENDER_HEIGHT) / f64::from(height);
    let scale = scale_w.min(scale_h).min(1.0);
    let w = ((f64::from(width) * scale).round() as u32).max(1);
    let h = ((f64::from(height) * scale).round() as u32).max(1);
    (w, h)
}

#[cfg(test)]
mod tests {
    use super::clamp_render_size;

    #[test]
    fn clamp_render_size_preserves_small_and_scales_large_frames() {
        assert_eq!(clamp_render_size(0, 720), (0, 0));
        assert_eq!(clamp_render_size(1280, 720), (1280, 720));
        assert_eq!(clamp_render_size(1920, 1080), (1920, 1080));
        assert_eq!(clamp_render_size(3840, 2160), (1920, 1080));
        assert_eq!(clamp_render_size(2160, 3840), (608, 1080));
    }
}
