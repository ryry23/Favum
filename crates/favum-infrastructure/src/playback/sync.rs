const MAX_GAP_SECONDS: f64 = 30.;

pub(super) fn pcm_block_align(channels: u16) -> usize {
    usize::from(channels.max(1)).saturating_mul(2)
}

pub(super) fn pcm_bytes_for_seconds(seconds: f64, sample_rate: u32, channels: u16) -> usize {
    if !seconds.is_finite() || seconds <= 0. {
        return 0;
    }
    let frames = (seconds * f64::from(sample_rate.max(1))).round() as usize;
    frames.saturating_mul(pcm_block_align(channels))
}

pub(super) fn pcm_duration_seconds(bytes: usize, sample_rate: u32, channels: u16) -> f64 {
    let align = pcm_block_align(channels).max(1);
    let frames = bytes / align;
    frames as f64 / f64::from(sample_rate.max(1))
}

pub(super) fn sample_seconds(sample_rate: u32) -> f64 {
    1. / f64::from(sample_rate.max(1))
}

/// Place PCM onto the media timeline that ends at `queued_until`.
///
/// Returns the updated queued-until time after appending silence and samples.
pub(super) fn append_aligned_pcm(
    pending: &mut std::collections::VecDeque<u8>,
    queued_until: f64,
    sample_time: f64,
    bytes: &[u8],
    sample_rate: u32,
    channels: u16,
    max_time: f64,
) -> f64 {
    let align = pcm_block_align(channels);
    if align == 0 || bytes.len() < align {
        return queued_until;
    }
    let usable = bytes.len() - (bytes.len() % align);
    let bytes = &bytes[..usable];
    let duration = pcm_duration_seconds(bytes.len(), sample_rate, channels);
    let start = if sample_time.is_finite() {
        sample_time
    } else {
        queued_until
    };
    let end = start + duration;
    let epsilon = sample_seconds(sample_rate);
    if end <= queued_until + epsilon {
        return queued_until;
    }

    let mut cursor = queued_until;
    let mut payload = bytes;
    if start + epsilon < cursor {
        let skip = pcm_bytes_for_seconds(cursor - start, sample_rate, channels).min(payload.len());
        let skip = skip - (skip % align);
        payload = &payload[skip..];
        if payload.is_empty() {
            return cursor;
        }
    } else if start > cursor + epsilon {
        let gap_end = start.min(max_time.max(cursor));
        let gap = (gap_end - cursor).clamp(0., MAX_GAP_SECONDS);
        let silence = pcm_bytes_for_seconds(gap, sample_rate, channels);
        pending.extend(std::iter::repeat_n(0, silence));
        cursor += pcm_duration_seconds(silence, sample_rate, channels);
        if start > cursor + epsilon && cursor + MAX_GAP_SECONDS <= start {
            // Keep the timeline moving when a corrupt gap exceeds the silence cap.
            cursor = start;
        }
    }

    pending.extend(payload.iter().copied());
    cursor + pcm_duration_seconds(payload.len(), sample_rate, channels)
}

#[cfg(test)]
pub(super) fn media_time_from_audio_clock(origin: f64, elapsed: f64) -> f64 {
    origin.max(0.) + elapsed.max(0.)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    #[test]
    fn delayed_audio_is_prefixed_with_silence() {
        let mut pending = VecDeque::new();
        let tone = vec![1u8, 0, 2, 0];
        let queued = append_aligned_pcm(&mut pending, 0., 0.5, &tone, 4, 1, 4.);
        let silence = pcm_bytes_for_seconds(0.5, 4, 1);
        assert_eq!(pending.len(), silence + tone.len());
        assert!(pending.iter().take(silence).all(|byte| *byte == 0));
        assert_eq!(
            pending.iter().skip(silence).copied().collect::<Vec<_>>(),
            tone
        );
        assert!((queued - 0.5 - pcm_duration_seconds(tone.len(), 4, 1)).abs() < 1e-9);
    }

    #[test]
    fn aligned_audio_starts_without_leading_silence() {
        let mut pending = VecDeque::new();
        let tone = vec![9u8, 0, 8, 0];
        let queued = append_aligned_pcm(&mut pending, 0., 0., &tone, 4, 1, 4.);
        assert_eq!(pending.iter().copied().collect::<Vec<_>>(), tone);
        assert!((queued - pcm_duration_seconds(tone.len(), 4, 1)).abs() < 1e-9);
    }

    #[test]
    fn midstream_gap_inserts_silence_and_late_overlap_is_trimmed() {
        let mut pending = VecDeque::new();
        let first = vec![1u8, 0, 1, 0];
        let queued = append_aligned_pcm(&mut pending, 0., 0., &first, 4, 1, 4.);
        let second = vec![2u8, 0, 3, 0, 4, 0];
        let queued = append_aligned_pcm(&mut pending, queued, 1.0, &second, 4, 1, 4.);
        let gap = pcm_bytes_for_seconds(1.0 - pcm_duration_seconds(first.len(), 4, 1), 4, 1);
        assert!(pending.len() > first.len() + gap);
        assert!(
            pending
                .iter()
                .skip(first.len())
                .take(gap)
                .all(|byte| *byte == 0)
        );

        let overlap = vec![5u8, 0, 6, 0, 7, 0];
        let before = pending.len();
        let queued = append_aligned_pcm(&mut pending, queued, queued - 0.25, &overlap, 4, 1, 4.);
        assert!(pending.len() > before);
        assert!(queued > 1.0);
    }

    #[test]
    fn audio_clock_maps_from_playback_origin() {
        assert!((media_time_from_audio_clock(0., 0.5) - 0.5).abs() < 1e-9);
        assert!((media_time_from_audio_clock(2.0, 0.25) - 2.25).abs() < 1e-9);
    }
}
