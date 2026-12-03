//! Clipboard, as Python Textual does it: copied text is kept by the app and
//! sent to the terminal with OSC 52, which works over ssh and needs no
//! display server. The system clipboard (arboard) is used as well when the
//! app runs in a real terminal; on Linux the clipboard is served by the
//! process that set it, so one handle is kept for the life of the app.

use std::cell::RefCell;

thread_local! {
    static SYSTEM: RefCell<Option<arboard::Clipboard>> = const { RefCell::new(None) };
}

fn with_system<T>(f: impl FnOnce(&mut arboard::Clipboard) -> Option<T>) -> Option<T> {
    SYSTEM.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            *slot = arboard::Clipboard::new().ok();
        }
        slot.as_mut().and_then(f)
    })
}

/// Put `text` on the system clipboard. Returns false if there is none.
pub(crate) fn set_system(text: &str) -> bool {
    with_system(|c| c.set_text(text.to_string()).ok()).is_some()
}

/// The system clipboard's text, if it has any.
pub(crate) fn get_system() -> Option<String> {
    with_system(|c| c.get_text().ok())
}

/// The OSC 52 sequence that asks the terminal to set its clipboard.
pub(crate) fn osc52(text: &str) -> String {
    format!("\x1b]52;c;{}\x07", base64(text.as_bytes()))
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(TABLE[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_matches_rfc_4648() {
        for (raw, enc) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foobar", "Zm9vYmFy"),
            ("hi", "aGk="),
        ] {
            assert_eq!(super::base64(raw.as_bytes()), enc);
        }
    }
}
