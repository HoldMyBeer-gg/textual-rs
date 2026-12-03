//! Bindings on the App itself, as Textual's `App.BINDINGS`: consulted
//! whichever screen is on top, after the focus chain finds no match;
//! priority bindings before it.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use std::cell::RefCell;
use textual_rs::event::keybinding::KeyBinding;
use textual_rs::testing::TestApp;
use textual_rs::widget::context::AppContext;
use textual_rs::widget::footer::Footer;
use textual_rs::widget::screen::ModalScreen;
use textual_rs::{App, Widget};

struct Leaf;
impl Widget for Leaf {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Leaf"
    }
    fn can_focus(&self) -> bool {
        true
    }
    fn key_bindings(&self) -> &[KeyBinding] {
        static B: &[KeyBinding] = &[KeyBinding {
            key: KeyCode::Char('x'),
            modifiers: KeyModifiers::NONE,
            action: "leaf_x",
            description: "Leaf",
            show: false,
        }];
        B
    }
    fn on_action(&self, action: &str, ctx: &AppContext) {
        let _ = ctx;
        LOG.with(|l| l.borrow_mut().push(action.to_string()));
    }
}

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

struct Base;
impl Widget for Base {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Base"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(Leaf), Box::new(Footer)]
    }
}

static APP_KEYS: &[KeyBinding] = &[
    KeyBinding {
        key: KeyCode::Char('r'),
        modifiers: KeyModifiers::CONTROL,
        action: "refresh",
        description: "Refresh",
        show: true,
    },
    KeyBinding {
        key: KeyCode::Char('x'),
        modifiers: KeyModifiers::NONE,
        action: "app_x",
        description: "App x",
        show: false,
    },
];

static PRIORITY: &[KeyBinding] = &[KeyBinding {
    key: KeyCode::Char('z'),
    modifiers: KeyModifiers::NONE,
    action: "prio_z",
    description: "Z",
    show: false,
}];

fn app() -> TestApp {
    LOG.with(|l| l.borrow_mut().clear());
    TestApp::from_app(
        60,
        6,
        App::new(|| Box::new(Base))
            .with_css("Base { layout-direction: vertical; } Leaf { height: 1; }")
            .with_bindings(APP_KEYS)
            .with_priority_bindings(PRIORITY)
            .on_app_action(|action, _ctx| {
                LOG.with(|l| l.borrow_mut().push(format!("app:{action}")))
            }),
    )
}

fn key(app: &mut TestApp, code: KeyCode, m: KeyModifiers) {
    app.inject_key_event(KeyEvent::new(code, m));
}

fn log() -> Vec<String> {
    LOG.with(|l| l.borrow().clone())
}

fn open_modal(app: &mut TestApp) {
    app.ctx()
        .push_screen_deferred(Box::new(ModalScreen::new(Box::new(Leaf))));
    app.process_event(textual_rs::event::AppEvent::RenderRequest);
}

#[test]
fn app_binding_fires_when_no_widget_binds_the_key() {
    let mut app = app();
    key(&mut app, KeyCode::Char('r'), KeyModifiers::CONTROL);
    assert_eq!(log(), ["app:refresh"]);
}

#[test]
fn focus_chain_wins_over_an_app_binding() {
    let mut app = app();
    key(&mut app, KeyCode::Char('x'), KeyModifiers::NONE);
    assert_eq!(log(), ["leaf_x"]);
}

#[test]
fn priority_binding_wins_over_the_focus_chain() {
    let mut app = app();
    key(&mut app, KeyCode::Char('z'), KeyModifiers::NONE);
    assert_eq!(log(), ["app:prio_z"]);
}

#[test]
fn app_binding_fires_under_a_modal() {
    let mut app = app();
    open_modal(&mut app);
    assert_eq!(app.ctx().screen_stack.len(), 2);
    key(&mut app, KeyCode::Char('r'), KeyModifiers::CONTROL);
    assert_eq!(log(), ["app:refresh"]);
}

#[test]
fn footer_shows_shown_app_bindings() {
    let app = app();
    let buf = app.buffer();
    let text: String = (0..6)
        .flat_map(|y| (0..60).map(move |x| (x, y)))
        .map(|p| buf.cell(p).unwrap().symbol().to_string())
        .collect();
    assert!(text.contains("Refresh"), "footer: {text:?}");
    assert!(!text.contains("App x"), "show: false listed: {text:?}");
}

/// Ctrl+Q quits by default (Textual's priority binding), even when a widget
/// binds it: the quit action reaches the app's event channel.
#[test]
fn ctrl_q_sends_quit_by_default() {
    let mut app = TestApp::new_styled(20, 4, "", || Box::new(Base));
    app.inject_key_event(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL));
    assert!(app.quit_requested(), "Ctrl+Q did not quit");
}

static SHOWN_QUIT: &[KeyBinding] = &[KeyBinding {
    key: KeyCode::Char('q'),
    modifiers: KeyModifiers::CONTROL,
    action: "quit",
    description: "Quit",
    show: true,
}];

/// A shown priority binding appears in the Footer, so an app can list
/// Ctrl+Q without binding it a second time on a screen.
#[test]
fn footer_shows_shown_priority_bindings() {
    let app = TestApp::from_app(
        60,
        6,
        App::new(|| Box::new(Base))
            .with_css("Base { layout-direction: vertical; } Leaf { height: 1; }")
            .with_priority_bindings(SHOWN_QUIT),
    );
    let buf = app.buffer();
    let text: String = (0..6)
        .flat_map(|y| (0..60).map(move |x| (x, y)))
        .map(|p| buf.cell(p).unwrap().symbol().to_string())
        .collect();
    assert!(text.contains("Quit"), "footer: {text:?}");
}

struct QuitScreen;
impl Widget for QuitScreen {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "QuitScreen"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(Footer)]
    }
    fn key_bindings(&self) -> &[KeyBinding] {
        static B: &[KeyBinding] = &[
            KeyBinding {
                key: KeyCode::Char('q'),
                modifiers: KeyModifiers::CONTROL,
                action: "quit",
                description: "Leave",
                show: true,
            },
            KeyBinding {
                key: KeyCode::Char('s'),
                modifiers: KeyModifiers::NONE,
                action: "save",
                description: "Save",
                show: true,
            },
        ];
        B
    }
}

/// A shown priority binding takes the place of a same-key binding already
/// listed, so an app keeps its order (a narrow Footer cuts off the end).
#[test]
fn shown_priority_binding_keeps_the_place_of_its_key() {
    let app = TestApp::from_app(
        60,
        3,
        App::new(|| Box::new(QuitScreen)).with_priority_bindings(SHOWN_QUIT),
    );
    let buf = app.buffer();
    let text: String = (0..3)
        .flat_map(|y| (0..60).map(move |x| (x, y)))
        .map(|p| buf.cell(p).unwrap().symbol().to_string())
        .collect();
    let quit = text.find("Quit").expect("Quit listed");
    let save = text.find("Save").expect("Save listed");
    assert!(quit < save, "Quit moved after Save: {text:?}");
    assert!(
        !text.contains("Leave"),
        "shadowed description shown: {text:?}"
    );
}
