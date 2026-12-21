use super::{PlaybackError, is_media, reader::Opened};
use std::path::Path;
use windows::Win32::{
    Media::MediaFoundation::{MF_VERSION, MFSTARTUP_FULL, MFShutdown, MFStartup},
    System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
};

pub struct Engine {
    com_initialized: bool,
    started: bool,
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
                };
            }
            Self {
                com_initialized,
                started,
            }
        }
    }

    pub(super) fn open(&mut self, path: &Path) -> Result<Opened, PlaybackError> {
        if !self.started {
            return Err(PlaybackError::Unavailable);
        }
        if !is_media(path) {
            return Err(PlaybackError::OpenFailed);
        }
        Opened::open(path)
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
