//! Built-in themes and theme variable resolution for TCSS color values.

use std::collections::{BTreeMap, HashMap};

use super::design::{Color, ColorSystem};
use super::types::TcssColor;

/// Convert RGB (0-255) to HSL (H: 0-360, S: 0.0-1.0, L: 0.0-1.0).
fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f64, f64, f64) {
    let rf = r as f64 / 255.0;
    let gf = g as f64 / 255.0;
    let bf = b as f64 / 255.0;

    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let delta = max - min;

    let l = (max + min) / 2.0;

    if delta < 1e-10 {
        return (0.0, 0.0, l);
    }

    let s = if l <= 0.5 {
        delta / (max + min)
    } else {
        delta / (2.0 - max - min)
    };

    let h = if (max - rf).abs() < 1e-10 {
        let mut h = (gf - bf) / delta;
        if h < 0.0 {
            h += 6.0;
        }
        h * 60.0
    } else if (max - gf).abs() < 1e-10 {
        ((bf - rf) / delta + 2.0) * 60.0
    } else {
        ((rf - gf) / delta + 4.0) * 60.0
    };

    (h, s, l)
}

/// Convert HSL (H: 0-360, S: 0.0-1.0, L: 0.0-1.0) back to RGB (0-255).
fn hsl_to_rgb(h: f64, s: f64, l: f64) -> (u8, u8, u8) {
    if s < 1e-10 {
        let v = (l * 255.0).round() as u8;
        return (v, v, v);
    }

    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let h_norm = h / 360.0;

    let hue_to_rgb = |t: f64| -> f64 {
        let mut t = t;
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };

    let r = (hue_to_rgb(h_norm + 1.0 / 3.0) * 255.0).round() as u8;
    let g = (hue_to_rgb(h_norm) * 255.0).round() as u8;
    let b = (hue_to_rgb(h_norm - 1.0 / 3.0) * 255.0).round() as u8;

    (r, g, b)
}

/// Adjust the luminosity of a color by `delta` (positive = lighten, negative = darken).
/// Only operates on `TcssColor::Rgb`; other variants are returned unchanged.
pub fn lighten_color(color: TcssColor, delta: f64) -> TcssColor {
    match color {
        TcssColor::Rgb(r, g, b) => {
            let (h, s, l) = rgb_to_hsl(r, g, b);
            let new_l = (l + delta).clamp(0.0, 1.0);
            let (nr, ng, nb) = hsl_to_rgb(h, s, new_l);
            TcssColor::Rgb(nr, ng, nb)
        }
        other => other,
    }
}

/// A semantic theme with named color slots and shade generation.
///
/// Colors are stored as `(u8, u8, u8)` RGB tuples. The `resolve` method
/// maps variable names like `"primary"`, `"primary-lighten-2"`, or
/// `"accent-darken-1"` to concrete `TcssColor::Rgb` values.
#[derive(Debug, Clone)]
pub struct Theme {
    /// The unique identifier name for this theme (e.g., "textual-dark").
    pub name: String,
    /// Primary brand color used for accented interactive elements.
    pub primary: (u8, u8, u8),
    /// Secondary brand color for supporting UI elements.
    pub secondary: (u8, u8, u8),
    /// Accent color for highlights and call-to-action elements.
    pub accent: (u8, u8, u8),
    /// Surface color for widget backgrounds.
    pub surface: (u8, u8, u8),
    /// Panel color for sidebars and container backgrounds.
    pub panel: (u8, u8, u8),
    /// Main application background color.
    pub background: (u8, u8, u8),
    /// Default text foreground color.
    pub foreground: (u8, u8, u8),
    /// Color for success/positive state indicators.
    pub success: (u8, u8, u8),
    /// Color for warning/caution state indicators.
    pub warning: (u8, u8, u8),
    /// Color for error/danger state indicators.
    pub error: (u8, u8, u8),
    /// Whether this is a dark theme; affects luminosity calculations.
    pub dark: bool,
    /// Luminosity delta per shade step for lighten/darken operations.
    pub luminosity_spread: f64,
    /// User-defined variable overrides. Checked before computed shades.
    pub variables: HashMap<String, TcssColor>,
    /// Overrides for variables that aren't colours, such as
    /// `button-focus-text-style`, as Textual writes them.
    pub style_variables: HashMap<String, String>,
}

impl Theme {
    /// Resolve a theme variable name to a concrete color.
    ///
    /// Supports base names (`"primary"`) and shade variants
    /// (`"primary-lighten-2"`, `"accent-darken-1"`).
    /// Checks `variables` HashMap first for user overrides.
    pub fn resolve(&self, name: &str) -> Option<TcssColor> {
        if let Some(color) = self.variables.get(name) {
            return Some(*color);
        }
        let generated = self.generated();
        tcss_from_textual(generated.get(name)?)
    }

    /// A theme variable as Textual writes it: a colour, `auto 87%`, or a
    /// text style such as `b reverse` (`$button-focus-text-style`).
    pub fn variable(&self, name: &str) -> Option<String> {
        if let Some(v) = self.style_variables.get(name) {
            return Some(v.clone());
        }
        self.generated().get(name).cloned()
    }

    /// This theme as Textual's colour system takes it.
    pub fn color_system(&self) -> ColorSystem {
        let hex = |(r, g, b): (u8, u8, u8)| Color::rgb(r.into(), g.into(), b.into()).hex();
        ColorSystem {
            primary: hex(self.primary),
            secondary: Some(hex(self.secondary)),
            warning: Some(hex(self.warning)),
            error: Some(hex(self.error)),
            success: Some(hex(self.success)),
            accent: Some(hex(self.accent)),
            foreground: Some(hex(self.foreground)),
            background: Some(hex(self.background)),
            surface: Some(hex(self.surface)),
            panel: Some(hex(self.panel)),
            boost: None,
            dark: self.dark,
            luminosity_spread: self.luminosity_spread,
            text_alpha: 0.95,
            variables: self
                .variables
                .iter()
                .filter_map(|(k, c)| Some((k.clone(), tcss_hex(c)?)))
                .collect(),
        }
    }

    /// Build a theme from a Textual colour-system definition.
    pub fn from_color_system(name: &str, system: &ColorSystem) -> Theme {
        let bases = system.bases();
        let rgb = |c: Color| {
            let c = c.clamped();
            (c.r as u8, c.g as u8, c.b as u8)
        };
        Theme {
            name: name.to_string(),
            primary: rgb(bases.primary),
            secondary: rgb(bases.secondary),
            accent: rgb(bases.accent),
            surface: rgb(bases.surface),
            panel: rgb(bases.panel),
            background: rgb(bases.background),
            foreground: rgb(bases.foreground),
            success: rgb(bases.success),
            warning: rgb(bases.warning),
            error: rgb(bases.error),
            dark: system.dark,
            luminosity_spread: system.luminosity_spread,
            variables: system
                .variables
                .iter()
                .filter_map(|(k, v)| Some((k.clone(), tcss_from_textual(v)?)))
                .collect(),
            style_variables: system
                .variables
                .iter()
                .filter(|(_, v)| tcss_from_textual(v).is_none())
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        }
    }

    /// Every variable Textual would generate for this theme, cached per
    /// distinct theme.
    fn generated(&self) -> std::rc::Rc<BTreeMap<String, String>> {
        thread_local! {
            static CACHE: std::cell::RefCell<HashMap<String, std::rc::Rc<BTreeMap<String, String>>>> =
                Default::default();
        }
        let system = self.color_system();
        let mut vars: Vec<_> = system.variables.iter().collect();
        vars.sort();
        let key = format!(
            "{} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {} {} {:?}",
            system.primary,
            system.secondary,
            system.warning,
            system.error,
            system.success,
            system.accent,
            system.foreground,
            system.background,
            system.surface,
            system.panel,
            system.dark,
            system.luminosity_spread,
            vars
        );
        CACHE.with(|cache| {
            cache
                .borrow_mut()
                .entry(key)
                .or_insert_with(|| std::rc::Rc::new(system.generate()))
                .clone()
        })
    }
}

/// A colour Textual writes as `#RRGGBB`, `#RRGGBBAA`, or `#RRGGBB N%`.
/// Anything else (`auto 87%`, a text style) is not a plain colour.
fn tcss_from_textual(value: &str) -> Option<TcssColor> {
    if let Some(rest) = value.strip_prefix("auto") {
        let alpha = match rest.trim() {
            "" => 1.0,
            pct => pct.strip_suffix('%')?.parse::<f64>().ok()? / 100.0,
        };
        return Some(TcssColor::Auto((alpha * 100.0).round() as u8));
    }
    let mut parts = value.split_whitespace();
    let mut c = Color::parse(parts.next()?)?;
    if let Some(pct) = parts.next() {
        c.a = pct.strip_suffix('%')?.parse::<f64>().ok()? / 100.0;
    }
    if parts.next().is_some() {
        return None;
    }
    let c = c.clamped();
    let (r, g, b) = (c.r as u8, c.g as u8, c.b as u8);
    Some(if c.a == 1.0 {
        TcssColor::Rgb(r, g, b)
    } else {
        TcssColor::Rgba(r, g, b, (c.a * 255.0) as u8)
    })
}

fn tcss_hex(c: &TcssColor) -> Option<String> {
    match *c {
        TcssColor::Rgb(r, g, b) => Some(Color::rgb(r.into(), g.into(), b.into()).hex()),
        TcssColor::Rgba(r, g, b, a) => Some(
            Color::rgb(r.into(), g.into(), b.into())
                .with_alpha(f64::from(a) / 255.0)
                .hex(),
        ),
        _ => None,
    }
}

/// Returns the default dark theme matching Python Textual's `textual-dark` palette.
pub fn default_dark_theme() -> Theme {
    textual_theme("textual-dark")
}

/// Returns the default light theme matching Python Textual's `textual-light` palette.
pub fn default_light_theme() -> Theme {
    textual_theme("textual-light")
}

/// Tokyo Night color scheme — a clean, dark theme inspired by Tokyo at night.
pub fn tokyo_night_theme() -> Theme {
    textual_theme("tokyo-night")
}

/// Nord color scheme — an arctic, north-bluish clean palette.
pub fn nord_theme() -> Theme {
    textual_theme("nord")
}

/// Gruvbox Dark color scheme — retro groove with warm earth tones.
pub fn gruvbox_dark_theme() -> Theme {
    textual_theme("gruvbox")
}

/// Dracula color scheme — a dark theme with vibrant colors.
pub fn dracula_theme() -> Theme {
    textual_theme("dracula")
}

/// Catppuccin Mocha color scheme — a soothing pastel theme for the high-spirited.
pub fn catppuccin_mocha_theme() -> Theme {
    textual_theme("catppuccin-mocha")
}

/// Returns all built-in themes (dark, light, and named community themes).
pub fn builtin_themes() -> Vec<Theme> {
    super::textual_themes::textual_themes()
        .iter()
        .map(|(name, system)| Theme::from_color_system(name, system))
        .collect()
}

fn textual_theme(name: &str) -> Theme {
    theme_by_name(name).expect("a built-in Textual theme")
}

/// Look up a built-in theme by name (`catppuccin` is `catppuccin-mocha`).
pub fn theme_by_name(name: &str) -> Option<Theme> {
    let name = if name == "catppuccin" {
        "catppuccin-mocha"
    } else {
        name
    };
    super::textual_themes::textual_themes()
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(n, system)| Theme::from_color_system(n, system))
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- HSL round-trip tests ---

    #[test]
    fn hsl_round_trip_pure_red() {
        let (h, s, l) = rgb_to_hsl(255, 0, 0);
        assert!((h - 0.0).abs() < 1.0);
        assert!((s - 1.0).abs() < 0.01);
        assert!((l - 0.5).abs() < 0.01);
        let (r, g, b) = hsl_to_rgb(h, s, l);
        assert_eq!((r, g, b), (255, 0, 0));
    }

    #[test]
    fn hsl_round_trip_white() {
        let (h, _s, l) = rgb_to_hsl(255, 255, 255);
        assert!((l - 1.0).abs() < 0.01);
        let (r, g, b) = hsl_to_rgb(h, 0.0, l);
        assert_eq!((r, g, b), (255, 255, 255));
    }

    #[test]
    fn hsl_round_trip_black() {
        let (_h, _s, l) = rgb_to_hsl(0, 0, 0);
        assert!((l - 0.0).abs() < 0.01);
        let (r, g, b) = hsl_to_rgb(0.0, 0.0, l);
        assert_eq!((r, g, b), (0, 0, 0));
    }

    #[test]
    fn hsl_round_trip_primary_blue() {
        // #0178D4 = (1, 120, 212)
        let (h, s, l) = rgb_to_hsl(1, 120, 212);
        let (r, g, b) = hsl_to_rgb(h, s, l);
        assert!((r as i16 - 1).abs() <= 1);
        assert!((g as i16 - 120).abs() <= 1);
        assert!((b as i16 - 212).abs() <= 1);
    }

    // --- Default dark theme tests ---

    #[test]
    fn default_dark_theme_primary() {
        let theme = default_dark_theme();
        assert_eq!(theme.primary, (1, 120, 212));
    }

    #[test]
    fn default_dark_theme_all_colors() {
        let theme = default_dark_theme();
        assert_eq!(theme.name, "textual-dark");
        assert_eq!(theme.primary, (1, 120, 212));
        assert_eq!(theme.secondary, (0, 69, 120));
        assert_eq!(theme.accent, (255, 166, 43));
        assert_eq!(theme.warning, (255, 166, 43));
        assert_eq!(theme.error, (186, 60, 91));
        assert_eq!(theme.success, (78, 191, 113));
        assert_eq!(theme.foreground, (224, 224, 224));
        assert_eq!(theme.background, (18, 18, 18));
        assert_eq!(theme.surface, (30, 30, 30));
        assert!(theme.dark);
        assert!((theme.luminosity_spread - 0.15).abs() < 0.001);
    }

    #[test]
    fn default_dark_theme_panel_blend() {
        let theme = default_dark_theme();
        // Textual: surface blended 10% toward primary, then boost (white
        // at 4%) composited over it: #242F38.
        assert_eq!(theme.panel, (0x24, 0x2F, 0x38));
    }

    // --- Resolve base names ---

    #[test]
    fn resolve_primary_returns_rgb() {
        let theme = default_dark_theme();
        assert_eq!(theme.resolve("primary"), Some(TcssColor::Rgb(1, 120, 212)));
    }

    #[test]
    fn resolve_all_base_names() {
        let theme = default_dark_theme();
        assert_eq!(theme.resolve("secondary"), Some(TcssColor::Rgb(0, 69, 120)));
        assert_eq!(theme.resolve("accent"), Some(TcssColor::Rgb(254, 166, 43)));
        assert_eq!(theme.resolve("surface"), Some(TcssColor::Rgb(30, 30, 30)));
        assert_eq!(
            theme.resolve("panel"),
            Some(TcssColor::Rgb(0x24, 0x2F, 0x38))
        );
        assert_eq!(
            theme.resolve("background"),
            Some(TcssColor::Rgb(18, 18, 18))
        );
        assert_eq!(
            theme.resolve("foreground"),
            Some(TcssColor::Rgb(224, 224, 224))
        );
        assert_eq!(theme.resolve("success"), Some(TcssColor::Rgb(78, 191, 113)));
        assert_eq!(theme.resolve("warning"), Some(TcssColor::Rgb(254, 166, 43)));
        assert_eq!(theme.resolve("error"), Some(TcssColor::Rgb(185, 60, 91)));
    }

    #[test]
    fn border_variables_match_textual() {
        let theme = default_dark_theme();
        // $border is the primary colour; $border-blurred is the surface
        // darkened 2.5 L* in Lab, as Textual's ColorSystem computes them.
        assert_eq!(theme.resolve("border"), Some(TcssColor::Rgb(1, 120, 212)));
        assert_eq!(
            theme.resolve("border-blurred"),
            Some(TcssColor::Rgb(0x19, 0x19, 0x19))
        );
        // Textual's values for other surfaces (nord, gruvbox).
        assert_eq!(
            theme_by_name("nord").unwrap().resolve("border-blurred"),
            Some(TcssColor::Rgb(0x35, 0x3C, 0x4C))
        );
        assert_eq!(
            theme_by_name("gruvbox").unwrap().resolve("border-blurred"),
            Some(TcssColor::Rgb(0x36, 0x32, 0x30))
        );
    }

    #[test]
    fn resolve_unknown_returns_none() {
        let theme = default_dark_theme();
        assert_eq!(theme.resolve("nonexistent"), None);
        assert_eq!(theme.resolve(""), None);
        assert_eq!(theme.resolve("primary-lighten-99"), None);
    }

    // --- Shade generation tests ---

    #[test]
    fn resolve_primary_lighten_1_is_lighter() {
        let theme = default_dark_theme();
        let base = theme.resolve("primary").unwrap();
        let lighter = theme.resolve("primary-lighten-1").unwrap();
        // Lighter means higher luminosity
        let base_l = match base {
            TcssColor::Rgb(r, g, b) => rgb_to_hsl(r, g, b).2,
            _ => panic!("expected Rgb"),
        };
        let lighter_l = match lighter {
            TcssColor::Rgb(r, g, b) => rgb_to_hsl(r, g, b).2,
            _ => panic!("expected Rgb"),
        };
        assert!(
            lighter_l > base_l,
            "lighten-1 should have higher L than base"
        );
    }

    #[test]
    fn resolve_primary_darken_1_is_darker() {
        let theme = default_dark_theme();
        let base = theme.resolve("primary").unwrap();
        let darker = theme.resolve("primary-darken-1").unwrap();
        let base_l = match base {
            TcssColor::Rgb(r, g, b) => rgb_to_hsl(r, g, b).2,
            _ => panic!("expected Rgb"),
        };
        let darker_l = match darker {
            TcssColor::Rgb(r, g, b) => rgb_to_hsl(r, g, b).2,
            _ => panic!("expected Rgb"),
        };
        assert!(darker_l < base_l, "darken-1 should have lower L than base");
    }

    #[test]
    fn shades_are_monotonically_ordered() {
        let theme = default_dark_theme();
        let names = [
            "primary-darken-3",
            "primary-darken-2",
            "primary-darken-1",
            "primary",
            "primary-lighten-1",
            "primary-lighten-2",
            "primary-lighten-3",
        ];
        let luminosities: Vec<f64> = names
            .iter()
            .map(|n| {
                let color = theme
                    .resolve(n)
                    .unwrap_or_else(|| panic!("failed to resolve {}", n));
                match color {
                    TcssColor::Rgb(r, g, b) => rgb_to_hsl(r, g, b).2,
                    _ => panic!("expected Rgb"),
                }
            })
            .collect();

        for i in 1..luminosities.len() {
            assert!(
                luminosities[i] > luminosities[i - 1],
                "L[{}] ({}) should be > L[{}] ({}), names: {} > {}",
                i,
                luminosities[i],
                i - 1,
                luminosities[i - 1],
                names[i],
                names[i - 1]
            );
        }
    }

    #[test]
    fn accent_lighten_2_works() {
        let theme = default_dark_theme();
        let result = theme.resolve("accent-lighten-2");
        assert!(result.is_some(), "accent-lighten-2 should resolve");
        let base_l = match theme.resolve("accent").unwrap() {
            TcssColor::Rgb(r, g, b) => rgb_to_hsl(r, g, b).2,
            _ => panic!("expected Rgb"),
        };
        let shade_l = match result.unwrap() {
            TcssColor::Rgb(r, g, b) => rgb_to_hsl(r, g, b).2,
            _ => panic!("expected Rgb"),
        };
        assert!(shade_l > base_l);
    }

    // --- Variables override ---

    #[test]
    fn variables_override_computed_shades() {
        let mut theme = default_dark_theme();
        let override_color = TcssColor::Rgb(99, 99, 99);
        theme
            .variables
            .insert("primary".to_string(), override_color);
        assert_eq!(theme.resolve("primary"), Some(TcssColor::Rgb(99, 99, 99)));
    }

    #[test]
    fn variables_override_shade_variant() {
        let mut theme = default_dark_theme();
        let override_color = TcssColor::Rgb(42, 42, 42);
        theme
            .variables
            .insert("primary-lighten-1".to_string(), override_color);
        assert_eq!(
            theme.resolve("primary-lighten-1"),
            Some(TcssColor::Rgb(42, 42, 42))
        );
    }

    // --- lighten_color direct tests ---

    #[test]
    fn lighten_color_positive_delta() {
        let base = TcssColor::Rgb(100, 100, 100);
        let lighter = lighten_color(base, 0.1);
        let base_l = rgb_to_hsl(100, 100, 100).2;
        match lighter {
            TcssColor::Rgb(r, g, b) => {
                let new_l = rgb_to_hsl(r, g, b).2;
                assert!(new_l > base_l);
            }
            _ => panic!("expected Rgb"),
        }
    }

    #[test]
    fn lighten_color_negative_delta_darkens() {
        let base = TcssColor::Rgb(100, 100, 100);
        let darker = lighten_color(base, -0.1);
        let base_l = rgb_to_hsl(100, 100, 100).2;
        match darker {
            TcssColor::Rgb(r, g, b) => {
                let new_l = rgb_to_hsl(r, g, b).2;
                assert!(new_l < base_l);
            }
            _ => panic!("expected Rgb"),
        }
    }

    #[test]
    fn lighten_color_clamps_to_max() {
        let base = TcssColor::Rgb(250, 250, 250);
        let result = lighten_color(base, 1.0);
        match result {
            TcssColor::Rgb(r, g, b) => {
                let l = rgb_to_hsl(r, g, b).2;
                assert!(l <= 1.0);
            }
            _ => panic!("expected Rgb"),
        }
    }

    #[test]
    fn lighten_color_non_rgb_unchanged() {
        let reset = TcssColor::Reset;
        assert_eq!(lighten_color(reset, 0.5), TcssColor::Reset);

        let named = TcssColor::Named("red");
        assert_eq!(lighten_color(named, 0.5), TcssColor::Named("red"));
    }

    // --- Light theme tests ---

    #[test]
    fn default_light_theme_colors() {
        let theme = default_light_theme();
        assert_eq!(theme.name, "textual-light");
        assert_eq!(theme.primary, (0, 69, 120));
        assert_eq!(theme.background, (224, 224, 224));
        // No foreground in the definition: the background's inverse.
        assert_eq!(theme.foreground, (31, 31, 31));
        assert!(!theme.dark);
    }

    #[test]
    fn light_theme_resolves_variables() {
        let theme = default_light_theme();
        assert_eq!(theme.resolve("primary"), Some(TcssColor::Rgb(0, 69, 120)));
        assert_eq!(
            theme.resolve("background"),
            Some(TcssColor::Rgb(224, 224, 224))
        );
        assert!(theme.resolve("primary-lighten-1").is_some());
    }

    // --- Named theme tests ---

    #[test]
    fn tokyo_night_theme_colors() {
        let theme = tokyo_night_theme();
        assert_eq!(theme.name, "tokyo-night");
        assert_eq!(theme.background, (26, 27, 38));
        assert_eq!(theme.primary, (0xBB, 0x9A, 0xF7));
        assert!(theme.dark);
    }

    #[test]
    fn nord_theme_colors() {
        let theme = nord_theme();
        assert_eq!(theme.name, "nord");
        assert_eq!(theme.background, (46, 52, 64));
        assert_eq!(theme.primary, (136, 192, 208));
        assert!(theme.dark);
    }

    #[test]
    fn gruvbox_dark_theme_colors() {
        let theme = gruvbox_dark_theme();
        assert_eq!(theme.name, "gruvbox");
        assert_eq!(theme.background, (40, 40, 40));
        assert_eq!(theme.primary, (0x85, 0xA5, 0x98));
        assert!(theme.dark);
    }

    #[test]
    fn dracula_theme_colors() {
        let theme = dracula_theme();
        assert_eq!(theme.name, "dracula");
        assert_eq!(theme.background, (40, 42, 54));
        assert_eq!(theme.primary, (189, 147, 249));
        assert!(theme.dark);
    }

    #[test]
    fn catppuccin_mocha_theme_colors() {
        let theme = catppuccin_mocha_theme();
        assert_eq!(theme.name, "catppuccin-mocha");
        assert_eq!(theme.background, (0x18, 0x18, 0x25));
        assert_eq!(theme.primary, (0xF5, 0xC2, 0xE7));
        assert_eq!(
            theme_by_name("catppuccin").unwrap().name,
            "catppuccin-mocha"
        );
        assert!(theme.dark);
    }

    // --- builtin_themes and theme_by_name ---

    #[test]
    fn builtin_themes_count() {
        let themes = builtin_themes();
        // Textual's built-in themes, less textual-ansi.
        assert_eq!(themes.len(), 19);
    }

    #[test]
    fn builtin_themes_unique_names() {
        let themes = builtin_themes();
        let names: Vec<&str> = themes.iter().map(|t| t.name.as_str()).collect();
        let mut unique = names.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(names.len(), unique.len(), "theme names must be unique");
    }

    #[test]
    fn theme_by_name_found() {
        assert!(theme_by_name("textual-dark").is_some());
        assert!(theme_by_name("textual-light").is_some());
        assert!(theme_by_name("tokyo-night").is_some());
        assert!(theme_by_name("nord").is_some());
        assert!(theme_by_name("gruvbox").is_some());
        assert!(theme_by_name("dracula").is_some());
        assert!(theme_by_name("catppuccin").is_some());
    }

    #[test]
    fn theme_by_name_not_found() {
        assert!(theme_by_name("nonexistent").is_none());
    }

    #[test]
    fn all_themes_resolve_all_base_names() {
        let base_names = [
            "primary",
            "secondary",
            "accent",
            "surface",
            "panel",
            "background",
            "foreground",
            "success",
            "warning",
            "error",
        ];
        for theme in builtin_themes() {
            for name in &base_names {
                assert!(
                    theme.resolve(name).is_some(),
                    "theme '{}' failed to resolve '{}'",
                    theme.name,
                    name
                );
            }
        }
    }

    #[test]
    fn all_themes_resolve_shades() {
        for theme in builtin_themes() {
            // Every theme should produce distinct lighten/darken shades
            let base = theme.resolve("primary").unwrap();
            let lighter = theme.resolve("primary-lighten-1").unwrap();
            let darker = theme.resolve("primary-darken-1").unwrap();
            assert_ne!(base, lighter, "theme '{}' lighten-1 == base", theme.name);
            assert_ne!(base, darker, "theme '{}' darken-1 == base", theme.name);
        }
    }
}
