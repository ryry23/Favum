mod cover;

use pixhive_application::ports::MediaSnapshot;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

type Wake = Arc<dyn Fn() + Send + Sync>;

enum Command {
    Open {
        generation: u64,
        root: PathBuf,
        path: PathBuf,
    },
    Play,
    Pause,
    Seek(f64),
    Volume(f32),
    Stop,
    Shutdown,
}

pub struct MediaPlayer {
    tx: mpsc::Sender<Command>,
    snapshot: Arc<Mutex<MediaSnapshot>>,
}

impl MediaPlayer {
    pub fn new(wake: Wake) -> Self {
        let (tx, rx) = mpsc::channel();
        let snapshot = Arc::new(Mutex::new(MediaSnapshot::default()));
        let shared = snapshot.clone();
        thread::spawn(move || run(rx, shared, wake));
        Self { tx, snapshot }
    }
    pub fn open(&self, generation: u64, root: PathBuf, path: PathBuf) {
        let _ = self.tx.send(Command::Open {
            generation,
            root,
            path,
        });
    }
    pub fn play(&self) {
        let _ = self.tx.send(Command::Play);
    }
    pub fn pause(&self) {
        let _ = self.tx.send(Command::Pause);
    }
    pub fn seek(&self, seconds: f64) {
        let _ = self.tx.send(Command::Seek(seconds));
    }
    pub fn stop(&self) {
        let _ = self.tx.send(Command::Stop);
    }
    pub fn set_volume(&self, volume: f32) {
        let _ = self.tx.send(Command::Volume(volume));
    }
    pub fn snapshot(&self) -> MediaSnapshot {
        self.snapshot.lock().unwrap().clone()
    }
}

impl Drop for MediaPlayer {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Shutdown);
    }
}

const MEDIA_EXT: &[&str] = &[
    "mp3", "wav", "wma", "m4a", "aac", "mp4", "m4v", "mov", "wmv", "avi", "3gp", "mkv",
];

pub(super) fn is_media(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            MEDIA_EXT
                .iter()
                .any(|known| ext.eq_ignore_ascii_case(known))
        })
}

fn run(rx: mpsc::Receiver<Command>, snapshot: Arc<Mutex<MediaSnapshot>>, wake: Wake) {
    #[cfg(windows)]
    let mut engine = engine::Engine::start();
    #[cfg(not(windows))]
    let mut engine = ();
    let mut session: Option<Session> = None;
    let mut volume = 1.0f32;
    loop {
        let playing = session.as_ref().is_some_and(|s| s.playing);
        let command = if playing {
            match rx.recv_timeout(Duration::from_millis(8)) {
                Ok(command) => Some(command),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match rx.recv() {
                Ok(command) => Some(command),
                Err(_) => break,
            }
        };
        match command {
            Some(Command::Shutdown) => break,
            Some(Command::Open {
                generation,
                root,
                path,
            }) => {
                session = None;
                publish(
                    &snapshot,
                    MediaSnapshot {
                        generation: pixhive_application::ids::Generation::new(generation),
                        path: path.clone(),
                        volume,
                        ..Default::default()
                    },
                    &wake,
                );
                match open_session(&mut engine, generation, &root, &path) {
                    Ok(mut opened) => {
                        opened.set_volume(volume);
                        publish(&snapshot, opened.snapshot(volume), &wake);
                        session = Some(opened);
                    }
                    Err(error) => publish(
                        &snapshot,
                        MediaSnapshot {
                            generation: pixhive_application::ids::Generation::new(generation),
                            path,
                            ready: true,
                            error: Some(pixhive_application::error::ViewerError::FileUnavailable(
                                Some(error),
                            )),
                            volume,
                            ..Default::default()
                        },
                        &wake,
                    ),
                }
            }
            Some(Command::Play) => {
                if let Some(session) = session.as_mut()
                    && session.error.is_none()
                {
                    if session.ended() {
                        let _ = session.seek(0.);
                    }
                    if let Err(error) = session.play() {
                        session.error = Some(error);
                    }
                    publish(&snapshot, session.snapshot(volume), &wake);
                }
            }
            Some(Command::Pause) => {
                if let Some(session) = session.as_mut() {
                    session.pause();
                    publish(&snapshot, session.snapshot(volume), &wake);
                }
            }
            Some(Command::Seek(seconds)) => {
                if let Some(session) = session.as_mut()
                    && session.error.is_none()
                {
                    if let Err(error) = session.seek(seconds) {
                        session.error = Some(error);
                    }
                    publish(&snapshot, session.snapshot(volume), &wake);
                }
            }
            Some(Command::Volume(next)) => {
                volume = pixhive_application::ports::clamp_volume(next);
                if let Some(session) = session.as_mut() {
                    session.set_volume(volume);
                    publish(&snapshot, session.snapshot(volume), &wake);
                } else {
                    let mut current = snapshot.lock().unwrap().clone();
                    current.volume = volume;
                    publish(&snapshot, current, &wake);
                }
            }
            Some(Command::Stop) => {
                session = None;
                publish(
                    &snapshot,
                    MediaSnapshot {
                        volume,
                        ..Default::default()
                    },
                    &wake,
                );
            }
            None => {
                if let Some(session) = session.as_mut() {
                    if let Err(error) = session.advance() {
                        session.pause();
                        session.error = Some(error);
                    }
                    publish(&snapshot, session.snapshot(volume), &wake);
                }
            }
        }
    }
}

fn publish(snapshot: &Mutex<MediaSnapshot>, next: MediaSnapshot, wake: &Wake) {
    *snapshot.lock().unwrap() = next;
    wake();
}

struct Session {
    generation: u64,
    path: PathBuf,
    duration: f64,
    position: f64,
    playing: bool,
    has_video: bool,
    width: u32,
    height: u32,
    bgra: Option<Arc<Vec<u8>>>,
    frame_id: u64,
    error: Option<String>,
    #[cfg(windows)]
    inner: engine::Opened,
    clock: Option<Instant>,
    clock_origin: f64,
}

impl Session {
    fn snapshot(&self, volume: f32) -> MediaSnapshot {
        MediaSnapshot {
            generation: pixhive_application::ids::Generation::new(self.generation),
            path: self.path.clone(),
            duration: self.duration,
            position: self.position.min(self.duration.max(0.)),
            playing: self.playing,
            ended: self.ended(),
            has_video: self.has_video,
            width: self.width,
            height: self.height,
            bgra: self.bgra.clone(),
            frame_id: self.frame_id,
            error: self
                .error
                .clone()
                .map(|_| pixhive_application::error::ViewerError::PlaybackUnavailable),
            ready: true,
            volume,
        }
    }
    fn set_volume(&mut self, volume: f32) {
        #[cfg(windows)]
        self.inner.set_volume(volume);
        #[cfg(not(windows))]
        let _ = volume;
    }
    fn ended(&self) -> bool {
        self.duration > 0. && self.position >= self.duration - 0.05
    }
    fn play(&mut self) -> Result<(), String> {
        #[cfg(windows)]
        self.inner.start_audio()?;
        self.playing = true;
        self.clock = Some(Instant::now());
        self.clock_origin = self.position;
        Ok(())
    }
    fn pause(&mut self) {
        self.sync_clock();
        self.playing = false;
        self.clock = None;
        #[cfg(windows)]
        self.inner.stop_audio();
    }
    fn seek(&mut self, seconds: f64) -> Result<(), String> {
        let playing = self.playing;
        self.pause();
        let target = seconds.clamp(0., self.duration.max(0.));
        #[cfg(windows)]
        self.inner.seek(
            target,
            &mut self.bgra,
            &mut self.frame_id,
            &mut self.width,
            &mut self.height,
        )?;
        self.position = target;
        if playing {
            self.play()?;
        }
        Ok(())
    }
    fn advance(&mut self) -> Result<(), String> {
        self.sync_clock();
        #[cfg(windows)]
        {
            self.inner.pump(
                self.position,
                &mut self.bgra,
                &mut self.frame_id,
                &mut self.width,
                &mut self.height,
            )?;
            if self.inner.ended {
                self.position = self.duration;
                self.pause();
            }
        }
        #[cfg(not(windows))]
        {
            self.pause();
        }
        Ok(())
    }
    fn sync_clock(&mut self) {
        if let Some(start) = self.clock {
            self.position = (self.clock_origin + start.elapsed().as_secs_f64()).min(self.duration);
        }
    }
}

fn open_session(
    engine: &mut engine::Engine,
    generation: u64,
    root: &Path,
    path: &Path,
) -> Result<Session, String> {
    if !super::filesystem::valid(root, path) || !is_media(path) {
        return Err("ファイルを開けません".into());
    }
    #[cfg(windows)]
    {
        let opened = engine.open(path)?;
        let (width, height, first_frame) = if !opened.has_video && cover::is_audio(path) {
            match cover::extract_cover(path) {
                Some((w, h, bgra)) => (w, h, Some(Arc::new(bgra))),
                None => (0, 0, None),
            }
        } else {
            (opened.width, opened.height, opened.first_frame.clone())
        };
        let mut session = Session {
            generation,
            path: path.to_path_buf(),
            duration: opened.duration,
            position: 0.,
            playing: false,
            has_video: opened.has_video,
            width,
            height,
            bgra: first_frame.clone(),
            frame_id: u64::from(first_frame.is_some()),
            error: None,
            inner: opened,
            clock: None,
            clock_origin: 0.,
        };
        session.position = 0.;
        Ok(session)
    }
    #[cfg(not(windows))]
    {
        let _ = (engine, generation);
        Err("この環境では再生できません".into())
    }
}

#[cfg(windows)]
mod engine {
    use super::is_media;
    use std::{collections::VecDeque, path::Path, sync::Arc};
    use windows::{
        Win32::{
            Media::{
                Audio::{
                    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
                    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioClient, IAudioRenderClient,
                    IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, WAVE_FORMAT_PCM,
                    WAVEFORMATEX, eConsole, eRender,
                },
                MediaFoundation::{
                    IMFAttributes, IMFMediaType, IMFSample, IMFSourceReader,
                    MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_NUM_CHANNELS,
                    MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE,
                    MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_PD_DURATION,
                    MF_SOURCE_READER_ANY_STREAM, MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING,
                    MF_SOURCE_READER_FIRST_AUDIO_STREAM, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
                    MF_SOURCE_READER_MEDIASOURCE, MF_SOURCE_READERF_ENDOFSTREAM, MF_VERSION,
                    MFAudioFormat_PCM, MFCreateAttributes, MFCreateMediaType,
                    MFCreateSourceReaderFromURL, MFMediaType_Audio, MFMediaType_Video,
                    MFSTARTUP_FULL, MFShutdown, MFStartup, MFVideoFormat_RGB32,
                },
            },
            System::Com::{
                CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
                StructuredStorage::PROPVARIANT,
            },
            System::Variant::{VT_I8, VT_UI8},
        },
        core::{GUID, HSTRING},
    };

    pub struct Engine {
        started: bool,
    }
    impl Engine {
        pub fn start() -> Self {
            // SAFETY: playback thread owns COM and Media Foundation for its lifetime.
            let started = unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                MFStartup(MF_VERSION, MFSTARTUP_FULL).is_ok()
            };
            Self { started }
        }
        pub fn open(&mut self, path: &Path) -> Result<Opened, String> {
            if !self.started {
                return Err("再生できません".into());
            }
            if !is_media(path) {
                return Err("ファイルを開けません".into());
            }
            Opened::open(path)
        }
    }
    impl Drop for Engine {
        fn drop(&mut self) {
            if self.started {
                // SAFETY: this thread started Media Foundation and COM.
                unsafe {
                    let _ = MFShutdown();
                    CoUninitialize();
                }
            }
        }
    }

    pub struct Opened {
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

    impl Opened {
        fn open(path: &Path) -> Result<Self, String> {
            let simplified = dunce::simplified(path);
            let url = HSTRING::from(simplified.as_os_str());
            // SAFETY: URL is a live wide string on the playback thread after MFStartup.
            let reader = unsafe {
                let attributes =
                    reader_attributes().map_err(|_| "ファイルを開けません".to_string())?;
                MFCreateSourceReaderFromURL(&url, &attributes)
                    .map_err(|_| "ファイルを開けません".to_string())?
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
                return Err("ファイルを開けません".into());
            }
            Ok(opened)
        }
        fn configure(&mut self) -> Result<(), String> {
            let video = stream(MF_SOURCE_READER_FIRST_VIDEO_STREAM);
            let audio = stream(MF_SOURCE_READER_FIRST_AUDIO_STREAM);
            // SAFETY: reader was created on this playback thread.
            unsafe {
                if self.reader.GetNativeMediaType(video, 0).is_ok() {
                    self.reader
                        .SetStreamSelection(video, true)
                        .map_err(|_| "ファイルを開けません".to_string())?;
                    let media_type = MFCreateMediaType().map_err(|_| "ファイルを開けません")?;
                    media_type
                        .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                        .map_err(|_| "ファイルを開けません")?;
                    media_type
                        .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
                        .map_err(|_| "ファイルを開けません")?;
                    self.reader
                        .SetCurrentMediaType(video, None, &media_type)
                        .map_err(|_| "このファイルは再生できません".to_string())?;
                    let current = self
                        .reader
                        .GetCurrentMediaType(video)
                        .map_err(|_| "このファイルは再生できません".to_string())?;
                    let packed = current
                        .GetUINT64(&MF_MT_FRAME_SIZE)
                        .map_err(|_| "このファイルは再生できません".to_string())?;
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
                        return Err("このファイルは再生できません".into());
                    }
                    self.has_video = true;
                    self.video_eos = false;
                } else {
                    let _ = self.reader.SetStreamSelection(video, false);
                }
                if self.reader.GetNativeMediaType(audio, 0).is_ok() {
                    self.reader
                        .SetStreamSelection(audio, true)
                        .map_err(|_| "ファイルを開けません".to_string())?;
                    let native = self
                        .reader
                        .GetNativeMediaType(audio, 0)
                        .map_err(|_| "ファイルを開けません".to_string())?;
                    let rate = native
                        .GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)
                        .unwrap_or(44100);
                    let channels = native.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(2) as u16;
                    let media_type = pcm_type(rate, channels)?;
                    self.reader
                        .SetCurrentMediaType(audio, None, &media_type)
                        .map_err(|_| "このファイルは再生できません".to_string())?;
                    let current = self
                        .reader
                        .GetCurrentMediaType(audio)
                        .map_err(|_| "このファイルは再生できません".to_string())?;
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
                    .GetPresentationAttribute(stream(MF_SOURCE_READER_MEDIASOURCE), &MF_PD_DURATION)
                    .ok()?
            };
            let ticks = variant_u64(&value)?;
            Some(ticks as f64 / 10_000_000.)
        }
        pub fn start_audio(&mut self) -> Result<(), String> {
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
        pub fn set_volume(&mut self, volume: f32) {
            self.volume = pixhive_application::ports::clamp_volume(volume);
            if let Some(audio) = &mut self.audio {
                audio.set_volume(self.volume);
            }
        }
        pub fn stop_audio(&mut self) {
            if let Some(audio) = &self.audio {
                audio.stop();
            }
        }
        pub fn seek(
            &mut self,
            seconds: f64,
            frame: &mut Option<Arc<Vec<u8>>>,
            frame_id: &mut u64,
            width: &mut u32,
            height: &mut u32,
        ) -> Result<(), String> {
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
                    .Flush(stream(MF_SOURCE_READER_ANY_STREAM))
                    .map_err(|_| "再生位置を変更できません".to_string())?;
                self.reader
                    .SetCurrentPosition(&GUID::zeroed(), &position)
                    .map_err(|_| "再生位置を変更できません".to_string())?;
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
        pub fn pump(
            &mut self,
            position: f64,
            frame: &mut Option<Arc<Vec<u8>>>,
            frame_id: &mut u64,
            width: &mut u32,
            height: &mut u32,
        ) -> Result<(), String> {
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
        fn fill_audio(&mut self) -> Result<(), String> {
            let Some(audio) = &self.audio else {
                return Ok(());
            };
            while !self.audio_eos && self.pending_audio.len() < audio.bytes_per_second() / 2 {
                match self.read_sample(stream(MF_SOURCE_READER_FIRST_AUDIO_STREAM))? {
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
        ) -> Result<(), String> {
            let mut shown = false;
            for _ in 0..32 {
                self.ensure_pending_video()?;
                let Some(pending) = self.pending_video.as_ref() else {
                    break;
                };
                if !super::video_frame_due(pending.time, position) {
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
        fn pull_video_frame(&mut self) -> Result<(), String> {
            self.pending_video = None;
            for _ in 0..30 {
                match self.read_sample(stream(MF_SOURCE_READER_FIRST_VIDEO_STREAM))? {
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
        fn ensure_pending_video(&mut self) -> Result<(), String> {
            if self.pending_video.is_some() || self.video_eos {
                return Ok(());
            }
            match self.read_sample(stream(MF_SOURCE_READER_FIRST_VIDEO_STREAM))? {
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
        fn read_sample(&self, stream: u32) -> Result<SampleRead, String> {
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
                    .map_err(|_| "ファイルを開けません".to_string())?;
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                return Ok(SampleRead::Eos);
            }
            let Some(sample) = sample else {
                return Ok(SampleRead::Empty);
            };
            Ok(SampleRead::Data {
                bytes: sample_bytes(&sample)?,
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

    enum SampleRead {
        Eos,
        Empty,
        Data { bytes: Vec<u8>, time: f64 },
    }

    struct AudioOut {
        client: IAudioClient,
        render: IAudioRenderClient,
        session_volume: Option<ISimpleAudioVolume>,
        buffer_frames: u32,
        block_align: u16,
        sample_rate: u32,
        volume: f32,
    }
    impl AudioOut {
        fn open(sample_rate: u32, channels: u16) -> Result<Self, String> {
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
                        .map_err(|_| "音声を再生できません".to_string())?;
                let device = enumerator
                    .GetDefaultAudioEndpoint(eRender, eConsole)
                    .map_err(|_| "音声を再生できません".to_string())?;
                let client: IAudioClient = device
                    .Activate(CLSCTX_ALL, None)
                    .map_err(|_| "音声を再生できません".to_string())?;
                client
                    .Initialize(
                        AUDCLNT_SHAREMODE_SHARED,
                        AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                            | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                        2_000_000,
                        0,
                        &format,
                        None,
                    )
                    .map_err(|_| "音声を再生できません".to_string())?;
                let render = client
                    .GetService::<IAudioRenderClient>()
                    .map_err(|_| "音声を再生できません".to_string())?;
                let session_volume = client.GetService::<ISimpleAudioVolume>().ok();
                let buffer_frames = client
                    .GetBufferSize()
                    .map_err(|_| "音声を再生できません".to_string())?;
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
        fn set_volume(&mut self, volume: f32) {
            self.volume = pixhive_application::ports::clamp_volume(volume);
            if let Some(session) = &self.session_volume {
                // SAFETY: session volume belongs to this initialized audio client on the playback thread.
                let _ = unsafe { session.SetMasterVolume(self.volume, std::ptr::null()) };
            }
        }
        fn start(&self) -> Result<(), String> {
            // SAFETY: client was initialized on this playback thread.
            unsafe { self.client.Start() }.map_err(|_| "音声を再生できません".into())
        }
        fn stop(&self) {
            // SAFETY: client was initialized on this playback thread.
            unsafe {
                let _ = self.client.Stop();
            }
        }
        fn bytes_per_second(&self) -> usize {
            self.sample_rate as usize * self.block_align as usize
        }
        fn drained(&self) -> bool {
            // SAFETY: client was initialized on this playback thread.
            unsafe { self.client.GetCurrentPadding() }.unwrap_or(0) == 0
        }
        fn write(&self, pending: &mut VecDeque<u8>) -> Result<(), String> {
            // SAFETY: render client belongs to this initialized audio client on the playback thread.
            unsafe {
                let padding = self
                    .client
                    .GetCurrentPadding()
                    .map_err(|_| "音声を再生できません".to_string())?;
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
                    .map_err(|_| "音声を再生できません".to_string())?;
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
                    .map_err(|_| "音声を再生できません".to_string())?;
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

    fn reader_attributes() -> windows::core::Result<IMFAttributes> {
        let mut attributes = None;
        // SAFETY: out pointer is a stack local on the playback thread.
        unsafe {
            MFCreateAttributes(&mut attributes, 1)?;
        }
        let attributes = attributes.ok_or_else(windows::core::Error::from_win32)?;
        // SAFETY: attributes were just created on this thread.
        unsafe {
            attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
        }
        Ok(attributes)
    }
    fn pcm_type(rate: u32, channels: u16) -> Result<IMFMediaType, String> {
        // SAFETY: media type is created on the playback thread.
        unsafe {
            let media_type = MFCreateMediaType().map_err(|_| "ファイルを開けません")?;
            media_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
                .map_err(|_| "ファイルを開けません")?;
            media_type
                .SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)
                .map_err(|_| "ファイルを開けません")?;
            media_type
                .SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)
                .map_err(|_| "ファイルを開けません")?;
            media_type
                .SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, u32::from(channels.max(1)))
                .map_err(|_| "ファイルを開けません")?;
            media_type
                .SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)
                .map_err(|_| "ファイルを開けません")?;
            Ok(media_type)
        }
    }
    fn sample_bytes(sample: &IMFSample) -> Result<Vec<u8>, String> {
        // SAFETY: sample was returned by ReadSample on this playback thread.
        unsafe {
            let buffer = sample
                .ConvertToContiguousBuffer()
                .map_err(|_| "ファイルを開けません".to_string())?;
            let mut ptr = std::ptr::null_mut();
            let mut length = 0u32;
            buffer
                .Lock(&mut ptr, None, Some(&mut length))
                .map_err(|_| "ファイルを開けません".to_string())?;
            let bytes = std::slice::from_raw_parts(ptr, length as usize).to_vec();
            let _ = buffer.Unlock();
            Ok(bytes)
        }
    }
    fn variant_u64(value: &PROPVARIANT) -> Option<u64> {
        // SAFETY: PROPVARIANT was returned by Media Foundation on this thread.
        unsafe {
            let vt = value.Anonymous.Anonymous.vt;
            if vt == VT_UI8 {
                Some(value.Anonymous.Anonymous.Anonymous.uhVal)
            } else if vt == VT_I8 {
                Some(value.Anonymous.Anonymous.Anonymous.hVal as u64)
            } else {
                None
            }
        }
    }
    fn stream(value: windows::Win32::Media::MediaFoundation::MF_SOURCE_READER_CONSTANTS) -> u32 {
        value.0 as u32
    }
}

#[cfg(not(windows))]
mod engine {
    pub struct Engine;
    impl Engine {
        pub fn start() -> Self {
            Self
        }
    }
}

fn video_frame_due(time: f64, position: f64) -> bool {
    time <= position
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supported_media_extensions_are_listed() {
        for name in [
            "a.MP3", "b.mp4", "c.wav", "d.WMA", "e.m4a", "f.aac", "g.m4v", "h.mov", "i.wmv",
            "j.avi", "k.3gp", "l.mkv", "m.MKV",
        ] {
            assert!(is_media(Path::new(name)), "{name}");
        }
        assert!(!is_media(Path::new("d.png")));
        assert!(!is_media(Path::new("e.webm")));
    }
    #[test]
    fn missing_media_fails_to_open() {
        let player = MediaPlayer::new(Arc::new(|| {}));
        player.open(
            1,
            PathBuf::from("missing-root"),
            PathBuf::from("missing.mp4"),
        );
        let started = Instant::now();
        loop {
            let snapshot = player.snapshot();
            if snapshot.ready {
                assert_eq!(
                    snapshot.error,
                    Some(pixhive_application::error::ViewerError::FileUnavailable(
                        Some("ファイルを開けません".into())
                    ))
                );
                break;
            }
            assert!(started.elapsed() < Duration::from_secs(3));
            thread::sleep(Duration::from_millis(10));
        }
    }
    #[cfg(windows)]
    #[test]
    fn unstarted_or_corrupt_media_reports_playback_error_messages() {
        let dir = std::env::temp_dir().join(format!("pixhive-playerr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let canonical = std::fs::canonicalize(&dir).unwrap();
        let broken = canonical.join("broken.mp4");
        std::fs::write(&broken, b"not a valid mp4").unwrap();

        let player = MediaPlayer::new(Arc::new(|| {}));
        player.open(2, canonical.clone(), broken);
        let started = Instant::now();
        loop {
            let snapshot = player.snapshot();
            if snapshot.ready {
                assert_eq!(
                    snapshot.error,
                    Some(pixhive_application::error::ViewerError::FileUnavailable(
                        Some("ファイルを開けません".into())
                    ))
                );
                break;
            }
            assert!(started.elapsed() < Duration::from_secs(3));
            thread::sleep(Duration::from_millis(10));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn video_frames_wait_until_their_timestamp() {
        assert!(!video_frame_due(0.033, 0.010));
        assert!(video_frame_due(0.033, 0.033));
        assert!(video_frame_due(0.033, 0.040));
    }
}
