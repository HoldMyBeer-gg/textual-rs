//! Event system: application events, message passing, key bindings, and timers.

pub(crate) mod apc;
pub mod dispatch;
pub mod keybinding;
pub mod message;
pub mod timer;

// Re-export key types
pub use dispatch::dispatch_message;
pub use keybinding::KeyBinding;
pub use message::Message;

use crossterm::event::{KeyEvent, MouseEvent};

/// Events flowing through the application event bus.
#[derive(Debug, Clone)]
pub enum AppEvent {
    /// A keyboard event from the terminal.
    Key(KeyEvent),
    /// A mouse event from the terminal.
    Mouse(MouseEvent),
    /// Text pasted into the terminal (bracketed paste), delivered whole.
    Paste(String),
    /// Terminal was resized to (columns, rows).
    Resize(u16, u16),
    /// Reserved for periodic tick events from spawn_tick_timer.
    Tick,
    /// Reactive signal change detected — triggers a render pass.
    RenderRequest,
    /// Application has requested a clean exit.
    Quit,
}

/// Text pasted into the terminal, sent to the focused widget's `on_event`
/// and bubbled up, as Textual's `events.Paste`. Arrives whole, newlines
/// included, rather than as one key event per character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paste {
    /// The pasted text.
    pub text: String,
}
