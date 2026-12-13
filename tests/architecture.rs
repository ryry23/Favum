use std::path::{Path, PathBuf};
fn sources(path: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(path).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(sources(&path));
        } else if path.extension().is_some_and(|e| e == "rs") {
            files.push(path);
        }
    }
    files
}
#[test]
fn layer_dependencies_point_inward() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for layer in ["domain", "application", "infrastructure", "presentation"] {
        for path in sources(&root.join(layer)) {
            let source = std::fs::read_to_string(&path).unwrap();
            let forbidden: &[&str] = match layer {
                "domain" => &[
                    "crate::application",
                    "crate::infrastructure",
                    "crate::presentation",
                    "eframe::",
                    "egui::",
                    "gpui::",
                    "image::ImageReader",
                    "rfd::",
                    "std::fs",
                    "std::thread",
                ],
                "application" => &[
                    "crate::infrastructure",
                    "crate::presentation",
                    "eframe::",
                    "egui::",
                    "gpui::",
                    "image::ImageReader",
                    "rfd::",
                    "std::fs",
                    "std::thread",
                ],
                "infrastructure" => &["crate::presentation", "eframe::", "egui::", "gpui::"],
                _ => &[
                    "crate::infrastructure",
                    "std::fs",
                    "rfd::",
                    "image::ImageReader",
                ],
            };
            for name in forbidden {
                assert!(
                    !source.contains(name),
                    "{} crosses layer boundary: {name}",
                    path.display()
                );
            }
        }
    }
}
