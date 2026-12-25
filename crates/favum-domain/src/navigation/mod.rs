use std::path::{Component, Path, PathBuf};

pub fn contains(root: &Path, path: &Path) -> bool {
    !root.as_os_str().is_empty()
        && path.strip_prefix(root).is_ok_and(|rest| {
            rest.components()
                .all(|part| matches!(part, Component::Normal(_)))
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Back,
    Forward,
    Up,
}

#[derive(Clone, Default)]
pub struct HistoryEntry {
    pub folder: PathBuf,
    pub image: Option<PathBuf>,
    pub selected: Option<PathBuf>,
    pub offset: f32,
}
const MAX_HISTORY: usize = 256;

#[derive(Default)]
pub struct NavigationHistory {
    entries: Vec<HistoryEntry>,
    cursor: usize,
}
impl NavigationHistory {
    pub fn current(&self) -> Option<&HistoryEntry> {
        self.entries.get(self.cursor)
    }
    pub fn remember(&mut self, selected: Option<PathBuf>, offset: f32) {
        if let Some(entry) = self.entries.get_mut(self.cursor) {
            entry.selected = selected;
            entry.offset = offset;
        }
    }
    pub fn scale_offsets(&mut self, factor: f32) {
        for entry in &mut self.entries {
            entry.offset *= factor;
        }
    }
    pub fn clear_image(&mut self) {
        if let Some(entry) = self.entries.get_mut(self.cursor) {
            entry.image = None;
        }
    }
    pub fn discard_forward(&mut self) {
        if !self.entries.is_empty() {
            self.entries.truncate(self.cursor + 1);
        }
    }
    pub fn record_image(&mut self, path: PathBuf) {
        if let Some(entry) = self.entries.get_mut(self.cursor) {
            entry.image = Some(path);
        }
    }
    pub fn target(&self, step: Step) -> Option<&Path> {
        let current = self.current()?;
        match step {
            Step::Back => Some(&self.entries.get(self.cursor.checked_sub(1)?)?.folder),
            Step::Forward => Some(&self.entries.get(self.cursor + 1)?.folder),
            Step::Up => current.folder.parent(),
        }
    }
    pub fn target_image(&self, step: Step) -> Option<&Path> {
        match step {
            Step::Back => self
                .entries
                .get(self.cursor.checked_sub(1)?)?
                .image
                .as_deref(),
            Step::Forward => self.entries.get(self.cursor + 1)?.image.as_deref(),
            Step::Up => None,
        }
    }
    pub fn skip(&mut self, step: Step) {
        match step {
            Step::Back if self.cursor > 0 => {
                self.cursor -= 1;
                self.entries.remove(self.cursor);
            }
            Step::Forward if self.cursor + 1 < self.entries.len() => {
                self.entries.remove(self.cursor + 1);
            }
            _ => {}
        }
    }
    pub fn commit(&mut self, folder: PathBuf, step: Option<Step>) {
        match step {
            Some(Step::Back) => {
                if let Some(prev) = self.cursor.checked_sub(1) {
                    self.cursor = prev;
                }
            }
            Some(Step::Forward) => {
                if self.cursor + 1 < self.entries.len() {
                    self.cursor += 1;
                }
            }
            _ => {
                let selected = if step == Some(Step::Up) {
                    self.current().map(|e| e.folder.clone())
                } else {
                    None
                };
                if !self.entries.is_empty() {
                    self.entries.truncate(self.cursor + 1);
                }
                self.entries.push(HistoryEntry {
                    folder,
                    selected,
                    image: None,
                    offset: 0.,
                });
                if self.entries.len() > MAX_HISTORY {
                    let extra = self.entries.len() - MAX_HISTORY;
                    self.entries.drain(0..extra);
                }
                self.cursor = self.entries.len() - 1;
            }
        }
    }
}
#[test]
fn scaled_offsets_stay_on_their_entries() {
    let mut history = NavigationHistory::default();
    history.commit("a".into(), None);
    history.remember(None, 172.);
    history.commit("b".into(), None);
    let factor = 332. / 172.;
    history.scale_offsets(factor);
    assert_eq!(history.current().unwrap().offset, 0.);
    history.commit("a".into(), Some(Step::Back));
    assert_eq!(history.current().unwrap().offset, 172. * factor);
}
#[test]
fn discard_forward_drops_later_entries_only() {
    let mut history = NavigationHistory::default();
    history.commit("a".into(), None);
    history.commit("b".into(), None);
    history.commit("c".into(), None);
    history.commit("b".into(), Some(Step::Back));
    history.discard_forward();
    assert_eq!(history.current().unwrap().folder, PathBuf::from("b"));
    assert!(history.target(Step::Forward).is_none());
    assert_eq!(history.target(Step::Back), Some(Path::new("a")));
}
#[test]
fn scope_uses_components() {
    let root = Path::new("base");
    assert!(contains(root, root));
    assert!(contains(root, Path::new("base/a")));
    assert!(!contains(root, Path::new("base/../outside")));
    assert!(!contains(root, Path::new("base2/a")));
}
