//! Key bindings on any ancestor of the focused widget fire, nearest first,
//! as in Python Textual (which walks the focus chain up to the screen).

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use std::cell::Cell;
use std::rc::Rc;
use textual_rs::event::keybinding::KeyBinding;
use textual_rs::event::AppEvent;
use textual_rs::testing::TestApp;
use textual_rs::widget::context::AppContext;
use textual_rs::widget::screen::ModalScreen;
use textual_rs::Widget;

static HOLDER_KEYS: &[KeyBinding] = &[KeyBinding {
    key: KeyCode::Esc,
    modifiers: KeyModifiers::NONE,
    action: "close",
    description: "Close",
    show: true,
}];

/// A focusable leaf with no bindings of its own.
struct Leaf;
impl Widget for Leaf {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Leaf"
    }
    fn can_focus(&self) -> bool {
        true
    }
}

/// The leaf's parent, holding the Esc binding (SavedPlaces in witt).
struct Holder(Rc<Cell<bool>>);
impl Widget for Holder {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Holder"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(Leaf)]
    }
    fn key_bindings(&self) -> &[KeyBinding] {
        HOLDER_KEYS
    }
    fn on_action(&self, action: &str, _: &AppContext) {
        if action == "close" {
            self.0.set(true);
        }
    }
}

struct Base;
impl Widget for Base {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Base"
    }
}

#[test]
fn binding_on_the_focused_widgets_parent_fires_inside_a_modal() {
    let mut app = TestApp::new(30, 10, || Box::new(Base));
    let fired = Rc::new(Cell::new(false));
    app.ctx()
        .push_screen_deferred(Box::new(ModalScreen::new(Box::new(Holder(fired.clone())))));
    app.process_event(AppEvent::RenderRequest);
    let focused = app.ctx().focused_widget.expect("leaf focused");
    assert_eq!(
        app.ctx().arena[focused].widget_type_name(),
        "Leaf",
        "the leaf should have focus"
    );
    app.process_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Esc,
        KeyModifiers::NONE,
    )));
    assert!(fired.get(), "Holder's Esc binding never fired");
}
