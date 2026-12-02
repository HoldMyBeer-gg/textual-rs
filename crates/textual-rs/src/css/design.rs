//! A port of Python Textual's colour system (textual/design.py and the parts
//! of textual/color.py it uses), so theme variables come out as Textual's.
//!
//! [`ColorSystem::generate`] returns every variable as Textual writes it: a
//! hex colour (`#RRGGBB`, or `#RRGGBBAA` with alpha), an `auto N%` contrast
//! colour, or a text style such as `bold`. The arithmetic follows Textual's
//! exactly, truncation included, and is checked against Textual's own output
//! for every built-in theme.

use std::collections::{BTreeMap, HashMap};

/// A colour as Textual's `Color` holds it: integer channels (which may stray
/// out of range until clamped) and a float alpha.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    /// Red, 0 to 255 once clamped.
    pub r: i64,
    /// Green, 0 to 255 once clamped.
    pub g: i64,
    /// Blue, 0 to 255 once clamped.
    pub b: i64,
    /// Alpha, 0 to 1.
    pub a: f64,
}

const WHITE: Color = Color::rgb(255, 255, 255);
const BLACK: Color = Color::rgb(0, 0, 0);

impl Color {
    /// An opaque colour.
    pub const fn rgb(r: i64, g: i64, b: i64) -> Self {
        Color { r, g, b, a: 1.0 }
    }

    /// Parse `#rgb`, `#rrggbb` or `#rrggbbaa`.
    pub fn parse(text: &str) -> Option<Self> {
        let hex = text.trim().strip_prefix('#')?;
        let byte = |s: &str| i64::from_str_radix(s, 16).ok();
        match hex.len() {
            3 => {
                let d = |i: usize| byte(&hex[i..=i]).map(|v| v * 17);
                Some(Color::rgb(d(0)?, d(1)?, d(2)?))
            }
            6 | 8 => {
                let mut c = Color::rgb(byte(&hex[0..2])?, byte(&hex[2..4])?, byte(&hex[4..6])?);
                if hex.len() == 8 {
                    c.a = byte(&hex[6..8])? as f64 / 255.0;
                }
                Some(c)
            }
            _ => None,
        }
    }

    /// This colour with channels clamped to 0..=255 and alpha to 0..=1.
    pub fn clamped(self) -> Self {
        Color {
            r: self.r.clamp(0, 255),
            g: self.g.clamp(0, 255),
            b: self.b.clamp(0, 255),
            a: self.a.clamp(0.0, 1.0),
        }
    }

    /// `#RRGGBB`, or `#RRGGBBAA` when not opaque.
    pub fn hex(self) -> String {
        let c = self.clamped();
        if c.a == 1.0 {
            format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b)
        } else {
            let a = (c.a * 255.0) as i64;
            format!("#{:02X}{:02X}{:02X}{:02X}", c.r, c.g, c.b, a)
        }
    }

    /// The same colour with another alpha.
    pub fn with_alpha(self, a: f64) -> Self {
        Color { a, ..self }
    }

    /// Each channel subtracted from 255.
    pub fn inverse(self) -> Self {
        Color::rgb(255 - self.r, 255 - self.g, 255 - self.b).with_alpha(self.a)
    }

    /// Perceptual brightness, 0 for black to 1 for white.
    pub fn brightness(self) -> f64 {
        let (r, g, b) = (
            self.r as f64 / 255.0,
            self.g as f64 / 255.0,
            self.b as f64 / 255.0,
        );
        (299.0 * r + 587.0 * g + 114.0 * b) / 1000.0
    }

    /// White on a dark colour, black on a light one, at `alpha`.
    pub fn contrast_text(self, alpha: f64) -> Self {
        let base = if self.brightness() < 0.5 {
            WHITE
        } else {
            BLACK
        };
        base.with_alpha(alpha)
    }

    /// A colour `factor` of the way to `destination`; alpha blends too
    /// unless given.
    pub fn blend(self, destination: Color, factor: f64, alpha: Option<f64>) -> Self {
        if factor <= 0.0 {
            return self;
        }
        if factor >= 1.0 {
            return destination;
        }
        let ch = |a: i64, b: i64| (a as f64 + (b - a) as f64 * factor) as i64;
        Color {
            r: ch(self.r, destination.r),
            g: ch(self.g, destination.g),
            b: ch(self.b, destination.b),
            a: alpha.unwrap_or(self.a + (destination.a - self.a) * factor),
        }
    }

    /// Composite `other` over this colour by its alpha (Textual's `+`).
    pub fn over(self, other: Color) -> Self {
        self.blend(other, other.a, Some(1.0))
    }

    /// Tint toward `color` by its alpha, keeping this colour's alpha.
    pub fn tint(self, color: Color) -> Self {
        let ch = |a: i64, b: i64| (a as f64 + (b - a) as f64 * color.a) as i64;
        Color {
            r: ch(self.r, color.r),
            g: ch(self.g, color.g),
            b: ch(self.b, color.b),
            a: self.a,
        }
    }

    /// Darken by `amount` (0 to 1) of L* in CIE-Lab; negative lightens.
    pub fn darken(self, amount: f64) -> Self {
        let (l, a, b) = rgb_to_lab(self);
        lab_to_rgb(l - amount * 100.0, a, b, self.a).clamped()
    }

    /// Lighten by `amount` (0 to 1) of L* in CIE-Lab.
    pub fn lighten(self, amount: f64) -> Self {
        self.darken(-amount)
    }
}

fn rgb_to_lab(c: Color) -> (f64, f64, f64) {
    let lin = |v: i64| {
        let v = v as f64 / 255.0;
        if v > 0.04045 {
            ((v + 0.055) / 1.055).powf(2.4)
        } else {
            v / 12.92
        }
    };
    let (r, g, b) = (lin(c.r), lin(c.g), lin(c.b));
    let x = (r * 41.24 + g * 35.76 + b * 18.05) / 95.047;
    let y = (r * 21.26 + g * 71.52 + b * 7.22) / 100.0;
    let z = (r * 1.93 + g * 11.92 + b * 95.05) / 108.883;
    let off = 16.0 / 116.0;
    let f = |t: f64| {
        if t > 0.008856 {
            t.powf(1.0 / 3.0)
        } else {
            7.787 * t + off
        }
    };
    let (x, y, z) = (f(x), f(y), f(z));
    (116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z))
}

fn lab_to_rgb(l: f64, a: f64, b: f64, alpha: f64) -> Color {
    let y = (l + 16.0) / 116.0;
    let x = a / 500.0 + y;
    let z = y - b / 200.0;
    let off = 16.0 / 116.0;
    let cut = 0.2068930344;
    let y = if y > cut {
        y.powf(3.0)
    } else {
        (y - off) / 7.787
    };
    let x = if x > cut {
        0.95047 * x.powf(3.0)
    } else {
        0.122059 * (x - off)
    };
    let z = if z > cut {
        1.08883 * z.powf(3.0)
    } else {
        0.139827 * (z - off)
    };
    let r = x * 3.2406 + y * -1.5372 + z * -0.4986;
    let g = x * -0.9689 + y * 1.8758 + z * 0.0415;
    let bl = x * 0.0557 + y * -0.2040 + z * 1.0570;
    let gamma = |c: f64| {
        let c = if c > 0.0031308 {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        } else {
            12.92 * c
        };
        (c * 255.0) as i64
    };
    Color {
        r: gamma(r),
        g: gamma(g),
        b: gamma(bl),
        a: alpha,
    }
}

const DEFAULT_DARK_BACKGROUND: Color = Color::rgb(0x12, 0x12, 0x12);
const DEFAULT_DARK_SURFACE: Color = Color::rgb(0x1e, 0x1e, 0x1e);
const DEFAULT_LIGHT_SURFACE: Color = Color::rgb(0xf5, 0xf5, 0xf5);
const DEFAULT_LIGHT_BACKGROUND: Color = Color::rgb(0xef, 0xef, 0xef);

/// A theme's definition, as Textual's `ColorSystem` takes it: base colours
/// as hex strings (`None` derives one), and overrides for any variable.
#[derive(Debug, Clone)]
pub struct ColorSystem {
    /// The main theme colour.
    pub primary: String,
    /// A second theme colour; defaults to `primary`.
    pub secondary: Option<String>,
    /// Warnings; defaults to `primary`.
    pub warning: Option<String>,
    /// Errors; defaults to `secondary`.
    pub error: Option<String>,
    /// Success; defaults to `secondary`.
    pub success: Option<String>,
    /// Accents; defaults to `primary`.
    pub accent: Option<String>,
    /// Text; defaults to the inverse of `background`.
    pub foreground: Option<String>,
    /// The screen; defaults to Textual's dark or light background.
    pub background: Option<String>,
    /// Widget surfaces; defaults to Textual's dark or light surface.
    pub surface: Option<String>,
    /// Panels; defaults to `surface` blended toward `primary`.
    pub panel: Option<String>,
    /// A faint highlight; defaults to contrast text at 4%.
    pub boost: Option<String>,
    /// A dark theme.
    pub dark: bool,
    /// How far apart the `-lighten-N` / `-darken-N` shades are.
    pub luminosity_spread: f64,
    /// Text alpha (kept for parity with Textual; unused by `generate`).
    pub text_alpha: f64,
    /// Values for specific variables, used as given.
    pub variables: HashMap<String, String>,
}

/// A colour system's base colours, after deriving the unset ones.
#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(missing_docs)]
pub struct Bases {
    pub primary: Color,
    pub secondary: Color,
    pub warning: Color,
    pub error: Color,
    pub success: Color,
    pub accent: Color,
    pub foreground: Color,
    pub background: Color,
    pub surface: Color,
    pub panel: Color,
    pub boost: Color,
}

impl ColorSystem {
    /// The base colours `generate` works from, with unset ones derived as
    /// Textual derives them. (The generated `$primary` and so on can differ
    /// from these by a level: Textual passes even shade 0 through Lab.)
    pub fn bases(&self) -> Bases {
        let parse = |s: &Option<String>| s.as_deref().and_then(Color::parse);
        let primary = Color::parse(&self.primary).unwrap_or(WHITE);
        let secondary = parse(&self.secondary).unwrap_or(primary);
        let (background, surface) = if self.dark {
            (
                parse(&self.background).unwrap_or(DEFAULT_DARK_BACKGROUND),
                parse(&self.surface).unwrap_or(DEFAULT_DARK_SURFACE),
            )
        } else {
            (
                parse(&self.background).unwrap_or(DEFAULT_LIGHT_BACKGROUND),
                parse(&self.surface).unwrap_or(DEFAULT_LIGHT_SURFACE),
            )
        };
        let contrast_text = background.contrast_text(1.0);
        let boost = parse(&self.boost).unwrap_or_else(|| contrast_text.with_alpha(0.04));
        let panel = match parse(&self.panel) {
            Some(p) => p,
            None => {
                let p = surface.blend(primary, 0.1, Some(1.0));
                if self.dark {
                    p.over(boost)
                } else {
                    p
                }
            }
        };
        Bases {
            primary,
            secondary,
            warning: parse(&self.warning).unwrap_or(primary),
            error: parse(&self.error).unwrap_or(secondary),
            success: parse(&self.success).unwrap_or(secondary),
            accent: parse(&self.accent).unwrap_or(primary),
            foreground: parse(&self.foreground).unwrap_or_else(|| background.inverse()),
            background,
            surface,
            panel,
            boost,
        }
    }

    /// Every theme variable, as Textual's `ColorSystem.generate()` makes it.
    pub fn generate(&self) -> BTreeMap<String, String> {
        let Bases {
            primary,
            secondary,
            warning,
            error,
            success,
            accent,
            foreground,
            background,
            surface,
            panel,
            boost,
        } = self.bases();
        let dark = self.dark;
        let spread = self.luminosity_spread;
        let contrast_text = background.contrast_text(1.0);

        let mut colors: BTreeMap<String, String> = BTreeMap::new();
        let get = |name: &str, default: String| -> String {
            self.variables.get(name).cloned().unwrap_or(default)
        };

        for (name, c) in [
            ("text-primary", primary),
            ("text-secondary", secondary),
            ("text-warning", warning),
            ("text-error", error),
            ("text-success", success),
            ("text-accent", accent),
        ] {
            colors.insert(name.into(), contrast_text.tint(c.with_alpha(0.66)).hex());
        }

        let step = spread / 2.0;
        let shades = (-3i32..=3).map(|n| {
            let label = match n.cmp(&0) {
                std::cmp::Ordering::Less => format!("-darken-{}", -n),
                std::cmp::Ordering::Greater => format!("-lighten-{n}"),
                std::cmp::Ordering::Equal => String::new(),
            };
            (label, f64::from(n) * step)
        });
        let shades: Vec<(String, f64)> = shades.collect();
        for (name, color) in [
            ("primary", primary),
            ("secondary", secondary),
            ("primary-background", primary),
            ("secondary-background", secondary),
            ("background", background),
            ("foreground", foreground),
            ("panel", panel),
            ("boost", boost),
            ("surface", surface),
            ("warning", warning),
            ("error", error),
            ("success", success),
            ("accent", accent),
        ] {
            let dark_shade = dark && matches!(name, "primary-background" | "secondary-background");
            for (suffix, delta) in &shades {
                let key = format!("{name}{suffix}");
                let value = if dark_shade {
                    match self.variables.get(&key) {
                        Some(v) => v.clone(),
                        None => background
                            .blend(color, 0.15, Some(1.0))
                            .blend(WHITE, spread + delta, Some(1.0))
                            .clamped()
                            .hex(),
                    }
                } else {
                    get(&key, color.lighten(*delta).hex())
                };
                colors.insert(key, value);
            }
        }

        colors.insert("text".into(), get("text", "auto 87%".into()));
        colors.insert("text-muted".into(), get("text-muted", "auto 60%".into()));
        colors.insert(
            "text-disabled".into(),
            get("text-disabled", "auto 38%".into()),
        );

        for (name, c) in [
            ("primary-muted", primary),
            ("secondary-muted", secondary),
            ("accent-muted", accent),
            ("warning-muted", warning),
            ("error-muted", error),
            ("success-muted", success),
        ] {
            colors.insert(name.into(), get(name, c.blend(background, 0.7, None).hex()));
        }

        colors.insert(
            "foreground-muted".into(),
            get("foreground-muted", foreground.with_alpha(0.6).hex()),
        );
        colors.insert(
            "foreground-disabled".into(),
            get("foreground-disabled", foreground.with_alpha(0.38).hex()),
        );

        let text = colors["text"].clone();
        let set = |colors: &mut BTreeMap<String, String>, name: &str, default: String| {
            colors.insert(name.into(), get(name, default));
        };
        set(&mut colors, "block-cursor-foreground", text.clone());
        set(&mut colors, "block-cursor-background", primary.hex());
        set(&mut colors, "block-cursor-text-style", "bold".into());
        set(
            &mut colors,
            "block-cursor-blurred-foreground",
            foreground.hex(),
        );
        set(
            &mut colors,
            "block-cursor-blurred-background",
            primary.with_alpha(0.3).hex(),
        );
        set(
            &mut colors,
            "block-cursor-blurred-text-style",
            "none".into(),
        );
        set(
            &mut colors,
            "block-hover-background",
            boost.with_alpha(0.1).hex(),
        );

        set(&mut colors, "border", primary.hex());
        set(&mut colors, "border-blurred", surface.darken(0.025).hex());
        set(
            &mut colors,
            "surface-active",
            surface.lighten(spread / 2.5).hex(),
        );

        let background_darken_1 =
            Color::parse(&colors["background-darken-1"]).unwrap_or(background);
        set(
            &mut colors,
            "scrollbar",
            background_darken_1.over(primary.with_alpha(0.4)).hex(),
        );
        set(
            &mut colors,
            "scrollbar-hover",
            background_darken_1.over(primary.with_alpha(0.5)).hex(),
        );
        set(&mut colors, "scrollbar-active", primary.hex());
        let bd1 = colors["background-darken-1"].clone();
        set(&mut colors, "scrollbar-background", bd1);
        let sb = colors["scrollbar-background"].clone();
        set(&mut colors, "scrollbar-corner-color", sb.clone());
        set(&mut colors, "scrollbar-background-hover", sb.clone());
        set(&mut colors, "scrollbar-background-active", sb);

        set(&mut colors, "link-background", "initial".into());
        set(&mut colors, "link-background-hover", primary.hex());
        set(&mut colors, "link-color", text.clone());
        set(&mut colors, "link-style", "underline".into());
        set(&mut colors, "link-color-hover", text.clone());
        set(&mut colors, "link-style-hover", "bold not underline".into());

        set(&mut colors, "footer-foreground", foreground.hex());
        set(&mut colors, "footer-background", panel.hex());
        set(&mut colors, "footer-key-foreground", accent.hex());
        set(&mut colors, "footer-key-background", "transparent".into());
        set(
            &mut colors,
            "footer-description-foreground",
            foreground.hex(),
        );
        set(
            &mut colors,
            "footer-description-background",
            "transparent".into(),
        );
        set(&mut colors, "footer-item-background", "transparent".into());

        set(&mut colors, "input-cursor-background", foreground.hex());
        set(&mut colors, "input-cursor-foreground", background.hex());
        set(&mut colors, "input-cursor-text-style", "none".into());
        let primary_lighten_1 = Color::parse(&colors["primary-lighten-1"]).unwrap_or(primary);
        set(
            &mut colors,
            "input-selection-background",
            primary_lighten_1.with_alpha(0.4).hex(),
        );

        for (n, color, style) in [
            (1, primary.hex(), "bold"),
            (2, primary.hex(), "underline"),
            (3, primary.hex(), "bold"),
            (4, foreground.hex(), "bold underline"),
            (5, foreground.hex(), "bold"),
            (6, colors["foreground-muted"].clone(), "bold"),
        ] {
            set(&mut colors, &format!("markdown-h{n}-color"), color);
            set(
                &mut colors,
                &format!("markdown-h{n}-background"),
                "transparent".into(),
            );
            set(
                &mut colors,
                &format!("markdown-h{n}-text-style"),
                style.into(),
            );
        }

        set(&mut colors, "button-foreground", foreground.hex());
        set(&mut colors, "button-color-foreground", text);
        set(&mut colors, "button-focus-text-style", "b reverse".into());

        colors
    }
}
