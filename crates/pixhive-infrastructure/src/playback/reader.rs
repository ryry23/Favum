use super::{PlaybackError, audio::AudioOut, mf, video_frame_due};
use std::{collections::VecDeque, path::Path, sync::Arc};
use windows::{
    Win32::{
        Media::MediaFoundation::{
            IMFMediaType, IMFSourceReader, MF_MT_AUDIO_NUM_CHANNELS,
            MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE,
            MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_PD_DURATION,
            MF_SOURCE_READER_ANY_STREAM, MF_SOURCE_READER_FIRST_AUDIO_STREAM,
            MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_SOURCE_READER_MEDIASOURCE,
            MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED, MF_SOURCE_READERF_ENDOFSTREAM,
            MF_SOURCE_READERF_ERROR, MFCreateMediaType, MFCreateSourceReaderFromURL,
            MFMediaType_Video, MFVideoFormat_RGB32,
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

    fn pack_frame(&self, bytes: &[u8]) -> Option<Vec<u8>> {
        Self::pack_frame_with(self.format(), bytes)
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
    clock_offset: f64,
    eos: bool,
}

impl AudioStream {
    fn new(sample_rate: u32, channels: u16) -> Self {
        Self {
            out: None,
            pending: VecDeque::new(),
            sample_rate,
            channels,
            clock_offset: 0.,
            eos: false,
        }
    }

    fn update_format(&mut self, sample_rate: u32, channels: u16) -> bool {
        let sample_rate = sample_rate.max(1);
        let channels = channels.max(1);
        let changed = self.sample_rate != sample_rate || self.channels != channels;
        if changed {
            self.sample_rate = sample_rate;
            self.channels = channels;
            self.pending.clear();
        }
        changed
    }

    fn reset_for_seek(&mut self) {
        self.pending.clear();
        self.clock_offset = 0.;
        self.eos = false;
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
        let packed = media_type
            .GetUINT64(&MF_MT_FRAME_SIZE)
            .map_err(|_| PlaybackError::UnsupportedFile)?;
        let default_stride = media_type.GetUINT32(&MF_MT_DEFAULT_STRIDE).ok();
        let frame_rate = media_type.GetUINT64(&MF_MT_FRAME_RATE).ok();
        video_format_from_attributes(packed, default_stride, frame_rate)
    }
}

fn read_audio_format(
    media_type: &IMFMediaType,
    fallback_rate: u32,
    fallback_channels: u16,
) -> (u32, u16) {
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
        (sample_rate, channels)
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
        let simplified = dunce::simplified(path);
        let url = HSTRING::from(simplified.as_os_str());
        // SAFETY: URL is a live wide string on the playback thread after MFStartup.
        let reader = unsafe {
            let attributes = mf::reader_attributes().map_err(|_| PlaybackError::OpenFailed)?;
            MFCreateSourceReaderFromURL(&url, &attributes).map_err(|_| PlaybackError::OpenFailed)?
        };
        let mut opened = Self {
            reader,
            duration: 0.,
            ended: false,
            video: None,
            audio: None,
            volume: 1.,
        };
        opened.configure()?;
        opened.duration = opened.read_duration().unwrap_or(0.);
        if opened.video.is_some() {
            opened.pull_video_frame()?;
        }
        if opened.video.is_none() && opened.audio.is_none() {
            return Err(PlaybackError::OpenFailed);
        }
        Ok(opened)
    }

    fn configure(&mut self) -> Result<(), PlaybackError> {
        let video_idx = mf::stream(MF_SOURCE_READER_FIRST_VIDEO_STREAM);
        let audio_idx = mf::stream(MF_SOURCE_READER_FIRST_AUDIO_STREAM);
        // SAFETY: reader was created on this playback thread.
        unsafe {
            if self.reader.GetNativeMediaType(video_idx, 0).is_ok() {
                self.reader
                    .SetStreamSelection(video_idx, true)
                    .map_err(|_| PlaybackError::OpenFailed)?;
                let media_type = MFCreateMediaType().map_err(|_| PlaybackError::OpenFailed)?;
                media_type
                    .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                    .map_err(|_| PlaybackError::OpenFailed)?;
                media_type
                    .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
                    .map_err(|_| PlaybackError::OpenFailed)?;
                self.reader
                    .SetCurrentMediaType(video_idx, None, &media_type)
                    .map_err(|_| PlaybackError::UnsupportedFile)?;
                let current = self
                    .reader
                    .GetCurrentMediaType(video_idx)
                    .map_err(|_| PlaybackError::UnsupportedFile)?;
                let format = read_video_format(&current)?;
                self.video = Some(VideoStream::new(format));
            } else {
                let _ = self.reader.SetStreamSelection(video_idx, false);
            }
            if self.reader.GetNativeMediaType(audio_idx, 0).is_ok() {
                self.reader
                    .SetStreamSelection(audio_idx, true)
                    .map_err(|_| PlaybackError::OpenFailed)?;
                let native = self
                    .reader
                    .GetNativeMediaType(audio_idx, 0)
                    .map_err(|_| PlaybackError::OpenFailed)?;
                let rate = native
                    .GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)
                    .unwrap_or(44100);
                let channels = native.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(2) as u16;
                let media_type = mf::pcm_type(rate, channels)?;
                self.reader
                    .SetCurrentMediaType(audio_idx, None, &media_type)
                    .map_err(|_| PlaybackError::UnsupportedFile)?;
                let current = self
                    .reader
                    .GetCurrentMediaType(audio_idx)
                    .map_err(|_| PlaybackError::UnsupportedFile)?;
                let (sample_rate, channels) = read_audio_format(&current, rate, channels);
                self.audio = Some(AudioStream::new(sample_rate, channels));
            } else {
                let _ = self.reader.SetStreamSelection(audio_idx, false);
            }
        }
        Ok(())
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
        self.volume = pixhive_application::ports::clamp_volume(volume);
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
            audio.reset_for_seek();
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
                .map_err(|_| PlaybackError::SeekFailed)?;
            self.reader
                .SetCurrentPosition(&GUID::zeroed(), &position)
                .map_err(|_| PlaybackError::SeekFailed)?;
        }
        if self.video.is_some() {
            if let Some(video) = &mut self.video {
                video.first_frame = None;
            }
            self.pull_video_frame()?;
            let video = self.video.as_ref().expect("video stream");
            *frame = video.first_frame.clone();
            *frame_id = frame_id.saturating_add(1);
            *width = video.width;
            *height = video.height;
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
            self.pull_due_video(position, frame, frame_id, width, height)?;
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
            self.reader
                .GetCurrentMediaType(video_idx)
                .map_err(|_| PlaybackError::UnsupportedFile)?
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
            self.reader
                .GetCurrentMediaType(audio_idx)
                .map_err(|_| PlaybackError::UnsupportedFile)?
        };
        let Some(audio) = &mut self.audio else {
            return Ok(());
        };
        let (sample_rate, channels) =
            read_audio_format(&current, audio.sample_rate, audio.channels);
        if audio.update_format(sample_rate, channels)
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
        let stream = mf::stream(MF_SOURCE_READER_FIRST_AUDIO_STREAM);
        let mut format_changes = 0u32;
        loop {
            let Some(target_bytes) = self
                .audio
                .as_ref()
                .and_then(|a| a.out.as_ref())
                .map(|out| out.bytes_per_second() / 2)
            else {
                return Ok(());
            };
            let need_more = self
                .audio
                .as_ref()
                .is_some_and(|a| !a.eos && a.pending.len() < target_bytes);
            if !need_more {
                break;
            }
            match self.read_sample(stream)? {
                SampleRead::Eos => {
                    if let Some(audio) = &mut self.audio {
                        audio.eos = true;
                    }
                }
                SampleRead::Empty => break,
                SampleRead::FormatChanged(data) => {
                    self.refresh_audio_format()?;
                    if let Some(SampleData { bytes, .. }) = data
                        && let Some(audio) = &mut self.audio
                    {
                        audio.pending.extend(bytes);
                    }
                    format_changes += 1;
                    if format_changes >= 8 {
                        break;
                    }
                }
                SampleRead::Data(SampleData { bytes, .. }) => {
                    if let Some(audio) = &mut self.audio {
                        audio.pending.extend(bytes);
                    }
                }
            }
        }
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

    fn pull_due_video(
        &mut self,
        position: f64,
        frame: &mut Option<Arc<Vec<u8>>>,
        frame_id: &mut u64,
        width: &mut u32,
        height: &mut u32,
    ) -> Result<(), PlaybackError> {
        let mut latest: Option<(Vec<u8>, VideoFormat)> = None;
        for _ in 0..32 {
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

    fn store_video_frame(&mut self, bytes: &[u8], time: f64) {
        if let Some(video) = &mut self.video {
            video.last_time = video.normalized_time(time);
            video.started = true;
            if let Some(pixels) = video.pack_frame(bytes) {
                video.first_frame = Some(Arc::new(pixels));
            }
        }
    }

    fn store_pending_video(&mut self, bytes: Vec<u8>, time: f64) {
        if let Some(video) = &mut self.video {
            let time = video.normalized_time(time);
            video.pending = Some(PendingVideo { bytes, time });
        }
    }

    fn pull_video_frame(&mut self) -> Result<(), PlaybackError> {
        if let Some(video) = &mut self.video {
            video.pending = None;
        }
        let stream = mf::stream(MF_SOURCE_READER_FIRST_VIDEO_STREAM);
        for _ in 0..30 {
            match self.read_sample(stream)? {
                SampleRead::Eos => {
                    if let Some(video) = &mut self.video {
                        video.eos = true;
                    }
                    return Ok(());
                }
                SampleRead::Empty => continue,
                SampleRead::FormatChanged(data) => {
                    self.refresh_video_format()?;
                    if let Some(SampleData { bytes, time }) = data {
                        self.store_video_frame(&bytes, time);
                        return Ok(());
                    }
                }
                SampleRead::Data(SampleData { bytes, time }) => {
                    self.store_video_frame(&bytes, time);
                    return Ok(());
                }
            }
        }
        Ok(())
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
                .map_err(|_| PlaybackError::OpenFailed)?;
        }
        if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 {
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
        let mut audio = AudioStream::new(44100, 2);
        audio.pending.extend([1, 2, 3, 4]);

        assert!(!audio.update_format(44100, 2));
        assert_eq!(audio.pending.len(), 4);

        assert!(audio.update_format(48000, 6));
        assert_eq!(audio.sample_rate, 48000);
        assert_eq!(audio.channels, 6);
        assert!(audio.pending.is_empty());

        assert!(audio.update_format(48000, 2));
        assert_eq!(audio.sample_rate, 48000);
        assert_eq!(audio.channels, 2);
    }
}
