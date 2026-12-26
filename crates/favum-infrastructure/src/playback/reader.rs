#[cfg(test)]
use super::sync::{PcmInputFormat, pcm_duration_seconds};
#[cfg(test)]
use super::video_stream::{resolve_video_stride, video_format_from_attributes};
use super::{
    PlaybackError,
    audio::AudioOut,
    audio_stream::{AudioStream, read_audio_format},
    mf,
    reader_config::{configure_streams, file_label},
    state::FrameSlot,
    video_stream::{PendingVideo, VideoFormat, VideoStream, read_video_format},
    worker::video_frame_due,
};
use std::{path::Path, sync::Arc};
use windows::{
    Win32::{
        Media::MediaFoundation::{
            IMFSourceReader, MF_PD_DURATION, MF_SOURCE_READER_ANY_STREAM,
            MF_SOURCE_READER_FIRST_AUDIO_STREAM, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
            MF_SOURCE_READER_MEDIASOURCE, MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED,
            MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READERF_ERROR, MF_SOURCE_READERF_STREAMTICK,
            MFCreateSourceReaderFromURL,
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
        let configured = configure_streams(&reader, &label)?;
        let mut opened = Self {
            reader,
            duration: 0.,
            ended: false,
            video: configured.video,
            audio: configured.audio,
            audio_failed: configured.audio_failed,
            volume: 1.,
        };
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
            open_and_start_audio_out(audio, self.volume)?;
        } else if let Some(out) = &audio.out {
            write_audio_pending(&mut audio.pending, audio.eos, out)?;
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
        frame: &mut FrameSlot,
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
            frame.clear_frame();
            self.pull_due_video(seconds, 240, frame)?;
            if frame.bgra.is_none() {
                let video = self.video.as_ref().expect("video stream");
                frame.set_dimensions(video.width, video.height);
            }
        }
        Ok(())
    }

    pub(super) fn pump(
        &mut self,
        position: f64,
        frame: &mut FrameSlot,
    ) -> Result<(), PlaybackError> {
        if self.audio.is_some() {
            self.fill_audio()?;
        }
        if self.video.is_some() {
            self.pull_due_video(position, 32, frame)?;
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
            open_and_start_audio_out(audio, self.volume)?;
        }
        Ok(())
    }

    fn fill_audio(&mut self) -> Result<(), PlaybackError> {
        self.enqueue_audio()?;
        if let Some(audio) = &mut self.audio
            && let Some(out) = &audio.out
        {
            write_audio_pending(&mut audio.pending, audio.eos, out)?;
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
        let mut slot = FrameSlot::default();
        self.pull_due_video(position, max_frames, &mut slot)?;
        if let Some(video) = &mut self.video {
            video.first_frame = slot.take_bgra();
        }
        Ok(())
    }

    fn pull_due_video(
        &mut self,
        position: f64,
        max_frames: u32,
        frame: &mut FrameSlot,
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
            frame.push(format.width, format.height, pixels);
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

fn write_audio_pending(
    pending: &mut std::collections::VecDeque<u8>,
    eos: bool,
    out: &AudioOut,
) -> Result<(), PlaybackError> {
    out.write(pending)?;
    if eos && pending.len() < out.block_align() {
        pending.clear();
    }
    Ok(())
}

fn open_and_start_audio_out(audio: &mut AudioStream, volume: f32) -> Result<(), PlaybackError> {
    let mut out = AudioOut::open(audio.sample_rate, audio.channels)?;
    out.set_volume(volume);
    write_audio_pending(&mut audio.pending, audio.eos, &out)?;
    out.start()?;
    audio.out = Some(out);
    Ok(())
}

#[cfg(test)]
#[path = "reader_tests.rs"]
mod tests;
