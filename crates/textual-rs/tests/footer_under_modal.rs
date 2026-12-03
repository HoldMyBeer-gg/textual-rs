//! A Footer shows the keys of the screen it sits on. While a modal is up,
//! the Footer of the screen beneath keeps that screen's keys (dimmed under
//! the modal), not the modal's.

use crossterm::event::{KeyCode, KeyModifiers};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use textual_rs::event::keybinding::KeyBinding;
use textual_rs::event::AppEvent;
use textual_rs::testing::TestApp;
use textual_rs::widget::context::AppContext;
use textual_rs::widget::footer::Footer;
use textual_rs::widget::screen::ModalScreen;
use textual_rs::{App, Widget};

static REFRESH: &[KeyBinding] = &[KeyBinding {
    key: KeyCode::Char('r'),
    modifiers: KeyModifiers::NONE,
    action: "refresh",
    description: "Refresh",
    show: true,
}];
static CLOSE: &[KeyBinding] = &[KeyBinding {
    key: KeyCode::Esc,
    modifiers: KeyModifiers::NONE,
    action: "close",
    description: "Close",
    show: true,
}];

struct Panel;
impl Widget for Panel {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Panel"
    }
    fn can_focus(&self) -> bool {
        true
    }
    fn key_bindings(&self) -> &[KeyBinding] {
        REFRESH
    }
}

struct Dialog;
impl Widget for Dialog {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Dialog"
    }
    fn can_focus(&self) -> bool {
        true
    }
    fn key_bindings(&self) -> &[KeyBinding] {
        CLOSE
    }
}

struct Main;
impl Widget for Main {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Main"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(Panel), Box::new(Footer)]
    }
}

fn row(app: &TestApp, y: u16) -> String {
    (0..40)
        .map(|x| app.buffer().cell((x, y)).unwrap().symbol().to_string())
        .collect()
}

#[test]
fn footer_beneath_a_modal_keeps_its_own_screens_keys() {
    let mut app = TestApp::from_app(
        40,
        6,
        App::new(|| Box::new(Main))
            .with_css("Panel { height: 5; } Dialog { width: 10; height: 2; }"),
    );
    assert!(
        row(&app, 5).contains("Refresh"),
        "before: {:?}",
        row(&app, 5)
    );
    app.ctx()
        .push_screen_deferred(Box::new(ModalScreen::new(Box::new(Dialog))));
    app.process_event(AppEvent::RenderRequest);
    let footer = row(&app, 5);
    assert!(footer.contains("Refresh"), "under the modal: {footer:?}");
    assert!(!footer.contains("Close"), "modal keys leaked: {footer:?}");
}
