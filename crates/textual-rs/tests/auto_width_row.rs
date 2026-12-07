//! A Switch and a Label side by side in a Horizontal, with no width rules,
//! as in Textual: each takes its own width and both are drawn.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use textual_rs::testing::TestApp;
use textual_rs::widget::context::AppContext;
use textual_rs::{Horizontal, Label, Switch, Widget};

struct Screen;
impl Widget for Screen {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Screen"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(
            Horizontal::with_children(vec![
                Box::new(Switch::new(true)),
                Box::new(Label::new("Dark mode")),
            ])
            .with_class("row"),
        )]
    }
}

fn row_text(buf: &Buffer, y: u16) -> String {
    (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect()
}

#[test]
fn switch_and_label_in_a_row_are_both_drawn() {
    let app = TestApp::new_styled(
        40,
        3,
        "Screen { layout-direction: vertical; } .row { height: 1; }",
        || Box::new(Screen),
    );
    let row = row_text(app.buffer(), 0);
    assert!(row.contains("Dark mode"), "{row:?}");
    let label_at = row.find("Dark mode").unwrap();
    assert!(label_at >= 8, "label overlaps the switch: {row:?}");
}
