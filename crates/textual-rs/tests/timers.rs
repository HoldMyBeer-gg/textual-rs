//! `AppContext::set_interval` / `set_timer`: messages on a schedule.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use ratatui::{buffer::Buffer, layout::Rect};
use textual_rs::event::timer::{TimerHandle, TimerTick};
use textual_rs::testing::TestApp;
use textual_rs::widget::context::AppContext;
use textual_rs::widget::EventPropagation;
use textual_rs::{Widget, WidgetId};

#[derive(Default)]
struct Log {
    ticks: Cell<u32>,
    fired_once: Cell<u32>,
    interval: RefCell<Option<TimerHandle>>,
    once: RefCell<Option<TimerHandle>>,
}

struct Clocked(Rc<Log>);
impl Widget for Clocked {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Clocked"
    }
    fn on_mounted(&self, id: WidgetId, ctx: &AppContext) {
        *self.0.interval.borrow_mut() = Some(ctx.set_interval(id, Duration::from_millis(20)));
        *self.0.once.borrow_mut() = Some(ctx.set_timer(id, Duration::from_millis(30)));
    }
    fn on_event(&self, event: &dyn std::any::Any, _: &AppContext) -> EventPropagation {
        if let Some(tick) = event.downcast_ref::<TimerTick>() {
            let is = |h: &RefCell<Option<TimerHandle>>| {
                h.borrow().as_ref().map(|h| h.id()) == Some(tick.timer)
            };
            if is(&self.0.interval) {
                self.0.ticks.set(self.0.ticks.get() + 1);
            } else if is(&self.0.once) {
                self.0.fired_once.set(self.0.fired_once.get() + 1);
            }
            return EventPropagation::Stop;
        }
        EventPropagation::Continue
    }
}

struct Screen(Rc<Log>);
impl Widget for Screen {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Screen"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(Clocked(self.0.clone()))]
    }
}

fn app(log: &Rc<Log>) -> TestApp {
    let log = log.clone();
    TestApp::new_styled(10, 2, "Screen { layout-direction: vertical; }", move || {
        Box::new(Screen(log))
    })
}

#[tokio::test]
async fn interval_ticks_repeatedly_and_timer_fires_once() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let log = Rc::new(Log::default());
            let mut app = app(&log);
            let l = log.clone();
            assert!(
                app.pilot()
                    .settle_until(move |_| l.ticks.get() >= 4, Duration::from_secs(2))
                    .await,
                "interval did not keep ticking"
            );
            assert_eq!(
                log.fired_once.get(),
                1,
                "one-shot timer must fire exactly once"
            );
        })
        .await;
}

#[tokio::test]
async fn cancelled_interval_stops() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let log = Rc::new(Log::default());
            let mut app = app(&log);
            let l = log.clone();
            app.pilot()
                .settle_until(move |_| l.ticks.get() >= 2, Duration::from_secs(2))
                .await;
            log.interval.borrow().as_ref().unwrap().cancel();
            // Let any tick already in flight land, then nothing more.
            tokio::time::sleep(Duration::from_millis(30)).await;
            app.pilot().settle().await;
            let after_cancel = log.ticks.get();
            tokio::time::sleep(Duration::from_millis(120)).await;
            app.pilot().settle().await;
            assert_eq!(log.ticks.get(), after_cancel, "ticks after cancel");
        })
        .await;
}
