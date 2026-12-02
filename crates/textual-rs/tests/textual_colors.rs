//! Theme variables come out exactly as Python Textual's
//! `ColorSystem.generate()` makes them, for every built-in theme.

use std::collections::BTreeMap;
use textual_rs::css::textual_themes;

include!("fixtures/textual_theme_variables.rs");

#[test]
fn every_theme_generates_textuals_variables() {
    let themes = textual_themes();
    assert_eq!(themes.len(), TEXTUAL_THEME_VARIABLES.len());
    for (name, expected) in TEXTUAL_THEME_VARIABLES {
        let (_, system) = themes
            .iter()
            .find(|(n, _)| n == name)
            .unwrap_or_else(|| panic!("no theme {name}"));
        let got = system.generate();
        let expected: BTreeMap<String, String> = expected
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let wrong: Vec<String> = expected
            .iter()
            .filter(|(k, v)| got.get(*k) != Some(*v))
            .map(|(k, v)| format!("{k}: want {v}, got {:?}", got.get(k)))
            .collect();
        assert!(wrong.is_empty(), "{name}:\n{}", wrong.join("\n"));
        assert_eq!(got.len(), expected.len(), "{name}: extra variables");
    }
}

/// A Textual hex colour as the TcssColor a theme variable resolves to.
fn tcss(hex: &str) -> Option<textual_rs::css::TcssColor> {
    use textual_rs::css::TcssColor;
    let h = hex.strip_prefix('#')?;
    if !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let b = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap();
    match h.len() {
        6 => Some(TcssColor::Rgb(b(0), b(2), b(4))),
        8 => Some(TcssColor::Rgba(b(0), b(2), b(4), b(6))),
        _ => None,
    }
}

#[test]
fn every_textual_theme_resolves_textuals_colours() {
    for (name, expected) in TEXTUAL_THEME_VARIABLES {
        let theme = textual_rs::css::theme_by_name(name)
            .unwrap_or_else(|| panic!("no built-in theme {name}"));
        let wrong: Vec<String> = expected
            .iter()
            .filter_map(|(k, v)| Some((k, v, tcss(v)?)))
            .filter(|(k, _, want)| theme.resolve(k).as_ref() != Some(want))
            .map(|(k, v, _)| format!("${k}: want {v}, got {:?}", theme.resolve(k)))
            .collect();
        assert!(wrong.is_empty(), "{name}:\n{}", wrong.join("\n"));
    }
}

#[test]
fn text_variables_are_auto_contrast_colours() {
    use textual_rs::css::TcssColor;
    let theme = textual_rs::css::theme_by_name("textual-dark").unwrap();
    assert_eq!(theme.resolve("text"), Some(TcssColor::Auto(87)));
    assert_eq!(theme.resolve("text-muted"), Some(TcssColor::Auto(60)));
    assert_eq!(theme.resolve("text-disabled"), Some(TcssColor::Auto(38)));
    assert_eq!(
        theme.variable("button-focus-text-style").as_deref(),
        Some("b reverse")
    );
    // nord overrides it.
    let nord = textual_rs::css::theme_by_name("nord").unwrap();
    assert_eq!(
        nord.variable("button-focus-text-style").as_deref(),
        Some("reverse")
    );
}
