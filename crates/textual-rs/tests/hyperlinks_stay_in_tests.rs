//! TestApp draws to a TestBackend, so a frame's hyperlinks must not be
//! written to the real stdout: they stay queued for the test to read.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use textual_rs::hyperlink::drain_frame_hyperlinks;
use textual_rs::testing::TestApp;
use textual_rs::widget::context::AppContext;
use textual_rs::{Markdown, Widget};

struct Screen;
impl Widget for Screen {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Screen"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(Markdown::new(
            "[Textual](https://textual.textualize.io)",
        ))]
    }
}

#[test]
fn a_test_frame_keeps_its_hyperlinks_off_stdout() {
    drain_frame_hyperlinks();
    let _app = TestApp::new_styled(40, 3, "Screen { layout-direction: vertical; }", || {
        Box::new(Screen)
    });
    let links = drain_frame_hyperlinks();
    assert!(
        links
            .iter()
            .any(|l| l.url == "https://textual.textualize.io"),
        "the link was flushed to stdout instead of staying queued"
    );
}
