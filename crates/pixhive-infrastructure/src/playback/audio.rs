use super::PlaybackError;
use std::collections::VecDeque;
use windows::Win32::{
    Media::Audio::{
        AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
        AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioClient, IAudioRenderClient,
        IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, WAVE_FORMAT_PCM, WAVEFORMATEX,
        eConsole, eRender,
    },
    System::Com::{CLSCTX_ALL, CoCreateInstance},
};

pub(super) struct AudioOut {
    client: IAudioClient,
    render: IAudioRenderClient,
    session_volume: Option<ISimpleAudioVolume>,
    buffer_frames: u32,
    block_align: u16,
    sample_rate: u32,
    volume: f32,
}

impl AudioOut {
    pub(super) fn open(sample_rate: u32, channels: u16) -> Result<Self, PlaybackError> {
        let channels = channels.max(1);
        let block_align = channels * 2;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: channels,
            nSamplesPerSec: sample_rate.max(1),
            nAvgBytesPerSec: sample_rate.max(1) * u32::from(block_align),
            nBlockAlign: block_align,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        // SAFETY: enumerator and client are created on the playback thread after COM init.
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|_| PlaybackError::AudioFailed)?;
            let device = enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .map_err(|_| PlaybackError::AudioFailed)?;
            let client: IAudioClient = device
                .Activate(CLSCTX_ALL, None)
                .map_err(|_| PlaybackError::AudioFailed)?;
            client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                    2_000_000,
                    0,
                    &format,
                    None,
                )
                .map_err(|_| PlaybackError::AudioFailed)?;
            let render = client
                .GetService::<IAudioRenderClient>()
                .map_err(|_| PlaybackError::AudioFailed)?;
            let session_volume = client.GetService::<ISimpleAudioVolume>().ok();
            let buffer_frames = client
                .GetBufferSize()
                .map_err(|_| PlaybackError::AudioFailed)?;
            Ok(Self {
                client,
                render,
                session_volume,
                buffer_frames,
                block_align,
                sample_rate: sample_rate.max(1),
                volume: 1.,
            })
        }
    }

    pub(super) fn set_volume(&mut self, volume: f32) {
        self.volume = pixhive_application::ports::clamp_volume(volume);
        if let Some(session) = &self.session_volume {
            // SAFETY: session volume belongs to this initialized audio client on the playback thread.
            let _ = unsafe { session.SetMasterVolume(self.volume, std::ptr::null()) };
        }
    }

    pub(super) fn start(&self) -> Result<(), PlaybackError> {
        // SAFETY: client was initialized on this playback thread.
        unsafe { self.client.Start() }.map_err(|_| PlaybackError::AudioFailed)
    }

    pub(super) fn stop(&self) {
        // SAFETY: client was initialized on this playback thread.
        unsafe {
            let _ = self.client.Stop();
        }
    }

    pub(super) fn bytes_per_second(&self) -> usize {
        self.sample_rate as usize * self.block_align as usize
    }

    pub(super) fn drained(&self) -> bool {
        // SAFETY: client was initialized on this playback thread.
        unsafe { self.client.GetCurrentPadding() }.unwrap_or(0) == 0
    }

    pub(super) fn write(&self, pending: &mut VecDeque<u8>) -> Result<(), PlaybackError> {
        // SAFETY: render client belongs to this initialized audio client on the playback thread.
        unsafe {
            let padding = self
                .client
                .GetCurrentPadding()
                .map_err(|_| PlaybackError::AudioFailed)?;
            let available = self.buffer_frames.saturating_sub(padding);
            if available == 0 {
                return Ok(());
            }
            let want_bytes = available as usize * self.block_align as usize;
            let frames = if pending.len() >= self.block_align as usize {
                (pending.len().min(want_bytes) / self.block_align as usize) as u32
            } else {
                0
            };
            if frames == 0 {
                return Ok(());
            }
            let ptr = self
                .render
                .GetBuffer(frames)
                .map_err(|_| PlaybackError::AudioFailed)?;
            let bytes = frames as usize * self.block_align as usize;
            let dest = std::slice::from_raw_parts_mut(ptr, bytes);
            for slot in dest.iter_mut() {
                *slot = pending.pop_front().unwrap_or(0);
            }
            if self.session_volume.is_none() {
                scale_pcm(dest, self.volume);
            }
            self.render
                .ReleaseBuffer(frames, 0)
                .map_err(|_| PlaybackError::AudioFailed)?;
        }
        Ok(())
    }
}

fn scale_pcm(bytes: &mut [u8], volume: f32) {
    if (volume - 1.).abs() <= f32::EPSILON {
        return;
    }
    for sample in bytes.as_chunks_mut::<2>().0 {
        let value = i16::from_le_bytes(*sample);
        let scaled = (f32::from(value) * volume)
            .round()
            .clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16;
        *sample = scaled.to_le_bytes();
    }
}
