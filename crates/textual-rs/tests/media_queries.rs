//! `@media` breakpoints are evaluated against the real terminal size.

use ratatui::{buffer::Buffer, layout::Rect};
use textual_rs::css::types::{TcssColor, TcssDisplay};
use textual_rs::testing::TestApp;
use textual_rs::widget::context::AppContext;
use textual_rs::{Label, Widget};

struct SidebarScreen;
impl Widget for SidebarScreen {
    fn render(&self, _ctx: &AppContext, _area: Rect, _buf: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "SidebarScreen"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(Label::new("side"))]
    }
}

const CSS: &str = r#"
Label { color: red; }
@media (width < 70) {
    Label { color: blue; display: none; }
}
"#;

fn label_style(app: &TestApp) -> (TcssColor, TcssDisplay) {
    let ctx = app.ctx();
    let (id, _) = ctx
        .arena
        .iter()
        .find(|(_, w)| w.widget_type_name() == "Label")
        .expect("label mounted");
    let s = &ctx.computed_styles[id];
    (s.color, s.display)
}

#[test]
fn wide_terminal_skips_narrow_breakpoint() {
    let app = TestApp::new_styled(100, 24, CSS, || Box::new(SidebarScreen));
    assert_eq!(app.ctx().terminal_size, (100, 24));
    assert_eq!(label_style(&app).0, TcssColor::Rgb(255, 0, 0));
}

#[test]
fn narrow_terminal_applies_breakpoint() {
    let app = TestApp::new_styled(60, 24, CSS, || Box::new(SidebarScreen));
    assert_eq!(app.ctx().terminal_size, (60, 24));
    let (color, display) = label_style(&app);
    assert_eq!(color, TcssColor::Rgb(0, 0, 255));
    assert_eq!(display, TcssDisplay::None);
}

// ---------------------------------------------------------------------------
// Breakpoint classes on the screen
// ---------------------------------------------------------------------------

const BP_CSS: &str = r#"
Label { color: red; }
SidebarScreen.-narrow Label { color: blue; }
SidebarScreen.-wide Label { color: green; }
SidebarScreen.-short Label { display: none; }
"#;

fn breakpoint_app(cols: u16, rows: u16) -> TestApp {
    let app = textual_rs::App::new(|| Box::new(SidebarScreen))
        .with_css(BP_CSS)
        .with_horizontal_breakpoints(&[(0, "-narrow"), (90, "-wide")])
        .with_vertical_breakpoints(&[(0, "-short"), (20, "-tall")]);
    TestApp::from_app(cols, rows, app)
}

fn screen_id(app: &TestApp) -> textual_rs::WidgetId {
    *app.ctx().screen_stack.last().expect("screen mounted")
}

#[test]
fn horizontal_breakpoint_puts_class_on_screen() {
    let app = breakpoint_app(60, 24);
    let s = screen_id(&app);
    assert!(app.ctx().has_class(s, "-narrow"));
    assert!(!app.ctx().has_class(s, "-wide"));
    assert!(app.ctx().has_class(s, "-tall"));
    assert_eq!(label_style(&app).0, TcssColor::Rgb(0, 0, 255));
}

#[test]
fn resize_swaps_breakpoint_classes() {
    let mut app = breakpoint_app(60, 24);
    app.resize(120, 10);
    let s = screen_id(&app);
    assert!(app.ctx().has_class(s, "-wide"));
    assert!(!app.ctx().has_class(s, "-narrow"));
    assert!(app.ctx().has_class(s, "-short"));
    assert!(!app.ctx().has_class(s, "-tall"));
    let (color, display) = label_style(&app);
    assert_eq!(color, TcssColor::Rgb(0, 128, 0));
    assert_eq!(display, TcssDisplay::None);
}

#[test]
fn resize_reflows_media_query_layout() {
    // The label is hidden below 70 columns: after shrinking, its text is gone.
    let mut app = TestApp::new_styled(100, 24, CSS, || Box::new(SidebarScreen));
    assert!(format!("{}", app.backend()).contains("side"));
    app.resize(60, 24);
    assert!(!format!("{}", app.backend()).contains("side"));
}
