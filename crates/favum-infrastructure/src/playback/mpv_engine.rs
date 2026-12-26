//! Optional fallback playback session backed by `libmpv-2.dll`.
//!
//! When Media Foundation cannot open or decode a media file (for example MKV
//! with unsupported codecs), playback falls back to `libmpv` using its
//! software render API (`sw` / `bgr0`). No compile-time link or bundling is
//! required; when the DLL is absent this module is a no-op.

use super::{
    PlaybackError,
    mpv_ffi::{
        MPV_FORMAT_DOUBLE, MPV_FORMAT_FLAG, MPV_FORMAT_INT64, MPV_RENDER_API_TYPE_SW,
        MPV_RENDER_PARAM_API_TYPE, MPV_RENDER_PARAM_INVALID, MPV_RENDER_PARAM_SW_FORMAT,
        MPV_RENDER_PARAM_SW_POINTER, MPV_RENDER_PARAM_SW_SIZE, MPV_RENDER_PARAM_SW_STRIDE,
        MPV_RENDER_UPDATE_FRAME, MPV_SW_FORMAT_BGR0, MpvHandle, MpvLibrary, MpvRenderContext,
        MpvRenderParam, dll_path_beside_exe,
    },
    state::FrameSlot,
};
use std::{
    ffi::{CStr, CString, c_int, c_void},
    path::Path,
    ptr,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

const MAX_RENDER_WIDTH: u32 = 1920;
const MAX_RENDER_HEIGHT: u32 = 1080;
const OPEN_TIMEOUT: Duration = Duration::from_secs(3);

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
        frame: &mut FrameSlot,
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
            if let Some(pixels) = self.render_frame(self.width, self.height) {
                frame.push(self.width, self.height, pixels);
            }
        }
        Ok(())
    }

    pub(super) fn pump(&mut self, frame: &mut FrameSlot) {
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
                && let Some(pixels) = self.render_frame(self.width, self.height)
            {
                frame.push(self.width, self.height, pixels);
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
