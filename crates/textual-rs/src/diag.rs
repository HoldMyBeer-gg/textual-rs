//! Diagnostic output that never lands on the app's screen.
//!
//! While the app owns the terminal, a line written to stderr goes straight
//! onto the screen it is drawing, scrolls it and corrupts the frame. So while
//! the screen is owned and stderr is that terminal, lines go to a log file
//! in the temp directory instead, and its path is printed when the app exits.
//! Redirected stderr (`2>log`) keeps getting every line.

use std::fs::{File, OpenOptions};
use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

static SCREEN_OWNED: AtomicBool = AtomicBool::new(false);
static LOG: Mutex<Option<(PathBuf, File)>> = Mutex::new(None);

/// Where a diagnostic line goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sink {
    Stderr,
    File,
}

/// Lines go to a file only when they would otherwise land on the app's screen.
pub(crate) fn route(screen_owned: bool, stderr_is_terminal: bool) -> Sink {
    if screen_owned && stderr_is_terminal {
        Sink::File
    } else {
        Sink::Stderr
    }
}

/// Mark the terminal as owned by the app (alternate screen, raw mode) or not.
pub(crate) fn set_screen_owned(owned: bool) {
    SCREEN_OWNED.store(owned, Ordering::SeqCst);
}

/// Path of the log file, if anything was written to it.
pub(crate) fn log_path() -> Option<PathBuf> {
    LOG.lock()
        .ok()
        .and_then(|g| g.as_ref().map(|(p, _)| p.clone()))
}

/// Write one diagnostic line.
pub(crate) fn line(text: &str) {
    let sink = route(
        SCREEN_OWNED.load(Ordering::SeqCst),
        std::io::stderr().is_terminal(),
    );
    match sink {
        Sink::Stderr => eprintln!("{text}"),
        Sink::File => write_to_file(text, default_log_path()),
    }
}

fn default_log_path() -> PathBuf {
    std::env::temp_dir().join(format!("textual-rs-{}.log", std::process::id()))
}

fn write_to_file(text: &str, path: PathBuf) {
    let Ok(mut guard) = LOG.lock() else {
        return;
    };
    if guard.is_none() {
        if let Ok(file) = OpenOptions::new().create(true).append(true).open(&path) {
            *guard = Some((path, file));
        }
    }
    if let Some((_, file)) = guard.as_mut() {
        let _ = writeln!(file, "{text}");
    }
}

/// `diag!("...", args)`: like `eprintln!`, but kept off the app's screen.
macro_rules! diag {
    ($($arg:tt)*) => {
        $crate::diag::line(&format!($($arg)*))
    };
}
pub(crate) use diag;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_avoid_the_screen_only_when_they_would_hit_it() {
        assert_eq!(route(true, true), Sink::File);
        assert_eq!(
            route(true, false),
            Sink::Stderr,
            "redirected stderr keeps lines"
        );
        assert_eq!(
            route(false, true),
            Sink::Stderr,
            "before and after the app runs"
        );
        assert_eq!(route(false, false), Sink::Stderr);
    }

    #[test]
    fn file_sink_appends_and_reports_its_path() {
        let path = std::env::temp_dir().join(format!("textual-rs-test-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&path);
        write_to_file("first", path.clone());
        write_to_file("second", path.clone());
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text, "first\nsecond\n");
        assert_eq!(log_path(), Some(path.clone()));
        let _ = std::fs::remove_file(&path);
    }
}
