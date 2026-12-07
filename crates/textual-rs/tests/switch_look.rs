//! Switch looks like Textual's: a tall border on $surface, two cells of
//! padding each side, and a four-cell slider whose thumb fills half of it,
//! $success at the right when on, $panel at the left when off, on
//! $panel-darken-2. Hovered, the thumb lightens.

use crossterm::event::{KeyModifiers, MouseEvent, MouseEventKind};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use textual_rs::event::AppEvent;
use textual_rs::testing::TestApp;
use textual_rs::widget::context::AppContext;
use textual_rs::{Label, Switch, Widget};

struct Screen;
impl Widget for Screen {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Screen"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        // The first takes the focus, which has its own border.
        vec![
            Box::new(Switch::new(false)),
            Box::new(Switch::new(true)),
            Box::new(Switch::new(false)),
            Box::new(Label::new("below")),
        ]
    }
}

fn app() -> TestApp {
    TestApp::new_styled(30, 12, "Screen { layout-direction: vertical; }", || {
        Box::new(Screen)
    })
}

fn theme(app: &TestApp, name: &str) -> Color {
    app.ctx().theme_color_over(name, None).expect(name)
}

/// The background of the slider's four cells for the switch at `index`.
fn slider(app: &TestApp, index: u16) -> [Color; 4] {
    let buf = app.buffer();
    let y = index * 3 + 1;
    [3, 4, 5, 6].map(|x| buf[(x, y)].bg)
}

#[test]
fn a_switch_is_three_rows_and_ten_cells() {
    let app = app();
    let buf = app.buffer();
    let below = (0..buf.area.height).find(|&y| buf[(0, y)].symbol() == "b");
    assert_eq!(below, Some(9), "three switches, three rows each");
    // The border spans border + padding + slider + padding + border.
    let top: String = (0..12).map(|x| buf[(x, 3)].symbol()).collect();
    assert_eq!(top.trim_end().chars().count(), 10, "{top:?}");
}

#[test]
fn the_thumb_fills_the_half_it_points_to() {
    let app = app();
    let (on, off, back) = (
        theme(&app, "success"),
        theme(&app, "panel"),
        theme(&app, "panel-darken-2"),
    );
    assert_eq!(slider(&app, 1), [back, back, on, on], "on");
    assert_eq!(slider(&app, 2), [off, off, back, back], "off");
}

#[test]
fn a_hovered_thumb_lightens() {
    let mut app = app();
    app.process_event(AppEvent::Mouse(MouseEvent {
        kind: MouseEventKind::Moved,
        column: 4,
        row: 4,
        modifiers: KeyModifiers::NONE,
    }));
    let lit = theme(&app, "success-lighten-1");
    assert_eq!(slider(&app, 1)[2], lit);
}
