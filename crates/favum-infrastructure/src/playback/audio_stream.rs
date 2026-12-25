use super::{
    PlaybackError,
    audio::AudioOut,
    mf,
    sync::{
        PcmInputFormat, append_aligned_pcm, convert_to_pcm16, pcm_block_align, pcm_duration_seconds,
    },
};
use std::collections::VecDeque;
use windows::Win32::Media::MediaFoundation::{
    IMFMediaType, MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_NUM_CHANNELS,
    MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_SUBTYPE,
};

pub(super) struct AudioStream {
    pub(super) out: Option<AudioOut>,
    pub(super) pending: VecDeque<u8>,
    pub(super) sample_rate: u32,
    pub(super) channels: u16,
    pub(super) input_format: PcmInputFormat,
    pub(super) clock_offset: f64,
    pub(super) last_clock: f64,
    pub(super) queued_until: f64,
    pub(super) eos: bool,
}

impl AudioStream {
    pub(super) fn new(sample_rate: u32, channels: u16, input_format: PcmInputFormat) -> Self {
        Self {
            out: None,
            pending: VecDeque::new(),
            sample_rate,
            channels,
            input_format,
            clock_offset: 0.,
            last_clock: 0.,
            queued_until: 0.,
            eos: false,
        }
    }

    pub(super) fn update_format(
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

    pub(super) fn reset_for_seek(&mut self, seconds: f64) {
        self.pending.clear();
        self.clock_offset = 0.;
        self.last_clock = 0.;
        self.queued_until = seconds.max(0.);
        self.eos = false;
    }

    pub(super) fn record_clock(&mut self, clock: f64) {
        if clock.is_finite() {
            self.last_clock = self.last_clock.max(clock);
        }
    }

    pub(super) fn advance_clock_offset(&mut self, clock: Option<f64>) {
        self.clock_offset += clock.unwrap_or(self.last_clock);
        self.last_clock = 0.;
    }

    pub(super) fn append_sample(&mut self, time: f64, bytes: &[u8], max_time: f64) {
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

    pub(super) fn bytes_per_second(&self) -> usize {
        self.out
            .as_ref()
            .map(AudioOut::bytes_per_second)
            .unwrap_or(self.sample_rate as usize * pcm_block_align(self.channels))
    }

    pub(super) fn drained(&self) -> bool {
        let pending_empty = match &self.out {
            Some(out) => self.pending.len() < out.block_align(),
            None => self.pending.is_empty(),
        };
        self.eos && pending_empty && self.out.as_ref().map(AudioOut::drained).unwrap_or(true)
    }
}

pub(super) fn parse_audio_channels(raw: u32) -> Result<u16, PlaybackError> {
    let channels = u16::try_from(raw).map_err(|_| PlaybackError::UnsupportedFile)?;
    if channels == 0 {
        return Err(PlaybackError::UnsupportedFile);
    }
    Ok(channels)
}

pub(super) fn read_audio_format(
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
        let raw_channels = media_type
            .GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)
            .unwrap_or(u32::from(fallback_channels));
        let channels = parse_audio_channels(raw_channels)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_audio_channels_rejects_zero_and_overflow() {
        assert_eq!(parse_audio_channels(0), Err(PlaybackError::UnsupportedFile));
        assert_eq!(
            parse_audio_channels(0x1_0000),
            Err(PlaybackError::UnsupportedFile)
        );
        assert_eq!(
            parse_audio_channels(u32::MAX),
            Err(PlaybackError::UnsupportedFile)
        );
        assert_eq!(parse_audio_channels(2), Ok(2));
        assert_eq!(parse_audio_channels(u16::MAX as u32), Ok(u16::MAX));
    }

    #[test]
    fn advance_clock_offset_falls_back_to_last_clock() {
        let mut audio = AudioStream::new(48000, 2, PcmInputFormat::I16);
        audio.record_clock(3.25);
        audio.advance_clock_offset(None);
        assert_eq!(audio.clock_offset, 3.25);
        assert_eq!(audio.last_clock, 0.0);

        audio.record_clock(1.0);
        audio.advance_clock_offset(Some(2.5));
        assert_eq!(audio.clock_offset, 5.75);
        assert_eq!(audio.last_clock, 0.0);
    }
}
