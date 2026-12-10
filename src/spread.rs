use std::ops::Range;

/// Stable groups from the beginning of the folder, independent of navigation direction.
pub fn groups(portrait: &[bool]) -> Vec<Range<usize>> {
    let mut result = Vec::new();
    let mut i = 0;
    while i < portrait.len() {
        let count = if i > 0 && portrait[i] && portrait.get(i + 1) == Some(&true) {
            2
        } else {
            1
        };
        result.push(i..i + count);
        i += count;
    }
    result
}

pub fn group_index(groups: &[Range<usize>], selected: usize) -> usize {
    groups
        .partition_point(|g| g.end <= selected)
        .min(groups.len().saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cover_pairs_and_last_page() {
        assert_eq!(groups(&[true; 6]), vec![0..1, 1..3, 3..5, 5..6]);
        assert!(groups(&[]).is_empty());
    }
    #[test]
    fn landscape_and_failed_headers_break_pairs() {
        let g = groups(&[true, true, false, true, true, false, true]);
        assert_eq!(g, vec![0..1, 1..2, 2..3, 3..5, 5..6, 6..7]);
        assert_eq!(group_index(&g, 4), 3);
        assert_eq!(g[group_index(&g, 4) - 1], 2..3);
    }
}
