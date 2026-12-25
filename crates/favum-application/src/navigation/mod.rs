use super::browsing::FolderContents;
use favum_domain::navigation::{NavigationHistory, Step, contains};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub enum Destination {
    Root(PathBuf),
    Restore(PathBuf, Option<PathBuf>),
    Folder(PathBuf, PathBuf),
}
pub struct Visit {
    pub root: PathBuf,
    pub folder: PathBuf,
    pub contents: FolderContents,
}
#[derive(Default)]
pub struct Navigation {
    pub history: NavigationHistory,
    pub pending: Option<Destination>,
    pub step: Option<Step>,
    pub offset: f32,
    pub reveal: bool,
    pub up_failed: bool,
}
impl Navigation {
    pub fn target(&self, root: &Path, step: Step) -> Option<&Path> {
        if step == Step::Up && self.up_failed {
            return None;
        }
        self.history
            .target(step)
            .filter(|path| contains(root, path))
    }
    pub fn scale_offsets(&mut self, factor: f32) {
        self.offset *= factor;
        self.history.scale_offsets(factor);
    }
    pub fn arrived(&mut self, folder: PathBuf, contents: &FolderContents) -> Option<usize> {
        self.up_failed = false;
        self.reveal = self.step == Some(Step::Up);
        self.history.commit(folder, self.step.take());
        let entry = self.history.current()?;
        self.offset = entry.offset;
        let selected = entry.selected.as_ref()?;
        contents.index_of(selected)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use favum_domain::image::Image;

    #[test]
    fn arrived_uses_full_folder_contents_order_including_executables() {
        let contents = FolderContents {
            folders: vec![PathBuf::from("root/dir")],
            documents: vec![PathBuf::from("root/book.pdf")],
            media: vec![PathBuf::from("root/clip.mp4")],
            executables: vec![
                PathBuf::from("root/app.exe"),
                PathBuf::from("root/tool.exe"),
            ],
            images: vec![Image {
                path: PathBuf::from("root/img.png"),
            }],
            error: None,
        };

        for path in [
            PathBuf::from("root/app.exe"),
            PathBuf::from("root/tool.exe"),
            PathBuf::from("root/img.png"),
        ] {
            let mut nav = Navigation::default();
            nav.history.commit(PathBuf::from("root"), None);
            nav.history.remember(Some(path.clone()), 12.0);
            nav.history.commit(PathBuf::from("other"), None);
            nav.step = Some(Step::Back);
            assert_eq!(
                nav.arrived(PathBuf::from("root"), &contents),
                contents.index_of(&path)
            );
        }
    }
}
