//! CSS cascade resolution: applies stylesheets in specificity order to compute final widget styles.

use crate::css::design::Color;
use crate::css::parser::{parse_stylesheet, Rule};
use crate::css::selector::{selector_matches, subject_has_focus, Specificity};
use crate::css::theme::Theme;
use crate::css::types::{ComputedStyle, Declaration, TcssColor, TcssValue, TextStyle};
use crate::widget::context::AppContext;
use crate::widget::WidgetId;

/// Resolve theme variable references in declarations.
///
/// Replaces `TcssValue::Variable(name)` with `TcssValue::Color(resolved)` using the theme.
/// Unknown variables are left as Variable (silently ignored by apply_declarations).
fn resolve_variables(decls: &[Declaration], theme: &Theme) -> Vec<Declaration> {
    decls
        .iter()
        .map(|d| match &d.value {
            TcssValue::Variable(ref name) => {
                if let Some(color) = theme.resolve(name) {
                    Declaration {
                        property: d.property.clone(),
                        value: TcssValue::Color(color),
                    }
                } else {
                    d.clone()
                }
            }
            TcssValue::BorderWithVariable(ref style, ref name) => {
                if let Some(color) = theme.resolve(name) {
                    Declaration {
                        property: d.property.clone(),
                        value: TcssValue::BorderWithColor(*style, color),
                    }
                } else {
                    d.clone()
                }
            }
            TcssValue::TextStyleVariable(ref name) => {
                match theme.variable(name).and_then(|v| TextStyle::parse(&v)) {
                    Some(ts) => Declaration {
                        property: d.property.clone(),
                        value: TcssValue::TextStyle(ts),
                    },
                    None => d.clone(),
                }
            }
            TcssValue::TintWithVariable(ref name, amount) => match theme.resolve(name) {
                Some(color) => Declaration {
                    property: d.property.clone(),
                    value: TcssValue::Tint(color, *amount),
                },
                None => d.clone(),
            },
            _ => d.clone(),
        })
        .collect()
}

/// Blend `from` toward `to` by `amount`, as Python Textual's `Color.blend`
/// does (each channel truncated).
pub(crate) fn textual_blend(from: (u8, u8, u8), to: (u8, u8, u8), amount: f32) -> (u8, u8, u8) {
    let ch = |a: u8, b: u8| {
        (f32::from(a) + (f32::from(b) - f32::from(a)) * amount)
            .trunc()
            .clamp(0.0, 255.0) as u8
    };
    (ch(from.0, to.0), ch(from.1, to.1), ch(from.2, to.2))
}

/// Fold `background-tint` into the background colour.
fn apply_tint(style: &mut ComputedStyle) {
    if let (TcssColor::Rgb(r, g, b), Some((TcssColor::Rgb(tr, tg, tb), amount))) =
        (style.background, style.background_tint)
    {
        let (r, g, b) = textual_blend((r, g, b), (tr, tg, tb), amount);
        style.background = TcssColor::Rgb(r, g, b);
    }
}

/// Put the text colour over the background, as Textual does: `auto` is
/// the background's contrast colour (white or black) at its alpha, and any
/// colour with alpha is blended over the background.
fn composite_color(style: &mut ComputedStyle) {
    let TcssColor::Rgb(r, g, b) = style.background else {
        return;
    };
    if let Some((r, g, b)) = color_over((r, g, b), style.color) {
        style.color = TcssColor::Rgb(r, g, b);
    }
}

/// `fg` as it shows over the opaque `bg`: `auto` is the background's
/// contrast colour at its alpha, and a colour with alpha is blended over
/// it. `None` for colours that need no compositing (opaque, named, reset).
pub(crate) fn color_over(bg: (u8, u8, u8), fg: TcssColor) -> Option<(u8, u8, u8)> {
    let bg = Color::rgb(bg.0.into(), bg.1.into(), bg.2.into());
    let fg = match fg {
        TcssColor::Auto(pct) => bg.contrast_text(f64::from(pct) / 100.0),
        TcssColor::Rgba(r, g, b, a) => {
            Color::rgb(r.into(), g.into(), b.into()).with_alpha(f64::from(a) / 255.0)
        }
        _ => return None,
    };
    let c = bg.over(fg).clamped();
    Some((c.r as u8, c.g as u8, c.b as u8))
}

/// A parsed TCSS stylesheet with its rules.
#[derive(Debug, Clone, Default)]
pub struct Stylesheet {
    /// The ordered list of CSS rules parsed from the stylesheet text.
    pub rules: Vec<Rule>,
    /// Widget defaults, like Textual's DEFAULT_CSS: every rule in a
    /// stylesheet that isn't defaults wins over these, whatever the
    /// specificity.
    pub defaults: bool,
}

impl Stylesheet {
    /// Parse a CSS string into a Stylesheet, returning any parse errors.
    pub fn parse(css: &str) -> (Self, Vec<String>) {
        let (rules, errors) = parse_stylesheet(css);
        (
            Stylesheet {
                rules,
                defaults: false,
            },
            errors,
        )
    }

    /// Create an empty stylesheet.
    pub fn empty() -> Self {
        Stylesheet::default()
    }
}

/// Build a stylesheet from multiple CSS strings (e.g. default CSS from widget types).
pub fn stylesheet_from_css_strings(css_strings: &[&str]) -> (Stylesheet, Vec<String>) {
    let combined = css_strings.join("\n");
    Stylesheet::parse(&combined)
}

/// Resolve the cascade for a single widget, returning its ComputedStyle.
///
/// Stylesheets are applied in order (index 0 = lowest precedence, last = highest),
/// within each stylesheet rules are applied in specificity order (lower specificity first),
/// with source order as tiebreaker (later rule wins at equal specificity).
/// Inline styles (ctx.inline_styles) are applied last, overriding all.
pub fn resolve_cascade(
    widget_id: WidgetId,
    stylesheets: &[Stylesheet],
    ctx: &AppContext,
) -> ComputedStyle {
    resolve_cascade_tracking_focus(widget_id, stylesheets, ctx).0
}

/// [`resolve_cascade`], also reporting whether a matched `:focus` rule set
/// the widget's border. Its focused border is then drawn as the stylesheet
/// says, instead of the built-in focus accent.
pub(crate) fn resolve_cascade_tracking_focus(
    widget_id: WidgetId,
    stylesheets: &[Stylesheet],
    ctx: &AppContext,
) -> (ComputedStyle, bool) {
    // Collect matching rules with their sort keys. Sort key: (tier,
    // specificity, source order), lower applied first and overridden by
    // higher; widget defaults are the lower tier. The flag says the rule's
    // subject has :focus and it sets a border.
    let mut matched: Vec<(bool, Specificity, usize, bool, &Vec<Declaration>)> = Vec::new();

    for (sheet_idx, stylesheet) in stylesheets.iter().enumerate() {
        for (rule_idx, rule) in stylesheet.rules.iter().enumerate() {
            if let Some(media) = &rule.media {
                if !media.matches(ctx.terminal_size.0, ctx.terminal_size.1) {
                    continue;
                }
            }
            // Find the highest specificity matching selector for this rule
            let matching: Vec<_> = rule
                .selectors
                .iter()
                .filter(|sel| selector_matches(sel, widget_id, ctx))
                .collect();
            let max_spec = matching.iter().map(|sel| sel.specificity()).max();

            let focus_border = matching.iter().any(|sel| subject_has_focus(sel));

            if let Some(spec) = max_spec {
                let source_order = sheet_idx * 100_000 + rule_idx;
                matched.push((
                    !stylesheet.defaults,
                    spec,
                    source_order,
                    focus_border,
                    &rule.declarations,
                ));
            }
        }
    }

    // Sort ascending: lower tier/specificity/source order first, applied
    // first, then overridden.
    matched.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });

    // Focus is "styled" when a :focus rule applies to the widget: then it
    // looks as the stylesheets say, as in Textual, with no fallback focus
    // border on top.
    let focus_border = matched.iter().any(|m| m.3);

    // Apply declarations in order (later overwrites earlier), resolving theme variables
    let mut style = ComputedStyle::default();
    // A screen gets Textual's Screen default, `background: $background`,
    // when the app uses the widget defaults at all.
    // A ModalScreen's is `$background 60%`: it dims the screen beneath.
    if stylesheets.iter().any(|s| s.defaults) && ctx.screen_stack.contains(&widget_id) {
        let (r, g, b) = ctx.theme.background;
        let modal = ctx.arena.get(widget_id).is_some_and(|w| w.is_modal());
        style.background = if modal {
            TcssColor::Rgba(r, g, b, 153)
        } else {
            TcssColor::Rgb(r, g, b)
        };
        // Textual's Screen is `color: $foreground`: the dim needs a colour to
        // blend text in the terminal's default colour from.
        if modal {
            let (r, g, b) = ctx.theme.foreground;
            style.color = TcssColor::Rgb(r, g, b);
        }
    }
    for (_, _, _, _, decls) in &matched {
        let resolved = resolve_variables(decls, &ctx.theme);
        style.apply_declarations(&resolved);
    }

    // Apply inline styles last (highest specificity), also resolving variables
    if let Some(inline) = ctx.inline_styles.get(widget_id) {
        let resolved = resolve_variables(inline, &ctx.theme);
        style.apply_declarations(&resolved);
    }
    apply_tint(&mut style);
    composite_color(&mut style);

    (style, focus_border)
}

/// Walk the widget subtree rooted at `screen_id` in DFS order and compute styles for all widgets.
pub fn apply_cascade_to_tree(
    screen_id: WidgetId,
    stylesheets: &[Stylesheet],
    ctx: &mut AppContext,
) {
    // Collect all widget IDs in DFS order
    let mut stack = vec![screen_id];
    let mut order = Vec::new();

    while let Some(id) = stack.pop() {
        order.push(id);
        if let Some(children) = ctx.children.get(id) {
            // Push in reverse order so we process first child first
            for &child in children.iter().rev() {
                stack.push(child);
            }
        }
    }

    // Compute and store styles
    for id in order {
        let (computed, focus_border) = resolve_cascade_tracking_focus(id, stylesheets, ctx);
        ctx.computed_styles.insert(id, computed);
        ctx.focus_border_styled.insert(id, focus_border);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::css::types::{
        BorderStyle, ComputedStyle, Declaration, PseudoClass, PseudoClassSet, TcssColor,
        TcssDisplay, TcssValue,
    };
    use crate::widget::context::AppContext;
    use ratatui::{buffer::Buffer, layout::Rect};

    // Test widgets
    struct TestWidget {
        type_name: &'static str,
        classes: Vec<&'static str>,
        id: Option<&'static str>,
    }

    impl crate::widget::Widget for TestWidget {
        fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
        fn widget_type_name(&self) -> &'static str {
            self.type_name
        }
        fn classes(&self) -> &[&str] {
            &self.classes
        }
        fn id(&self) -> Option<&str> {
            self.id
        }
    }

    fn btn() -> Box<dyn crate::widget::Widget> {
        Box::new(TestWidget {
            type_name: "Button",
            classes: vec![],
            id: None,
        })
    }

    fn btn_with_class(cls: &'static str) -> Box<dyn crate::widget::Widget> {
        Box::new(TestWidget {
            type_name: "Button",
            classes: vec![cls],
            id: None,
        })
    }

    fn btn_with_id(id: &'static str) -> Box<dyn crate::widget::Widget> {
        Box::new(TestWidget {
            type_name: "Button",
            classes: vec![],
            id: Some(id),
        })
    }

    fn setup_single_widget(w: Box<dyn crate::widget::Widget>) -> (AppContext, WidgetId) {
        let mut ctx = AppContext::new();
        let id = ctx.arena.insert(w);
        ctx.parent.insert(id, None);
        ctx.pseudo_classes.insert(id, PseudoClassSet::default());
        ctx.computed_styles.insert(id, ComputedStyle::default());
        ctx.inline_styles.insert(id, Vec::new());
        (ctx, id)
    }

    #[test]
    fn resolve_cascade_single_type_rule() {
        let (ctx, id) = setup_single_widget(btn());
        let (stylesheet, errors) = Stylesheet::parse("Button { color: #ff0000; }");
        assert!(errors.is_empty());

        let style = resolve_cascade(id, &[stylesheet], &ctx);
        assert_eq!(style.color, TcssColor::Rgb(255, 0, 0));
    }

    #[test]
    fn resolve_cascade_class_overrides_type() {
        // Button selector (type specificity) and .active selector (class specificity)
        // .active should win because it has higher specificity
        let (ctx, id) = setup_single_widget(btn_with_class("active"));
        let css = "Button { color: #ff0000; } .active { color: #0000ff; }";
        let (stylesheet, errors) = Stylesheet::parse(css);
        assert!(errors.is_empty(), "errors: {:?}", errors);

        let style = resolve_cascade(id, &[stylesheet], &ctx);
        // Class (.active) has higher specificity than type (Button), so blue should win
        assert_eq!(
            style.color,
            TcssColor::Rgb(0, 0, 255),
            "class should override type"
        );
    }

    #[test]
    fn resolve_cascade_id_overrides_class() {
        let (_ctx, _id) = setup_single_widget(btn_with_id("main"));
        let css = ".active { color: #0000ff; } #main { color: #00ff00; }";
        // Only #main matches since this widget has no class "active"
        // But let's make a widget with both to test ID beats class
        let mut ctx2 = AppContext::new();
        let id2 = ctx2.arena.insert(Box::new(TestWidget {
            type_name: "Button",
            classes: vec!["active"],
            id: Some("main"),
        }) as Box<dyn crate::widget::Widget>);
        ctx2.parent.insert(id2, None);
        ctx2.pseudo_classes.insert(id2, PseudoClassSet::default());
        ctx2.computed_styles.insert(id2, ComputedStyle::default());
        ctx2.inline_styles.insert(id2, Vec::new());

        let (stylesheet, errors) = Stylesheet::parse(css);
        assert!(errors.is_empty());

        let style = resolve_cascade(id2, &[stylesheet], &ctx2);
        assert_eq!(
            style.color,
            TcssColor::Rgb(0, 255, 0),
            "ID should override class"
        );
    }

    #[test]
    fn resolve_cascade_inline_overrides_id() {
        let mut ctx = AppContext::new();
        let id = ctx.arena.insert(Box::new(TestWidget {
            type_name: "Button",
            classes: vec!["active"],
            id: Some("main"),
        }) as Box<dyn crate::widget::Widget>);
        ctx.parent.insert(id, None);
        ctx.pseudo_classes.insert(id, PseudoClassSet::default());
        ctx.computed_styles.insert(id, ComputedStyle::default());
        // Inline style sets color to red
        ctx.inline_styles.insert(
            id,
            vec![Declaration {
                property: "color".to_string(),
                value: TcssValue::Color(TcssColor::Rgb(255, 0, 0)),
            }],
        );

        let css = "#main { color: #0000ff; }";
        let (stylesheet, errors) = Stylesheet::parse(css);
        assert!(errors.is_empty());

        let style = resolve_cascade(id, &[stylesheet], &ctx);
        // Inline should win over ID selector
        assert_eq!(
            style.color,
            TcssColor::Rgb(255, 0, 0),
            "inline should override ID"
        );
    }

    #[test]
    fn resolve_cascade_same_specificity_later_source_wins() {
        let (ctx, id) = setup_single_widget(btn());
        // Two type selectors — same specificity; second rule (blue) should win
        let css = "Button { color: red; } Button { color: #0000ff; }";
        let (stylesheet, errors) = Stylesheet::parse(css);
        assert!(errors.is_empty(), "errors: {:?}", errors);

        let style = resolve_cascade(id, &[stylesheet], &ctx);
        assert_eq!(
            style.color,
            TcssColor::Rgb(0, 0, 255),
            "later source should win at equal specificity"
        );
    }

    #[test]
    fn resolve_cascade_focus_pseudo_class_only_when_focused() {
        let mut ctx = AppContext::new();
        let id = ctx.arena.insert(btn());
        ctx.parent.insert(id, None);
        ctx.pseudo_classes.insert(id, PseudoClassSet::default()); // no focus
        ctx.computed_styles.insert(id, ComputedStyle::default());
        ctx.inline_styles.insert(id, Vec::new());

        let css = "Button { color: red; } Button:focus { color: #0000ff; }";
        let (stylesheet, errors) = Stylesheet::parse(css);
        assert!(errors.is_empty(), "errors: {:?}", errors);

        // Without focus — should be red
        let style = resolve_cascade(id, std::slice::from_ref(&stylesheet), &ctx);
        assert_eq!(
            style.color,
            TcssColor::Rgb(255, 0, 0),
            "without focus should be red"
        );

        // Now add focus
        let mut pcs = PseudoClassSet::default();
        pcs.insert(PseudoClass::Focus);
        ctx.pseudo_classes.insert(id, pcs);

        let style = resolve_cascade(id, &[stylesheet], &ctx);
        assert_eq!(
            style.color,
            TcssColor::Rgb(0, 0, 255),
            "with focus should be blue"
        );
    }

    #[test]
    fn resolve_cascade_default_css_overridden_by_user() {
        let (ctx, id) = setup_single_widget(btn());

        // Default CSS at sheet index 0 (lowest)
        let (default_sheet, _) = Stylesheet::parse("Button { color: red; }");
        // User CSS at sheet index 1 (higher)
        let (user_sheet, _) = Stylesheet::parse("Button { color: #0000ff; }");

        let style = resolve_cascade(id, &[default_sheet, user_sheet], &ctx);
        // User stylesheet (sheet 1) should override default (sheet 0) even at equal specificity
        assert_eq!(
            style.color,
            TcssColor::Rgb(0, 0, 255),
            "user CSS should override default CSS"
        );
    }

    #[test]
    fn app_css_beats_widget_defaults_whatever_the_specificity() {
        // Textual: DEFAULT_CSS is a lower tier than the app's CSS, so a
        // plain type rule in the app wins over a more specific default.
        let (ctx, id) = setup_single_widget(btn_with_class("x"));
        let (mut defaults, _) = Stylesheet::parse("Button.x { color: red; }");
        defaults.defaults = true;
        let (user, _) = Stylesheet::parse("Button { color: #0000ff; }");
        let style = resolve_cascade(id, &[defaults, user], &ctx);
        assert_eq!(style.color, TcssColor::Rgb(0, 0, 255));
    }

    #[test]
    fn full_roundtrip_parse_cascade_computed_style() {
        let mut ctx = AppContext::new();
        let id = ctx.arena.insert(Box::new(TestWidget {
            type_name: "Button",
            classes: vec!["active"],
            id: Some("main"),
        }) as Box<dyn crate::widget::Widget>);
        ctx.parent.insert(id, None);
        ctx.pseudo_classes.insert(id, PseudoClassSet::default());
        ctx.computed_styles.insert(id, ComputedStyle::default());
        ctx.inline_styles.insert(id, Vec::new());

        let css = r#"
            Button { color: red; display: block; }
            .active { border: rounded; }
            #main { width: 50%; }
        "#;
        let (stylesheet, errors) = Stylesheet::parse(css);
        assert!(errors.is_empty(), "parse errors: {:?}", errors);

        let style = resolve_cascade(id, &[stylesheet], &ctx);

        // Type rule applied (lowest specificity)
        assert_eq!(style.color, TcssColor::Rgb(255, 0, 0));
        assert_eq!(style.display, TcssDisplay::Block);
        // Class rule applied (middle specificity)
        assert_eq!(style.border, BorderStyle::Rounded);
        // ID rule applied (highest specificity from selector)
        assert_eq!(style.width, crate::css::types::TcssDimension::Percent(50.0));
    }

    #[test]
    fn apply_cascade_to_tree_sets_computed_styles() {
        let mut ctx = AppContext::new();
        let screen = ctx.arena.insert(Box::new(TestWidget {
            type_name: "Screen",
            classes: vec![],
            id: None,
        }) as Box<dyn crate::widget::Widget>);
        let button = ctx.arena.insert(Box::new(TestWidget {
            type_name: "Button",
            classes: vec![],
            id: None,
        }) as Box<dyn crate::widget::Widget>);

        ctx.parent.insert(screen, None);
        ctx.parent.insert(button, Some(screen));
        ctx.children.insert(screen, vec![button]);
        ctx.children.insert(button, vec![]);
        ctx.pseudo_classes.insert(screen, PseudoClassSet::default());
        ctx.pseudo_classes.insert(button, PseudoClassSet::default());
        ctx.computed_styles.insert(screen, ComputedStyle::default());
        ctx.computed_styles.insert(button, ComputedStyle::default());
        ctx.inline_styles.insert(screen, Vec::new());
        ctx.inline_styles.insert(button, Vec::new());

        let css = "Button { color: red; }";
        let (stylesheet, errors) = Stylesheet::parse(css);
        assert!(errors.is_empty());

        apply_cascade_to_tree(screen, &[stylesheet], &mut ctx);

        let button_style = ctx.computed_styles.get(button).unwrap();
        assert_eq!(button_style.color, TcssColor::Rgb(255, 0, 0));
    }

    #[test]
    fn stylesheet_from_css_strings_combines_multiple() {
        let css1 = "Button { color: red; }";
        let css2 = "Label { display: block; }";
        let (stylesheet, errors) = stylesheet_from_css_strings(&[css1, css2]);
        assert!(errors.is_empty(), "errors: {:?}", errors);
        assert_eq!(stylesheet.rules.len(), 2);
    }

    // --- Theme variable resolution tests ---

    #[test]
    fn resolve_cascade_variable_primary_resolves_to_rgb() {
        let (ctx, id) = setup_single_widget(btn());
        let css = "Button { color: $primary; }";
        let (stylesheet, errors) = Stylesheet::parse(css);
        assert!(errors.is_empty(), "errors: {:?}", errors);

        let style = resolve_cascade(id, &[stylesheet], &ctx);
        // Default dark theme primary = (1, 120, 212)
        assert_eq!(style.color, TcssColor::Rgb(1, 120, 212));
    }

    #[test]
    fn resolve_cascade_variable_lighten() {
        let (ctx, id) = setup_single_widget(btn());
        let css = "Button { background: $primary-lighten-2; }";
        let (stylesheet, errors) = Stylesheet::parse(css);
        assert!(errors.is_empty(), "errors: {:?}", errors);

        let style = resolve_cascade(id, &[stylesheet], &ctx);
        // Should be a lighter shade of primary — not Reset, and not the base primary
        assert_ne!(style.background, TcssColor::Reset);
        assert_ne!(style.background, TcssColor::Rgb(1, 120, 212));
        // Verify it's an Rgb value
        assert!(matches!(style.background, TcssColor::Rgb(_, _, _)));
    }

    #[test]
    fn resolve_cascade_variable_darken() {
        let (ctx, id) = setup_single_widget(btn());
        let css = "Button { color: $accent-darken-1; }";
        let (stylesheet, errors) = Stylesheet::parse(css);
        assert!(errors.is_empty(), "errors: {:?}", errors);

        let style = resolve_cascade(id, &[stylesheet], &ctx);
        // Should be a darker shade of accent — not Reset, not base accent
        assert_ne!(style.color, TcssColor::Reset);
        assert_ne!(style.color, TcssColor::Rgb(255, 166, 43));
        assert!(matches!(style.color, TcssColor::Rgb(_, _, _)));
    }

    #[test]
    fn resolve_cascade_unknown_variable_ignored() {
        let (ctx, id) = setup_single_widget(btn());
        let css = "Button { color: $nonexistent; }";
        let (stylesheet, errors) = Stylesheet::parse(css);
        assert!(errors.is_empty(), "errors: {:?}", errors);

        let style = resolve_cascade(id, &[stylesheet], &ctx);
        // Unknown variable should not be applied — color stays at default Reset
        assert_eq!(style.color, TcssColor::Reset);
    }

    #[test]
    fn resolve_cascade_custom_theme() {
        let (mut ctx, id) = setup_single_widget(btn());
        // Set a custom theme with a different primary color
        ctx.theme.primary = (42, 42, 42);

        let css = "Button { color: $primary; }";
        let (stylesheet, errors) = Stylesheet::parse(css);
        assert!(errors.is_empty(), "errors: {:?}", errors);

        let style = resolve_cascade(id, &[stylesheet], &ctx);
        assert_eq!(style.color, TcssColor::Rgb(42, 42, 42));
    }

    #[test]
    fn resolve_cascade_all_base_variables() {
        let (ctx, id) = setup_single_widget(btn());
        let theme = &ctx.theme;

        // Test each base variable resolves correctly
        for (var_name, expected_rgb) in &[
            ("primary", theme.primary),
            ("secondary", theme.secondary),
            ("accent", theme.accent),
            ("surface", theme.surface),
            ("panel", theme.panel),
            ("background", theme.background),
            ("foreground", theme.foreground),
            ("success", theme.success),
            ("warning", theme.warning),
            ("error", theme.error),
        ] {
            let css = format!("Button {{ color: ${}; }}", var_name);
            let (stylesheet, errors) = Stylesheet::parse(&css);
            assert!(errors.is_empty(), "errors for {}: {:?}", var_name, errors);

            let style = resolve_cascade(id, &[stylesheet], &ctx);
            // Textual's $name is the base colour through Lab at shade 0,
            // which can be a level off the base itself.
            assert_eq!(
                Some(style.color),
                theme.resolve(var_name),
                "variable ${} near {:?}",
                var_name,
                expected_rgb
            );
        }
    }

    #[test]
    fn resolve_cascade_border_with_variable_resolves_to_color() {
        let (ctx, id) = setup_single_widget(btn());
        let css = "Button { border: tall $primary; }";
        let (stylesheet, errors) = Stylesheet::parse(css);
        assert!(errors.is_empty(), "errors: {:?}", errors);

        let style = resolve_cascade(id, &[stylesheet], &ctx);
        // border style should be Tall
        assert_eq!(style.border, BorderStyle::Tall);
        // The border colour comes from $primary (1, 120, 212); the text
        // colour is left alone, as in Textual.
        assert_eq!(style.border_color, Some(TcssColor::Rgb(1, 120, 212)));
        assert_eq!(style.color, TcssColor::Reset);
    }

    #[test]
    fn appcontext_has_default_dark_theme() {
        let ctx = AppContext::new();
        assert_eq!(ctx.theme.name, "textual-dark");
        assert_eq!(ctx.theme.primary, (1, 120, 212));
    }

    #[test]
    fn full_roundtrip_variable_resolution() {
        // Full pipeline: CSS text -> parse -> cascade with theme -> ComputedStyle with correct RGB
        let mut ctx = AppContext::new();
        let id = ctx.arena.insert(Box::new(TestWidget {
            type_name: "Button",
            classes: vec![],
            id: None,
        }) as Box<dyn crate::widget::Widget>);
        ctx.parent.insert(id, None);
        ctx.pseudo_classes.insert(id, PseudoClassSet::default());
        ctx.computed_styles.insert(id, ComputedStyle::default());
        ctx.inline_styles.insert(id, Vec::new());

        let css = r#"
            Button {
                color: $primary;
                background: $surface;
            }
        "#;
        let (stylesheet, errors) = Stylesheet::parse(css);
        assert!(errors.is_empty(), "parse errors: {:?}", errors);

        let style = resolve_cascade(id, &[stylesheet], &ctx);
        assert_eq!(style.color, TcssColor::Rgb(1, 120, 212));
        assert_eq!(style.background, TcssColor::Rgb(30, 30, 30));
    }

    #[test]
    fn resolve_cascade_media_rule_applies_only_when_size_matches() {
        let (stylesheet, errors) = Stylesheet::parse(
            "Button { color: red; } @media (width < 70) { Button { color: blue; } }",
        );
        assert!(errors.is_empty(), "{:?}", errors);
        let (mut ctx, id) = setup_single_widget(btn());

        ctx.terminal_size = (100, 30);
        let wide = resolve_cascade(id, std::slice::from_ref(&stylesheet), &ctx);
        assert_eq!(wide.color, TcssColor::Rgb(255, 0, 0));

        ctx.terminal_size = (60, 30);
        let narrow = resolve_cascade(id, &[stylesheet], &ctx);
        assert_eq!(narrow.color, TcssColor::Rgb(0, 0, 255));
    }
}
