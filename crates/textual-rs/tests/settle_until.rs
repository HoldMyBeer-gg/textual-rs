//! `Pilot::settle_until`: wait for work that finishes off the event loop.

use std::cell::Cell;
use std::time::Duration;

use ratatui::{buffer::Buffer, layout::Rect};
use textual_rs::testing::TestApp;
use textual_rs::widget::context::AppContext;
use textual_rs::widget::EventPropagation;
use textual_rs::{Widget, WidgetId, WorkerResult};

/// Fetches on mount through spawn_blocking, like a slow network call.
struct SlowFetcher {
    result: Cell<Option<u32>>,
    delay_ms: u64,
}
impl Widget for SlowFetcher {
    fn render(&self, _: &AppContext, area: Rect, buf: &mut Buffer) {
        let text = match self.result.get() {
            Some(v) => format!("got {v}"),
            None => "loading".into(),
        };
        buf.set_string(area.x, area.y, text, ratatui::style::Style::default());
    }
    fn widget_type_name(&self) -> &'static str {
        "SlowFetcher"
    }
    fn on_mounted(&self, id: WidgetId, ctx: &AppContext) {
        let delay = self.delay_ms;
        ctx.run_worker(id, async move {
            tokio::task::spawn_blocking(move || {
                std::thread::sleep(Duration::from_millis(delay));
                42u32
            })
            .await
            .unwrap()
        });
    }
    fn on_event(&self, event: &dyn std::any::Any, _: &AppContext) -> EventPropagation {
        if let Some(r) = event.downcast_ref::<WorkerResult<u32>>() {
            self.result.set(Some(r.value));
            return EventPropagation::Stop;
        }
        EventPropagation::Continue
    }
}

struct Screen(u64);
impl Widget for Screen {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Screen"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(SlowFetcher {
            result: Cell::new(None),
            delay_ms: self.0,
        })]
    }
}

const CSS: &str = "Screen { layout-direction: vertical; } SlowFetcher { height: 1; }";

fn shows(app: &TestApp, text: &str) -> bool {
    format!("{}", app.backend()).contains(text)
}

#[tokio::test]
async fn settle_alone_returns_before_blocking_work_finishes() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let mut app = TestApp::new_styled(20, 2, CSS, || Box::new(Screen(150)));
            app.pilot().settle().await;
            assert!(shows(&app, "loading"), "this is why settle_until exists");
        })
        .await;
}

#[tokio::test]
async fn settle_until_waits_for_the_condition() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let mut app = TestApp::new_styled(20, 2, CSS, || Box::new(Screen(150)));
            let ok = app
                .pilot()
                .settle_until(|app| shows(app, "got 42"), Duration::from_secs(5))
                .await;
            assert!(ok, "condition never became true");
            assert!(shows(&app, "got 42"));
        })
        .await;
}

#[tokio::test]
async fn settle_until_gives_up_at_the_timeout() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let mut app = TestApp::new_styled(20, 2, CSS, || Box::new(Screen(1_000)));
            let start = std::time::Instant::now();
            let ok = app
                .pilot()
                .settle_until(|app| shows(app, "got 42"), Duration::from_millis(200))
                .await;
            assert!(!ok, "should time out");
            assert!(
                start.elapsed() < Duration::from_secs(2),
                "took far longer than the timeout"
            );
        })
        .await;
}
