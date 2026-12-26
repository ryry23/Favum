use super::audio_stream::{AudioStream, parse_audio_channels, read_audio_format};
#[cfg(test)]
use super::sync::PcmInputFormat;
#[cfg(test)]
use super::sync::pcm_duration_seconds;
use super::video_stream::{PendingVideo, VideoFormat, VideoStream, read_video_format};
#[cfg(test)]
use super::video_stream::{resolve_video_stride, video_format_from_attributes};
use super::{PlaybackError, audio::AudioOut, mf, worker::video_frame_due};
use std::{path::Path, sync::Arc};
use windows::{
    Win32::{
        Media::MediaFoundation::{
            IMFSourceReader, MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND,
            MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_PD_DURATION, MF_SOURCE_READER_ANY_STREAM,
            MF_SOURCE_READER_FIRST_AUDIO_STREAM, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
            MF_SOURCE_READER_MEDIASOURCE, MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED,
            MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READERF_ERROR, MF_SOURCE_READERF_STREAMTICK,
            MFAudioFormat_Float, MFAudioFormat_PCM, MFCreateMediaType, MFCreateSourceReaderFromURL,
            MFMediaType_Video, MFVideoFormat_RGB32,
        },
        System::{Com::StructuredStorage::PROPVARIANT, Variant::VT_I8},
    },
    core::{GUID, HSTRING},
};

pub(super) struct SampleData {
    bytes: Vec<u8>,
    pub(super) time: f64,
}

enum SampleRead {
    Eos,
    Empty,
    Gap,
    FormatChanged { data: Option<SampleData>, eos: bool },
    Data(SampleData),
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

fn file_label(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("<unknown>")
        .to_string()
}
pub(super) struct Opened {
    pub(super) reader: IMFSourceReader,
    pub duration: f64,
    pub ended: bool,
    pub(super) video: Option<VideoStream>,
    pub(super) audio: Option<AudioStream>,
    pub(super) audio_failed: bool,
    pub(super) volume: f32,
}

impl Opened {
    pub(super) fn has_video(&self) -> bool {
        self.video.is_some()
    }

    pub(super) fn take_video_info(&mut self) -> (u32, u32, Option<Arc<Vec<u8>>>) {
        match &mut self.video {
            Some(video) => (video.width, video.height, video.first_frame.take()),
            None => (0, 0, None),
        }
    }

    pub(super) fn open(path: &Path) -> Result<Self, PlaybackError> {
        let label = file_label(path);
        let simplified = dunce::simplified(path);
        let url = HSTRING::from(simplified.as_os_str());
        // SAFETY: URL is a live wide string on the playback thread after MFStartup.
        let reader = unsafe {
            let attributes = mf::reader_attributes().map_err(|err| {
                mf::log_error_with_context("MFCreateAttributes", &label, &err);
                PlaybackError::OpenFailed
            })?;
            MFCreateSourceReaderFromURL(&url, &attributes).map_err(|err| {
                mf::log_error_with_context("MFCreateSourceReaderFromURL", &label, &err);
                PlaybackError::OpenFailed
            })?
        };
        let mut opened = Self {
            reader,
            duration: 0.,
            ended: false,
            video: None,
            audio: None,
            audio_failed: false,
            volume: 1.,
        };
        opened.configure(&label)?;
        opened.duration = opened.read_duration().unwrap_or(0.);
        if opened.video.is_some() {
            opened.present_due_video(0., 32)?;
        }
        if opened.video.is_none() && opened.audio.is_none() {
            eprintln!("[playback] no video or audio stream found [{label}]");
            return Err(PlaybackError::OpenFailed);
        }
        Ok(opened)
    }

    fn configure(&mut self, label: &str) -> Result<(), PlaybackError> {
        let video_idx = mf::stream(MF_SOURCE_READER_FIRST_VIDEO_STREAM);
        let audio_idx = mf::stream(MF_SOURCE_READER_FIRST_AUDIO_STREAM);
        // SAFETY: reader was created on this playback thread.
        unsafe {
            if self.reader.GetNativeMediaType(video_idx, 0).is_ok() {
                let subtype = native_subtype(&self.reader, video_idx);
                let context = format!("{label}, subtype={subtype}");
                self.reader
                    .SetStreamSelection(video_idx, true)
                    .map_err(|err| {
                        mf::log_error_with_context("video SetStreamSelection", &context, &err);
                        PlaybackError::OpenFailed
                    })?;
                let media_type = MFCreateMediaType().map_err(|err| {
                    mf::log_error_with_context("video MFCreateMediaType", &context, &err);
                    PlaybackError::OpenFailed
                })?;
                media_type
                    .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                    .map_err(|err| {
                        mf::log_error_with_context(
                            "video SetGUID(MF_MT_MAJOR_TYPE)",
                            &context,
                            &err,
                        );
                        PlaybackError::OpenFailed
                    })?;
                media_type
                    .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
                    .map_err(|err| {
                        mf::log_error_with_context("video SetGUID(MF_MT_SUBTYPE)", &context, &err);
                        PlaybackError::OpenFailed
                    })?;
                self.reader
                    .SetCurrentMediaType(video_idx, None, &media_type)
                    .map_err(|err| {
                        mf::log_error_with_context(
                            "video SetCurrentMediaType(RGB32)",
                            &context,
                            &err,
                        );
                        PlaybackError::UnsupportedFile
                    })?;
                let current = self.reader.GetCurrentMediaType(video_idx).map_err(|err| {
                    mf::log_error_with_context("video GetCurrentMediaType", &context, &err);
                    PlaybackError::UnsupportedFile
                })?;
                let format = read_video_format(&current)?;
                self.video = Some(VideoStream::new(format));
            } else {
                let _ = self.reader.SetStreamSelection(video_idx, false);
            }
            if self.reader.GetNativeMediaType(audio_idx, 0).is_ok() {
                let subtype = native_subtype(&self.reader, audio_idx);
                let context = format!("{label}, subtype={subtype}");
                match self.configure_audio(audio_idx, &context) {
                    Ok(stream) => self.audio = Some(stream),
                    Err(err) => {
                        let _ = self.reader.SetStreamSelection(audio_idx, false);
                        if self.video.is_some() {
                            self.audio_failed = true;
                            eprintln!(
                                "[playback] audio stream disabled (video-only fallback) [{context}]"
                            );
                        } else {
                            return Err(err);
                        }
                    }
                }
            } else {
                let _ = self.reader.SetStreamSelection(audio_idx, false);
            }
        }
        Ok(())
    }

    fn configure_audio(
        &mut self,
        audio_idx: u32,
        context: &str,
    ) -> Result<AudioStream, PlaybackError> {
        // SAFETY: reader was created on this playback thread.
        unsafe {
            self.reader
                .SetStreamSelection(audio_idx, true)
                .map_err(|err| {
                    mf::log_error_with_context("audio SetStreamSelection", context, &err);
                    PlaybackError::OpenFailed
                })?;
            let native = self
                .reader
                .GetNativeMediaType(audio_idx, 0)
                .map_err(|err| {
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
                match self.reader.SetCurrentMediaType(audio_idx, None, &candidate) {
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
                    && self
                        .reader
                        .SetCurrentMediaType(audio_idx, None, &native)
                        .is_ok()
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
            let current = self.reader.GetCurrentMediaType(audio_idx).map_err(|err| {
                mf::log_error_with_context("audio GetCurrentMediaType", context, &err);
                PlaybackError::UnsupportedFile
            })?;
            let (sample_rate, channels, input_format) =
                read_audio_format(&current, rate, channels)?;
            Ok(AudioStream::new(sample_rate, channels, input_format))
        }
    }

    fn read_duration(&self) -> Option<f64> {
        // SAFETY: reader lives on the playback thread.
        let value = unsafe {
            self.reader
                .GetPresentationAttribute(mf::stream(MF_SOURCE_READER_MEDIASOURCE), &MF_PD_DURATION)
                .ok()?
        };
        let ticks = mf::variant_u64(&value)?;
        Some(ticks as f64 / 10_000_000.)
    }

    pub(super) fn start_audio(&mut self) -> Result<(), PlaybackError> {
        if self.audio.is_none() {
            return Ok(());
        }
        // Pre-roll before opening AudioOut so initial FormatChanged settles
        // without tearing down and reopening the WASAPI client, and so the
        // buffer is already populated before client.Start().
        self.enqueue_audio()?;
        let Some(audio) = &mut self.audio else {
            return Ok(());
        };
        if audio.out.is_none() {
            let mut out = AudioOut::open(audio.sample_rate, audio.channels)?;
            out.set_volume(self.volume);
            audio.out = Some(out);
        }
        if let Some(out) = &audio.out {
            out.write(&mut audio.pending)?;
            if audio.eos && audio.pending.len() < out.block_align() {
                audio.pending.clear();
            }
            out.start()?;
        }
        Ok(())
    }

    pub(super) fn set_volume(&mut self, volume: f32) {
        self.volume = favum_application::ports::clamp_volume(volume);
        if let Some(out) = self.audio.as_mut().and_then(|a| a.out.as_mut()) {
            out.set_volume(self.volume);
        }
    }

    pub(super) fn pause_audio(&mut self) {
        if let Some(out) = self.audio.as_ref().and_then(|a| a.out.as_ref()) {
            out.pause();
        }
    }

    pub(super) fn stop_audio(&mut self) {
        if let Some(out) = self.audio.as_ref().and_then(|a| a.out.as_ref()) {
            out.stop();
        }
    }

    pub(super) fn audio_clock_seconds(&mut self) -> Option<f64> {
        let audio = self.audio.as_mut()?;
        let seconds = audio.out.as_ref().and_then(AudioOut::clock_seconds)?;
        audio.record_clock(seconds);
        Some(seconds + audio.clock_offset)
    }

    pub(super) fn seek(
        &mut self,
        seconds: f64,
        frame: &mut Option<Arc<Vec<u8>>>,
        frame_id: &mut u64,
        width: &mut u32,
        height: &mut u32,
    ) -> Result<(), PlaybackError> {
        self.stop_audio();
        self.ended = false;
        if let Some(audio) = &mut self.audio {
            audio.reset_for_seek(seconds);
        }
        if let Some(video) = &mut self.video {
            video.reset_for_seek(seconds);
        }
        let ticks = (seconds.max(0.) * 10_000_000.) as i64;
        let mut position = PROPVARIANT::default();
        // SAFETY: PROPVARIANT is a stack value used only for this seek on the playback thread.
        unsafe {
            (*position.Anonymous.Anonymous).vt = VT_I8;
            (*position.Anonymous.Anonymous).Anonymous.hVal = ticks;
            self.reader
                .Flush(mf::stream(MF_SOURCE_READER_ANY_STREAM))
                .map_err(|err| {
                    mf::log_error("Flush", &err);
                    PlaybackError::SeekFailed
                })?;
            self.reader
                .SetCurrentPosition(&GUID::zeroed(), &position)
                .map_err(|err| {
                    mf::log_error("SetCurrentPosition", &err);
                    PlaybackError::SeekFailed
                })?;
        }
        if self.video.is_some() {
            if let Some(video) = &mut self.video {
                video.first_frame = None;
            }
            if frame.take().is_some() {
                *frame_id = frame_id.saturating_add(1);
            }
            self.pull_due_video(seconds, 240, frame, frame_id, width, height)?;
            if frame.is_none() {
                let video = self.video.as_ref().expect("video stream");
                *width = video.width;
                *height = video.height;
            }
        }
        Ok(())
    }

    pub(super) fn pump(
        &mut self,
        position: f64,
        frame: &mut Option<Arc<Vec<u8>>>,
        frame_id: &mut u64,
        width: &mut u32,
        height: &mut u32,
    ) -> Result<(), PlaybackError> {
        if self.audio.is_some() {
            self.fill_audio()?;
        }
        if self.video.is_some() {
            self.pull_due_video(position, 32, frame, frame_id, width, height)?;
        }
        let video_done = self.video.as_ref().is_none_or(|v| v.eos);
        let audio_done = self.audio.as_ref().is_none_or(AudioStream::drained);
        if video_done && audio_done {
            self.ended = true;
        }
        Ok(())
    }

    fn refresh_video_format(&mut self) -> Result<(), PlaybackError> {
        let video_idx = mf::stream(MF_SOURCE_READER_FIRST_VIDEO_STREAM);
        // SAFETY: reader was created on this playback thread.
        let current = unsafe {
            self.reader.GetCurrentMediaType(video_idx).map_err(|err| {
                mf::log_error("video refresh GetCurrentMediaType", &err);
                PlaybackError::UnsupportedFile
            })?
        };
        let format = read_video_format(&current)?;
        if let Some(video) = &mut self.video {
            video.update_format(format);
        }
        Ok(())
    }

    fn refresh_audio_format(&mut self) -> Result<(), PlaybackError> {
        let audio_idx = mf::stream(MF_SOURCE_READER_FIRST_AUDIO_STREAM);
        // SAFETY: reader was created on this playback thread.
        let current = unsafe {
            self.reader.GetCurrentMediaType(audio_idx).map_err(|err| {
                mf::log_error("audio refresh GetCurrentMediaType", &err);
                PlaybackError::UnsupportedFile
            })?
        };
        let Some(audio) = &mut self.audio else {
            return Ok(());
        };
        let (sample_rate, channels, input_format) =
            read_audio_format(&current, audio.sample_rate, audio.channels)?;
        if audio.update_format(sample_rate, channels, input_format)
            && let Some(old_out) = audio.out.take()
        {
            audio.advance_clock_offset(old_out.clock_seconds());
            old_out.stop();
            drop(old_out);
            let mut out = AudioOut::open(audio.sample_rate, audio.channels)?;
            out.set_volume(self.volume);
            out.write(&mut audio.pending)?;
            if audio.eos && audio.pending.len() < out.block_align() {
                audio.pending.clear();
            }
            out.start()?;
            audio.out = Some(out);
        }
        Ok(())
    }

    fn fill_audio(&mut self) -> Result<(), PlaybackError> {
        self.enqueue_audio()?;
        if let Some(audio) = &mut self.audio
            && let Some(out) = &audio.out
        {
            out.write(&mut audio.pending)?;
            if audio.eos && audio.pending.len() < out.block_align() {
                audio.pending.clear();
            }
        }
        Ok(())
    }

    fn enqueue_audio(&mut self) -> Result<(), PlaybackError> {
        let stream = mf::stream(MF_SOURCE_READER_FIRST_AUDIO_STREAM);
        let max_time = if self.duration > 0. {
            self.duration
        } else {
            f64::MAX
        };
        let mut format_changes = 0u32;
        for _ in 0..64 {
            let Some(audio) = self.audio.as_ref() else {
                return Ok(());
            };
            let target_bytes = audio.bytes_per_second() / 2;
            if audio.eos || audio.pending.len() >= target_bytes {
                break;
            }
            match self.read_sample(stream)? {
                SampleRead::Eos => {
                    if let Some(audio) = &mut self.audio {
                        audio.eos = true;
                    }
                }
                SampleRead::Empty => break,
                SampleRead::Gap => {}
                SampleRead::FormatChanged { data, eos } => {
                    self.refresh_audio_format()?;
                    if let Some(SampleData { bytes, time }) = data
                        && let Some(audio) = &mut self.audio
                    {
                        audio.append_sample(time, &bytes, max_time);
                    }
                    if eos && let Some(audio) = &mut self.audio {
                        audio.eos = true;
                    }
                    format_changes += 1;
                    if format_changes >= 8 {
                        break;
                    }
                }
                SampleRead::Data(SampleData { bytes, time }) => {
                    if let Some(audio) = &mut self.audio {
                        audio.append_sample(time, &bytes, max_time);
                    }
                }
            }
        }
        Ok(())
    }

    fn present_due_video(&mut self, position: f64, max_frames: u32) -> Result<(), PlaybackError> {
        let mut frame = None;
        let mut frame_id = 0;
        let mut width = 0;
        let mut height = 0;
        self.pull_due_video(
            position,
            max_frames,
            &mut frame,
            &mut frame_id,
            &mut width,
            &mut height,
        )?;
        if let Some(video) = &mut self.video {
            video.first_frame = frame;
        }
        Ok(())
    }

    fn pull_due_video(
        &mut self,
        position: f64,
        max_frames: u32,
        frame: &mut Option<Arc<Vec<u8>>>,
        frame_id: &mut u64,
        width: &mut u32,
        height: &mut u32,
    ) -> Result<(), PlaybackError> {
        let mut latest: Option<(Vec<u8>, VideoFormat)> = None;
        for _ in 0..max_frames {
            self.ensure_pending_video()?;
            let Some(video) = &mut self.video else {
                break;
            };
            let Some(pending) = video.pending.as_ref() else {
                break;
            };
            if !video_frame_due(pending.time, position) {
                break;
            }
            let pending = video.pending.take().expect("pending video");
            video.last_time = pending.time;
            video.started = true;
            latest = Some((pending.bytes, video.format()));
        }
        if let Some((bytes, format)) = latest
            && let Some(pixels) = VideoStream::pack_frame_with(format, bytes)
        {
            *frame = Some(Arc::new(pixels));
            *frame_id = frame_id.saturating_add(1);
            *width = format.width;
            *height = format.height;
        }
        Ok(())
    }

    fn store_pending_video(&mut self, bytes: Vec<u8>, time: f64) {
        if let Some(video) = &mut self.video {
            let time = video.normalized_time(time);
            video.pending = Some(PendingVideo { bytes, time });
        }
    }

    fn ensure_pending_video(&mut self) -> Result<(), PlaybackError> {
        let needs_read = self
            .video
            .as_ref()
            .is_some_and(|v| v.pending.is_none() && !v.eos);
        if !needs_read {
            return Ok(());
        }
        let stream = mf::stream(MF_SOURCE_READER_FIRST_VIDEO_STREAM);
        for _ in 0..8 {
            match self.read_sample(stream)? {
                SampleRead::Eos => {
                    if let Some(video) = &mut self.video {
                        video.eos = true;
                    }
                    break;
                }
                SampleRead::Empty => break,
                SampleRead::Gap => {}
                SampleRead::FormatChanged { data, eos } => {
                    self.refresh_video_format()?;
                    if eos && let Some(video) = &mut self.video {
                        video.eos = true;
                    }
                    if let Some(SampleData { bytes, time }) = data {
                        self.store_pending_video(bytes, time);
                        break;
                    }
                    if eos {
                        break;
                    }
                }
                SampleRead::Data(SampleData { bytes, time }) => {
                    self.store_pending_video(bytes, time);
                    break;
                }
            }
        }
        Ok(())
    }

    fn read_sample(&self, stream: u32) -> Result<SampleRead, PlaybackError> {
        let mut flags = 0u32;
        let mut timestamp = 0i64;
        let mut sample = None;
        // SAFETY: reader lives on the playback thread; out pointers are stack locals.
        unsafe {
            self.reader
                .ReadSample(
                    stream,
                    0,
                    None,
                    Some(&mut flags),
                    Some(&mut timestamp),
                    Some(&mut sample),
                )
                .map_err(|err| {
                    mf::log_error_with_context("ReadSample", &format!("stream={stream:#x}"), &err);
                    PlaybackError::OpenFailed
                })?;
        }
        if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 {
            eprintln!(
                "[playback] ReadSample returned MF_SOURCE_READERF_ERROR [stream={stream:#x}, flags={flags:#x}]"
            );
            return Err(PlaybackError::OpenFailed);
        }
        let data = match sample {
            Some(sample) => Some(SampleData {
                bytes: mf::sample_bytes(&sample)?,
                time: timestamp as f64 / 10_000_000.,
            }),
            None => None,
        };
        if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
            let eos = flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0;
            return Ok(SampleRead::FormatChanged { data, eos });
        }
        if let Some(data) = data {
            return Ok(SampleRead::Data(data));
        }
        if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
            return Ok(SampleRead::Eos);
        }
        if flags & MF_SOURCE_READERF_STREAMTICK.0 as u32 != 0 {
            return Ok(SampleRead::Gap);
        }
        Ok(SampleRead::Empty)
    }
}

#[cfg(test)]
#[path = "reader_tests.rs"]
mod tests;
