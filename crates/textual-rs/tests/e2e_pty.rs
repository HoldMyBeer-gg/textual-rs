//! End to end: the app runs in a real pseudo-terminal, gets real bytes and
//! its screen is read back with a terminal emulator (vt100). TestApp calls
//! the handlers directly; these tests go through `App::run`, its input
//! reader and its event loop, where a terminal is attached.
//!
//! The test binary runs itself as the app: `child` does nothing unless
//! `TEXTUAL_E2E` names a scenario.
#![cfg(unix)]

use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use textual_rs::event::keybinding::KeyBinding;
use textual_rs::widget::context::AppContext;
use textual_rs::widget::screen::ModalScreen;
use textual_rs::widget::EventPropagation;
use textual_rs::{App, Widget};

const SCENARIO: &str = "TEXTUAL_E2E";

// ---------------------------------------------------------------------------
// The apps the scenarios run.
// ---------------------------------------------------------------------------

static CLOSE: &[KeyBinding] = &[KeyBinding {
    key: KeyCode::Esc,
    modifiers: KeyModifiers::NONE,
    action: "close",
    description: "Close",
    show: true,
}];

/// A focusable leaf with no bindings (the ListView in witt's popup).
struct Leaf;
impl Widget for Leaf {
    fn render(&self, _: &AppContext, area: Rect, buf: &mut Buffer) {
        buf.set_string(area.x, area.y, "MODAL", ratatui::style::Style::default());
    }
    fn widget_type_name(&self) -> &'static str {
        "Leaf"
    }
    fn can_focus(&self) -> bool {
        true
    }
}

/// The leaf's parent, binding Esc (SavedPlaces).
struct Holder;
impl Widget for Holder {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Holder"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(Leaf)]
    }
    fn key_bindings(&self) -> &[KeyBinding] {
        CLOSE
    }
    fn on_action(&self, action: &str, ctx: &AppContext) {
        if action == "close" {
            ctx.pop_screen_deferred();
        }
    }
}

/// `m` opens the modal, `q` quits.
struct Base;
impl Widget for Base {
    fn render(&self, _: &AppContext, area: Rect, buf: &mut Buffer) {
        buf.set_string(area.x, area.y + 5, "BASE", ratatui::style::Style::default());
    }
    fn widget_type_name(&self) -> &'static str {
        "Base"
    }
    fn on_event(&self, event: &dyn std::any::Any, ctx: &AppContext) -> EventPropagation {
        if let Some(k) = event.downcast_ref::<KeyEvent>() {
            match k.code {
                KeyCode::Char('m') => {
                    ctx.push_screen_deferred(Box::new(ModalScreen::new(Box::new(Holder))));
                    return EventPropagation::Stop;
                }
                KeyCode::Char('q') => {
                    ctx.quit();
                    return EventPropagation::Stop;
                }
                _ => {}
            }
        }
        EventPropagation::Continue
    }
}

/// One Input; a pasted line must not submit it.
struct Field;
impl Widget for Field {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Field"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(textual_rs::Input::new("type"))]
    }
}

struct Filled;
impl Widget for Filled {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Filled"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(textual_rs::Input::new("").with_value("hello"))]
    }
}

struct WithFooter;
impl Widget for WithFooter {
    fn render(&self, _: &AppContext, area: Rect, buf: &mut Buffer) {
        buf.set_string(area.x, area.y, "FOOTED", ratatui::style::Style::default());
    }
    fn widget_type_name(&self) -> &'static str {
        "WithFooter"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(textual_rs::widget::footer::Footer)]
    }
}

static SHOWN_QUIT: &[KeyBinding] = &[KeyBinding {
    key: KeyCode::Char('q'),
    modifiers: crossterm::event::KeyModifiers::CONTROL,
    action: "quit",
    description: "Quit",
    show: true,
}];

/// Runs the app named by `TEXTUAL_E2E`; a no-op in a normal test run.
#[test]
fn child() {
    let Ok(name) = std::env::var(SCENARIO) else {
        return;
    };
    let mut app = match name.as_str() {
        "modal" => App::new(|| Box::new(Base)).with_css("Leaf { height: 1; }"),
        "input" => App::new(|| Box::new(Field)).with_css("Input { width: 30; }"),
        // OSC 52 only: the test must not touch the machine's clipboard.
        "copy" => App::new(|| Box::new(Filled))
            .with_css("Input { width: 30; }")
            .with_system_clipboard(false),
        "footer" => App::new(|| Box::new(WithFooter))
            .with_css("Footer { dock: bottom; height: 1; }")
            .with_priority_bindings(SHOWN_QUIT),
        other => panic!("unknown scenario {other}"),
    };
    app.run().expect("app failed");
}

// ---------------------------------------------------------------------------
// The terminal side.
// ---------------------------------------------------------------------------

struct Term {
    screen: Arc<Mutex<vt100::Parser>>,
    /// Every byte the app wrote.
    raw: Arc<Mutex<Vec<u8>>>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn portable_pty::Child + Send + Sync>,
}

impl Term {
    fn spawn(scenario: &str) -> Term {
        let pty = native_pty_system()
            .openpty(PtySize {
                rows: 12,
                cols: 40,
                pixel_width: 0,
                pixel_height: 0,
            })
            .expect("openpty");
        let mut cmd = CommandBuilder::new(std::env::current_exe().unwrap());
        cmd.args(["--exact", "child", "--nocapture", "--test-threads=1"]);
        cmd.env(SCENARIO, scenario);
        cmd.env(textual_rs::image::PROTOCOL_ENV, "halfblocks");
        cmd.env("TERM", "xterm-256color");
        let child = pty.slave.spawn_command(cmd).expect("spawn");
        drop(pty.slave);
        let screen = Arc::new(Mutex::new(vt100::Parser::new(12, 40, 0)));
        let mut reader = pty.master.try_clone_reader().unwrap();
        let sink = screen.clone();
        let raw = Arc::new(Mutex::new(Vec::new()));
        let raw_sink = raw.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
                raw_sink.lock().unwrap().extend_from_slice(&buf[..n]);
                sink.lock().unwrap().process(&buf[..n]);
            }
        });
        let writer = pty.master.take_writer().unwrap();
        // Keep the master open for the life of the test.
        std::mem::forget(pty.master);
        Term {
            screen,
            raw,
            writer,
            child,
        }
    }

    fn text(&self) -> String {
        self.screen.lock().unwrap().screen().contents()
    }

    /// Wait up to five seconds for the screen to satisfy `ok`.
    fn wait(&self, what: &str, ok: impl Fn(&str) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if ok(&self.text()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("timed out waiting for {what}; screen:\n{}", self.text());
    }

    fn send(&mut self, bytes: &[u8]) {
        self.writer.write_all(bytes).unwrap();
        self.writer.flush().unwrap();
    }
}

impl Drop for Term {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

#[test]
fn esc_bound_on_a_modal_widgets_parent_closes_it() {
    let mut term = Term::spawn("modal");
    term.wait("the base screen", |s| s.contains("BASE"));
    term.send(b"m");
    term.wait("the modal", |s| s.contains("MODAL"));
    term.send(b"\x1b");
    term.wait("the modal to close", |s| !s.contains("MODAL"));
    term.send(b"q");
}

#[test]
fn bracketed_paste_reaches_the_input_whole_and_first_line_only() {
    let mut term = Term::spawn("input");
    term.wait("the input", |s| s.contains("type"));
    // What a terminal sends for a paste of "xy\nzz" in bracketed paste mode.
    term.send(b"\x1b[200~xy\nzz\x1b[201~");
    term.wait("the pasted line", |s| s.contains("xy"));
    std::thread::sleep(Duration::from_millis(200));
    let text = term.text();
    assert!(!text.contains("zz"), "second line typed in:\n{text}");
}

/// Ctrl+Q is the app's own priority binding, as in Textual: it quits from
/// inside a modal, which no screen's bindings reach.
#[test]
fn ctrl_q_quits_from_inside_a_modal() {
    let mut term = Term::spawn("modal");
    term.wait("the base screen", |s| s.contains("BASE"));
    term.send(b"m");
    term.wait("the modal", |s| s.contains("MODAL"));
    term.send(b"\x11");
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if let Ok(Some(_)) = term.child.try_wait() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("still running after Ctrl+Q; screen:\n{}", term.text());
}

/// Copy sends the text to the terminal as OSC 52 (Textual's
/// copy_to_clipboard): focus selects the Input's value, Ctrl+C copies it.
#[test]
fn copy_writes_osc_52_to_the_terminal() {
    let mut term = Term::spawn("copy");
    term.wait("the input", |s| s.contains("hello"));
    term.send(b"\x03");
    // "hello" in base64.
    let want: &[u8] = b"\x1b]52;c;aGVsbG8=\x07";
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if term
            .raw
            .lock()
            .unwrap()
            .windows(want.len())
            .any(|w| w == want)
        {
            term.send(b"\x11");
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("no OSC 52 for \"hello\"");
}

/// A click on a Footer key presses it: the mouse report a terminal sends
/// for a left click on "Quit" ends the app.
#[test]
fn clicking_the_footers_quit_key_quits() {
    let mut term = Term::spawn("footer");
    term.wait("the footer", |s| s.contains("Quit"));
    let (row, col) = {
        let parser = term.screen.lock().unwrap();
        let screen = parser.screen();
        let (rows, cols) = screen.size();
        (0..rows)
            .find_map(|r| {
                let line: String = (0..cols)
                    .map(|c| {
                        screen
                            .cell(r, c)
                            .map_or(" ".into(), |c| c.contents().to_string())
                    })
                    .map(|s| if s.is_empty() { " ".to_string() } else { s })
                    .collect();
                line.find("Quit").map(|c| (r, c as u16))
            })
            .unwrap()
    };
    // SGR mouse report, 1-based: press then release.
    let press = format!("\x1b[<0;{};{}M", col + 1, row + 1);
    let release = format!("\x1b[<0;{};{}m", col + 1, row + 1);
    term.send(press.as_bytes());
    term.send(release.as_bytes());
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if let Ok(Some(_)) = term.child.try_wait() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("still running after the click; screen:\n{}", term.text());
}
