use super::{
    PlaybackError,
    audio::AudioOut,
    mf,
    sync::{
        PcmInputFormat, append_aligned_pcm, convert_to_pcm16, pcm_block_align, pcm_duration_seconds,
    },
    video_frame_due,
};
use std::{collections::VecDeque, path::Path, sync::Arc};
use windows::{
    Win32::{
        Media::MediaFoundation::{
            IMFMediaType, IMFSourceReader, MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_NUM_CHANNELS,
            MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE,
            MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_PD_DURATION,
            MF_SOURCE_READER_ANY_STREAM, MF_SOURCE_READER_FIRST_AUDIO_STREAM,
            MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_SOURCE_READER_MEDIASOURCE,
            MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED, MF_SOURCE_READERF_ENDOFSTREAM,
            MF_SOURCE_READERF_ERROR, MF_SOURCE_READERF_STREAMTICK, MFAudioFormat_Float,
            MFAudioFormat_PCM, MFCreateMediaType, MFCreateSourceReaderFromURL, MFMediaType_Video,
            MFVideoFormat_RGB32,
        },
        System::{Com::StructuredStorage::PROPVARIANT, Variant::VT_I8},
    },
    core::{GUID, HSTRING},
};

#[derive(Clone, Copy, Debug, PartialEq)]
struct VideoFormat {
    width: u32,
    height: u32,
    stride: i32,
    frame_duration: f64,
}

struct VideoStream {
    width: u32,
    height: u32,
    stride: i32,
    pending: Option<PendingVideo>,
    frame_duration: f64,
    last_time: f64,
    started: bool,
    first_frame: Option<Arc<Vec<u8>>>,
    eos: bool,
}

impl VideoStream {
    fn new(format: VideoFormat) -> Self {
        Self {
            width: format.width,
            height: format.height,
            stride: format.stride,
            pending: None,
            frame_duration: format.frame_duration,
            last_time: 0.,
            started: false,
            first_frame: None,
            eos: false,
        }
    }

    fn format(&self) -> VideoFormat {
        VideoFormat {
            width: self.width,
            height: self.height,
            stride: self.stride,
            frame_duration: self.frame_duration,
        }
    }

    fn update_format(&mut self, format: VideoFormat) {
        if self.width != format.width
            || self.height != format.height
            || self.stride != format.stride
        {
            self.pending = None;
        }
        self.width = format.width;
        self.height = format.height;
        self.stride = format.stride;
        self.frame_duration = format.frame_duration;
    }

    fn reset_for_seek(&mut self, seconds: f64) {
        self.pending = None;
        self.eos = false;
        self.last_time = seconds.max(0.);
        self.started = false;
    }

    fn normalized_time(&self, time: f64) -> f64 {
        if !self.started || time > self.last_time {
            time.max(0.)
        } else {
            self.last_time + self.frame_duration
        }
    }

    fn pack_frame_with(format: VideoFormat, bytes: &[u8]) -> Option<Vec<u8>> {
        let width = format.width as usize;
        let height = format.height as usize;
        let row_bytes = width.checked_mul(4)?;
        let stride = if format.stride == 0 {
            i32::try_from(row_bytes).ok()?
        } else {
            format.stride
        };
        let src_stride = stride.unsigned_abs() as usize;
        let needed = src_stride.checked_mul(height)?;
        if width == 0 || height == 0 || src_stride < row_bytes || bytes.len() < needed {
            return None;
        }
        let total = row_bytes.checked_mul(height)?;
        let mut out = vec![0u8; total];
        for y in 0..height {
            let src_y = if stride < 0 { height - 1 - y } else { y };
            let src = src_y * src_stride;
            let dst = y * row_bytes;
            out[dst..dst + row_bytes].copy_from_slice(&bytes[src..src + row_bytes]);
        }
        Some(out)
    }
}

struct AudioStream {
    out: Option<AudioOut>,
    pending: VecDeque<u8>,
    sample_rate: u32,
    channels: u16,
    input_format: PcmInputFormat,
    clock_offset: f64,
    queued_until: f64,
    eos: bool,
}

impl AudioStream {
    fn new(sample_rate: u32, channels: u16, input_format: PcmInputFormat) -> Self {
        Self {
            out: None,
            pending: VecDeque::new(),
            sample_rate,
            channels,
            input_format,
            clock_offset: 0.,
            queued_until: 0.,
            eos: false,
        }
    }

    fn update_format(
        &mut self,
        sample_rate: u32,
        channels: u16,
        input_format: PcmInputFormat,
    ) -> bool {
        let sample_rate = sample_rate.max(1);
        let channels = channels.max(1);
        let changed = self.sample_rate != sample_rate || self.channels != channels;
        self.input_format = input_format;
        if changed {
            let pending_secs =
                pcm_duration_seconds(self.pending.len(), self.sample_rate, self.channels);
            self.queued_until = (self.queued_until - pending_secs).max(0.);
            self.sample_rate = sample_rate;
            self.channels = channels;
            self.pending.clear();
        }
        changed
    }

    fn reset_for_seek(&mut self, seconds: f64) {
        self.pending.clear();
        self.clock_offset = 0.;
        self.queued_until = seconds.max(0.);
        self.eos = false;
    }

    fn append_sample(&mut self, time: f64, bytes: &[u8], max_time: f64) {
        let converted = if self.input_format == PcmInputFormat::I16 {
            None
        } else {
            Some(convert_to_pcm16(self.input_format, bytes))
        };
        let pcm = converted.as_deref().unwrap_or(bytes);
        self.queued_until = append_aligned_pcm(
            &mut self.pending,
            self.queued_until,
            time,
            pcm,
            self.sample_rate,
            self.channels,
            max_time,
        );
    }

    fn bytes_per_second(&self) -> usize {
        self.out
            .as_ref()
            .map(AudioOut::bytes_per_second)
            .unwrap_or(self.sample_rate as usize * pcm_block_align(self.channels))
    }

    fn drained(&self) -> bool {
        let pending_empty = match &self.out {
            Some(out) => self.pending.len() < out.block_align(),
            None => self.pending.is_empty(),
        };
        self.eos && pending_empty && self.out.as_ref().map(AudioOut::drained).unwrap_or(true)
    }
}

pub(super) struct Opened {
    reader: IMFSourceReader,
    pub duration: f64,
    pub ended: bool,
    video: Option<VideoStream>,
    audio: Option<AudioStream>,
    volume: f32,
}

struct PendingVideo {
    bytes: Vec<u8>,
    time: f64,
}

struct SampleData {
    bytes: Vec<u8>,
    time: f64,
}

enum SampleRead {
    Eos,
    Empty,
    Gap,
    FormatChanged(Option<SampleData>),
    Data(SampleData),
}

fn resolve_video_stride(width: u32, default_stride: Option<u32>) -> Result<i32, PlaybackError> {
    match default_stride {
        Some(value) => Ok(value as i32),
        None => width
            .checked_mul(4)
            .and_then(|v| i32::try_from(v).ok())
            .ok_or(PlaybackError::UnsupportedFile),
    }
}

fn video_format_from_attributes(
    packed_size: u64,
    default_stride: Option<u32>,
    frame_rate: Option<u64>,
) -> Result<VideoFormat, PlaybackError> {
    let width = (packed_size >> 32) as u32;
    let height = packed_size as u32;
    let stride = resolve_video_stride(width, default_stride)?;
    let mut frame_duration = 1. / 30.;
    if let Some(rate) = frame_rate {
        let numerator = (rate >> 32) as u32;
        let denominator = rate as u32;
        if numerator > 0 && denominator > 0 {
            frame_duration = f64::from(denominator) / f64::from(numerator);
        }
    }
    if width == 0 || height == 0 {
        return Err(PlaybackError::UnsupportedFile);
    }
    Ok(VideoFormat {
        width,
        height,
        stride,
        frame_duration,
    })
}

fn read_video_format(media_type: &IMFMediaType) -> Result<VideoFormat, PlaybackError> {
    // SAFETY: media_type is a valid IMFMediaType on this playback thread.
    unsafe {
        let packed = media_type.GetUINT64(&MF_MT_FRAME_SIZE).map_err(|err| {
            mf::log_error("video GetUINT64(MF_MT_FRAME_SIZE)", &err);
            PlaybackError::UnsupportedFile
        })?;
        let default_stride = media_type.GetUINT32(&MF_MT_DEFAULT_STRIDE).ok();
        let frame_rate = media_type.GetUINT64(&MF_MT_FRAME_RATE).ok();
        video_format_from_attributes(packed, default_stride, frame_rate)
    }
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

fn read_audio_format(
    media_type: &IMFMediaType,
    fallback_rate: u32,
    fallback_channels: u16,
) -> Result<(u32, u16, PcmInputFormat), PlaybackError> {
    // SAFETY: media_type is a valid IMFMediaType on this playback thread.
    unsafe {
        let sample_rate = media_type
            .GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)
            .unwrap_or(fallback_rate)
            .max(1);
        let channels = media_type
            .GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)
            .unwrap_or(u32::from(fallback_channels))
            .max(1) as u16;
        let subtype = media_type
            .GetGUID(&MF_MT_SUBTYPE)
            .map_err(|_| PlaybackError::UnsupportedFile)?;
        let is_float = mf::is_float_subtype(&subtype);
        if !is_float && !mf::is_pcm_subtype(&subtype) {
            return Err(PlaybackError::UnsupportedFile);
        }
        let default_bits = if is_float { 32 } else { 16 };
        let bits = media_type
            .GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE)
            .unwrap_or(default_bits);
        let input_format =
            PcmInputFormat::from_mf(is_float, bits).ok_or(PlaybackError::UnsupportedFile)?;
        Ok((sample_rate, channels, input_format))
    }
}

impl Opened {
    pub(super) fn has_video(&self) -> bool {
        self.video.is_some()
    }

    pub(super) fn video_info(&self) -> (u32, u32, Option<Arc<Vec<u8>>>) {
        match &self.video {
            Some(video) => (video.width, video.height, video.first_frame.clone()),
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
            let channels = native.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(2) as u16;

            let candidates = [
                ("PCM16", mf::pcm_type(rate, channels)?),
                ("PCM", mf::audio_subtype_type(&MFAudioFormat_PCM)?),
                ("Float", mf::audio_subtype_type(&MFAudioFormat_Float)?),
            ];
            let mut negotiated = false;
            let mut last_err = None;
            for (kind, candidate) in &candidates {
                match self.reader.SetCurrentMediaType(audio_idx, None, candidate) {
                    Ok(()) => {
                        negotiated = true;
                        break;
                    }
                    Err(err) => {
                        last_err = Some((*kind, err));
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
        let Some(audio) = &mut self.audio else {
            return Ok(());
        };
        if audio.out.is_none() {
            let mut out = AudioOut::open(audio.sample_rate, audio.channels)?;
            out.set_volume(self.volume);
            audio.out = Some(out);
        }
        if let Some(out) = &audio.out {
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

    pub(super) fn audio_clock_seconds(&self) -> Option<f64> {
        self.audio.as_ref().and_then(|a| {
            a.out
                .as_ref()
                .and_then(AudioOut::clock_seconds)
                .map(|seconds| seconds + a.clock_offset)
        })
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
            if let Some(clock) = old_out.clock_seconds() {
                audio.clock_offset += clock;
            }
            old_out.stop();
            drop(old_out);
            let mut out = AudioOut::open(audio.sample_rate, audio.channels)?;
            out.set_volume(self.volume);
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
                SampleRead::FormatChanged(data) => {
                    self.refresh_audio_format()?;
                    if let Some(SampleData { bytes, time }) = data
                        && let Some(audio) = &mut self.audio
                    {
                        audio.append_sample(time, &bytes, max_time);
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
        )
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
            && let Some(video) = &mut self.video
            && let Some(pixels) = VideoStream::pack_frame_with(format, &bytes)
        {
            video.first_frame = Some(Arc::new(pixels));
            *frame = video.first_frame.clone();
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
                SampleRead::FormatChanged(data) => {
                    self.refresh_video_format()?;
                    if let Some(SampleData { bytes, time }) = data {
                        self.store_pending_video(bytes, time);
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
            return Ok(SampleRead::FormatChanged(data));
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
mod tests {
    use super::*;

    #[test]
    fn resolve_video_stride_rejects_overflow_boundaries() {
        assert_eq!(resolve_video_stride(640, None), Ok(2560));
        assert_eq!(resolve_video_stride(0x1FFF_FFFF, None), Ok(0x7FFF_FFFC));
        assert_eq!(
            resolve_video_stride(0x2000_0000, None),
            Err(PlaybackError::UnsupportedFile)
        );
        assert_eq!(
            resolve_video_stride(0x4000_0000, None),
            Err(PlaybackError::UnsupportedFile)
        );
        assert_eq!(
            resolve_video_stride(u32::MAX, None),
            Err(PlaybackError::UnsupportedFile)
        );
        assert_eq!(
            resolve_video_stride(640, Some((-2560i32) as u32)),
            Ok(-2560)
        );
    }

    #[test]
    fn video_format_update_replaces_metadata_and_clears_stale_pending() {
        let initial =
            video_format_from_attributes((640u64 << 32) | 360, Some(2560), Some((30u64 << 32) | 1))
                .unwrap();
        let mut video = VideoStream::new(initial);
        video.pending = Some(PendingVideo {
            bytes: vec![1, 2, 3, 4],
            time: 0.1,
        });

        let rate_only =
            video_format_from_attributes((640u64 << 32) | 360, Some(2560), Some((60u64 << 32) | 1))
                .unwrap();
        video.update_format(rate_only);
        assert!((video.frame_duration - (1. / 60.)).abs() < 1e-9);
        assert!(video.pending.is_some());

        let resized = video_format_from_attributes((1280u64 << 32) | 720, None, None).unwrap();
        video.update_format(resized);
        assert_eq!(video.width, 1280);
        assert_eq!(video.height, 720);
        assert_eq!(video.stride, 5120);
        assert!((video.frame_duration - (1. / 30.)).abs() < 1e-9);
        assert!(video.pending.is_none());

        assert_eq!(
            video_format_from_attributes((0x4000_0000u64 << 32) | 1, None, None),
            Err(PlaybackError::UnsupportedFile)
        );
        assert_eq!(
            video_format_from_attributes(720, None, None),
            Err(PlaybackError::UnsupportedFile)
        );
        assert_eq!(
            video_format_from_attributes(1280u64 << 32, None, None),
            Err(PlaybackError::UnsupportedFile)
        );
    }

    #[test]
    fn audio_format_update_detects_change_and_clears_pending() {
        let mut audio = AudioStream::new(44100, 2, PcmInputFormat::I16);
        audio.pending.extend([1, 2, 3, 4]);

        assert!(!audio.update_format(44100, 2, PcmInputFormat::I24));
        assert_eq!(audio.input_format, PcmInputFormat::I24);
        assert_eq!(audio.pending.len(), 4);

        assert!(audio.update_format(48000, 6, PcmInputFormat::I16));
        assert_eq!(audio.sample_rate, 48000);
        assert_eq!(audio.channels, 6);
        assert_eq!(audio.input_format, PcmInputFormat::I16);
        assert!(audio.pending.is_empty());

        assert!(audio.update_format(48000, 2, PcmInputFormat::F32));
        assert_eq!(audio.sample_rate, 48000);
        assert_eq!(audio.channels, 2);
        assert_eq!(audio.input_format, PcmInputFormat::F32);
    }

    fn write_u16(buf: &mut Vec<u8>, value: u16) {
        buf.extend(value.to_le_bytes());
    }

    fn write_u32(buf: &mut Vec<u8>, value: u32) {
        buf.extend(value.to_le_bytes());
    }

    fn write_i32(buf: &mut Vec<u8>, value: i32) {
        buf.extend(value.to_le_bytes());
    }

    fn begin_chunk(buf: &mut Vec<u8>, id: &[u8; 4]) -> usize {
        buf.extend(id);
        let pos = buf.len();
        write_u32(buf, 0);
        pos
    }

    fn end_chunk(buf: &mut Vec<u8>, size_pos: usize) {
        let size = (buf.len() - size_pos - 4) as u32;
        buf[size_pos..size_pos + 4].copy_from_slice(&size.to_le_bytes());
        if buf.len() % 2 == 1 {
            buf.push(0);
        }
    }

    fn begin_list(buf: &mut Vec<u8>, kind: &[u8; 4]) -> usize {
        buf.extend(b"LIST");
        let pos = buf.len();
        write_u32(buf, 0);
        buf.extend(kind);
        pos
    }

    struct TestAviSpec {
        width: u32,
        height: u32,
        fps: u32,
        frames: u32,
        sample_rate: u32,
        video_start: u32,
        audio_start: u32,
    }

    impl TestAviSpec {
        fn new(video_start: u32, audio_start: u32) -> Self {
            Self {
                width: 160,
                height: 120,
                fps: 10,
                frames: 20,
                sample_rate: 22_050,
                video_start,
                audio_start,
            }
        }

        fn frame_bytes(&self) -> u32 {
            self.width * self.height * 3
        }

        fn samples_per_frame(&self) -> u32 {
            self.sample_rate / self.fps
        }

        fn audio_chunk_bytes(&self) -> u32 {
            self.samples_per_frame() * 2
        }
    }

    fn write_avih(buf: &mut Vec<u8>, spec: &TestAviSpec) {
        let avih = begin_chunk(buf, b"avih");
        write_u32(buf, 1_000_000 / spec.fps);
        write_u32(buf, spec.frame_bytes() * spec.fps + spec.sample_rate * 2);
        write_u32(buf, 0);
        write_u32(buf, 0x10);
        write_u32(buf, spec.frames);
        write_u32(buf, 0);
        write_u32(buf, 2);
        write_u32(buf, spec.frame_bytes());
        write_u32(buf, spec.width);
        write_u32(buf, spec.height);
        write_u32(buf, 0);
        write_u32(buf, 0);
        write_u32(buf, 0);
        write_u32(buf, 0);
        end_chunk(buf, avih);
    }

    fn write_video_strl(buf: &mut Vec<u8>, spec: &TestAviSpec) {
        let vstrl = begin_list(buf, b"strl");
        let vstrh = begin_chunk(buf, b"strh");
        buf.extend(b"vids");
        buf.extend(b"DIB ");
        write_u32(buf, 0);
        write_u16(buf, 0);
        write_u16(buf, 0);
        write_u32(buf, 0);
        write_u32(buf, 1);
        write_u32(buf, spec.fps);
        write_u32(buf, spec.video_start);
        write_u32(buf, spec.frames);
        write_u32(buf, spec.frame_bytes());
        write_i32(buf, -1);
        write_u32(buf, 0);
        write_u16(buf, 0);
        write_u16(buf, 0);
        write_u16(buf, spec.width as u16);
        write_u16(buf, spec.height as u16);
        end_chunk(buf, vstrh);
        let vstrf = begin_chunk(buf, b"strf");
        write_u32(buf, 40);
        write_i32(buf, spec.width as i32);
        write_i32(buf, spec.height as i32);
        write_u16(buf, 1);
        write_u16(buf, 24);
        write_u32(buf, 0);
        write_u32(buf, spec.frame_bytes());
        write_i32(buf, 0);
        write_i32(buf, 0);
        write_u32(buf, 0);
        write_u32(buf, 0);
        end_chunk(buf, vstrf);
        end_chunk(buf, vstrl);
    }

    fn write_audio_strl(buf: &mut Vec<u8>, spec: &TestAviSpec) {
        let astrl = begin_list(buf, b"strl");
        let astrh = begin_chunk(buf, b"strh");
        buf.extend(b"auds");
        write_u32(buf, 0);
        write_u32(buf, 0);
        write_u16(buf, 0);
        write_u16(buf, 0);
        write_u32(buf, 0);
        write_u32(buf, 1);
        write_u32(buf, spec.sample_rate);
        write_u32(buf, spec.audio_start);
        write_u32(buf, spec.frames * spec.samples_per_frame());
        write_u32(buf, spec.audio_chunk_bytes());
        write_i32(buf, -1);
        write_u32(buf, 2);
        write_u16(buf, 0);
        write_u16(buf, 0);
        write_u16(buf, 0);
        write_u16(buf, 0);
        end_chunk(buf, astrh);
        let astrf = begin_chunk(buf, b"strf");
        write_u16(buf, 1);
        write_u16(buf, 1);
        write_u32(buf, spec.sample_rate);
        write_u32(buf, spec.sample_rate * 2);
        write_u16(buf, 2);
        write_u16(buf, 16);
        end_chunk(buf, astrf);
        end_chunk(buf, astrl);
    }

    fn write_movi(buf: &mut Vec<u8>, spec: &TestAviSpec) -> Vec<([u8; 4], u32, u32, u32)> {
        let movi = begin_list(buf, b"movi");
        let movi_data_start = buf.len() - 4;
        let mut index = Vec::new();
        for i in 0..spec.frames {
            let offset = (buf.len() - movi_data_start) as u32;
            buf.extend(b"00db");
            write_u32(buf, spec.frame_bytes());
            let pixel = if i % spec.fps == 0 {
                [255, 255, 255]
            } else {
                [32, 32, 32]
            };
            for _ in 0..(spec.width * spec.height) {
                buf.extend(pixel);
            }
            index.push((*b"00db", 0x10u32, offset, spec.frame_bytes()));

            let offset = (buf.len() - movi_data_start) as u32;
            buf.extend(b"01wb");
            write_u32(buf, spec.audio_chunk_bytes());
            let t0 = i * spec.samples_per_frame();
            for s in 0..spec.samples_per_frame() {
                let sec = (t0 + s) as f64 / f64::from(spec.sample_rate);
                let sample = if sec % 1.0 < 0.08 {
                    ((sec * 880. * std::f64::consts::TAU).sin() * 12_000.) as i16
                } else {
                    0
                };
                buf.extend(sample.to_le_bytes());
            }
            index.push((*b"01wb", 0, offset, spec.audio_chunk_bytes()));
        }
        end_chunk(buf, movi);
        index
    }

    fn test_avi(video_start: u32, audio_start: u32) -> Vec<u8> {
        let spec = TestAviSpec::new(video_start, audio_start);
        let mut buf = Vec::new();
        buf.extend(b"RIFF");
        let riff_size = buf.len();
        write_u32(&mut buf, 0);
        buf.extend(b"AVI ");
        let hdrl = begin_list(&mut buf, b"hdrl");
        write_avih(&mut buf, &spec);
        write_video_strl(&mut buf, &spec);
        write_audio_strl(&mut buf, &spec);
        end_chunk(&mut buf, hdrl);
        let index = write_movi(&mut buf, &spec);
        let idx = begin_chunk(&mut buf, b"idx1");
        for (id, flags, offset, size) in index {
            buf.extend(id);
            write_u32(&mut buf, flags);
            write_u32(&mut buf, offset);
            write_u32(&mut buf, size);
        }
        end_chunk(&mut buf, idx);
        let riff_len = (buf.len() - 8) as u32;
        buf[riff_size..riff_size + 4].copy_from_slice(&riff_len.to_le_bytes());
        buf
    }

    fn write_temp_avi(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("favum-avsync-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn pending_bytes(opened: &Opened) -> Vec<u8> {
        opened
            .audio
            .as_ref()
            .map(|audio| audio.pending.iter().copied().collect())
            .unwrap_or_default()
    }

    fn leading_silence_seconds(bytes: &[u8], sample_rate: u32, channels: u16) -> f64 {
        let align = pcm_block_align(channels);
        let silent = bytes
            .chunks_exact(align)
            .take_while(|frame| frame.iter().all(|byte| *byte == 0))
            .count();
        pcm_duration_seconds(silent * align, sample_rate, channels)
    }

    #[test]
    fn delayed_starts_keep_audio_and_video_within_one_frame() {
        let _engine = crate::playback::engine::Engine::start();
        let frame = 1. / 10.;

        let aligned = write_temp_avi("aligned.avi", &test_avi(0, 0));
        let mut opened = Opened::open(&aligned).expect("aligned avi");
        assert!(opened.video_info().2.is_some());
        opened.fill_audio().unwrap();
        let audio = opened.audio.as_ref().expect("aligned audio");
        let pending = pending_bytes(&opened);
        assert!(!pending.is_empty());
        assert!(
            leading_silence_seconds(&pending, audio.sample_rate, audio.channels) < frame,
            "aligned file should not invent a long silent lead-in"
        );

        let audio_delay = write_temp_avi("audio-delay.avi", &test_avi(0, 11_025));
        let mut opened = Opened::open(&audio_delay).expect("audio delay avi");
        assert!(opened.video_info().2.is_some());
        opened.fill_audio().unwrap();
        let audio = opened.audio.as_ref().expect("delayed audio");
        let pending = pending_bytes(&opened);
        let silence = leading_silence_seconds(&pending, audio.sample_rate, audio.channels);
        assert!(
            (silence - 0.5).abs() <= frame,
            "audio delay silence {silence} should match 0.5s start"
        );

        let video_delay = write_temp_avi("video-delay.avi", &test_avi(5, 0));
        let mut opened = Opened::open(&video_delay).expect("video delay avi");
        assert!(opened.video_info().2.is_none());
        opened.present_due_video(0.5, 32).unwrap();
        assert!(opened.video_info().2.is_some());
        opened.fill_audio().unwrap();
        let audio = opened.audio.as_ref().expect("video delay audio");
        let pending = pending_bytes(&opened);
        assert!(
            leading_silence_seconds(&pending, audio.sample_rate, audio.channels) < frame,
            "video delay should keep audio at the start"
        );

        let _ = std::fs::remove_dir_all(aligned.parent().unwrap());
    }
}
