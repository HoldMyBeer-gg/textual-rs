//! Every focusable widget shows where the focus is, with no app CSS. The
//! rule, for widgets without a `:focus` style of their own:
//! - with a border: the border takes `$border`;
//! - no border, room for one: an inner border in `$border`;
//! - one row: the label on `$block-cursor-background`, as Python Textual's
//!   ToggleButton (`&:focus > .toggle--label`).

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};
use textual_rs::event::AppEvent;
use textual_rs::testing::TestApp;
use textual_rs::widget::checkbox::Checkbox;
use textual_rs::widget::context::AppContext;
use textual_rs::widget::radio::RadioButton;
use textual_rs::widget::select::Select;
use textual_rs::widget::switch::Switch;
use textual_rs::widget::tabs::Tabs;
use textual_rs::{App, Widget};

/// textual-dark `$block-cursor-background` / `$border`.
const CURSOR: Color = Color::Rgb(0x01, 0x78, 0xD4);
/// `$block-cursor-foreground`, auto 87% over it.
const CURSOR_TEXT: Color = Color::Rgb(0xDD, 0xED, 0xF9);

struct Column(fn() -> Vec<Box<dyn Widget>>);
impl Widget for Column {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Column"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        (self.0)()
    }
}

fn app(children: fn() -> Vec<Box<dyn Widget>>, css: &str) -> TestApp {
    TestApp::new_styled(30, 10, css, move || Box::new(Column(children)))
}

fn tab(app: &mut TestApp) {
    app.process_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Tab,
        KeyModifiers::NONE,
    )));
}

fn find(buf: &Buffer, text: &str) -> (u16, u16) {
    for y in 0..buf.area.height {
        let row: String = (0..buf.area.width)
            .map(|x| buf.cell((x, y)).unwrap().symbol().to_string())
            .collect();
        if let Some(i) = row.find(text) {
            return (row[..i].chars().count() as u16, y);
        }
    }
    panic!("{text:?} not on screen");
}

#[test]
fn focused_checkbox_label_is_on_the_block_cursor() {
    let mut app = app(
        || {
            vec![
                Box::new(Checkbox::new("Hours", true)),
                Box::new(Checkbox::new("Wind", false)),
            ]
        },
        "",
    );
    let buf = app.buffer();
    let (x, y) = find(buf, "Hours");
    for i in 0..5 {
        let c = buf.cell((x + i, y)).unwrap();
        assert_eq!((c.fg, c.bg), (CURSOR_TEXT, CURSOR), "label at {}", x + i);
        assert!(c.modifier.contains(Modifier::BOLD));
    }
    // Only the label: the box before it keeps its colours.
    assert_ne!(
        buf.cell((0, y)).unwrap().bg,
        CURSOR,
        "the box is highlighted"
    );
    let (wx, wy) = find(buf, "Wind");
    assert_ne!(
        buf.cell((wx, wy)).unwrap().bg,
        CURSOR,
        "blurred one highlighted"
    );

    tab(&mut app);
    let buf = app.buffer();
    assert_eq!(buf.cell((wx, wy)).unwrap().bg, CURSOR, "focus did not move");
    assert_ne!(
        buf.cell((x, y)).unwrap().bg,
        CURSOR,
        "old focus still shown"
    );
}

/// Tab onto each built-in one-row focusable widget changes how it looks.
#[test]
fn tab_onto_each_widget_changes_its_cells() {
    type Children = fn() -> Vec<Box<dyn Widget>>;
    let cases: [(&str, Children); 4] = [
        ("RadioButton", || {
            vec![
                Box::new(Checkbox::new("A", false)),
                Box::new(RadioButton::new("Pick", false)),
            ]
        }),
        ("Switch", || {
            vec![
                Box::new(Checkbox::new("A", false)),
                Box::new(Switch::new(false)),
            ]
        }),
        ("Select", || {
            vec![
                Box::new(Checkbox::new("A", false)),
                Box::new(Select::new(vec!["One".into()])),
            ]
        }),
        ("Tabs", || {
            vec![
                Box::new(Checkbox::new("A", false)),
                Box::new(Tabs::new(vec!["Now".into(), "Later".into()])),
            ]
        }),
    ];
    for (name, children) in cases {
        let mut app = app(children, "Column { layout-direction: vertical; }");
        // Rows 1.. hold the widget under test (the Checkbox is row 0).
        let rows = |app: &TestApp| -> Vec<(String, Color, Color)> {
            let buf = app.buffer();
            (1..10)
                .flat_map(|y| (0..30).map(move |x| (x, y)))
                .map(|p| {
                    let c = buf.cell(p).unwrap();
                    (c.symbol().to_string(), c.fg, c.bg)
                })
                .collect()
        };
        let before = rows(&app);
        tab(&mut app);
        assert_ne!(rows(&app), before, "{name}: focus not visible");
    }
}

/// A focusable widget of the app's own, with no `:focus` rule.
struct Pane;
impl Widget for Pane {
    fn render(&self, _: &AppContext, area: Rect, buf: &mut Buffer) {
        buf.set_string(area.x, area.y, "pane", ratatui::style::Style::default());
    }
    fn widget_type_name(&self) -> &'static str {
        "Pane"
    }
    fn can_focus(&self) -> bool {
        true
    }
}

#[test]
fn bordered_widget_border_takes_the_border_colour() {
    let app = app(
        || vec![Box::new(Pane)],
        "Pane { border: round #444444; height: 4; }",
    );
    let c = app.buffer().cell((0, 0)).unwrap();
    assert_eq!(c.symbol(), "╭", "border style kept");
    assert_eq!(c.fg, CURSOR);
}

#[test]
fn borderless_widget_with_room_gets_an_inner_border() {
    let app = app(|| vec![Box::new(Pane)], "Pane { height: 4; width: 12; }");
    let buf = app.buffer();
    let c = buf.cell((0, 0)).unwrap();
    assert_eq!((c.symbol(), c.fg), ("╭", CURSOR));
    assert_eq!(buf.cell((11, 3)).unwrap().symbol(), "╯");
    // Its content moves inside the border rather than under it.
    assert_eq!(find(buf, "pane"), (1, 1));
}

#[test]
fn one_row_widget_of_the_apps_own_is_highlighted() {
    let app = app(|| vec![Box::new(Pane)], "Pane { height: 1; }");
    let c = app.buffer().cell((0, 0)).unwrap();
    assert_eq!((c.symbol(), c.bg), ("p", CURSOR));
}

/// A `:focus` rule of the app's own replaces the default look.
#[test]
fn an_apps_focus_rule_replaces_the_default() {
    let app = TestApp::from_app(
        30,
        4,
        App::new(|| Box::new(Column(|| vec![Box::new(Pane)])))
            .with_css("Pane { height: 1; } Pane:focus { background: #FF0000; }"),
    );
    let c = app.buffer().cell((0, 0)).unwrap();
    assert_eq!(c.bg, Color::Rgb(255, 0, 0));
}

/// The same holds for a widget with room for the default inner border: a
/// `:focus` rule that sets none means none is drawn.
#[test]
fn an_apps_focus_rule_keeps_the_inner_border_off() {
    let app = app(
        || vec![Box::new(Pane)],
        "Pane { height: 4; width: 12; } Pane:focus { border: none; }",
    );
    assert_eq!(find(app.buffer(), "pane"), (0, 0));
}
