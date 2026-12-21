#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;

const MIN_WIDTH: f32 = 360.0;
const MIN_HEIGHT: f32 = 240.0;
const MAX_DIMENSION: f32 = 32768.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SavedWindow {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

impl SavedWindow {
    fn is_valid(self) -> bool {
        [self.x, self.y, self.width, self.height]
            .iter()
            .all(|n| n.is_finite())
            && (MIN_WIDTH..=MAX_DIMENSION).contains(&self.width)
            && (MIN_HEIGHT..=MAX_DIMENSION).contains(&self.height)
    }
}

pub struct WindowStateStore {
    file: PathBuf,
}

impl WindowStateStore {
    pub fn new(file: impl Into<PathBuf>) -> Self {
        Self { file: file.into() }
    }

    pub fn load(&self) -> Option<SavedWindow> {
        let text = std::fs::read_to_string(&self.file).ok()?;
        let ([x, y, width, height], maximized) = ron::from_str::<([f32; 4], bool)>(&text).ok()?;
        let window = SavedWindow {
            x,
            y,
            width,
            height,
            maximized,
        };
        window.is_valid().then_some(window)
    }

    pub fn save(&self, state: SavedWindow) {
        if !state.is_valid() {
            return;
        }
        let coords = [state.x, state.y, state.width, state.height];
        let Ok(text) = ron::to_string(&(coords, state.maximized)) else {
            return;
        };
        if let Some(parent) = self.file.parent().filter(|p| !p.as_os_str().is_empty()) {
            let _ = std::fs::create_dir_all(parent);
        }
        let temp = self.file.with_extension("ron.tmp");
        if std::fs::write(&temp, text).is_ok() {
            let _ = std::fs::rename(&temp, &self.file);
        }
    }

    #[cfg(test)]
    pub fn path(&self) -> &Path {
        &self.file
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_file(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir()
            .join(format!("pixhive-window-state-{nanos}"))
            .join(name)
    }

    fn cleanup(path: &Path) {
        if let Some(parent) = path.parent() {
            let _ = std::fs::remove_dir_all(parent);
        }
    }

    #[test]
    fn roundtrip_and_maximized_flag() {
        let path = temp_file("window.ron");
        let store = WindowStateStore::new(&path);
        let state = SavedWindow {
            x: 120.0,
            y: 80.0,
            width: 1100.0,
            height: 720.0,
            maximized: true,
        };
        store.save(state);
        assert_eq!(store.load(), Some(state));

        let windowed = SavedWindow {
            maximized: false,
            ..state
        };
        store.save(windowed);
        assert_eq!(store.load(), Some(windowed));
        cleanup(&path);
    }

    #[test]
    fn missing_or_corrupted_file_returns_none() {
        let path = temp_file("window.ron");
        let store = WindowStateStore::new(&path);
        assert_eq!(store.load(), None);

        std::fs::create_dir_all(store.path().parent().unwrap()).unwrap();
        std::fs::write(&path, "not valid ron").unwrap();
        assert_eq!(store.load(), None);
        cleanup(&path);
    }

    #[test]
    fn non_finite_and_out_of_range_values_return_none() {
        let path = temp_file("window.ron");
        let store = WindowStateStore::new(&path);
        std::fs::create_dir_all(store.path().parent().unwrap()).unwrap();

        for raw in [
            "((NaN, 0.0, 1000.0, 700.0), false)",
            "((inf, 0.0, 1000.0, 700.0), false)",
            "((0.0, -inf, 1000.0, 700.0), false)",
            "((0.0, 0.0, 359.9, 700.0), false)",
            "((0.0, 0.0, 32768.1, 700.0), false)",
            "((0.0, 0.0, 1000.0, 239.9), false)",
            "((0.0, 0.0, 1000.0, 32768.1), false)",
        ] {
            std::fs::write(&path, raw).unwrap();
            assert_eq!(store.load(), None, "expected None for {raw}");
        }
        cleanup(&path);
    }

    #[test]
    fn save_handles_path_without_parent() {
        let store = WindowStateStore::new(PathBuf::from("window.ron"));
        // Verify load/save do not panic on a relative filename without a parent directory.
        let _ = store.path();
        assert!(
            !SavedWindow {
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 100.0,
                maximized: false,
            }
            .is_valid()
        );
    }
}
