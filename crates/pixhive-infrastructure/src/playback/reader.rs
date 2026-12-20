// Media Foundation の IMFSourceReader を扱う単一の責務（Opened）であり、
// 状態や補助関数と共有する内部フィールドが多いため1ファイルにまとめている（本体426行）。
use super::{PlaybackError, audio::AudioOut, mf, video_frame_due};
use std::{collections::VecDeque, path::Path, sync::Arc};
use windows::{
    Win32::{
        Media::MediaFoundation::{
            IMFSourceReader, MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND,
            MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE,
            MF_MT_SUBTYPE, MF_PD_DURATION, MF_SOURCE_READER_ANY_STREAM,
            MF_SOURCE_READER_FIRST_AUDIO_STREAM, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
            MF_SOURCE_READER_MEDIASOURCE, MF_SOURCE_READERF_ENDOFSTREAM, MFCreateMediaType,
            MFCreateSourceReaderFromURL, MFMediaType_Video, MFVideoFormat_RGB32,
        },
        System::{Com::StructuredStorage::PROPVARIANT, Variant::VT_I8},
    },
    core::{GUID, HSTRING},
};

pub(super) struct Opened {
    reader: IMFSourceReader,
    pub duration: f64,
    pub has_video: bool,
    has_audio: bool,
    pub width: u32,
    pub height: u32,
    stride: i32,
    audio: Option<AudioOut>,
    volume: f32,
    pending_audio: VecDeque<u8>,
    pending_video: Option<PendingVideo>,
    sample_rate: u32,
    channels: u16,
    frame_duration: f64,
    last_video_time: f64,
    video_started: bool,
    pub first_frame: Option<Arc<Vec<u8>>>,
    pub ended: bool,
    video_eos: bool,
    audio_eos: bool,
}

struct PendingVideo {
    pixels: Option<Vec<u8>>,
    time: f64,
}

enum SampleRead {
    Eos,
    Empty,
    Data { bytes: Vec<u8>, time: f64 },
}

impl Opened {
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
            has_video: false,
            has_audio: false,
            width: 0,
            height: 0,
            stride: 0,
            audio: None,
            volume: 1.,
            pending_audio: VecDeque::new(),
            pending_video: None,
            sample_rate: 0,
            channels: 0,
            frame_duration: 1. / 30.,
            last_video_time: 0.,
            video_started: false,
            first_frame: None,
            ended: false,
            video_eos: true,
            audio_eos: true,
        };
        opened.configure()?;
        opened.duration = opened.read_duration().unwrap_or(0.);
        if opened.has_video {
            opened.pull_video_frame()?;
        }
        if !opened.has_video && !opened.has_audio {
            return Err(PlaybackError::OpenFailed);
        }
        Ok(opened)
    }

    fn configure(&mut self) -> Result<(), PlaybackError> {
        let video = mf::stream(MF_SOURCE_READER_FIRST_VIDEO_STREAM);
        let audio = mf::stream(MF_SOURCE_READER_FIRST_AUDIO_STREAM);
        // SAFETY: reader was created on this playback thread.
        unsafe {
            if self.reader.GetNativeMediaType(video, 0).is_ok() {
                self.reader
                    .SetStreamSelection(video, true)
                    .map_err(|_| PlaybackError::OpenFailed)?;
                let media_type = MFCreateMediaType().map_err(|_| PlaybackError::OpenFailed)?;
                media_type
                    .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                    .map_err(|_| PlaybackError::OpenFailed)?;
                media_type
                    .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
                    .map_err(|_| PlaybackError::OpenFailed)?;
                self.reader
                    .SetCurrentMediaType(video, None, &media_type)
                    .map_err(|_| PlaybackError::UnsupportedFile)?;
                let current = self
                    .reader
                    .GetCurrentMediaType(video)
                    .map_err(|_| PlaybackError::UnsupportedFile)?;
                let packed = current
                    .GetUINT64(&MF_MT_FRAME_SIZE)
                    .map_err(|_| PlaybackError::UnsupportedFile)?;
                self.width = (packed >> 32) as u32;
                self.height = packed as u32;
                self.stride = current
                    .GetUINT32(&MF_MT_DEFAULT_STRIDE)
                    .map(|value| value as i32)
                    .unwrap_or((self.width * 4) as i32);
                if let Ok(rate) = current.GetUINT64(&MF_MT_FRAME_RATE) {
                    let numerator = (rate >> 32) as u32;
                    let denominator = rate as u32;
                    if numerator > 0 && denominator > 0 {
                        self.frame_duration = f64::from(denominator) / f64::from(numerator);
                    }
                }
                if self.width == 0 || self.height == 0 {
                    return Err(PlaybackError::UnsupportedFile);
                }
                self.has_video = true;
                self.video_eos = false;
            } else {
                let _ = self.reader.SetStreamSelection(video, false);
            }
            if self.reader.GetNativeMediaType(audio, 0).is_ok() {
                self.reader
                    .SetStreamSelection(audio, true)
                    .map_err(|_| PlaybackError::OpenFailed)?;
                let native = self
                    .reader
                    .GetNativeMediaType(audio, 0)
                    .map_err(|_| PlaybackError::OpenFailed)?;
                let rate = native
                    .GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)
                    .unwrap_or(44100);
                let channels = native.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(2) as u16;
                let media_type = mf::pcm_type(rate, channels)?;
                self.reader
                    .SetCurrentMediaType(audio, None, &media_type)
                    .map_err(|_| PlaybackError::UnsupportedFile)?;
                let current = self
                    .reader
                    .GetCurrentMediaType(audio)
                    .map_err(|_| PlaybackError::UnsupportedFile)?;
                self.sample_rate = current
                    .GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)
                    .unwrap_or(rate)
                    .max(1);
                self.channels = current
                    .GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)
                    .unwrap_or(u32::from(channels))
                    .max(1) as u16;
                self.has_audio = true;
                self.audio_eos = false;
            } else {
                let _ = self.reader.SetStreamSelection(audio, false);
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
        if !self.has_audio {
            return Ok(());
        }
        if self.audio.is_none() {
            let mut audio = AudioOut::open(self.sample_rate, self.channels)?;
            audio.set_volume(self.volume);
            self.audio = Some(audio);
        }
        if let Some(audio) = &self.audio {
            audio.start()?;
        }
        Ok(())
    }

    pub(super) fn set_volume(&mut self, volume: f32) {
        self.volume = pixhive_application::ports::clamp_volume(volume);
        if let Some(audio) = &mut self.audio {
            audio.set_volume(self.volume);
        }
    }

    pub(super) fn stop_audio(&mut self) {
        if let Some(audio) = &self.audio {
            audio.stop();
        }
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
        self.pending_audio.clear();
        self.pending_video = None;
        self.ended = false;
        self.video_eos = !self.has_video;
        self.audio_eos = !self.has_audio;
        self.last_video_time = seconds.max(0.);
        self.video_started = false;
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
        if self.has_video {
            self.pull_video_frame()?;
            *frame = self.first_frame.clone();
            *frame_id = frame_id.saturating_add(1);
            *width = self.width;
            *height = self.height;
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
        if self.has_audio {
            self.fill_audio()?;
        }
        if self.has_video {
            self.pull_due_video(position, frame, frame_id)?;
            *width = self.width;
            *height = self.height;
        }
        if self.video_eos && self.audio_eos && self.pending_audio.is_empty() {
            let drained = self.audio.as_ref().map(AudioOut::drained).unwrap_or(true);
            if drained {
                self.ended = true;
            }
        }
        Ok(())
    }

    fn fill_audio(&mut self) -> Result<(), PlaybackError> {
        let Some(audio) = &self.audio else {
            return Ok(());
        };
        while !self.audio_eos && self.pending_audio.len() < audio.bytes_per_second() / 2 {
            match self.read_sample(mf::stream(MF_SOURCE_READER_FIRST_AUDIO_STREAM))? {
                SampleRead::Eos => self.audio_eos = true,
                SampleRead::Empty => break,
                SampleRead::Data { bytes, .. } => self.pending_audio.extend(bytes),
            }
        }
        audio.write(&mut self.pending_audio)
    }

    fn pull_due_video(
        &mut self,
        position: f64,
        frame: &mut Option<Arc<Vec<u8>>>,
        frame_id: &mut u64,
    ) -> Result<(), PlaybackError> {
        let mut shown = false;
        for _ in 0..32 {
            self.ensure_pending_video()?;
            let Some(pending) = self.pending_video.as_ref() else {
                break;
            };
            if !video_frame_due(pending.time, position) {
                break;
            }
            let pending = self.pending_video.take().expect("pending video");
            self.last_video_time = pending.time;
            self.video_started = true;
            if let Some(pixels) = pending.pixels {
                self.first_frame = Some(Arc::new(pixels));
                *frame = self.first_frame.clone();
                shown = true;
            }
        }
        if shown {
            *frame_id = frame_id.saturating_add(1);
        }
        Ok(())
    }

    fn pull_video_frame(&mut self) -> Result<(), PlaybackError> {
        self.pending_video = None;
        for _ in 0..30 {
            match self.read_sample(mf::stream(MF_SOURCE_READER_FIRST_VIDEO_STREAM))? {
                SampleRead::Eos => {
                    self.video_eos = true;
                    return Ok(());
                }
                SampleRead::Empty => continue,
                SampleRead::Data { bytes, time } => {
                    self.last_video_time = self.normalized_video_time(time);
                    self.video_started = true;
                    if let Some(pixels) = self.pack_frame(&bytes) {
                        self.first_frame = Some(Arc::new(pixels));
                    }
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    fn ensure_pending_video(&mut self) -> Result<(), PlaybackError> {
        if self.pending_video.is_some() || self.video_eos {
            return Ok(());
        }
        match self.read_sample(mf::stream(MF_SOURCE_READER_FIRST_VIDEO_STREAM))? {
            SampleRead::Eos => self.video_eos = true,
            SampleRead::Empty => {}
            SampleRead::Data { bytes, time } => {
                self.pending_video = Some(PendingVideo {
                    pixels: self.pack_frame(&bytes),
                    time: self.normalized_video_time(time),
                });
            }
        }
        Ok(())
    }

    fn normalized_video_time(&self, time: f64) -> f64 {
        if !self.video_started || time > self.last_video_time {
            time.max(0.)
        } else {
            self.last_video_time + self.frame_duration
        }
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
        if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
            return Ok(SampleRead::Eos);
        }
        let Some(sample) = sample else {
            return Ok(SampleRead::Empty);
        };
        Ok(SampleRead::Data {
            bytes: mf::sample_bytes(&sample)?,
            time: timestamp as f64 / 10_000_000.,
        })
    }

    fn pack_frame(&self, bytes: &[u8]) -> Option<Vec<u8>> {
        let width = self.width as usize;
        let height = self.height as usize;
        let stride = if self.stride == 0 {
            (self.width * 4) as i32
        } else {
            self.stride
        };
        let src_stride = stride.unsigned_abs() as usize;
        if bytes.len() < src_stride.saturating_mul(height) || width == 0 || height == 0 {
            return None;
        }
        let mut out = vec![0u8; width * height * 4];
        for y in 0..height {
            let src_y = if stride < 0 { height - 1 - y } else { y };
            let src = src_y * src_stride;
            let dst = y * width * 4;
            out[dst..dst + width * 4].copy_from_slice(&bytes[src..src + width * 4]);
        }
        Some(out)
    }
}
