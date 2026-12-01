//! `shadow: <color>`: a drop shadow 2 columns right and 1 row down.

use ratatui::{buffer::Buffer, layout::Rect, style::Color};
use textual_rs::testing::TestApp;
use textual_rs::widget::context::AppContext;
use textual_rs::Widget;

struct Panel;
impl Widget for Panel {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Panel"
    }
}

struct Screen;
impl Widget for Screen {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Screen"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(Panel)]
    }
}

fn bg(css: &str, x: u16, y: u16) -> Color {
    let app = TestApp::new_styled(12, 6, css, || Box::new(Screen));
    app.buffer().cell((x, y)).unwrap().bg
}

// Panel at columns 2..=5, rows 1..=2 (padding 1 row, 2 columns).
const CSS: &str = "Screen { layout-direction: vertical; background: #ffffff; padding: 1 2; } \
                   Panel { width: 4; height: 2; background: #000080; shadow: #000000; }";

const SHADE: Color = Color::Rgb(102, 102, 102); // white, 60% toward black

#[test]
fn shadow_falls_right_and_below() {
    // Right strip: two columns past the panel, from its second row down.
    assert_eq!(bg(CSS, 6, 2), SHADE);
    assert_eq!(bg(CSS, 7, 2), SHADE);
    assert_eq!(bg(CSS, 7, 3), SHADE);
    // Bottom strip: the row below, shifted two columns right.
    assert_eq!(bg(CSS, 4, 3), SHADE);
}

#[test]
fn shadow_leaves_everything_else_alone() {
    assert_eq!(
        bg(CSS, 6, 1),
        Color::Rgb(255, 255, 255),
        "level with the top row"
    );
    assert_eq!(
        bg(CSS, 3, 3),
        Color::Rgb(255, 255, 255),
        "under the first two columns"
    );
    assert_eq!(bg(CSS, 8, 2), Color::Rgb(255, 255, 255), "past the strip");
    assert_eq!(bg(CSS, 2, 1), Color::Rgb(0, 0, 128), "the panel itself");
}

#[test]
fn shadow_none_draws_nothing() {
    let css = CSS.replace("shadow: #000000", "shadow: none");
    assert_eq!(bg(&css, 6, 2), Color::Rgb(255, 255, 255));
}

#[test]
fn shadow_takes_theme_variables() {
    let css = CSS.replace("shadow: #000000", "shadow: $background-darken-3");
    let shaded = bg(&css, 6, 2);
    assert_ne!(
        shaded,
        Color::Rgb(255, 255, 255),
        "variable shadow not drawn"
    );
    assert!(matches!(shaded, Color::Rgb(..)));
}
