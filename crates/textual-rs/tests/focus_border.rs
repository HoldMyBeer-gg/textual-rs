//! A `:focus` rule's border wins over the built-in focus accent.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use textual_rs::testing::TestApp;
use textual_rs::widget::context::AppContext;
use textual_rs::{Input, Widget};

struct PlaceScreen;
impl Widget for PlaceScreen {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "PlaceScreen"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(Input::new("Place"))]
    }
}

const ACCENT: Color = Color::Rgb(0, 255, 163);

/// Foreground of the Input's left border edge (column 0, middle row).
fn edge(css: &str) -> Color {
    let app = TestApp::new_styled(30, 5, css, || Box::new(PlaceScreen));
    app.buffer().cell((0, 1)).unwrap().fg
}

#[allow(dead_code)]
fn colours(css: &str) -> Vec<Color> {
    let app = TestApp::new_styled(30, 5, css, || Box::new(PlaceScreen));
    let ctx = app.ctx();
    let input = ctx
        .arena
        .iter()
        .find(|(_, w)| w.widget_type_name() == "Input")
        .map(|(id, _)| id)
        .unwrap();
    // A pushed screen focuses its first focusable widget.
    assert_eq!(ctx.focused_widget, Some(input));
    let buf = app.buffer();
    (0..buf.area.height)
        .flat_map(|y| (0..buf.area.width).map(move |x| (x, y)))
        .map(|p| buf.cell(p).unwrap().fg)
        .collect()
}

#[test]
fn focus_rule_border_colour_is_used() {
    let fg = colours(
        "PlaceScreen { layout-direction: vertical; } \
         Input { height: 3; border: inner #5c6686; } \
         Input:focus { border: inner #8fa0d8; }",
    );
    assert!(
        !fg.contains(&ACCENT),
        "built-in accent still painted over the rule"
    );
    assert_eq!(
        edge(
            "PlaceScreen { layout-direction: vertical; } \
              Input { height: 3; border: inner #5c6686; } \
              Input:focus { border: inner #8fa0d8; }"
        ),
        Color::Rgb(0x8f, 0xa0, 0xd8),
        "border edge not in the focus rule's colour"
    );
}

#[test]
fn descendant_focus_rule_also_counts() {
    assert_eq!(
        edge(
            "PlaceScreen { layout-direction: vertical; } \
              Input { height: 3; border: inner #5c6686; } \
              PlaceScreen Input:focus { border: inner #8fa0d8; }"
        ),
        Color::Rgb(0x8f, 0xa0, 0xd8)
    );
}

#[test]
fn app_border_stays_when_focused_as_in_textual() {
    // Input's built-in `:focus` rule is a default, and an app rule beats
    // every default: so, as in Textual, the app's border keeps its colour
    // when focused, with no accent painted over it.
    assert_eq!(
        edge("PlaceScreen { layout-direction: vertical; } Input { height: 3; border: inner #5c6686; }"),
        Color::Rgb(0x5c, 0x66, 0x86),
    );
}
