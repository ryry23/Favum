use super::PlaybackError;
use windows::Win32::{
    Media::MediaFoundation::{
        IMFAttributes, IMFMediaType, IMFSample, MF_MT_AUDIO_BITS_PER_SAMPLE,
        MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
        MF_SOURCE_READER_CONSTANTS, MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING,
        MFAudioFormat_PCM, MFCreateAttributes, MFCreateMediaType, MFMediaType_Audio,
    },
    System::{
        Com::StructuredStorage::PROPVARIANT,
        Variant::{VT_I8, VT_UI8},
    },
};

pub(super) fn reader_attributes() -> windows::core::Result<IMFAttributes> {
    let mut attributes = None;
    // SAFETY: out pointer is a stack local on the playback thread.
    unsafe {
        MFCreateAttributes(&mut attributes, 1)?;
    }
    let attributes = attributes.ok_or_else(windows::core::Error::from_win32)?;
    // SAFETY: attributes were just created on this thread.
    unsafe {
        attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
    }
    Ok(attributes)
}

pub(super) fn pcm_type(rate: u32, channels: u16) -> Result<IMFMediaType, PlaybackError> {
    // SAFETY: media type is created on the playback thread.
    unsafe {
        let media_type = MFCreateMediaType().map_err(|_| PlaybackError::OpenFailed)?;
        media_type
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
            .map_err(|_| PlaybackError::OpenFailed)?;
        media_type
            .SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)
            .map_err(|_| PlaybackError::OpenFailed)?;
        media_type
            .SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)
            .map_err(|_| PlaybackError::OpenFailed)?;
        media_type
            .SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, u32::from(channels.max(1)))
            .map_err(|_| PlaybackError::OpenFailed)?;
        media_type
            .SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)
            .map_err(|_| PlaybackError::OpenFailed)?;
        Ok(media_type)
    }
}

pub(super) fn sample_bytes(sample: &IMFSample) -> Result<Vec<u8>, PlaybackError> {
    struct UnlockGuard<'a>(&'a windows::Win32::Media::MediaFoundation::IMFMediaBuffer);
    impl Drop for UnlockGuard<'_> {
        fn drop(&mut self) {
            // SAFETY: Unlock pairs with a successful Lock on this buffer.
            unsafe {
                let _ = self.0.Unlock();
            }
        }
    }
    // SAFETY: sample was returned by ReadSample on this playback thread.
    unsafe {
        let buffer = sample
            .ConvertToContiguousBuffer()
            .map_err(|_| PlaybackError::OpenFailed)?;
        let mut ptr = std::ptr::null_mut();
        let mut length = 0u32;
        buffer
            .Lock(&mut ptr, None, Some(&mut length))
            .map_err(|_| PlaybackError::OpenFailed)?;
        let _guard = UnlockGuard(&buffer);
        if ptr.is_null() {
            return Err(PlaybackError::OpenFailed);
        }
        let bytes = std::slice::from_raw_parts(ptr, length as usize).to_vec();
        Ok(bytes)
    }
}

pub(super) fn variant_u64(value: &PROPVARIANT) -> Option<u64> {
    // SAFETY: PROPVARIANT was returned by Media Foundation on this thread.
    unsafe {
        let vt = value.Anonymous.Anonymous.vt;
        if vt == VT_UI8 {
            Some(value.Anonymous.Anonymous.Anonymous.uhVal)
        } else if vt == VT_I8 {
            u64::try_from(value.Anonymous.Anonymous.Anonymous.hVal).ok()
        } else {
            None
        }
    }
}

pub(super) fn stream(value: MF_SOURCE_READER_CONSTANTS) -> u32 {
    value.0 as u32
}
