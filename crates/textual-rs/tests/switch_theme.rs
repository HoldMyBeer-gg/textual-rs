//! Switch takes its colours from the theme, as Textual's does: the slider is
//! $success when on and $panel when off, on $panel-darken-2.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use textual_rs::testing::TestApp;
use textual_rs::widget::context::AppContext;
use textual_rs::{Switch, Widget};

struct Screen;
impl Widget for Screen {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Screen"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        // The first takes the focus, which has its own look.
        vec![
            Box::new(Switch::new(false)),
            Box::new(Switch::new(true)),
            Box::new(Switch::new(false)),
        ]
    }
}

fn theme(app: &TestApp, name: &str) -> Color {
    app.ctx().theme_color_over(name, None).expect(name)
}

/// The knob's cell on row `y`: the first full block.
fn knob(app: &TestApp, y: u16) -> (Color, Color) {
    let buf = app.buffer();
    let x = (0..buf.area.width)
        .find(|&x| buf[(x, y)].symbol() == "█")
        .expect("knob drawn");
    (buf[(x, y)].fg, buf[(x, y)].bg)
}

#[test]
fn switch_colours_come_from_the_theme() {
    let app = TestApp::new_styled(20, 3, "Screen { layout-direction: vertical; }", || {
        Box::new(Screen)
    });
    let track = theme(&app, "panel-darken-2");
    assert_eq!(knob(&app, 1), (theme(&app, "success"), track), "on");
    assert_eq!(knob(&app, 2), (theme(&app, "panel"), track), "off");
}
