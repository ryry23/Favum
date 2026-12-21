use super::theme;
use pixhive_application::viewing::NavGroup;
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

pub(super) fn rule_color(group: NavGroup) -> u32 {
    if group == NavGroup::Favorites {
        theme::RULE_FAVORITES
    } else {
        theme::RULE
    }
}

pub(super) fn nav_id(kind: &'static str, group: NavGroup, origin: &Path, path: &Path) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    kind.hash(&mut hasher);
    std::mem::discriminant(&group).hash(&mut hasher);
    origin.hash(&mut hasher);
    path.hash(&mut hasher);
    hasher.finish()
}

pub(super) fn nav_bg(group: NavGroup, selected: bool) -> u32 {
    if selected {
        theme::BG_NAV_ACTIVE
    } else if group == NavGroup::Favorites {
        theme::BG_NAV_FAVORITES
    } else {
        theme::BG_NAV_OPENED
    }
}

pub(super) fn is_nav_selected(
    active: Option<&(NavGroup, PathBuf, PathBuf)>,
    group: NavGroup,
    origin: &Path,
    path: &Path,
) -> bool {
    matches!(
        active,
        Some((active_group, active_origin, active_folder))
            if *active_group == group
                && active_origin.as_path() == origin
                && active_folder.as_path() == path
    )
}

#[cfg(test)]
mod tests {
    use super::{is_nav_selected, nav_id, split_bracket_prefix};
    use pixhive_application::viewing::NavGroup;
    use std::path::PathBuf;

    #[test]
    fn nav_id_distinguishes_group_and_origin() {
        let path = PathBuf::from("shared/sub");
        let origin_a = PathBuf::from("origin-a");
        let origin_b = PathBuf::from("origin-b");
        assert_ne!(
            nav_id("toggle", NavGroup::Favorites, &origin_a, &path),
            nav_id("toggle", NavGroup::Opened, &origin_a, &path)
        );
        assert_ne!(
            nav_id("folder", NavGroup::Opened, &origin_a, &path),
            nav_id("folder", NavGroup::Opened, &origin_b, &path)
        );
    }

    #[test]
    fn is_nav_selected_matches_only_one_group_and_origin() {
        let origin = PathBuf::from("root");
        let sub = PathBuf::from("root/sub");
        let active = (NavGroup::Favorites, origin.clone(), sub.clone());
        assert!(is_nav_selected(
            Some(&active),
            NavGroup::Favorites,
            &origin,
            &sub
        ));
        assert!(!is_nav_selected(
            Some(&active),
            NavGroup::Favorites,
            &origin,
            &origin
        ));
        assert!(!is_nav_selected(
            Some(&active),
            NavGroup::Opened,
            &origin,
            &sub
        ));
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
