//! `text-style` on a Label, as in Textual: `Label { text-style: bold; }`.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use textual_rs::testing::TestApp;
use textual_rs::widget::context::AppContext;
use textual_rs::{Label, Widget};

struct Screen;
impl Widget for Screen {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Screen"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![
            Box::new(Label::new("plain")),
            Box::new(Label::new("loud").with_class("loud")),
        ]
    }
}

#[test]
fn label_takes_its_text_style_from_the_stylesheet() {
    let app = TestApp::new_styled(
        20,
        4,
        "Screen { layout-direction: vertical; } .loud { text-style: bold underline; }",
        || Box::new(Screen),
    );
    let buf = app.buffer();
    assert_eq!(buf[(0, 0)].symbol(), "p");
    assert!(!buf[(0, 0)].modifier.contains(Modifier::BOLD));
    assert_eq!(buf[(0, 1)].symbol(), "l");
    let loud = buf[(3, 1)].modifier;
    assert!(
        loud.contains(Modifier::BOLD | Modifier::UNDERLINED),
        "{loud:?}"
    );
}
