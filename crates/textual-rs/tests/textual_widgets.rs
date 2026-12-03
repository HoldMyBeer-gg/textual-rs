//! Built-in widgets look like Python Textual's defaults (each widget's
//! DEFAULT_CSS, Textual 8), with the textual-dark theme.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use textual_rs::testing::TestApp;
use textual_rs::widget::context::AppContext;
use textual_rs::{Input, Widget};

/// textual-dark: $surface, $border (primary), $border-blurred.
const SURFACE: Color = Color::Rgb(0x1E, 0x1E, 0x1E);
const BORDER: Color = Color::Rgb(0x01, 0x78, 0xD4);
const BORDER_BLURRED: Color = Color::Rgb(0x19, 0x19, 0x19);

struct TwoInputs;
impl Widget for TwoInputs {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "TwoInputs"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(Input::new("Place")), Box::new(Input::new("Zip"))]
    }
}

/// The first Input is focused (a screen focuses its first focusable widget);
/// the second is not.
fn app() -> TestApp {
    TestApp::new_styled(30, 6, "", || Box::new(TwoInputs))
}

#[test]
fn input_is_one_solid_field_with_a_tall_border() {
    let app = app();
    let buf = app.buffer();
    // Textual: border: tall; sides run the full height, top and bottom are
    // eighth-block lines on the field's own $surface.
    for y in 0..3 {
        assert_eq!(buf.cell((0, y)).unwrap().symbol(), "▊", "left at {y}");
        assert_eq!(buf.cell((29, y)).unwrap().symbol(), "▎", "right at {y}");
    }
    // The top and bottom rows are part of the field: same colour as its
    // middle (the second, blurred field is plain $surface).
    for (top, mid, bottom) in [(0, 1, 2), (3, 4, 5)] {
        let field = buf.cell((5, mid)).unwrap().bg;
        let cell = buf.cell((5, top)).unwrap();
        assert_eq!(cell.symbol(), "▔");
        assert_eq!(cell.bg, field, "top row is part of the field");
        assert_eq!(buf.cell((5, bottom)).unwrap().bg, field, "bottom row too");
    }
    assert_eq!(
        buf.cell((5, 4)).unwrap().bg,
        SURFACE,
        "background: $surface"
    );
}

#[test]
fn input_text_starts_after_two_columns_of_padding() {
    let app = app();
    // border (1) + padding: 0 2 -> the placeholder starts at column 3.
    let row: Vec<String> = (0..30)
        .map(|x| app.buffer().cell((x, 1)).unwrap().symbol().to_string())
        .collect();
    assert_eq!(row[1..3].concat(), "  ", "row: {row:?}");
    assert_eq!(row[3..8].concat(), "Place", "row: {row:?}");
}

#[test]
fn input_border_is_blurred_until_focused() {
    let app = app();
    let buf = app.buffer();
    // Focused: border: tall $border.
    assert_eq!(buf.cell((5, 0)).unwrap().fg, BORDER, "focused top line");
    assert_eq!(buf.cell((0, 1)).unwrap().bg, BORDER, "focused left bar");
    // Not focused: border: tall $border-blurred.
    assert_eq!(
        buf.cell((5, 3)).unwrap().fg,
        BORDER_BLURRED,
        "blurred top line"
    );
    assert_eq!(
        buf.cell((0, 4)).unwrap().bg,
        BORDER_BLURRED,
        "blurred left bar"
    );
}

#[test]
fn screen_has_the_theme_background() {
    // Textual's Screen: background: $background (textual-dark #121212).
    let app = TestApp::new_styled(30, 9, "", || Box::new(TwoInputs));
    assert_eq!(
        app.buffer().cell((10, 8)).unwrap().bg,
        Color::Rgb(0x12, 0x12, 0x12)
    );
    // So the tall border's outer bar is the screen's colour, not the
    // terminal's default.
    assert_eq!(
        app.buffer().cell((0, 4)).unwrap().fg,
        Color::Rgb(0x12, 0x12, 0x12)
    );
}

#[test]
fn focused_input_is_tinted_toward_the_foreground() {
    // Textual: Input:focus { background-tint: $foreground 5%; }
    // $surface #1E1E1E blended 5% toward $foreground #E0E0E0: Textual's
    // Color.blend gives #272727 (it truncates).
    let app = app();
    assert_eq!(
        app.buffer().cell((10, 1)).unwrap().bg,
        Color::Rgb(0x27, 0x27, 0x27)
    );
    assert_eq!(
        app.buffer().cell((10, 4)).unwrap().bg,
        SURFACE,
        "blurred: untinted"
    );
}

struct InputAndButtons;
impl Widget for InputAndButtons {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "InputAndButtons"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![
            Box::new(Input::new("x")),
            Box::new(textual_rs::Button::new("Go")),
            Box::new(
                textual_rs::Button::new("Save")
                    .with_variant(textual_rs::widget::button::ButtonVariant::Primary),
            ),
        ]
    }
}

/// Symbol, fg, bg and bold at (x, y).
fn cell(buf: &Buffer, x: u16, y: u16) -> (String, Color, Color, bool) {
    let c = buf.cell((x, y)).unwrap();
    (
        c.symbol().to_string(),
        c.fg,
        c.bg,
        c.modifier.contains(ratatui::style::Modifier::BOLD),
    )
}

fn rgb(hex: u32) -> Color {
    Color::Rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Cells taken from Python Textual 8 rendering the same app at 24x10
/// (the Input is focused; the buttons are not).
#[test]
fn buttons_match_textual() {
    let app = TestApp::new_styled(24, 10, "", || Box::new(InputAndButtons));
    let buf = app.buffer();
    // Default button, rows 3..6: 16 wide (min-width), a light line above
    // ($surface-lighten-1) and a dark one below ($surface-darken-1).
    for x in 0..16 {
        assert_eq!(cell(buf, x, 3).0, "▔", "top at {x}");
        assert_eq!(
            (cell(buf, x, 3).1, cell(buf, x, 3).2),
            (rgb(0x2D2D2D), rgb(0x1E1E1E))
        );
        assert_eq!(cell(buf, x, 5).0, "▁", "bottom at {x}");
        assert_eq!(
            (cell(buf, x, 5).1, cell(buf, x, 5).2),
            (rgb(0x0D0D0D), rgb(0x1E1E1E))
        );
    }
    assert_eq!(cell(buf, 16, 3).2, rgb(0x121212), "the button ends at 16");
    // The label: bold $button-foreground, centred.
    assert_eq!(
        cell(buf, 7, 4),
        ("G".into(), rgb(0xE0E0E0), rgb(0x1E1E1E), true)
    );
    assert_eq!(cell(buf, 8, 4).0, "o");

    // Primary: $primary, lines $primary-lighten-3 / $primary-darken-3, text
    // $button-color-foreground (auto 87%: white at 87% over #0178D4).
    assert_eq!(
        (
            cell(buf, 3, 6).0.as_str(),
            cell(buf, 3, 6).1,
            cell(buf, 3, 6).2
        ),
        ("▔", rgb(0x6DB2FF), rgb(0x0178D4))
    );
    assert_eq!(
        cell(buf, 6, 7),
        ("S".into(), rgb(0xDDEDF9), rgb(0x0178D4), true)
    );
    assert_eq!(
        (cell(buf, 3, 8).0.as_str(), cell(buf, 3, 8).1),
        ("▁", rgb(0x004295))
    );
}

/// Textual: `&>.input--placeholder { color: $text-disabled; }`, which is
/// `auto 38%` over the field's background, not a dimmed foreground.
/// Cells from Python Textual 8 rendering `TwoInputs` at 30x6.
#[test]
fn placeholder_is_text_disabled() {
    let app = app();
    let buf = app.buffer();
    let modifier = |x, y| buf.cell((x, y)).unwrap().modifier;
    // Blurred field: #737373 over $surface.
    for x in 3..6 {
        assert_eq!(cell(buf, x, 4).1, rgb(0x737373), "blurred at {x}");
        assert!(!modifier(x, 4).contains(ratatui::style::Modifier::DIM));
    }
    // Focused field: the same 38% over the tinted #272727.
    for x in 4..8 {
        assert_eq!(
            (cell(buf, x, 1).1, cell(buf, x, 1).2),
            (rgb(0x797979), rgb(0x272727)),
            "focused at {x}"
        );
        assert!(!modifier(x, 1).contains(ratatui::style::Modifier::DIM));
    }
}

/// Textual: `&>.input--cursor { background: $input-cursor-background;
/// color: $input-cursor-foreground; }`: #121212 on #E0E0E0 in
/// textual-dark, drawn in those colours rather than reversed.
#[tokio::test]
async fn cursor_is_input_cursor_colours() {
    let mut app = app();
    let reversed = |buf: &Buffer, x, y| {
        buf.cell((x, y))
            .unwrap()
            .modifier
            .contains(ratatui::style::Modifier::REVERSED)
    };
    let buf = app.buffer();
    // On the placeholder's first character.
    assert_eq!(
        cell(buf, 3, 1),
        ("P".into(), rgb(0x121212), rgb(0xE0E0E0), false)
    );
    assert!(!reversed(buf, 3, 1));

    // After typed text.
    app.pilot().type_text("ab").await;
    let buf = app.buffer();
    assert_eq!(cell(buf, 3, 1).0, "a");
    assert_eq!(
        (cell(buf, 5, 1).1, cell(buf, 5, 1).2),
        (rgb(0x121212), rgb(0xE0E0E0)),
        "cursor at the end"
    );
    assert!(!reversed(buf, 5, 1));
}

struct TwoFilledInputs;
impl Widget for TwoFilledInputs {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "TwoFilledInputs"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![
            Box::new(Input::new("").with_value("hello")),
            Box::new(Input::new("").with_value("world")),
        ]
    }
}

/// Textual selects an Input's value when it gains focus (select_on_focus)
/// and draws the selection as `&>.input--selection { background:
/// $input-selection-background; }`: $primary-lighten-1 at 40% over the
/// field. Cells from Python Textual 8 rendering `TwoFilledInputs` at 20x6.
#[tokio::test]
async fn focus_selects_the_value_in_selection_colour() {
    let mut app = TestApp::new_styled(20, 6, "", || Box::new(TwoFilledInputs));
    let buf = app.buffer();
    for x in 3..8 {
        assert_eq!(
            (cell(buf, x, 1).1, cell(buf, x, 1).2),
            (rgb(0xE0E0E0), rgb(0x2D4E74)),
            "selected at {x}"
        );
        // The blurred field shows no selection.
        assert_eq!(cell(buf, x, 4).2, rgb(0x1E1E1E), "blurred at {x}");
    }
    // The cursor sits after the selection, in the cursor colours.
    assert_eq!(
        (cell(buf, 8, 1).1, cell(buf, 8, 1).2),
        (rgb(0x121212), rgb(0xE0E0E0))
    );
    assert_eq!(cell(buf, 9, 1).2, rgb(0x272727), "past the cursor");

    // Tab: the second field is selected, the first no longer shows it.
    app.pilot().press(crossterm::event::KeyCode::Tab).await;
    let buf = app.buffer();
    assert_eq!(cell(buf, 3, 1).2, rgb(0x1E1E1E));
    assert_eq!(cell(buf, 3, 4).2, rgb(0x2D4E74));

    // Typing replaces the selected value.
    app.pilot().type_text("x").await;
    let buf = app.buffer();
    assert_eq!(cell(buf, 3, 4).0, "x");
    assert_eq!(cell(buf, 4, 4).0, " ");
}
