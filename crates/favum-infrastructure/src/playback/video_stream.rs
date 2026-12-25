use super::{PlaybackError, mf};
use std::sync::Arc;
use windows::Win32::Media::MediaFoundation::{
    IMFMediaType, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE,
};
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct VideoFormat {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) stride: i32,
    pub(super) frame_duration: f64,
}

pub(super) struct VideoStream {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) stride: i32,
    pub(super) pending: Option<PendingVideo>,
    pub(super) frame_duration: f64,
    pub(super) last_time: f64,
    pub(super) started: bool,
    pub(super) first_frame: Option<Arc<Vec<u8>>>,
    pub(super) eos: bool,
}

impl VideoStream {
    pub(super) fn new(format: VideoFormat) -> Self {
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

    pub(super) fn format(&self) -> VideoFormat {
        VideoFormat {
            width: self.width,
            height: self.height,
            stride: self.stride,
            frame_duration: self.frame_duration,
        }
    }

    pub(super) fn update_format(&mut self, format: VideoFormat) {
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

    pub(super) fn reset_for_seek(&mut self, seconds: f64) {
        self.pending = None;
        self.eos = false;
        self.last_time = seconds.max(0.);
        self.started = false;
    }

    pub(super) fn normalized_time(&self, time: f64) -> f64 {
        if !self.started || time > self.last_time {
            time.max(0.)
        } else {
            self.last_time + self.frame_duration
        }
    }

    pub(super) fn pack_frame_with(format: VideoFormat, mut bytes: Vec<u8>) -> Option<Vec<u8>> {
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
        if stride >= 0 && src_stride == row_bytes {
            bytes.truncate(total);
            return Some(bytes);
        }
        let mut out = Vec::with_capacity(total);
        for y in 0..height {
            let src_y = if stride < 0 { height - 1 - y } else { y };
            let src = src_y * src_stride;
            out.extend_from_slice(&bytes[src..src + row_bytes]);
        }
        Some(out)
    }
}

pub(super) struct PendingVideo {
    pub(super) bytes: Vec<u8>,
    pub(super) time: f64,
}

pub(super) fn resolve_video_stride(
    width: u32,
    default_stride: Option<u32>,
) -> Result<i32, PlaybackError> {
    match default_stride {
        Some(value) => Ok(value as i32),
        None => width
            .checked_mul(4)
            .and_then(|v| i32::try_from(v).ok())
            .ok_or(PlaybackError::UnsupportedFile),
    }
}

pub(super) fn video_format_from_attributes(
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

pub(super) fn read_video_format(media_type: &IMFMediaType) -> Result<VideoFormat, PlaybackError> {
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
