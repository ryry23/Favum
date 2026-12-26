use super::*;
use crate::playback::sync::pcm_block_align;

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
            width: 32,
            height: 24,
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
    let bright_frame = vec![255u8; spec.frame_bytes() as usize];
    let dark_frame = vec![32u8; spec.frame_bytes() as usize];
    for i in 0..spec.frames {
        let offset = (buf.len() - movi_data_start) as u32;
        buf.extend(b"00db");
        write_u32(buf, spec.frame_bytes());
        buf.extend_from_slice(if i % spec.fps == 0 {
            &bright_frame
        } else {
            &dark_frame
        });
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
    assert!(opened.take_video_info().2.is_some());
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
    assert!(opened.take_video_info().2.is_some());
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
    assert!(opened.take_video_info().2.is_none());
    opened.present_due_video(0.5, 32).unwrap();
    assert!(opened.take_video_info().2.is_some());
    opened.fill_audio().unwrap();
    let audio = opened.audio.as_ref().expect("video delay audio");
    let pending = pending_bytes(&opened);
    assert!(
        leading_silence_seconds(&pending, audio.sample_rate, audio.channels) < frame,
        "video delay should keep audio at the start"
    );

    let _ = std::fs::remove_dir_all(aligned.parent().unwrap());
}

#[test]
fn seek_clears_stale_frame_for_delayed_video() {
    let _engine = crate::playback::engine::Engine::start();
    let video_delay = write_temp_avi("video-delay-seek.avi", &test_avi(5, 0));
    let mut opened = Opened::open(&video_delay).expect("video delay avi");
    let mut frame = None;
    let mut frame_id = 0;
    let mut width = 0;
    let mut height = 0;

    opened
        .pull_due_video(0.6, 32, &mut frame, &mut frame_id, &mut width, &mut height)
        .unwrap();
    assert!(frame.is_some(), "expected a frame once past 0.5s delay");
    let prev_frame_id = frame_id;

    opened
        .seek(0.0, &mut frame, &mut frame_id, &mut width, &mut height)
        .unwrap();
    assert!(
        frame.is_none(),
        "seeking before delayed first frame must clear stale frame"
    );
    assert!(frame_id > prev_frame_id);

    let _ = std::fs::remove_file(video_delay);
}
