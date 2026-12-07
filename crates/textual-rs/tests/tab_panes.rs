//! TabbedContent mounts each pane as a real widget, as Textual's TabPane is,
//! so a rule on the pane's own type styles it.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use textual_rs::testing::TestApp;
use textual_rs::widget::context::AppContext;
use textual_rs::{Label, TabbedContent, Widget};

struct InputsPane;
impl Widget for InputsPane {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "InputsPane"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(Label::new("inside"))]
    }
}

struct Screen;
impl Widget for Screen {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Screen"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(TabbedContent::new(
            vec!["One".into()],
            vec![Box::new(InputsPane)],
        ))]
    }
}

fn find(buf: &Buffer, text: &str) -> Option<(u16, u16)> {
    (0..buf.area.height).find_map(|y| {
        let row: String = (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect();
        row.find(text).map(|x| (x as u16, y))
    })
}

#[test]
fn a_rule_on_the_pane_type_styles_the_pane() {
    let plain = TestApp::new_styled(30, 8, "Screen { layout-direction: vertical; }", || {
        Box::new(Screen)
    });
    let padded = TestApp::new_styled(
        30,
        8,
        "Screen { layout-direction: vertical; } InputsPane { padding: 1 2; }",
        || Box::new(Screen),
    );
    let (x0, y0) = find(plain.buffer(), "inside").expect("pane content drawn");
    let (x1, y1) = find(padded.buffer(), "inside").expect("pane content drawn");
    assert_eq!((x1, y1), (x0 + 2, y0 + 1));
}
