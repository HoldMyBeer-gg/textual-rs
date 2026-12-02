use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use textual_rs::widget::context::AppContext;
use textual_rs::{App, Button, Input, Widget};

struct TestScreen;
impl Widget for TestScreen {
    fn widget_type_name(&self) -> &'static str {
        "TestScreen"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![
            Box::new(Button::new("Click Me")),
            Box::new(Input::new("Type here...")),
        ]
    }
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
}

#[test]
fn focus_highlight_test() {
    let css = "TestScreen { layout-direction: vertical; background: rgb(10,10,15); } Button { border: rounded; height: 3; color: rgb(224,224,224); } Input { border: rounded; height: 3; }";
    let mut app = App::new(|| Box::new(TestScreen)).with_css(css);

    // push_screen auto-focuses the first focusable widget (Button) on initial render
    let buf = app.render_to_test_backend(40, 8);
    for y in 0..8u16 {
        let mut line = String::new();
        for x in 0..40u16 {
            line.push_str(buf.cell((x, y)).unwrap().symbol());
        }
        println!("{:2}|{}", y, line.trim_end());
    }

    // Button has Textual's built-in `:focus` rule, so, as in Textual, the
    // app's border stays as styled and the label turns bold reverse
    // ($button-focus-text-style) instead of a fallback accent border.
    assert_eq!(buf.cell((0, 0)).unwrap().symbol(), "╭");
    let label = (0..40u16)
        .find(|&x| buf.cell((x, 1)).unwrap().symbol() == "C")
        .expect("label on row 1");
    let m = buf.cell((label, 1)).unwrap().modifier;
    assert!(
        m.contains(ratatui::style::Modifier::REVERSED)
            && m.contains(ratatui::style::Modifier::BOLD),
        "focused label style: {m:?}"
    );
}
