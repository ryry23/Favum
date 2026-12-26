use super::{PlaybackError, mf};
use std::collections::VecDeque;
use windows::Win32::{
    Media::Audio::{
        AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
        AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioClient, IAudioClock, IAudioRenderClient,
        IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, WAVE_FORMAT_PCM, WAVEFORMATEX,
        eConsole, eRender,
    },
    System::Com::{CLSCTX_ALL, CoCreateInstance},
};

pub(super) struct AudioOut {
    client: IAudioClient,
    render: IAudioRenderClient,
    clock: Option<(IAudioClock, u64)>,
    session_volume: Option<ISimpleAudioVolume>,
    buffer_frames: u32,
    block_align: u16,
    sample_rate: u32,
    volume: f32,
}

impl AudioOut {
    pub(super) fn open(sample_rate: u32, channels: u16) -> Result<Self, PlaybackError> {
        let channels = channels.max(1);
        let block_align = channels.checked_mul(2).ok_or(PlaybackError::AudioFailed)?;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: channels,
            nSamplesPerSec: sample_rate.max(1),
            nAvgBytesPerSec: sample_rate
                .max(1)
                .checked_mul(u32::from(block_align))
                .ok_or(PlaybackError::AudioFailed)?,
            nBlockAlign: block_align,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        // SAFETY: enumerator and client are created on the playback thread after COM init.
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|err| {
                    mf::log_error("WASAPI CoCreateInstance(MMDeviceEnumerator)", &err);
                    PlaybackError::AudioFailed
                })?;
            let device = enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .map_err(|err| {
                    mf::log_error("WASAPI GetDefaultAudioEndpoint", &err);
                    PlaybackError::AudioFailed
                })?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None).map_err(|err| {
                mf::log_error("WASAPI Activate(IAudioClient)", &err);
                PlaybackError::AudioFailed
            })?;
            client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                    2_000_000,
                    0,
                    &format,
                    None,
                )
                .map_err(|err| {
                    mf::log_error_with_context(
                        "WASAPI IAudioClient::Initialize",
                        &format!("rate={sample_rate}, ch={channels}"),
                        &err,
                    );
                    PlaybackError::AudioFailed
                })?;
            let render = client.GetService::<IAudioRenderClient>().map_err(|err| {
                mf::log_error("WASAPI GetService(IAudioRenderClient)", &err);
                PlaybackError::AudioFailed
            })?;
            let clock = client.GetService::<IAudioClock>().ok().and_then(|c| {
                let freq = c.GetFrequency().ok()?;
                (freq > 0).then_some((c, freq))
            });
            let session_volume = client.GetService::<ISimpleAudioVolume>().ok();
            let buffer_frames = client.GetBufferSize().map_err(|err| {
                mf::log_error("WASAPI GetBufferSize", &err);
                PlaybackError::AudioFailed
            })?;
            Ok(Self {
                client,
                render,
                clock,
                session_volume,
                buffer_frames,
                block_align,
                sample_rate: sample_rate.max(1),
                volume: 1.,
            })
        }
    }

    pub(super) fn set_volume(&mut self, volume: f32) {
        self.volume = favum_application::ports::clamp_volume(volume);
        if let Some(session) = &self.session_volume {
            // SAFETY: session volume belongs to this initialized audio client on the playback thread.
            let _ = unsafe { session.SetMasterVolume(self.volume, std::ptr::null()) };
        }
    }

    pub(super) fn start(&self) -> Result<(), PlaybackError> {
        // SAFETY: client was initialized on this playback thread.
        unsafe { self.client.Start() }.map_err(|err| {
            mf::log_error("WASAPI IAudioClient::Start", &err);
            PlaybackError::AudioFailed
        })
    }

    pub(super) fn pause(&self) {
        // SAFETY: client was initialized on this playback thread.
        unsafe {
            let _ = self.client.Stop();
        }
    }

    pub(super) fn stop(&self) {
        // SAFETY: client was initialized on this playback thread.
        unsafe {
            let _ = self.client.Stop();
            let _ = self.client.Reset();
        }
    }

    pub(super) fn block_align(&self) -> usize {
        usize::from(self.block_align.max(1))
    }

    pub(super) fn bytes_per_second(&self) -> usize {
        self.sample_rate as usize * self.block_align as usize
    }

    pub(super) fn drained(&self) -> bool {
        // SAFETY: client was initialized on this playback thread.
        unsafe { self.client.GetCurrentPadding() }.is_ok_and(|padding| padding == 0)
    }

    pub(super) fn clock_seconds(&self) -> Option<f64> {
        let (clock, freq) = self.clock.as_ref()?;
        let mut position = 0u64;
        // SAFETY: clock belongs to this initialized audio client on the playback thread.
        unsafe { clock.GetPosition(&mut position, None) }.ok()?;
        Some(position as f64 / *freq as f64)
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
            if ptr.is_null() {
                let _ = self.render.ReleaseBuffer(0, 0);
                return Err(PlaybackError::AudioFailed);
            }
            struct ReleaseGuard<'a> {
                render: &'a IAudioRenderClient,
                frames: u32,
                released: bool,
            }
            impl Drop for ReleaseGuard<'_> {
                fn drop(&mut self) {
                    if !self.released {
                        // SAFETY: ReleaseBuffer pairs with a successful GetBuffer on this thread.
                        unsafe {
                            let _ = self.render.ReleaseBuffer(0, 0);
                        }
                    }
                }
            }
            let mut guard = ReleaseGuard {
                render: &self.render,
                frames,
                released: false,
            };
            let bytes = frames as usize * self.block_align as usize;
            let dest = std::slice::from_raw_parts_mut(ptr, bytes);
            let (first, second) = pending.as_slices();
            let first_len = first.len().min(bytes);
            dest[..first_len].copy_from_slice(&first[..first_len]);
            let rest = bytes - first_len;
            if rest > 0 {
                let second_len = second.len().min(rest);
                dest[first_len..first_len + second_len].copy_from_slice(&second[..second_len]);
                dest[first_len + second_len..].fill(0);
            }
            pending.drain(..bytes.min(pending.len()));
            if self.session_volume.is_none() {
                scale_pcm(dest, self.volume);
            }
            guard.released = true;
            self.render
                .ReleaseBuffer(guard.frames, 0)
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
