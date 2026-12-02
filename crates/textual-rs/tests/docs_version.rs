//! The install snippets in the README and guide name the current version.

use std::path::Path;

/// "0.7" for crate version 0.7.1.
fn major_minor() -> String {
    let v = env!("CARGO_PKG_VERSION");
    let mut parts = v.split('.');
    format!("{}.{}", parts.next().unwrap(), parts.next().unwrap())
}

/// Every version quoted on a `textual-rs = ...` line in the file.
fn quoted_versions(rel: &str) -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
    let text = std::fs::read_to_string(&path).expect("read doc");
    text.lines()
        .map(str::trim)
        .filter(|l| l.starts_with("textual-rs ="))
        .filter_map(|l| {
            let start = l.find('"')? + 1;
            let end = start + l[start..].find('"')?;
            Some(l[start..end].to_string())
        })
        .collect()
}

fn assert_current(rel: &str) {
    let found = quoted_versions(rel);
    assert!(!found.is_empty(), "{rel} has no textual-rs install line");
    for v in found {
        assert_eq!(v, major_minor(), "{rel} tells people to install {v}");
    }
}

#[test]
fn readme_install_line_is_current() {
    assert_current("../../README.md");
}

#[test]
fn guide_install_lines_are_current() {
    assert_current("../../docs/guide.md");
}
