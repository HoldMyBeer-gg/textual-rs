//! Kitty graphics replies (`ESC _ G ... ESC \`) that reach the input reader
//! as keys. The startup image query is answered before the reader starts,
//! but a slow terminal can answer after its deadline; crossterm then turns
//! the reply into Alt+`_`, the reply text as typed characters, and Alt+`\`,
//! which would land in the focused Input. This drops them.

use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};

/// The longest reply swallowed; anything longer is passed through as keys.
const MAX_REPLY: usize = 256;

/// Holds back keys that may be a Kitty graphics reply and drops them when
/// they are one.
#[derive(Default)]
pub(crate) struct ApcFilter {
    /// Events held since an Alt+`_`; empty when not inside a possible reply.
    held: Vec<Event>,
}

fn is_alt_char(event: &Event, c: char) -> bool {
    matches!(event, Event::Key(KeyEvent { code: KeyCode::Char(k), modifiers, .. })
        if *k == c && *modifiers == KeyModifiers::ALT)
}

fn plain_char(event: &Event) -> Option<char> {
    match event {
        Event::Key(KeyEvent {
            code: KeyCode::Char(c),
            modifiers,
            ..
        }) if (*modifiers - KeyModifiers::SHIFT).is_empty() => Some(*c),
        _ => None,
    }
}

impl ApcFilter {
    /// Feed one event; returns the events to deliver now.
    pub(crate) fn push(&mut self, event: Event) -> Vec<Event> {
        if self.held.is_empty() {
            if is_alt_char(&event, '_') {
                self.held.push(event);
                return Vec::new();
            }
            return vec![event];
        }
        // Inside a possible reply: Alt+`_`, then `G`, then text, then Alt+`\`.
        if self.held.len() >= 2 && is_alt_char(&event, '\\') {
            self.held.clear();
            return Vec::new();
        }
        let fits = match plain_char(&event) {
            Some('G') => true,
            Some(_) => self.held.len() >= 2,
            None => false,
        };
        if fits && self.held.len() < MAX_REPLY {
            self.held.push(event);
            return Vec::new();
        }
        // Not a reply after all: deliver what was held, then this event.
        let mut out = std::mem::take(&mut self.held);
        out.extend(self.push(event));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(c: char, m: KeyModifiers) -> Event {
        Event::Key(KeyEvent::new(KeyCode::Char(c), m))
    }

    fn feed(f: &mut ApcFilter, events: Vec<Event>) -> Vec<Event> {
        events.into_iter().flat_map(|e| f.push(e)).collect()
    }

    /// `ESC _ G i=31;OK ESC \` as crossterm parses it.
    fn reply() -> Vec<Event> {
        let mut v = vec![key('_', KeyModifiers::ALT)];
        v.extend("Gi=31;OK".chars().map(|c| key(c, KeyModifiers::NONE)));
        v.push(key('\\', KeyModifiers::ALT));
        v
    }

    #[test]
    fn a_kitty_graphics_reply_is_dropped() {
        let mut f = ApcFilter::default();
        let mut input = vec![key('a', KeyModifiers::NONE)];
        input.extend(reply());
        input.push(key('b', KeyModifiers::NONE));
        assert_eq!(
            feed(&mut f, input),
            vec![key('a', KeyModifiers::NONE), key('b', KeyModifiers::NONE)]
        );
    }

    #[test]
    fn alt_underscore_alone_is_delivered() {
        let mut f = ApcFilter::default();
        let input = vec![key('_', KeyModifiers::ALT), key('x', KeyModifiers::NONE)];
        assert_eq!(feed(&mut f, input.clone()), input);
    }

    #[test]
    fn an_unfinished_reply_is_delivered_once_something_else_arrives() {
        let mut f = ApcFilter::default();
        let input = vec![
            key('_', KeyModifiers::ALT),
            key('G', KeyModifiers::SHIFT),
            key('i', KeyModifiers::NONE),
            Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
        ];
        assert_eq!(feed(&mut f, input.clone()), input);
    }
}
