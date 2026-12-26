use super::PlaybackError;
use windows::Win32::{
    Media::MediaFoundation::{
        IMFAttributes, IMFMediaType, IMFSample, MF_MT_AUDIO_BITS_PER_SAMPLE,
        MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
        MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, MF_SOURCE_READER_CONSTANTS,
        MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, MFAudioFormat_Float, MFAudioFormat_PCM,
        MFCreateAttributes, MFCreateMediaType, MFMediaType_Audio,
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
        MFCreateAttributes(&mut attributes, 2)?;
    }
    let attributes = attributes.ok_or_else(windows::core::Error::from_thread)?;
    // SAFETY: attributes were just created on this thread.
    unsafe {
        attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
        // Best-effort hardware decode; Media Foundation falls back to software when unsupported.
        let _ = attributes.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1);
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

pub(super) fn audio_subtype_type(
    subtype: &windows::core::GUID,
) -> Result<IMFMediaType, PlaybackError> {
    // SAFETY: media type is created on the playback thread.
    unsafe {
        let media_type = MFCreateMediaType().map_err(|_| PlaybackError::OpenFailed)?;
        media_type
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
            .map_err(|_| PlaybackError::OpenFailed)?;
        media_type
            .SetGUID(&MF_MT_SUBTYPE, subtype)
            .map_err(|_| PlaybackError::OpenFailed)?;
        Ok(media_type)
    }
}

pub(super) fn is_pcm_subtype(subtype: &windows::core::GUID) -> bool {
    *subtype == MFAudioFormat_PCM
}

pub(super) fn is_float_subtype(subtype: &windows::core::GUID) -> bool {
    *subtype == MFAudioFormat_Float
}

pub(super) fn format_mf_error(step: &str, hresult: i32, message: &str) -> String {
    let message = message.trim();
    if message.is_empty() {
        format!("[playback] {step} failed: hr=0x{:08X}", hresult as u32)
    } else {
        format!(
            "[playback] {step} failed: hr=0x{:08X} ({message})",
            hresult as u32
        )
    }
}

pub(super) fn log_error(step: &str, err: &windows::core::Error) {
    eprintln!("{}", format_mf_error(step, err.code().0, &err.message()));
}

pub(super) fn log_error_with_context(step: &str, context: &str, err: &windows::core::Error) {
    eprintln!(
        "{} [{context}]",
        format_mf_error(step, err.code().0, &err.message())
    );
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
        let buffer = sample.ConvertToContiguousBuffer().map_err(|err| {
            log_error("ConvertToContiguousBuffer", &err);
            PlaybackError::OpenFailed
        })?;
        let mut ptr = std::ptr::null_mut();
        let mut length = 0u32;
        buffer
            .Lock(&mut ptr, None, Some(&mut length))
            .map_err(|err| {
                log_error("IMFMediaBuffer::Lock", &err);
                PlaybackError::OpenFailed
            })?;
        let _guard = UnlockGuard(&buffer);
        if ptr.is_null() {
            eprintln!("[playback] IMFMediaBuffer::Lock returned null pointer");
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

#[cfg(test)]
mod tests {
    use super::format_mf_error;

    #[test]
    fn format_mf_error_prints_hex_hresult_and_message() {
        assert_eq!(
            format_mf_error(
                "video SetCurrentMediaType",
                -1072875852,
                "No suitable transform"
            ),
            "[playback] video SetCurrentMediaType failed: hr=0xC00D36B4 (No suitable transform)"
        );
        assert_eq!(
            format_mf_error("Flush", -2147467259, "  "),
            "[playback] Flush failed: hr=0x80004005"
        );
    }
}
