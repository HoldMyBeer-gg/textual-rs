//! Fixes from building weather-tui on 0.4.0: Footer shows screen bindings,
//! widgets get the AppContext on mount, workers run under TestApp, and
//! Header/Footer keep their row under flex pressure.

use std::cell::Cell;

use crossterm::event::{KeyCode, KeyModifiers};
use ratatui::{buffer::Buffer, layout::Rect};
use textual_rs::event::keybinding::KeyBinding;
use textual_rs::testing::TestApp;
use textual_rs::widget::context::AppContext;
use textual_rs::widget::EventPropagation;
use textual_rs::{Footer, Header, Widget, WidgetId, WorkerResult};

fn row_text(buf: &Buffer, y: u16) -> String {
    (0..buf.area.width)
        .map(|x| buf.cell((x, y)).map(|c| c.symbol()).unwrap_or(" "))
        .collect()
}

fn all_text(buf: &Buffer) -> String {
    (0..buf.area.height)
        .map(|y| row_text(buf, y))
        .collect::<Vec<_>>()
        .join("\n")
}

// ---------------------------------------------------------------------------
// 1. Footer lists the screen's bindings, not only the focused widget's
// ---------------------------------------------------------------------------

const SCREEN_KEYS: &[KeyBinding] = &[
    KeyBinding {
        key: KeyCode::Char('r'),
        modifiers: KeyModifiers::NONE,
        action: "refresh",
        description: "Refresh",
        show: true,
    },
    KeyBinding {
        key: KeyCode::Char('x'),
        modifiers: KeyModifiers::NONE,
        action: "hidden",
        description: "Secret",
        show: false,
    },
];

const FOCUSED_KEYS: &[KeyBinding] = &[KeyBinding {
    key: KeyCode::Char('r'),
    modifiers: KeyModifiers::NONE,
    action: "reroll",
    description: "Reroll",
    show: true,
}];

struct Focusable;
impl Widget for Focusable {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Focusable"
    }
    fn can_focus(&self) -> bool {
        true
    }
    fn key_bindings(&self) -> &[KeyBinding] {
        FOCUSED_KEYS
    }
}

struct BindingScreen {
    with_focusable: bool,
}
impl Widget for BindingScreen {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "BindingScreen"
    }
    fn key_bindings(&self) -> &[KeyBinding] {
        SCREEN_KEYS
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        let mut v: Vec<Box<dyn Widget>> = Vec::new();
        if self.with_focusable {
            v.push(Box::new(Focusable));
        }
        v.push(Box::new(Footer));
        v
    }
}

const FOOTER_CSS: &str =
    "BindingScreen { layout-direction: vertical; } Focusable { height: 1; } Footer { height: 1; }";

#[test]
fn footer_shows_screen_bindings_without_focus() {
    let app = TestApp::new_styled(80, 4, FOOTER_CSS, || {
        Box::new(BindingScreen {
            with_focusable: false,
        })
    });
    let text = all_text(app.buffer());
    assert!(text.contains("Refresh"), "screen binding missing:\n{text}");
    assert!(
        !text.contains("Secret"),
        "show:false binding leaked:\n{text}"
    );
}

#[test]
fn footer_focused_binding_shadows_screen_binding_on_same_key() {
    let app = TestApp::new_styled(80, 4, FOOTER_CSS, || {
        Box::new(BindingScreen {
            with_focusable: true,
        })
    });
    let text = all_text(app.buffer());
    // 'r' goes to the focused widget first, so only its label is accurate.
    assert!(text.contains("Reroll"), "focused binding missing:\n{text}");
    assert!(
        !text.contains("Refresh"),
        "shadowed screen binding shown:\n{text}"
    );
}

// ---------------------------------------------------------------------------
// 2 + 3. on_mounted gets the AppContext, and workers run under TestApp
// ---------------------------------------------------------------------------

struct Fetcher {
    own_id: Cell<Option<WidgetId>>,
    saw_size: Cell<Option<(u16, u16)>>,
    result: Cell<Option<u32>>,
}
impl Fetcher {
    fn new() -> Self {
        Self {
            own_id: Cell::new(None),
            saw_size: Cell::new(None),
            result: Cell::new(None),
        }
    }
}
impl Widget for Fetcher {
    fn render(&self, _: &AppContext, area: Rect, buf: &mut Buffer) {
        if let Some(v) = self.result.get() {
            buf.set_string(
                area.x,
                area.y,
                format!("got {v}"),
                ratatui::style::Style::default(),
            );
        }
    }
    fn widget_type_name(&self) -> &'static str {
        "Fetcher"
    }
    fn on_mounted(&self, id: WidgetId, ctx: &AppContext) {
        self.own_id.set(Some(id));
        self.saw_size.set(Some(ctx.terminal_size));
        ctx.run_worker(id, async { 42u32 });
    }
    fn on_event(&self, event: &dyn std::any::Any, _ctx: &AppContext) -> EventPropagation {
        if let Some(r) = event.downcast_ref::<WorkerResult<u32>>() {
            self.result.set(Some(r.value));
            return EventPropagation::Stop;
        }
        EventPropagation::Continue
    }
}

struct FetchScreen;
impl Widget for FetchScreen {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "FetchScreen"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(Fetcher::new())]
    }
}

#[tokio::test]
async fn on_mounted_worker_result_arrives_under_test_app() {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let mut app = TestApp::new_styled(
                20,
                2,
                "FetchScreen { layout-direction: vertical; } Fetcher { height: 1; }",
                || Box::new(FetchScreen),
            );
            app.pilot().settle().await;
            let text = all_text(app.buffer());
            assert!(
                text.contains("got 42"),
                "worker result not delivered:\n{text}"
            );
        })
        .await;
}

// ---------------------------------------------------------------------------
// 4. Header and Footer keep their row when the screen is too short
// ---------------------------------------------------------------------------

struct Crowded;
impl Widget for Crowded {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Crowded"
    }
}

struct ChromeScreen;
impl Widget for ChromeScreen {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "ChromeScreen"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![
            Box::new(Header::new("Weather")),
            Box::new(Crowded),
            Box::new(Footer),
        ]
    }
}

#[test]
fn header_and_footer_do_not_shrink_under_flex_pressure() {
    let app = TestApp::new_styled(
        40,
        12,
        "ChromeScreen { layout-direction: vertical; } Crowded { height: 30; }",
        || Box::new(ChromeScreen),
    );
    let ctx = app.ctx();
    for name in ["Header", "Footer"] {
        let (id, _) = ctx
            .arena
            .iter()
            .find(|(_, w)| w.widget_type_name() == name)
            .unwrap();
        assert_eq!(
            ctx.computed_styles[id].flex_shrink, 0.0,
            "{name} flex-shrink"
        );
    }
    let text = all_text(app.buffer());
    assert!(text.contains("Weather"), "Header squeezed out:\n{text}");
    assert!(text.contains("Palette"), "Footer squeezed out:\n{text}");
}

#[test]
fn flex_shrink_parses_and_defaults_to_one() {
    let (sheet, errors) = textual_rs::css::Stylesheet::parse("Crowded { flex-shrink: 0; }");
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(textual_rs::css::ComputedStyle::default().flex_shrink, 1.0);
    let mut s = textual_rs::css::ComputedStyle::default();
    s.apply_declarations(&sheet.rules[0].declarations);
    assert_eq!(s.flex_shrink, 0.0);
}
