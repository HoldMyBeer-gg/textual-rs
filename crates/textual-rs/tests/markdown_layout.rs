//! Markdown, as in Textual: it takes the height of its text, wraps long
//! lines at its width, and draws inline code without the backticks.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use textual_rs::testing::TestApp;
use textual_rs::widget::context::AppContext;
use textual_rs::{Label, Markdown, Widget};

struct Screen(&'static str);
impl Widget for Screen {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Screen"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![
            Box::new(Markdown::new(self.0)),
            Box::new(Label::new("below")),
        ]
    }
}

fn rows(source: &'static str, width: u16) -> Vec<String> {
    let app = TestApp::new_styled(
        width,
        20,
        "Screen { layout-direction: vertical; }",
        move || Box::new(Screen(source)),
    );
    let buf = app.buffer();
    (0..buf.area.height)
        .map(|y| {
            let row: String = (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect();
            row.trim_end().to_string()
        })
        .collect()
}

#[test]
fn inline_code_is_drawn_without_backticks() {
    let rows = rows("Run `cargo test` now.", 30);
    assert_eq!(rows[0], "Run cargo test now.");
}

#[test]
fn long_lines_wrap_at_the_width() {
    let rows = rows("one two three four five six seven eight", 12);
    assert_eq!(
        &rows[..4],
        ["one two", "three four", "five six", "seven eight"]
    );
}

#[test]
fn markdown_takes_the_height_of_its_text() {
    let source = "# Title\n\nFirst paragraph.\n\nSecond paragraph.\n\n- a\n- b\n- c";
    let rows = rows(source, 30);
    let below = rows.iter().position(|r| r == "below").expect("label drawn");
    let last = rows.iter().rposition(|r| r.contains('c')).unwrap();
    assert!(below > last, "label drawn over the text: {rows:#?}");
    assert_eq!(below, last + 1, "{rows:#?}");
}

#[test]
fn wrapped_lines_count_toward_the_height() {
    let rows = rows("one two three four five six seven eight", 12);
    assert_eq!(rows[4], "below", "{rows:#?}");
}

#[test]
fn a_wrapped_list_item_lines_up_under_its_text() {
    let rows = rows("- one two three four", 12);
    assert_eq!(&rows[..3], ["  • one two", "    three", "    four"]);
}
