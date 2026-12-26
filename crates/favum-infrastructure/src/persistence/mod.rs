mod dto;

use dto::SettingsDto;
use favum_application::{ports::SettingsStore, settings::AppSettings};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

static PROCESS_ABORTING: AtomicBool = AtomicBool::new(false);

pub fn abort_settings_saves() {
    PROCESS_ABORTING.store(true, Ordering::Release);
}

fn is_aborted(flag: &AtomicBool) -> bool {
    thread::panicking() || PROCESS_ABORTING.load(Ordering::Acquire) || flag.load(Ordering::Acquire)
}

fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn data_dir() -> PathBuf {
    let base = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    choose_data_dir(&base)
}

fn choose_data_dir(base: &Path) -> PathBuf {
    let current = base.join("viewer-data");
    let previous = base.join("viewer-data-gpui");
    if !current.exists() && previous.is_dir() && std::fs::rename(&previous, &current).is_err() {
        return previous;
    }
    current
}

struct SaveSlot {
    pending: Option<AppSettings>,
    queued: u64,
    done: u64,
    #[cfg(test)]
    writes: u64,
    stop: bool,
    hurry: bool,
}

struct StoreInner {
    directory: PathBuf,
    slot: Arc<(Mutex<SaveSlot>, Condvar)>,
    aborted: Arc<AtomicBool>,
    writer: Mutex<Option<thread::JoinHandle<()>>>,
}

impl Drop for StoreInner {
    fn drop(&mut self) {
        let (lock, wake) = &*self.slot;
        let mut slot = lock_unpoisoned(lock);
        if is_aborted(&self.aborted) {
            slot.pending = None;
        }
        slot.hurry = true;
        slot.stop = true;
        wake.notify_one();
        drop(slot);
        if let Some(writer) = lock_unpoisoned(&self.writer).take() {
            let _ = writer.join();
        }
    }
}

#[derive(Clone)]
pub struct FileSettingsStore(Arc<StoreInner>);

impl FileSettingsStore {
    pub fn new(directory: PathBuf) -> Self {
        let slot = Arc::new((
            Mutex::new(SaveSlot {
                pending: None,
                queued: 0,
                done: 0,
                #[cfg(test)]
                writes: 0,
                stop: false,
                hurry: false,
            }),
            Condvar::new(),
        ));
        let aborted = Arc::new(AtomicBool::new(false));
        let shared = slot.clone();
        let writer_aborted = aborted.clone();
        let writing = directory.clone();
        let writer = thread::spawn(move || write_settings(writing, shared, writer_aborted));
        Self(Arc::new(StoreInner {
            directory,
            slot,
            aborted,
            writer: Mutex::new(Some(writer)),
        }))
    }

    #[cfg(test)]
    fn abort(&self) {
        self.0.aborted.store(true, Ordering::Release);
    }

    #[cfg(test)]
    fn flush(&self) {
        let (lock, wake) = &*self.0.slot;
        let mut slot = lock_unpoisoned(lock);
        let target = slot.queued;
        slot.hurry = true;
        wake.notify_one();
        while slot.done < target || slot.pending.is_some() {
            slot = wake.wait(slot).unwrap_or_else(|e| e.into_inner());
        }
        slot.hurry = false;
    }
}

fn write_settings(
    directory: PathBuf,
    slot: Arc<(Mutex<SaveSlot>, Condvar)>,
    aborted: Arc<AtomicBool>,
) {
    let (lock, wake) = &*slot;
    loop {
        let mut guard = lock_unpoisoned(lock);
        while guard.pending.is_none() && !guard.stop {
            guard = wake.wait(guard).unwrap_or_else(|e| e.into_inner());
        }
        if guard.pending.is_none() {
            break;
        }
        if !guard.hurry && !guard.stop {
            let deadline = std::time::Instant::now() + Duration::from_millis(1000);
            loop {
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                if remaining.is_zero() {
                    break;
                }
                let wait = remaining.min(Duration::from_millis(200));
                let (next, _timeout) = wake
                    .wait_timeout(guard, wait)
                    .unwrap_or_else(|e| e.into_inner());
                guard = next;
                if guard.hurry || guard.stop || is_aborted(&aborted) {
                    break;
                }
            }
        }
        let Some(settings) = guard.pending.take() else {
            break;
        };
        let mark = guard.queued;
        drop(guard);
        let wrote = if is_aborted(&aborted) {
            false
        } else {
            if let Err(err) = write_file(&directory, settings, &aborted) {
                eprintln!("failed to save settings: {err}");
            }
            true
        };
        let mut guard = lock_unpoisoned(lock);
        #[cfg(test)]
        if wrote {
            guard.writes += 1;
        }
        #[cfg(not(test))]
        let _ = wrote;
        if guard.done < mark {
            guard.done = mark;
        }
        wake.notify_all();
        if guard.stop && guard.pending.is_none() {
            break;
        }
    }
}

fn write_file(directory: &Path, settings: AppSettings, aborted: &AtomicBool) -> Result<(), String> {
    if is_aborted(aborted) {
        return Err("aborted settings update during panic".into());
    }
    std::fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    let text = ron::to_string(&SettingsDto::from(settings)).map_err(|e| e.to_string())?;
    use std::io::Write;
    let temp = directory.join(format!("app-settings.{}.ron.tmp", std::process::id()));
    {
        let mut file = std::fs::File::create(&temp).map_err(|e| e.to_string())?;
        file.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
    }
    std::fs::rename(temp, directory.join("app-settings.ron")).map_err(|e| e.to_string())
}

fn decode_settings(text: &str) -> Result<AppSettings, favum_application::error::ViewerError> {
    use favum_application::error::ViewerError;
    let mut settings: AppSettings = ron::from_str::<SettingsDto>(text)
        .map(Into::into)
        .map_err(|e| ViewerError::SettingsLoad(e.to_string()))?;
    settings.roots = dto::canonical_roots(settings.roots);
    Ok(settings)
}

impl SettingsStore for FileSettingsStore {
    fn load(&mut self) -> Result<AppSettings, favum_application::error::ViewerError> {
        use favum_application::error::ViewerError;
        let path = self.0.directory.join("app-settings.ron");
        match std::fs::read_to_string(&path) {
            Ok(text) => return decode_settings(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(ViewerError::SettingsLoad(e.to_string())),
        }
        let legacy = self.0.directory.join("settings.ron");
        let text = match std::fs::read_to_string(&legacy) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(AppSettings::default());
            }
            Err(e) => return Err(ViewerError::SettingsLoad(e.to_string())),
        };
        let map: HashMap<String, String> =
            ron::from_str(&text).map_err(|e| ViewerError::SettingsLoad(e.to_string()))?;
        match map.get("settings") {
            Some(s) => decode_settings(s),
            None => Ok(AppSettings::default()),
        }
    }

    fn save(
        &mut self,
        settings: &AppSettings,
    ) -> Result<(), favum_application::error::ViewerError> {
        use favum_application::error::ViewerError;
        if is_aborted(&self.0.aborted) {
            return Err(ViewerError::SettingsSave(
                "aborted settings update during panic".into(),
            ));
        }
        let (lock, wake) = &*self.0.slot;
        let mut slot = lock_unpoisoned(lock);
        slot.pending = Some(settings.clone());
        slot.queued += 1;
        wake.notify_one();
        Ok(())
    }
}

#[cfg(test)]
mod tests;
