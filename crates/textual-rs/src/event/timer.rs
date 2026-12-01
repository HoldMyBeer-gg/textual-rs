//! Timer utilities for scheduling periodic tick events in the application event loop.

use crate::event::AppEvent;
use std::time::Duration;

/// Spawn a periodic tick timer on the Tokio LocalSet.
/// Posts AppEvent::Tick to the event bus at the given interval.
/// Returns a JoinHandle that can be aborted to stop the timer.
pub fn spawn_tick_timer(
    tx: flume::Sender<AppEvent>,
    interval: Duration,
) -> tokio::task::JoinHandle<()> {
    tokio::task::spawn_local(async move {
        let mut ticker = tokio::time::interval(interval);
        loop {
            ticker.tick().await;
            if tx.send(AppEvent::Tick).is_err() {
                break; // channel closed, app shutting down
            }
        }
    })
}

/// Identifies one timer, so a widget running several can tell their
/// [`TimerTick`]s apart: compare `tick.timer` with [`TimerHandle::id`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TimerId(u64);

impl TimerId {
    pub(crate) fn next() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        TimerId(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// Message delivered to a widget's `on_event` each time one of its timers
/// fires (see [`crate::widget::context::AppContext::set_interval`] and
/// [`set_timer`](crate::widget::context::AppContext::set_timer)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimerTick {
    /// Which timer fired.
    pub timer: TimerId,
}

/// A running timer. Dropping the handle does not stop it; call
/// [`TimerHandle::cancel`], or let the widget unmount.
#[derive(Debug, Clone)]
pub struct TimerHandle {
    id: TimerId,
    abort: tokio::task::AbortHandle,
}

impl TimerHandle {
    pub(crate) fn new(id: TimerId, abort: tokio::task::AbortHandle) -> Self {
        Self { id, abort }
    }

    /// This timer's id, as carried by its [`TimerTick`]s.
    pub fn id(&self) -> TimerId {
        self.id
    }

    /// Stop the timer. A tick already on its way may still arrive.
    pub fn cancel(&self) {
        self.abort.abort();
    }

    /// Whether the timer has stopped: cancelled, unmounted, or a one-shot
    /// timer that has fired.
    pub fn is_finished(&self) -> bool {
        self.abort.is_finished()
    }
}
