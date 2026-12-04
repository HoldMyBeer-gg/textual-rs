//! Text from outside (a file, the network, a paste) can carry control
//! characters. None of them may reach the terminal: an ESC would start an
//! escape sequence of the text's choosing.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use textual_rs::testing::TestApp;
use textual_rs::widget::context::AppContext;
use textual_rs::widget::tabs::{TabbedContent, Tabs};
use textual_rs::{Label, Widget};

const EVIL: &str = "a\x1b]0;pwned\x07b\x1b[2Jc";

fn assert_clean(buf: &Buffer) {
    for (i, cell) in buf.content.iter().enumerate() {
        assert!(
            !cell.symbol().contains(char::is_control),
            "control character in cell {i}: {:?}",
            cell.symbol()
        );
    }
}

struct WithTabs;
impl Widget for WithTabs {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "WithTabs"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![
            Box::new(Tabs::new(vec![EVIL.into(), "ok".into()])),
            Box::new(TabbedContent::new(
                vec![EVIL.into(), "ok".into()],
                vec![Box::new(Label::new("one")), Box::new(Label::new("two"))],
            )),
        ]
    }
}

#[test]
fn tab_labels_draw_no_control_characters() {
    let app = TestApp::new_styled(60, 10, "", || Box::new(WithTabs));
    assert_clean(app.buffer());
    // The visible text is still there.
    let text: String = app.buffer().content.iter().map(|c| c.symbol()).collect();
    assert!(text.contains("a]0;pwnedb[2Jc"), "{text:?}");
}

#[test]
fn hyperlinks_write_no_control_characters() {
    let mut buf = Buffer::empty(Rect::new(0, 0, 40, 1));
    textual_rs::hyperlink::drain_frame_hyperlinks();
    textual_rs::hyperlink::render_hyperlink(
        &mut buf,
        0,
        0,
        "https://x.test/\x1b\\\x1b[2J\x07",
        EVIL,
        Style::default(),
    );
    let mut out = Vec::new();
    textual_rs::hyperlink::flush_frame_hyperlinks(&mut out).unwrap();
    let out = String::from_utf8(out).unwrap();
    // Between the OSC 8 open and close there is only text.
    let open = out.find("\x1b]8;;").unwrap() + 5;
    let close = out.rfind("\x1b]8;;\x1b\\").unwrap();
    let inner = &out[open..close];
    let (url, label) = inner.split_once("\x1b\\").expect("one terminator");
    assert!(!url.contains(char::is_control), "url {url:?}");
    assert!(!label.contains(char::is_control), "label {label:?}");
    assert_eq!(label, "a]0;pwnedb[2Jc");
}
