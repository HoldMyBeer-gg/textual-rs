//! An opaque background covers whatever was drawn beneath the widget: in
//! Python Textual a widget owns every cell of its region, so the glyphs of
//! a screen under a modal popup never show through the popup.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use textual_rs::event::AppEvent;
use textual_rs::testing::TestApp;
use textual_rs::widget::context::AppContext;
use textual_rs::widget::screen::ModalScreen;
use textual_rs::{App, Widget};

/// Fills its whole area with X.
struct Busy;
impl Widget for Busy {
    fn render(&self, _: &AppContext, area: Rect, buf: &mut Buffer) {
        for y in area.top()..area.bottom() {
            buf.set_string(
                area.x,
                y,
                "X".repeat(area.width as usize),
                Style::default().fg(Color::Rgb(0xE0, 0xE0, 0xE0)),
            );
        }
    }
    fn widget_type_name(&self) -> &'static str {
        "Busy"
    }
}

/// Draws nothing of its own.
struct Popup;
impl Widget for Popup {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Popup"
    }
}

#[test]
fn popup_background_hides_the_screen_beneath() {
    let mut app = TestApp::from_app(
        20,
        8,
        App::new(|| Box::new(Busy)).with_css(
            "ModalScreen { background: transparent; } \
             Popup { width: 8; height: 3; padding: 0 1; background: #123456; }",
        ),
    );
    assert_eq!(app.buffer().cell((0, 0)).unwrap().symbol(), "X");
    app.ctx()
        .push_screen_deferred(Box::new(ModalScreen::new(Box::new(Popup))));
    app.process_event(AppEvent::RenderRequest);
    let buf = app.buffer();
    let popup: Vec<(u16, u16)> = (0..8)
        .flat_map(|y| (0..20).map(move |x| (x, y)))
        .filter(|&p| buf.cell(p).unwrap().bg == Color::Rgb(0x12, 0x34, 0x56))
        .collect();
    assert_eq!(popup.len(), 24, "popup not drawn where expected");
    for p in popup {
        assert_ne!(
            buf.cell(p).unwrap().symbol(),
            "X",
            "X shows through at {p:?}"
        );
    }
}

/// Textual's ModalScreen is `background: $background 60%`: the screen
/// beneath stays, dimmed. Cells from Python Textual 8: #E0E0E0 text on
/// #121212 shows as #646464 on #121212.
#[test]
fn modal_screen_dims_the_screen_beneath() {
    let mut app = TestApp::from_app(
        20,
        8,
        App::new(|| Box::new(Busy)).with_css("Popup { width: 8; height: 3; background: #123456; }"),
    );
    app.ctx()
        .push_screen_deferred(Box::new(ModalScreen::new(Box::new(Popup))));
    app.process_event(AppEvent::RenderRequest);
    let cell = app.buffer().cell((19, 7)).unwrap();
    assert_eq!(cell.symbol(), "X");
    assert_eq!(
        (cell.fg, cell.bg),
        (Color::Rgb(0x64, 0x64, 0x64), Color::Rgb(0x12, 0x12, 0x12))
    );
}

/// Text in the terminal's default colour (no fg set).
struct Plain;
impl Widget for Plain {
    fn render(&self, _: &AppContext, area: Rect, buf: &mut Buffer) {
        buf.set_string(area.x, area.y, "Hours", Style::default());
    }
    fn widget_type_name(&self) -> &'static str {
        "Plain"
    }
}

fn plain_under_modal(css: &str) -> TestApp {
    let mut app = TestApp::from_app(
        20,
        8,
        App::new(|| Box::new(Plain)).with_css(&format!(
            "Popup {{ width: 4; height: 1; dock: bottom; }} {css}"
        )),
    );
    app.ctx()
        .push_screen_deferred(Box::new(ModalScreen::new(Box::new(Popup))));
    app.process_event(AppEvent::RenderRequest);
    app
}

/// Default-colour text dims like any other under the 60% modal (Textual's
/// Screen is `color: $foreground`), instead of vanishing into the dim.
#[test]
fn default_colour_text_dims_under_a_modal() {
    let app = plain_under_modal("");
    let cell = app.buffer().cell((0, 0)).unwrap();
    assert_eq!(cell.symbol(), "H");
    assert_ne!(cell.fg, cell.bg, "text vanished into the dim");
    // textual-dark $foreground #E0E0E0 60% toward #121212.
    assert_eq!(cell.fg, Color::Rgb(0x64, 0x64, 0x64));
}

/// A transparent modal leaves the screen beneath exactly as it was.
#[test]
fn transparent_modal_leaves_the_screen_beneath_alone() {
    let app = plain_under_modal("ModalScreen { background: transparent; }");
    let cell = app.buffer().cell((0, 0)).unwrap();
    assert_eq!(cell.symbol(), "H");
    assert_eq!(cell.fg, Color::Reset, "default-colour text changed");
}

/// Text in one of the terminal's sixteen named colours.
struct Named;
impl Widget for Named {
    fn render(&self, _: &AppContext, area: Rect, buf: &mut Buffer) {
        buf.set_string(area.x, area.y, "Hours", Style::default().fg(Color::Gray));
    }
    fn widget_type_name(&self) -> &'static str {
        "Named"
    }
}

/// A named colour has no exact value to blend from (the terminal picks it),
/// so it dims from its usual one rather than vanishing into the dim.
#[test]
fn named_colour_text_dims_under_a_modal() {
    let mut app = TestApp::from_app(
        20,
        8,
        App::new(|| Box::new(Named)).with_css("Popup { width: 4; height: 1; dock: bottom; }"),
    );
    app.ctx()
        .push_screen_deferred(Box::new(ModalScreen::new(Box::new(Popup))));
    app.process_event(AppEvent::RenderRequest);
    let cell = app.buffer().cell((0, 0)).unwrap();
    assert_eq!(cell.symbol(), "H");
    assert_ne!(cell.fg, cell.bg, "text vanished into the dim");
    // Gray as #AAAAAA, 60% toward #121212.
    assert_eq!(cell.fg, Color::Rgb(0x4E, 0x4E, 0x4E));
}
