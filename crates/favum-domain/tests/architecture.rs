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

fn forbidden(layer: &str) -> &'static [&'static str] {
    match layer {
        "domain" => &[
            "favum_application",
            "favum_infrastructure",
            "favum_presentation",
            "gpui::",
            "gpui",
            "image::ImageReader",
            "rfd::",
            "rfd",
            "std::fs",
            "std::thread",
        ],
        "application" => &[
            "favum_infrastructure",
            "favum_presentation",
            "gpui::",
            "gpui",
            "image::ImageReader",
            "rfd::",
            "rfd",
            "std::fs",
            "std::thread",
        ],
        "infrastructure" => &["favum_presentation", "gpui::", "gpui"],
        _ => &[
            "favum_infrastructure",
            "std::fs",
            "rfd::",
            "rfd",
            "image::ImageReader",
        ],
    }
}

/// Strips line comments (`//`), block comments (`/* ... */`), and string/char literals
/// so dependency analysis does not trip on comments or error text while catching real references.
fn strip_comments_and_literals(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut i = 0;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            let mut depth = 1usize;
            while i + 1 < bytes.len() && depth > 0 {
                if bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    if bytes[i] == b'\n' {
                        out.push('\n');
                    }
                    i += 1;
                }
            }
            out.push(' ');
            continue;
        }
        if bytes[i] == b'r' {
            let mut hashes = 0usize;
            let mut j = i + 1;
            while j < bytes.len() && bytes[j] == b'#' {
                hashes += 1;
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'"' {
                i = j + 1;
                while i < bytes.len() {
                    if bytes[i] == b'"'
                        && i + hashes < bytes.len()
                        && bytes[i + 1..=i + hashes].iter().all(|&b| b == b'#')
                    {
                        i += hashes + 1;
                        break;
                    }
                    if bytes[i] == b'\n' {
                        out.push('\n');
                    }
                    i += 1;
                }
                out.push_str("\"\"");
                continue;
            }
        }
        if bytes[i] == b'"' {
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                if bytes[i] == b'\n' {
                    out.push('\n');
                }
                i += 1;
            }
            out.push_str("\"\"");
            continue;
        }
        let ch = source[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn expand_use_tree(tree: &str) -> Vec<String> {
    let trimmed = tree.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let bytes = trimmed.as_bytes();
    let mut depth = 0i32;
    let mut parts = Vec::new();
    let mut start = 0usize;
    for (idx, &b) in bytes.iter().enumerate() {
        match b {
            b'{' => depth += 1,
            b'}' => depth -= 1,
            b',' if depth == 0 => {
                parts.push(&trimmed[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    parts.push(&trimmed[start..]);
    if parts.len() > 1 {
        return parts.into_iter().flat_map(expand_use_tree).collect();
    }

    if let Some(open) = trimmed.find('{') {
        let close = trimmed.rfind('}').unwrap_or(trimmed.len());
        let prefix = trimmed[..open].trim().trim_end_matches("::");
        let inner = &trimmed[open + 1..close];
        return expand_use_tree(inner)
            .into_iter()
            .map(|sub| {
                let sub = sub.trim();
                if sub == "self" || sub.starts_with("self ") {
                    prefix.to_string()
                } else if prefix.is_empty() {
                    sub.to_string()
                } else {
                    format!("{prefix}::{sub}")
                }
            })
            .collect();
    }

    let path = trimmed
        .split_once(" as ")
        .map_or(trimmed, |(left, _)| left)
        .trim();
    vec![path.replace(' ', "")]
}

fn collect_use_paths(clean: &str) -> Vec<String> {
    let mut paths = Vec::new();
    let bytes = clean.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let is_word_start =
            i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
        if is_word_start && clean[i..].starts_with("use") {
            let after = i + 3;
            if after < bytes.len() && bytes[after].is_ascii_whitespace() {
                let mut end = after;
                let mut brace_depth = 0i32;
                while end < bytes.len() {
                    match bytes[end] {
                        b'{' => brace_depth += 1,
                        b'}' => brace_depth -= 1,
                        b';' if brace_depth <= 0 => break,
                        _ => {}
                    }
                    end += 1;
                }
                if end < bytes.len() {
                    let body = clean[after..end].trim_start_matches("::");
                    paths.extend(expand_use_tree(body));
                    i = end + 1;
                    continue;
                }
            }
        }
        let ch = clean[i..].chars().next().unwrap();
        i += ch.len_utf8();
    }
    paths
}

fn collect_inline_paths(clean: &str) -> Vec<String> {
    let mut paths = Vec::new();
    let mut token = String::new();
    let mut chars = clean.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            token.push(ch);
        } else if ch == ':' && chars.peek() == Some(&':') {
            chars.next();
            token.push_str("::");
        } else {
            if token.contains("::") {
                paths.push(std::mem::take(&mut token));
            } else {
                token.clear();
            }
        }
    }
    if token.contains("::") {
        paths.push(token);
    }
    paths
}

fn module_segments(src_root: &Path, file: &Path) -> Vec<String> {
    let rel = file.strip_prefix(src_root).unwrap_or(file);
    let mut segs: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    if let Some(last) = segs.pop() {
        let stem = last.strip_suffix(".rs").unwrap_or(&last);
        if stem != "mod" && stem != "main" && stem != "lib" {
            if segs.as_slice() == ["application", "viewing"]
                && matches!(stem, "background_tabs" | "restore" | "tabs" | "visit")
            {
                segs.push("service".into());
            }
            segs.push(stem.into());
        }
    }
    segs
}

/// Resolves relative paths (`super::...`, `self::...`) against every plausible module depth in the file
/// (the file's own module and inline child modules such as `mod tests`).
fn resolve_path(raw: &str, module: &[String], inline_mod_depth: usize) -> Vec<String> {
    let raw = raw.trim_start_matches("::");
    if !raw.starts_with("super::") && !raw.starts_with("self::") && raw != "super" && raw != "self"
    {
        return vec![raw.to_string()];
    }
    let mut resolved = Vec::new();
    for extra in 0..=inline_mod_depth {
        let mut base: Vec<&str> = module.iter().map(String::as_str).collect();
        base.extend(std::iter::repeat_n("_inline", extra));
        let mut rest = raw;
        let mut ok = true;
        loop {
            if let Some(tail) = rest.strip_prefix("self::") {
                rest = tail;
            } else if rest == "self" {
                rest = "";
                break;
            } else if let Some(tail) = rest.strip_prefix("super::") {
                if base.pop().is_none() {
                    ok = false;
                    break;
                }
                rest = tail;
            } else if rest == "super" {
                if base.pop().is_none() {
                    ok = false;
                }
                rest = "";
                break;
            } else {
                break;
            }
        }
        if !ok {
            continue;
        }
        let mut full = String::from("crate");
        for seg in &base {
            if *seg != "_inline" {
                full.push_str("::");
                full.push_str(seg);
            }
        }
        if !rest.is_empty() {
            full.push_str("::");
            full.push_str(rest);
        }
        if !resolved.contains(&full) {
            resolved.push(full);
        }
    }
    resolved
}

fn count_inline_mod_depth(clean: &str) -> usize {
    clean.matches("mod ").count().min(4)
}

fn matches_forbidden(candidate: &str, rule: &str) -> bool {
    if let Some(prefix) = rule.strip_suffix("::") {
        candidate == prefix || candidate.starts_with(rule)
    } else {
        candidate == rule
            || candidate
                .strip_prefix(rule)
                .is_some_and(|rest| rest.starts_with("::"))
    }
}

fn find_violations(layer: &str, module: &[String], source: &str) -> Vec<String> {
    let rules = forbidden(layer);
    let mut violations = Vec::new();

    for &rule in rules {
        if (rule.contains("::") || rule.ends_with("::")) && source.contains(rule) {
            violations.push(rule.to_string());
        }
    }

    let clean = strip_comments_and_literals(source);
    let inline_depth = count_inline_mod_depth(&clean);
    let mut candidates = Vec::new();
    for path in collect_use_paths(&clean)
        .into_iter()
        .chain(collect_inline_paths(&clean))
    {
        candidates.extend(resolve_path(&path, module, inline_depth));
    }

    for candidate in &candidates {
        for &rule in rules {
            if matches_forbidden(candidate, rule) && !violations.iter().any(|v| v == rule) {
                violations.push(rule.to_string());
            }
        }
    }

    violations
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

#[test]
fn layer_dependencies_point_inward() {
    let manifest_dir = workspace_root();
    for layer in ["domain", "application", "infrastructure", "presentation"] {
        let layer_root = manifest_dir
            .join("crates")
            .join(format!("favum-{layer}"))
            .join("src");
        for path in sources(&layer_root) {
            let source = std::fs::read_to_string(&path).unwrap();
            let module = module_segments(&layer_root, &path);
            let violations = find_violations(layer, &module, &source);
            assert!(
                violations.is_empty(),
                "{} crosses layer boundary: {}",
                path.display(),
                violations.join(", ")
            );
        }
    }
}

#[test]
fn detector_catches_grouped_use_super_chains_and_direct_paths() {
    let app_mod = vec![
        "application".to_string(),
        "viewing".to_string(),
        "service".to_string(),
    ];
    let domain_mod = vec!["domain".to_string(), "image".to_string()];
    let infra_mod = vec!["infrastructure".to_string(), "filesystem".to_string()];
    let pres_mod = vec!["presentation".to_string(), "browser".to_string()];

    let cases: &[(&str, &[String], &str, &str)] = &[
        (
            "grouped crate use",
            &app_mod,
            "use favum_infrastructure::filesystem;",
            "favum_infrastructure",
        ),
        (
            "nested grouped crate use",
            &app_mod,
            "use favum_presentation::{theme, layout};",
            "favum_presentation",
        ),
        (
            "grouped std use",
            &app_mod,
            "use std::{path::PathBuf, fs::File, thread};",
            "std::fs",
        ),
        (
            "grouped std thread use",
            &app_mod,
            "use std::{path::PathBuf, thread};",
            "std::thread",
        ),
        (
            "direct path without use",
            &pres_mod,
            "fn f() { let _ = favum_infrastructure::filesystem::scan; }",
            "favum_infrastructure",
        ),
        (
            "domain importing application",
            &domain_mod,
            "fn f() { let _ = favum_application::viewing::ViewerState; }",
            "favum_application",
        ),
        (
            "bare crate import of gpui in infrastructure",
            &infra_mod,
            "use gpui;",
            "gpui",
        ),
        (
            "grouped image reader import in presentation",
            &pres_mod,
            "use image::{DynamicImage, ImageReader};",
            "image::ImageReader",
        ),
    ];

    for (name, module, snippet, expected) in cases {
        let layer = module[0].as_str();
        let found = find_violations(layer, module, snippet);
        assert!(
            found.iter().any(|v| v == expected),
            "{name}: expected violation {expected:?}, got {found:?}"
        );
    }

    let allowed: &[(&str, &[String], &str)] = &[
        (
            "super within same layer",
            &app_mod,
            "use super::super::ports::BackgroundPort;",
        ),
        (
            "application importing domain via grouped use",
            &app_mod,
            "use crate::{application::ports, domain::viewing::DisplayMode};",
        ),
        (
            "presentation importing gpui and application",
            &pres_mod,
            "use gpui::prelude::*; use crate::{application::viewing::ViewerCommand, domain::image::Image};",
        ),
    ];

    for (name, module, snippet) in allowed {
        let layer = module[0].as_str();
        let found = find_violations(layer, module, snippet);
        assert!(
            found.is_empty(),
            "{name}: expected no violations, got {found:?}"
        );
    }
}

#[test]
fn viewer_service_does_not_implement_deref() {
    let manifest_dir = workspace_root();
    let app_src = manifest_dir
        .join("crates")
        .join("favum-application")
        .join("src");
    for path in sources(&app_src) {
        let source = std::fs::read_to_string(&path).unwrap();
        let clean = strip_comments_and_literals(&source);
        let compact: String = clean.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(
            !compact.contains("DerefMutforViewerService")
                && !compact.contains("DerefforViewerService"),
            "{} must not implement Deref or DerefMut for ViewerService",
            path.display()
        );
    }
}

fn strip_test_mod(source: &str) -> &str {
    source
        .split_once("#[cfg(test)]")
        .map_or(source, |(head, _)| head)
}

#[test]
fn presentation_uses_theme_constants_for_hex_colors() {
    let manifest_dir = workspace_root();
    let pres_src = manifest_dir
        .join("crates")
        .join("favum-presentation")
        .join("src");
    for path in sources(&pres_src) {
        if path.file_name().is_some_and(|n| n == "theme.rs") {
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        let body = strip_test_mod(&source);
        let clean = strip_comments_and_literals(body);
        assert!(
            !clean.contains("rgb(0x") && !clean.contains("rgba(0x"),
            "{} must use theme.rs constants instead of hardcoded rgb(0x...)/rgba(0x...)",
            path.display()
        );
    }
}

fn contains_japanese(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c, '\u{3040}'..='\u{30FF}' | '\u{4E00}'..='\u{9FFF}'))
}

/// Extracts all string literal bodies after stripping line/block comments.
fn find_japanese_string_literals(source: &str) -> Vec<String> {
    let bytes = source.as_bytes();
    let mut found = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            let mut depth = 1usize;
            while i + 1 < bytes.len() && depth > 0 {
                if bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        if bytes[i] == b'r' {
            let mut hashes = 0usize;
            let mut j = i + 1;
            while j < bytes.len() && bytes[j] == b'#' {
                hashes += 1;
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'"' {
                let start = j + 1;
                i = start;
                while i < bytes.len() {
                    if bytes[i] == b'"'
                        && i + hashes < bytes.len()
                        && bytes[i + 1..=i + hashes].iter().all(|&b| b == b'#')
                    {
                        let lit = &source[start..i];
                        if contains_japanese(lit) {
                            found.push(lit.to_string());
                        }
                        i += hashes + 1;
                        break;
                    }
                    i += source[i..].chars().next().unwrap().len_utf8();
                }
                continue;
            }
        }
        if bytes[i] == b'"' {
            let start = i + 1;
            i = start;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    let lit = &source[start..i];
                    if contains_japanese(lit) {
                        found.push(lit.to_string());
                    }
                    i += 1;
                    break;
                }
                i += source[i..].chars().next().unwrap().len_utf8();
            }
            continue;
        }
        i += source[i..].chars().next().unwrap().len_utf8();
    }
    found
}

fn is_test_file(path: &Path) -> bool {
    path.file_name().is_some_and(|n| n == "tests.rs")
        || path.components().any(|c| c.as_os_str() == "tests")
}

#[test]
fn all_crates_centralize_japanese_ui_strings_in_text_rs() {
    let manifest_dir = workspace_root();
    for layer in ["domain", "application", "infrastructure", "presentation"] {
        let src_root = manifest_dir
            .join("crates")
            .join(format!("favum-{layer}"))
            .join("src");
        for path in sources(&src_root) {
            if is_test_file(&path)
                || (layer == "presentation" && path.file_name().is_some_and(|n| n == "text.rs"))
            {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            let body = strip_test_mod(&source);
            let literals = find_japanese_string_literals(body);
            assert!(
                literals.is_empty(),
                "{} must not hardcode Japanese string literals outside presentation/src/text.rs: {:?}",
                path.display(),
                literals
            );
        }
    }
}
