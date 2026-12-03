//! Footer keys are clickable, as Python Textual's FooterKey: a click runs
//! what the key would, and the key under the pointer takes the hover style
//! (`$block-hover-background`).

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use std::cell::RefCell;
use textual_rs::event::keybinding::KeyBinding;
use textual_rs::event::AppEvent;
use textual_rs::testing::TestApp;
use textual_rs::widget::context::AppContext;
use textual_rs::widget::footer::Footer;
use textual_rs::widget::screen::ModalScreen;
use textual_rs::{App, Widget};

thread_local! {
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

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

struct Main;
impl Widget for Main {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Main"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(Leaf), Box::new(Leaf), Box::new(Footer)]
    }
    fn key_bindings(&self) -> &[KeyBinding] {
        static B: &[KeyBinding] = &[KeyBinding {
            key: KeyCode::Char('s'),
            modifiers: KeyModifiers::NONE,
            action: "save",
            description: "Save",
            show: true,
        }];
        B
    }
    fn on_action(&self, action: &str, _: &AppContext) {
        LOG.with(|l| l.borrow_mut().push(action.to_string()));
    }
}

const ROWS: u16 = 5;

fn app() -> TestApp {
    LOG.with(|l| l.borrow_mut().clear());
    TestApp::from_app(
        60,
        ROWS,
        App::new(|| Box::new(Main)).with_css(
            "Main { layout-direction: vertical; } Leaf { height: 1; } Footer { dock: bottom; height: 1; }",
        ),
    )
}

/// Column of `text` on the Footer row.
fn col(app: &TestApp, text: &str) -> u16 {
    let buf = app.buffer();
    let row: String = (0..buf.area.width)
        .map(|x| buf.cell((x, ROWS - 1)).unwrap().symbol().to_string())
        .collect();
    row.find(text)
        .unwrap_or_else(|| panic!("{text:?} not in {row:?}")) as u16
}

fn mouse(app: &mut TestApp, kind: MouseEventKind, x: u16, y: u16) {
    app.process_event(AppEvent::Mouse(MouseEvent {
        kind,
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    }));
}

fn click(app: &mut TestApp, x: u16, y: u16) {
    mouse(app, MouseEventKind::Down(MouseButton::Left), x, y);
    mouse(app, MouseEventKind::Up(MouseButton::Left), x, y);
}

#[test]
fn clicking_a_key_runs_its_binding() {
    let mut app = app();
    let x = col(&app, "Save");
    click(&mut app, x, ROWS - 1);
    assert_eq!(LOG.with(|l| l.borrow().clone()), ["save"]);
    // The key badge works too.
    let x = col(&app, " s ");
    click(&mut app, x + 1, ROWS - 1);
    assert_eq!(LOG.with(|l| l.borrow().len()), 2);
}

#[test]
fn clicking_tab_moves_focus() {
    let mut app = app();
    let before = app.ctx().focused_widget;
    let x = col(&app, "Focus");
    click(&mut app, x, ROWS - 1);
    assert_ne!(app.ctx().focused_widget, before);
}

#[test]
fn clicking_palette_opens_it() {
    let mut app = app();
    let x = col(&app, "Palette");
    click(&mut app, x, ROWS - 1);
    assert!(app.ctx().active_overlay.borrow().is_some());
}

#[test]
fn hovered_key_takes_the_hover_background() {
    let mut app = app();
    let save = col(&app, "Save");
    let focus = col(&app, "Focus");
    let plain = app.buffer().cell((save, ROWS - 1)).unwrap().bg;
    mouse(&mut app, MouseEventKind::Moved, save, ROWS - 1);
    let hovered = app.buffer().cell((save, ROWS - 1)).unwrap().bg;
    assert_ne!(hovered, plain, "no hover style");
    // textual-dark $block-hover-background over the footer.
    assert!(matches!(hovered, Color::Rgb(..)));
    assert_eq!(
        app.buffer().cell((focus, ROWS - 1)).unwrap().bg,
        plain,
        "another key hovered too"
    );
    // Moving off clears it.
    mouse(&mut app, MouseEventKind::Moved, save, 0);
    assert_eq!(app.buffer().cell((save, ROWS - 1)).unwrap().bg, plain);
}

#[test]
fn a_footer_beneath_a_modal_is_not_clickable() {
    let mut app = app();
    let x = col(&app, "Save");
    app.ctx()
        .push_screen_deferred(Box::new(ModalScreen::new(Box::new(Leaf))));
    app.process_event(AppEvent::RenderRequest);
    click(&mut app, x, ROWS - 1);
    assert!(LOG.with(|l| l.borrow().is_empty()));
}

fn rgb(c: Color) -> (u8, u8, u8) {
    match c {
        Color::Rgb(r, g, b) => (r, g, b),
        other => panic!("not rgb: {other:?}"),
    }
}

/// Hover gains emphasis rather than greying out: the badge keeps its hue and
/// gets lighter, and the description's text gets brighter.
#[test]
fn hover_brightens_rather_than_greys() {
    let mut app = app();
    let badge = col(&app, " s ") + 1;
    let desc = col(&app, "Save");
    let cell = |app: &TestApp, x| app.buffer().cell((x, ROWS - 1)).unwrap().clone();
    let (badge_before, desc_before) = (cell(&app, badge), cell(&app, desc));
    mouse(&mut app, MouseEventKind::Moved, desc, ROWS - 1);
    let (badge_after, desc_after) = (cell(&app, badge), cell(&app, desc));

    let (r0, g0, b0) = rgb(badge_before.bg);
    let (r1, g1, b1) = rgb(badge_after.bg);
    assert!(
        r1 >= r0 && g1 >= g0 && b1 >= b0,
        "badge darker: {badge_after:?}"
    );
    assert_ne!((r1, g1, b1), (r0, g0, b0), "badge unchanged");
    // Still the badge's hue: blue stays its strongest channel.
    assert!(b1 >= r1, "badge lost its colour: {badge_after:?}");

    let lum = |c: Color| {
        let (r, g, b) = rgb(c);
        r as u32 + g as u32 + b as u32
    };
    assert!(
        lum(desc_after.fg) > lum(desc_before.fg),
        "description not brighter"
    );
}
