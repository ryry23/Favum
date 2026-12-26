use super::{PlaybackError, is_media, mpv_engine, reader::Opened, state::FrameSlot};
use std::{path::Path, sync::Arc};
use windows::Win32::{
    Media::MediaFoundation::{MF_VERSION, MFSTARTUP_FULL, MFShutdown, MFStartup},
    System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
};

pub(super) enum SessionClock {
    /// Monotonic clock relative to stream start (WASAPI `IAudioClock`).
    Relative(f64),
    /// Absolute media position reported directly by the backend (libmpv `time-pos`).
    Absolute(f64),
}

pub(super) enum OpenedSession {
    Mf(Opened),
    Mpv(mpv_engine::MpvOpened),
}

impl OpenedSession {
    pub(super) fn duration(&self) -> f64 {
        match self {
            Self::Mf(opened) => opened.duration,
            Self::Mpv(opened) => opened.duration,
        }
    }

    pub(super) fn ended(&self) -> bool {
        match self {
            Self::Mf(opened) => opened.ended,
            Self::Mpv(opened) => opened.ended,
        }
    }

    pub(super) fn has_video(&self) -> bool {
        match self {
            Self::Mf(opened) => opened.has_video(),
            Self::Mpv(opened) => opened.has_video(),
        }
    }

    pub(super) fn take_video_info(&mut self) -> (u32, u32, Option<Arc<Vec<u8>>>) {
        match self {
            Self::Mf(opened) => opened.take_video_info(),
            Self::Mpv(opened) => opened.take_video_info(),
        }
    }

    pub(super) fn set_volume(&mut self, volume: f32) {
        match self {
            Self::Mf(opened) => opened.set_volume(volume),
            Self::Mpv(opened) => opened.set_volume(volume),
        }
    }

    pub(super) fn start(&mut self) -> Result<(), PlaybackError> {
        match self {
            Self::Mf(opened) => opened.start_audio(),
            Self::Mpv(opened) => {
                opened.play();
                Ok(())
            }
        }
    }

    pub(super) fn pause(&mut self) {
        match self {
            Self::Mf(opened) => opened.pause_audio(),
            Self::Mpv(opened) => opened.pause(),
        }
    }

    pub(super) fn clock(&mut self) -> Option<SessionClock> {
        match self {
            Self::Mf(opened) => opened.audio_clock_seconds().map(SessionClock::Relative),
            Self::Mpv(opened) => opened.time_pos().map(SessionClock::Absolute),
        }
    }

    pub(super) fn seek(&mut self, target: f64, frame: &mut FrameSlot) -> Result<(), PlaybackError> {
        match self {
            Self::Mf(opened) => opened.seek(target, frame),
            Self::Mpv(opened) => opened.seek(target, frame),
        }
    }

    pub(super) fn pump(
        &mut self,
        position: f64,
        frame: &mut FrameSlot,
    ) -> Result<(), PlaybackError> {
        match self {
            Self::Mf(opened) => opened.pump(position, frame),
            Self::Mpv(opened) => {
                opened.pump(frame);
                Ok(())
            }
        }
    }
}

pub struct Engine {
    com_initialized: bool,
    started: bool,
    mpv: mpv_engine::MpvEngine,
}

impl Engine {
    pub fn start() -> Self {
        // SAFETY: playback thread owns COM and Media Foundation for its lifetime.
        unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            let com_initialized = hr.is_ok();
            let started = MFStartup(MF_VERSION, MFSTARTUP_FULL).is_ok();
            if !started && com_initialized {
                CoUninitialize();
                return Self {
                    com_initialized: false,
                    started: false,
                    mpv: mpv_engine::MpvEngine::new(),
                };
            }
            Self {
                com_initialized,
                started,
                mpv: mpv_engine::MpvEngine::new(),
            }
        }
    }

    pub(super) fn open(&mut self, path: &Path) -> Result<OpenedSession, PlaybackError> {
        if !is_media(path) {
            return Err(PlaybackError::OpenFailed);
        }
        let mf_result = if self.started {
            match Opened::open(path) {
                Ok(opened) if !opened.audio_failed => return Ok(OpenedSession::Mf(opened)),
                Ok(opened) => Ok(opened),
                Err(err) => Err(err),
            }
        } else {
            Err(PlaybackError::Unavailable)
        };
        if let Some(Ok(opened)) = self.mpv.open(path) {
            return Ok(OpenedSession::Mpv(opened));
        }
        mf_result.map(OpenedSession::Mf)
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // SAFETY: pair MFShutdown and CoUninitialize with successful startup on this thread.
        unsafe {
            if self.started {
                let _ = MFShutdown();
            }
            if self.com_initialized {
                CoUninitialize();
            }
        }
    }
}
