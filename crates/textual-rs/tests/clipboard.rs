//! Copy and paste as Python Textual does them: copying keeps the text in the
//! app and writes it to the terminal with OSC 52 (works over ssh, needs no
//! display server); a terminal paste arrives as one bracketed Paste event.
//! Headless tests never touch the system clipboard.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use textual_rs::event::AppEvent;
use textual_rs::testing::TestApp;
use textual_rs::widget::context::AppContext;
use textual_rs::widget::text_area::TextArea;
use textual_rs::{Input, Widget};

#[test]
fn copy_keeps_the_text_and_queues_osc_52() {
    let ctx = AppContext::new();
    ctx.copy_to_clipboard("hi");
    assert_eq!(ctx.clipboard(), "hi");
    // base64("hi") = "aGk=".
    assert_eq!(ctx.take_osc52(), vec!["\x1b]52;c;aGk=\x07".to_string()]);
    assert!(ctx.take_osc52().is_empty(), "sent once");
}

struct Form;
impl Widget for Form {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Form"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(Input::new("").with_value("abc"))]
    }
}

fn row(app: &TestApp, y: u16) -> String {
    (0..30)
        .map(|x| app.buffer().cell((x, y)).unwrap().symbol().to_string())
        .collect::<String>()
        .trim()
        .to_string()
}

fn key(app: &mut TestApp, code: KeyCode, mods: KeyModifiers) {
    app.process_event(AppEvent::Key(KeyEvent::new(code, mods)));
}

#[test]
fn input_copies_and_pastes_through_the_app_clipboard() {
    let mut app = TestApp::new_styled(30, 3, "", || Box::new(Form));
    // Focus selects "abc"; Ctrl+C copies it.
    key(&mut app, KeyCode::Char('c'), KeyModifiers::CONTROL);
    assert_eq!(app.ctx().clipboard(), "abc");
    assert_eq!(app.ctx().take_osc52().len(), 1);
    key(&mut app, KeyCode::End, KeyModifiers::NONE);
    key(&mut app, KeyCode::Char('v'), KeyModifiers::CONTROL);
    assert!(row(&app, 1).contains("abcabc"), "{:?}", row(&app, 1));
}

#[test]
fn terminal_paste_goes_to_the_focused_input_as_one_line() {
    let mut app = TestApp::new_styled(30, 3, "", || Box::new(Form));
    key(&mut app, KeyCode::End, KeyModifiers::NONE);
    // Textual's Input takes the first line of a paste.
    app.process_event(AppEvent::Paste("xy\nzz".into()));
    assert!(row(&app, 1).contains("abcxy"), "{:?}", row(&app, 1));
    assert!(!row(&app, 1).contains("zz"));
}

struct Editor;
impl Widget for Editor {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Editor"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(TextArea::new())]
    }
}

#[test]
fn terminal_paste_goes_to_the_focused_text_area_whole() {
    let mut app = TestApp::from_app(
        30,
        6,
        textual_rs::App::new(|| Box::new(Editor)).with_css("TextArea { width: 20; height: 4; }"),
    );
    app.process_event(AppEvent::Paste("one\ntwo".into()));
    let text = format!("{}", app.backend());
    assert!(text.contains("one") && text.contains("two"), "{text}");
}
