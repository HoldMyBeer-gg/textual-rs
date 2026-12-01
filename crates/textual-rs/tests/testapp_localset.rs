//! TestApp carries its own LocalSet: tests don't need to wrap themselves in
//! one to mount widgets that start timers or workers.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use ratatui::{buffer::Buffer, layout::Rect};
use textual_rs::event::timer::TimerTick;
use textual_rs::testing::TestApp;
use textual_rs::widget::context::AppContext;
use textual_rs::widget::EventPropagation;
use textual_rs::{Widget, WidgetId};

struct Ticker(Rc<Cell<u32>>);
impl Widget for Ticker {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Ticker"
    }
    fn on_mounted(&self, id: WidgetId, ctx: &AppContext) {
        ctx.set_interval(id, Duration::from_millis(10));
    }
    fn on_event(&self, event: &dyn std::any::Any, _: &AppContext) -> EventPropagation {
        if event.downcast_ref::<TimerTick>().is_some() {
            self.0.set(self.0.get() + 1);
            return EventPropagation::Stop;
        }
        EventPropagation::Continue
    }
}

struct Screen(Rc<Cell<u32>>);
impl Widget for Screen {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Screen"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(Ticker(self.0.clone()))]
    }
}

fn app(ticks: &Rc<Cell<u32>>) -> TestApp {
    let t = ticks.clone();
    TestApp::new_styled(10, 2, "Screen { layout-direction: vertical; }", move || {
        Box::new(Screen(t))
    })
}

#[tokio::test]
async fn timers_run_without_a_local_set_in_the_test() {
    let ticks = Rc::new(Cell::new(0));
    let mut app = app(&ticks);
    let t = ticks.clone();
    assert!(
        app.pilot()
            .settle_until(move |_| t.get() >= 2, Duration::from_secs(2))
            .await
    );
}

#[test]
fn building_an_app_with_timers_needs_no_runtime_at_all() {
    // Just reading the first frame, as many layout tests do.
    let ticks = Rc::new(Cell::new(0));
    let app = app(&ticks);
    assert_eq!(app.buffer().area.width, 10);
}
