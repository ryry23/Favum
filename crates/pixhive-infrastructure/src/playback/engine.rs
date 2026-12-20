use super::{PlaybackError, is_media, reader::Opened};
use std::path::Path;
use windows::Win32::{
    Media::MediaFoundation::{MF_VERSION, MFSTARTUP_FULL, MFShutdown, MFStartup},
    System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
};

pub struct Engine {
    started: bool,
}

impl Engine {
    pub fn start() -> Self {
        // SAFETY: playback thread owns COM and Media Foundation for its lifetime.
        let started = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_FULL).is_ok()
        };
        Self { started }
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
        if self.started {
            // SAFETY: this thread started Media Foundation and COM.
            unsafe {
                let _ = MFShutdown();
                CoUninitialize();
            }
        }
    }
}
