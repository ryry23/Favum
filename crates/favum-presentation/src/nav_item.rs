use super::theme;
use std::path::{Path, PathBuf};

pub(super) fn split_bracket_prefix(name: &str) -> Option<(&str, &str)> {
    let rest = name.strip_prefix('[')?;
    let end = rest.find(']')?;
    if end == 0 {
        return None;
    }
    let prefix = &name[..end + 2];
    let body = rest[end + 1..].trim_start();
    if body.is_empty() {
        return None;
    }
    Some((prefix, body))
}

pub(super) fn nav_id(kind: &'static str, origin: &Path, path: &Path) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    kind.hash(&mut hasher);
    origin.hash(&mut hasher);
    path.hash(&mut hasher);
    hasher.finish()
}

pub(super) fn nav_bg(selected: bool) -> u32 {
    if selected {
        theme::bg_nav_active()
    } else {
        theme::bg_nav_opened()
    }
}

pub(super) fn is_nav_selected(
    active: Option<&(PathBuf, PathBuf)>,
    origin: &Path,
    path: &Path,
) -> bool {
    matches!(
        active,
        Some((active_origin, active_folder))
            if active_origin.as_path() == origin
                && active_folder.as_path() == path
    )
}

#[cfg(test)]
mod tests {
    use super::{is_nav_selected, nav_id, split_bracket_prefix};
    use std::path::PathBuf;

    #[test]
    fn nav_id_distinguishes_origin() {
        let path = PathBuf::from("shared/sub");
        let origin_a = PathBuf::from("origin-a");
        let origin_b = PathBuf::from("origin-b");
        assert_ne!(
            nav_id("folder", &origin_a, &path),
            nav_id("folder", &origin_b, &path)
        );
    }

    #[test]
    fn is_nav_selected_matches_only_one_origin_and_path() {
        let origin = PathBuf::from("root");
        let sub = PathBuf::from("root/sub");
        let active = (origin.clone(), sub.clone());
        assert!(is_nav_selected(Some(&active), &origin, &sub));
        assert!(!is_nav_selected(Some(&active), &origin, &origin));
    }

    #[test]
    fn split_bracket_prefix_splits_only_nonempty_prefix_and_body() {
        assert_eq!(
            split_bracket_prefix("[1000000000 (Billion)] 夏色キャンバス"),
            Some(("[1000000000 (Billion)]", "夏色キャンバス"))
        );
        assert_eq!(
            split_bracket_prefix("[Circle]Title"),
            Some(("[Circle]", "Title"))
        );
        assert_eq!(split_bracket_prefix("[2026]"), None);
        assert_eq!(split_bracket_prefix("[2026]   "), None);
        assert_eq!(split_bracket_prefix("[] Title"), None);
        assert_eq!(split_bracket_prefix("01_同人誌"), None);
        assert_eq!(split_bracket_prefix("(([LOOPTHELOOP] Title"), None);
    }
}
