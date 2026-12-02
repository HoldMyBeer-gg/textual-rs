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

#[test]
fn css_reference_lists_the_real_widget_defaults() {
    // The defaults block in the CSS reference must be the framework's own
    // BUILTIN_CSS, line for line, or readers style against stale defaults.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    // Windows checkouts can have CRLF line endings.
    let app = std::fs::read_to_string(root.join("src/app.rs"))
        .unwrap()
        .replace("\r\n", "\n");
    let start = app.find("const BUILTIN_CSS: &str = r#\"\n").unwrap();
    let body = &app[start..];
    let body = &body[body.find('\n').unwrap() + 1..body.find("\"#;").unwrap()];
    let docs = std::fs::read_to_string(root.join("../../docs/css-reference.md"))
        .unwrap()
        .replace("\r\n", "\n");
    for line in body.lines().filter(|l| !l.trim().is_empty()) {
        assert!(docs.contains(line), "css-reference.md lacks: {line}");
    }
}

#[test]
fn guide_lists_every_built_in_theme() {
    let guide =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide.md"))
            .expect("read guide");
    let missing: Vec<String> = textual_rs::css::builtin_themes()
        .into_iter()
        .map(|t| t.name)
        .filter(|name| !guide.contains(&format!("| `{name}` |")))
        .collect();
    assert!(
        missing.is_empty(),
        "docs/guide.md misses themes: {missing:?}"
    );
}
