use super::{
    PlaybackError,
    audio_stream::{AudioStream, parse_audio_channels, read_audio_format},
    mf,
    video_stream::{VideoStream, read_video_format},
};
use std::path::Path;
use windows::Win32::Media::MediaFoundation::{
    IMFSourceReader, MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_MAJOR_TYPE,
    MF_MT_SUBTYPE, MF_SOURCE_READER_FIRST_AUDIO_STREAM, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
    MFAudioFormat_Float, MFAudioFormat_PCM, MFCreateMediaType, MFMediaType_Video,
    MFVideoFormat_RGB32,
};

pub(super) struct ConfiguredStreams {
    pub(super) video: Option<VideoStream>,
    pub(super) audio: Option<AudioStream>,
    pub(super) audio_failed: bool,
}

pub(super) fn file_label(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("<unknown>")
        .to_string()
}

fn native_subtype(reader: &IMFSourceReader, stream_index: u32) -> String {
    // SAFETY: reader was created on this playback thread.
    unsafe {
        reader
            .GetNativeMediaType(stream_index, 0)
            .and_then(|media_type| media_type.GetGUID(&MF_MT_SUBTYPE))
            .map(|guid| format!("{guid:?}"))
            .unwrap_or_else(|_| "unknown".to_string())
    }
}

pub(super) fn configure_streams(
    reader: &IMFSourceReader,
    label: &str,
) -> Result<ConfiguredStreams, PlaybackError> {
    let video_idx = mf::stream(MF_SOURCE_READER_FIRST_VIDEO_STREAM);
    let audio_idx = mf::stream(MF_SOURCE_READER_FIRST_AUDIO_STREAM);
    let mut video = None;
    let mut audio = None;
    let mut audio_failed = false;

    // SAFETY: reader was created on this playback thread.
    unsafe {
        if reader.GetNativeMediaType(video_idx, 0).is_ok() {
            let subtype = native_subtype(reader, video_idx);
            let context = format!("{label}, subtype={subtype}");
            video = Some(configure_video(reader, video_idx, &context)?);
        } else {
            let _ = reader.SetStreamSelection(video_idx, false);
        }

        if reader.GetNativeMediaType(audio_idx, 0).is_ok() {
            let subtype = native_subtype(reader, audio_idx);
            let context = format!("{label}, subtype={subtype}");
            match configure_audio(reader, audio_idx, &context) {
                Ok(stream) => audio = Some(stream),
                Err(err) => {
                    let _ = reader.SetStreamSelection(audio_idx, false);
                    if video.is_some() {
                        audio_failed = true;
                        eprintln!(
                            "[playback] audio stream disabled (video-only fallback) [{context}]"
                        );
                    } else {
                        return Err(err);
                    }
                }
            }
        } else {
            let _ = reader.SetStreamSelection(audio_idx, false);
        }
    }

    Ok(ConfiguredStreams {
        video,
        audio,
        audio_failed,
    })
}

fn configure_video(
    reader: &IMFSourceReader,
    video_idx: u32,
    context: &str,
) -> Result<VideoStream, PlaybackError> {
    // SAFETY: reader was created on this playback thread.
    unsafe {
        reader.SetStreamSelection(video_idx, true).map_err(|err| {
            mf::log_error_with_context("video SetStreamSelection", context, &err);
            PlaybackError::OpenFailed
        })?;
        let media_type = MFCreateMediaType().map_err(|err| {
            mf::log_error_with_context("video MFCreateMediaType", context, &err);
            PlaybackError::OpenFailed
        })?;
        media_type
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|err| {
                mf::log_error_with_context("video SetGUID(MF_MT_MAJOR_TYPE)", context, &err);
                PlaybackError::OpenFailed
            })?;
        media_type
            .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
            .map_err(|err| {
                mf::log_error_with_context("video SetGUID(MF_MT_SUBTYPE)", context, &err);
                PlaybackError::OpenFailed
            })?;
        reader
            .SetCurrentMediaType(video_idx, None, &media_type)
            .map_err(|err| {
                mf::log_error_with_context("video SetCurrentMediaType(RGB32)", context, &err);
                PlaybackError::UnsupportedFile
            })?;
        let current = reader.GetCurrentMediaType(video_idx).map_err(|err| {
            mf::log_error_with_context("video GetCurrentMediaType", context, &err);
            PlaybackError::UnsupportedFile
        })?;
        let format = read_video_format(&current)?;
        Ok(VideoStream::new(format))
    }
}

fn configure_audio(
    reader: &IMFSourceReader,
    audio_idx: u32,
    context: &str,
) -> Result<AudioStream, PlaybackError> {
    // SAFETY: reader was created on this playback thread.
    unsafe {
        reader.SetStreamSelection(audio_idx, true).map_err(|err| {
            mf::log_error_with_context("audio SetStreamSelection", context, &err);
            PlaybackError::OpenFailed
        })?;
        let native = reader.GetNativeMediaType(audio_idx, 0).map_err(|err| {
            mf::log_error_with_context("audio GetNativeMediaType", context, &err);
            PlaybackError::OpenFailed
        })?;
        let rate = native
            .GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)
            .unwrap_or(44100);
        let channels =
            parse_audio_channels(native.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(2))?;
        // WASAPI shared mode rejects plain WAVE_FORMAT_PCM for >2 channels without
        // WAVEFORMATEXTENSIBLE channel masks, so ask Media Foundation to downmix to stereo first.
        let target_channels = channels.min(2);

        let mut negotiated = false;
        let mut last_err = None;
        for step in 0..4 {
            let (kind, candidate) = match step {
                0 => ("PCM16-stereo", mf::pcm_type(rate, target_channels)?),
                1 if target_channels != channels => ("PCM16", mf::pcm_type(rate, channels)?),
                1 => continue,
                2 => ("PCM", mf::audio_subtype_type(&MFAudioFormat_PCM)?),
                _ => ("Float", mf::audio_subtype_type(&MFAudioFormat_Float)?),
            };
            match reader.SetCurrentMediaType(audio_idx, None, &candidate) {
                Ok(()) => {
                    negotiated = true;
                    break;
                }
                Err(err) => {
                    last_err = Some((kind, err));
                }
            }
        }
        if !negotiated {
            let native_is_uncompressed = native
                .GetGUID(&MF_MT_SUBTYPE)
                .is_ok_and(|g| mf::is_pcm_subtype(&g) || mf::is_float_subtype(&g));
            if native_is_uncompressed
                && reader.SetCurrentMediaType(audio_idx, None, &native).is_ok()
            {
                negotiated = true;
            }
        }
        if !negotiated {
            if let Some((kind, err)) = last_err {
                mf::log_error_with_context(
                    &format!("audio SetCurrentMediaType({kind})"),
                    context,
                    &err,
                );
            }
            return Err(PlaybackError::UnsupportedFile);
        }
        let current = reader.GetCurrentMediaType(audio_idx).map_err(|err| {
            mf::log_error_with_context("audio GetCurrentMediaType", context, &err);
            PlaybackError::UnsupportedFile
        })?;
        let (sample_rate, channels, input_format) = read_audio_format(&current, rate, channels)?;
        Ok(AudioStream::new(sample_rate, channels, input_format))
    }
}
