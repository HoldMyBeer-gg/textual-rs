//! Pixel images: protocol selection, and (with the `images` feature) the
//! `Image` widget.
//!
//! Terminals draw real pixels over one of three protocols: Kitty, Sixel or
//! iTerm2. Everything else gets half blocks, two pixels per cell.
//!
//! Which protocol is used, highest priority first:
//!
//! 1. the `TEXTUAL_IMAGE_PROTOCOL` environment variable
//!    (`kitty`, `sixel`, `iterm2` or `halfblocks`), so a user can force one
//!    for their terminal without rebuilding;
//! 2. [`crate::App::with_image_protocol`], set by the app author;
//! 3. what the terminal reports when asked at startup.

/// A way of drawing pixels in a terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImageProtocol {
    /// Unicode half blocks: two pixels per cell, works everywhere.
    #[default]
    Halfblocks,
    /// DEC Sixel graphics.
    Sixel,
    /// Kitty graphics protocol (Unicode placeholders).
    Kitty,
    /// iTerm2 inline images.
    Iterm2,
}

/// Name of the environment variable that forces a protocol.
pub const PROTOCOL_ENV: &str = "TEXTUAL_IMAGE_PROTOCOL";

impl ImageProtocol {
    /// Parse a protocol name, case-insensitively. Accepts `kitty`, `sixel`,
    /// `iterm2` (or `iterm`) and `halfblocks` (or `halfblock`, `blocks`).
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "halfblocks" | "halfblock" | "blocks" => Some(Self::Halfblocks),
            "sixel" => Some(Self::Sixel),
            "kitty" => Some(Self::Kitty),
            "iterm2" | "iterm" => Some(Self::Iterm2),
            _ => None,
        }
    }

    /// The protocol forced by `TEXTUAL_IMAGE_PROTOCOL`, if it is set to a
    /// known name.
    pub fn from_env() -> Option<Self> {
        std::env::var(PROTOCOL_ENV)
            .ok()
            .and_then(|v| Self::parse(&v))
    }
}

/// Pick the protocol to use: the environment override, then the app's
/// choice, then what was detected.
pub fn resolve_protocol(
    env_override: Option<ImageProtocol>,
    app_choice: Option<ImageProtocol>,
    detected: ImageProtocol,
) -> ImageProtocol {
    env_override.or(app_choice).unwrap_or(detected)
}

/// How many of `rows` cell rows a Sixel picture may use, given cells
/// `cell_h` pixels tall, the picture's top row `top`, and the screen's height.
///
/// After a Sixel the terminal moves the cursor to the line below the last one
/// the picture touched; if that is past the bottom, the whole screen scrolls.
/// Sixel draws in 6-pixel bands, so the last band can spill into the row
/// below the picture. Rows are given up until the band-rounded picture stays
/// off the last screen row. Mid-screen, nothing is trimmed.
pub fn sixel_rows(rows: u16, cell_h: u16, top: u16, screen_rows: u16) -> u16 {
    let cell_h = u32::from(cell_h.max(1));
    // Last screen row the picture may touch, so the cursor stays on screen.
    let limit = u32::from(screen_rows).saturating_sub(1);
    (0..=rows)
        .rev()
        .find(|&r| {
            let px = u32::from(r) * cell_h;
            let banded = px.div_ceil(6) * 6;
            let touched = banded.div_ceil(cell_h);
            u32::from(top) + touched <= limit
        })
        .unwrap_or(0)
}

/// Whether to ask the terminal about graphics at startup.
///
/// The query is skipped when a protocol is already forced (nothing to learn)
/// and on Windows, where ConPTY often drops the answers. A terminal that never
/// answers leaves the query's reader blocked on stdin, and it swallows the
/// user's first keypress.
pub fn should_query_terminal(forced: Option<ImageProtocol>, is_windows: bool) -> bool {
    forced.is_none() && !is_windows
}

/// Cell size in pixels from the window size in cells and pixels, as the
/// terminal reports it. `None` when it reports no pixel size.
pub fn cell_size_from_window(cols: u16, rows: u16, px_w: u16, px_h: u16) -> Option<(u16, u16)> {
    if cols == 0 || rows == 0 || px_w == 0 || px_h == 0 {
        return None;
    }
    Some((px_w / cols, px_h / rows))
}

/// Whether this is Konsole 26.04 or newer, which draws Sixel well, judged
/// from `KONSOLE_VERSION` (such as `260400`). Not inside tmux: the variable
/// is left over from whichever terminal started the session.
pub fn konsole_draws_sixel(version: Option<&str>, in_tmux: bool) -> bool {
    !in_tmux
        && version
            .and_then(|v| v.trim().parse::<u32>().ok())
            .is_some_and(|v| v >= 260_400)
}

/// Whether this is Windows Terminal on Windows, judged from `WT_SESSION`.
/// It draws Sixel from 1.22 (stable since February 2025). Windows skips the
/// startup query, so this is the only way to know. Under WSL the variable is
/// inherited and the query answers instead.
pub fn windows_terminal_draws_sixel(wt_session: Option<&str>, is_windows: bool) -> bool {
    is_windows && wt_session.is_some_and(|s| !s.trim().is_empty())
}

/// What a terminal said to the startup graphics query.
#[cfg(feature = "images")]
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct QueryReplies {
    /// Anything came back at all.
    pub answered: bool,
    /// It accepted the Kitty graphics query.
    pub kitty: bool,
    /// Its device attributes list Sixel.
    pub sixel: bool,
    /// Its cell size in pixels, `(width, height)`.
    pub cell: Option<(u16, u16)>,
}

/// Read replies to the graphics query until the terminal's status report,
/// or until `timeout`. `next` returns the bytes available within the time
/// given, or `None` if none arrived; it must not block past it. Nothing is
/// read after the status report or the deadline, so no keypress is lost to
/// a reader left waiting on stdin.
#[cfg(feature = "images")]
pub(crate) fn read_query_replies(
    timeout: std::time::Duration,
    mut next: impl FnMut(std::time::Duration) -> Option<Vec<u8>>,
) -> QueryReplies {
    use ratatui_image::picker::cap_parser::{Parser, Response};
    let deadline = std::time::Instant::now() + timeout;
    let mut parser = Parser::new();
    let mut replies = QueryReplies::default();
    loop {
        let now = std::time::Instant::now();
        if now >= deadline {
            return replies;
        }
        let Some(bytes) = next(deadline - now) else {
            continue;
        };
        for byte in bytes {
            for response in parser.push(char::from(byte)) {
                replies.answered = true;
                match response {
                    Response::Kitty => replies.kitty = true,
                    Response::Sixel => replies.sixel = true,
                    Response::CellSize(Some(cell)) => replies.cell = Some(cell),
                    Response::Status => return replies,
                    _ => {}
                }
            }
        }
    }
}

/// Send the graphics query and read the replies from stdin, polling with a
/// deadline. Must run in raw mode, before anything else reads stdin.
#[cfg(all(feature = "images", unix))]
pub(crate) fn query_terminal(is_tmux: bool, timeout: std::time::Duration) -> QueryReplies {
    use ratatui_image::picker::cap_parser::{Parser, QueryStdioOptions};
    use rustix::event::{poll, PollFd, PollFlags, Timespec};
    use std::io::Write;
    use std::os::fd::AsFd;

    let query = Parser::query(is_tmux, QueryStdioOptions::default());
    let mut out = std::io::stdout();
    if out
        .write_all(query.as_bytes())
        .and_then(|_| out.flush())
        .is_err()
    {
        return QueryReplies::default();
    }
    let stdin = std::io::stdin();
    let fd = stdin.as_fd();
    read_query_replies(timeout, |remaining| {
        let wait = Timespec {
            tv_sec: remaining.as_secs().try_into().unwrap_or(i64::MAX),
            tv_nsec: remaining.subsec_nanos().into(),
        };
        let mut fds = [PollFd::new(&fd, PollFlags::IN)];
        match poll(&mut fds, Some(&wait)) {
            Ok(n) if n > 0 => {
                let mut buf = [0u8; 256];
                match rustix::io::read(fd, &mut buf) {
                    Ok(n) if n > 0 => Some(buf[..n].to_vec()),
                    _ => None,
                }
            }
            _ => None,
        }
    })
}

/// Pick the protocol from the query replies. Konsole and WezTerm answer the
/// Kitty and Sixel queries but draw them badly, so their replies aren't
/// trusted (as in ratatui-image), except Sixel from Konsole 26.04 and newer
/// (`konsole_sixel`, see [`konsole_draws_sixel`]); a Kitty window attached to
/// a tmux session started elsewhere still gets Kitty. With nothing usable,
/// `env_fallback` (ratatui-image's environment hints, such as iTerm2) applies.
#[cfg(feature = "images")]
pub(crate) fn choose_protocol(
    replies: &QueryReplies,
    distrusted: bool,
    konsole_sixel: bool,
    env_fallback: ratatui_image::picker::ProtocolType,
    attached_kitty: bool,
) -> ratatui_image::picker::ProtocolType {
    use ratatui_image::picker::ProtocolType;
    if attached_kitty || (!distrusted && replies.kitty) {
        ProtocolType::Kitty
    } else if (!distrusted || konsole_sixel) && replies.sixel {
        ProtocolType::Sixel
    } else {
        env_fallback
    }
}

/// Whether the terminal attached right now is Kitty, judged from `TERM` and,
/// inside tmux, the attached client's terminal name.
///
/// This matters because terminal env vars go stale in tmux: a session started
/// from Konsole keeps `KONSOLE_VERSION` after you reattach from Kitty, and
/// ratatui-image then refuses Kitty graphics in a real Kitty window.
pub fn attached_terminal_is_kitty(term: Option<&str>, tmux_client_term: Option<&str>) -> bool {
    // Inside tmux the attached client decides; TERM is tmux's own there.
    match tmux_client_term {
        Some(client) => client.contains("kitty"),
        None => term.is_some_and(|t| t.contains("kitty")),
    }
}

/// `TERM`, and the attached client's terminal name when inside tmux.
#[cfg(feature = "images")]
pub(crate) fn attached_terminal_names() -> (Option<String>, Option<String>) {
    let term = std::env::var("TERM").ok();
    let client = std::env::var_os("TMUX").and_then(|_| {
        let out = std::process::Command::new("tmux")
            .args(["display-message", "-p", "#{client_termname}"])
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
    });
    (term, client)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_accepts_names_case_insensitively() {
        assert_eq!(ImageProtocol::parse("kitty"), Some(ImageProtocol::Kitty));
        assert_eq!(ImageProtocol::parse(" Sixel "), Some(ImageProtocol::Sixel));
        assert_eq!(ImageProtocol::parse("ITERM2"), Some(ImageProtocol::Iterm2));
        assert_eq!(ImageProtocol::parse("iterm"), Some(ImageProtocol::Iterm2));
        assert_eq!(
            ImageProtocol::parse("halfblocks"),
            Some(ImageProtocol::Halfblocks)
        );
        assert_eq!(
            ImageProtocol::parse("blocks"),
            Some(ImageProtocol::Halfblocks)
        );
        assert_eq!(ImageProtocol::parse("png"), None);
        assert_eq!(ImageProtocol::parse(""), None);
    }

    #[test]
    fn kitty_is_recognised_from_term_or_tmux_client() {
        // Plain Kitty window.
        assert!(attached_terminal_is_kitty(Some("xterm-kitty"), None));
        // tmux started from Konsole, now attached from Kitty: TERM is tmux's,
        // the client says kitty. KONSOLE_VERSION may still be set; it's stale.
        assert!(attached_terminal_is_kitty(
            Some("tmux-256color"),
            Some("xterm-kitty")
        ));
        // tmux attached from Konsole.
        assert!(!attached_terminal_is_kitty(
            Some("tmux-256color"),
            Some("xterm-256color")
        ));
        assert!(!attached_terminal_is_kitty(Some("xterm-256color"), None));
        assert!(!attached_terminal_is_kitty(None, None));
        // The tmux client wins over TERM when both are known.
        assert!(!attached_terminal_is_kitty(
            Some("xterm-kitty"),
            Some("xterm-256color")
        ));
    }

    #[test]
    fn query_only_when_nothing_is_forced_and_not_on_windows() {
        // The query's reader thread swallows the next keypress when the
        // terminal never answers, so skip it whenever it isn't needed.
        assert!(should_query_terminal(None, false));
        assert!(!should_query_terminal(Some(ImageProtocol::Sixel), false));
        assert!(!should_query_terminal(
            Some(ImageProtocol::Halfblocks),
            false
        ));
        assert!(!should_query_terminal(None, true));
    }

    #[test]
    fn cell_size_comes_from_window_pixels() {
        assert_eq!(cell_size_from_window(80, 24, 800, 480), Some((10, 20)));
        assert_eq!(cell_size_from_window(100, 30, 900, 600), Some((9, 20)));
        // Terminals that don't report pixels give zeros.
        assert_eq!(cell_size_from_window(80, 24, 0, 0), None);
        assert_eq!(cell_size_from_window(0, 0, 800, 480), None);
    }

    #[test]
    fn sixel_rows_keep_the_picture_off_the_last_screen_row() {
        // Konsole, 36 rows, 26 px cells. 34 rows from row 1 = 884 px, which
        // rounds up to 888 in 6 px bands and touches row 35, the last one:
        // the cursor then lands below the screen and it scrolls.
        assert_eq!(sixel_rows(34, 26, 1, 36), 33); // 858 px, ends on row 33
                                                   // Band-aligned and clear of the bottom: untouched.
        assert_eq!(sixel_rows(10, 24, 0, 40), 10);
        // Mid-screen, a few pixels of spill into the next row are harmless.
        assert_eq!(sixel_rows(34, 26, 0, 100), 34);
        assert_eq!(sixel_rows(2, 20, 0, 24), 2);
        // Ending exactly on the last row scrolls too.
        assert_eq!(sixel_rows(10, 24, 30, 40), 9);
        // 20 px cells: 11 rows = 220 -> 222 px spills into a 12th row.
        assert_eq!(sixel_rows(12, 20, 28, 40), 10);
        // No room at all.
        assert_eq!(sixel_rows(5, 20, 39, 40), 0);
    }

    #[cfg(feature = "images")]
    #[test]
    fn replies_are_read_until_the_status_report() {
        use std::time::Duration;
        // Kitty OK, DA1 with Sixel (4), cell size 9x20, then the status report.
        let mut chunks = vec![
            b"\x1b_Gi=31;OK\x1b\\\x1b[?62;4;22c".to_vec(),
            b"\x1b[6;20;9t\x1b[0n".to_vec(),
            b"q".to_vec(), // a keypress after the status: must not be read
        ]
        .into_iter();
        let mut reads = 0;
        let replies = read_query_replies(Duration::from_secs(1), |_| {
            reads += 1;
            chunks.next()
        });
        assert!(replies.answered);
        assert!(replies.kitty && replies.sixel);
        assert_eq!(replies.cell, Some((9, 20)));
        assert_eq!(reads, 2, "read past the status report");
    }

    #[cfg(feature = "images")]
    #[test]
    fn a_silent_terminal_times_out_without_blocking() {
        use std::time::{Duration, Instant};
        let start = Instant::now();
        let replies = read_query_replies(Duration::from_millis(100), |remaining| {
            // A poll that finds nothing waits out its timeout and returns.
            std::thread::sleep(remaining.min(Duration::from_millis(20)));
            None
        });
        assert!(!replies.answered);
        assert!(start.elapsed() < Duration::from_millis(500));
    }

    #[cfg(feature = "images")]
    #[test]
    fn protocol_choice_follows_replies_blacklist_and_attached_kitty() {
        use ratatui_image::picker::ProtocolType::*;
        let r = |kitty, sixel| QueryReplies {
            answered: true,
            kitty,
            sixel,
            cell: None,
        };
        assert_eq!(
            choose_protocol(&r(true, true), false, false, Halfblocks, false),
            Kitty
        );
        assert_eq!(
            choose_protocol(&r(false, true), false, false, Halfblocks, false),
            Sixel
        );
        assert_eq!(
            choose_protocol(&r(false, false), false, false, Iterm2, false),
            Iterm2,
            "env hint"
        );
        // Konsole/WezTerm: their Kitty and Sixel replies aren't trusted...
        assert_eq!(
            choose_protocol(&r(true, true), true, false, Halfblocks, false),
            Halfblocks
        );
        // ...unless the attached terminal is really Kitty.
        assert_eq!(
            choose_protocol(&r(false, false), true, false, Halfblocks, true),
            Kitty
        );
    }

    #[cfg(feature = "images")]
    #[test]
    fn konsole_26_04_gets_sixel_but_not_kitty() {
        use ratatui_image::picker::ProtocolType::*;
        let r = |kitty, sixel| QueryReplies {
            answered: true,
            kitty,
            sixel,
            cell: None,
        };
        // Konsole 26.04 draws Sixel well; its Kitty reply still isn't trusted.
        assert_eq!(
            choose_protocol(&r(true, true), true, true, Halfblocks, false),
            Sixel
        );
        // It must still say it speaks Sixel.
        assert_eq!(
            choose_protocol(&r(true, false), true, true, Halfblocks, false),
            Halfblocks
        );
        // Older Konsole: nothing trusted, as before.
        assert_eq!(
            choose_protocol(&r(true, true), true, false, Halfblocks, false),
            Halfblocks
        );
    }

    #[test]
    fn windows_terminal_gets_sixel_on_windows() {
        let guid = Some("b7e3d6c2-0f1a-4c7e-9d2b-3a1f5e6c8d90");
        assert!(windows_terminal_draws_sixel(guid, true));
        // Not Windows Terminal: conhost and others.
        assert!(!windows_terminal_draws_sixel(None, true));
        assert!(!windows_terminal_draws_sixel(Some(""), true));
        // WSL inherits WT_SESSION; there the startup query decides instead.
        assert!(!windows_terminal_draws_sixel(guid, false));
    }

    #[test]
    fn konsole_sixel_from_version_outside_tmux() {
        assert!(konsole_draws_sixel(Some("260400"), false));
        assert!(konsole_draws_sixel(Some("260803"), false));
        assert!(!konsole_draws_sixel(Some("251204"), false));
        // KONSOLE_VERSION goes stale in tmux: the attached terminal may differ.
        assert!(!konsole_draws_sixel(Some("260400"), true));
        assert!(!konsole_draws_sixel(None, false));
        assert!(!konsole_draws_sixel(Some(""), false));
        assert!(!konsole_draws_sixel(Some("abc"), false));
    }

    #[test]
    fn env_beats_app_beats_detection() {
        use ImageProtocol::*;
        assert_eq!(resolve_protocol(None, None, Kitty), Kitty);
        assert_eq!(resolve_protocol(None, Some(Sixel), Kitty), Sixel);
        assert_eq!(
            resolve_protocol(Some(Halfblocks), Some(Sixel), Kitty),
            Halfblocks
        );
        assert_eq!(resolve_protocol(Some(Sixel), None, Halfblocks), Sixel);
    }
}

#[cfg(feature = "images")]
pub(crate) use widget::FrameImage;
#[cfg(feature = "images")]
pub use widget::Image;

/// Kitty's Unicode placeholder character.
#[cfg(feature = "images")]
const KITTY_PLACEHOLDER: char = '\u{10EEEE}';

/// Kitty's row/column diacritics: entry n marks row or column n of a
/// Unicode-placeholder image. From Kitty's rowcolumn-diacritics.txt
/// (<https://sw.kovidgoyal.net/kitty/graphics-protocol/#unicode-placeholders>),
/// as also carried, privately, by ratatui-image (MIT).
#[cfg(feature = "images")]
const KITTY_DIACRITICS: [char; 297] = [
    '\u{305}',
    '\u{30D}',
    '\u{30E}',
    '\u{310}',
    '\u{312}',
    '\u{33D}',
    '\u{33E}',
    '\u{33F}',
    '\u{346}',
    '\u{34A}',
    '\u{34B}',
    '\u{34C}',
    '\u{350}',
    '\u{351}',
    '\u{352}',
    '\u{357}',
    '\u{35B}',
    '\u{363}',
    '\u{364}',
    '\u{365}',
    '\u{366}',
    '\u{367}',
    '\u{368}',
    '\u{369}',
    '\u{36A}',
    '\u{36B}',
    '\u{36C}',
    '\u{36D}',
    '\u{36E}',
    '\u{36F}',
    '\u{483}',
    '\u{484}',
    '\u{485}',
    '\u{486}',
    '\u{487}',
    '\u{592}',
    '\u{593}',
    '\u{594}',
    '\u{595}',
    '\u{597}',
    '\u{598}',
    '\u{599}',
    '\u{59C}',
    '\u{59D}',
    '\u{59E}',
    '\u{59F}',
    '\u{5A0}',
    '\u{5A1}',
    '\u{5A8}',
    '\u{5A9}',
    '\u{5AB}',
    '\u{5AC}',
    '\u{5AF}',
    '\u{5C4}',
    '\u{610}',
    '\u{611}',
    '\u{612}',
    '\u{613}',
    '\u{614}',
    '\u{615}',
    '\u{616}',
    '\u{617}',
    '\u{657}',
    '\u{658}',
    '\u{659}',
    '\u{65A}',
    '\u{65B}',
    '\u{65D}',
    '\u{65E}',
    '\u{6D6}',
    '\u{6D7}',
    '\u{6D8}',
    '\u{6D9}',
    '\u{6DA}',
    '\u{6DB}',
    '\u{6DC}',
    '\u{6DF}',
    '\u{6E0}',
    '\u{6E1}',
    '\u{6E2}',
    '\u{6E4}',
    '\u{6E7}',
    '\u{6E8}',
    '\u{6EB}',
    '\u{6EC}',
    '\u{730}',
    '\u{732}',
    '\u{733}',
    '\u{735}',
    '\u{736}',
    '\u{73A}',
    '\u{73D}',
    '\u{73F}',
    '\u{740}',
    '\u{741}',
    '\u{743}',
    '\u{745}',
    '\u{747}',
    '\u{749}',
    '\u{74A}',
    '\u{7EB}',
    '\u{7EC}',
    '\u{7ED}',
    '\u{7EE}',
    '\u{7EF}',
    '\u{7F0}',
    '\u{7F1}',
    '\u{7F3}',
    '\u{816}',
    '\u{817}',
    '\u{818}',
    '\u{819}',
    '\u{81B}',
    '\u{81C}',
    '\u{81D}',
    '\u{81E}',
    '\u{81F}',
    '\u{820}',
    '\u{821}',
    '\u{822}',
    '\u{823}',
    '\u{825}',
    '\u{826}',
    '\u{827}',
    '\u{829}',
    '\u{82A}',
    '\u{82B}',
    '\u{82C}',
    '\u{82D}',
    '\u{951}',
    '\u{953}',
    '\u{954}',
    '\u{F82}',
    '\u{F83}',
    '\u{F86}',
    '\u{F87}',
    '\u{135D}',
    '\u{135E}',
    '\u{135F}',
    '\u{17DD}',
    '\u{193A}',
    '\u{1A17}',
    '\u{1A75}',
    '\u{1A76}',
    '\u{1A77}',
    '\u{1A78}',
    '\u{1A79}',
    '\u{1A7A}',
    '\u{1A7B}',
    '\u{1A7C}',
    '\u{1B6B}',
    '\u{1B6D}',
    '\u{1B6E}',
    '\u{1B6F}',
    '\u{1B70}',
    '\u{1B71}',
    '\u{1B72}',
    '\u{1B73}',
    '\u{1CD0}',
    '\u{1CD1}',
    '\u{1CD2}',
    '\u{1CDA}',
    '\u{1CDB}',
    '\u{1CE0}',
    '\u{1DC0}',
    '\u{1DC1}',
    '\u{1DC3}',
    '\u{1DC4}',
    '\u{1DC5}',
    '\u{1DC6}',
    '\u{1DC7}',
    '\u{1DC8}',
    '\u{1DC9}',
    '\u{1DCB}',
    '\u{1DCC}',
    '\u{1DD1}',
    '\u{1DD2}',
    '\u{1DD3}',
    '\u{1DD4}',
    '\u{1DD5}',
    '\u{1DD6}',
    '\u{1DD7}',
    '\u{1DD8}',
    '\u{1DD9}',
    '\u{1DDA}',
    '\u{1DDB}',
    '\u{1DDC}',
    '\u{1DDD}',
    '\u{1DDE}',
    '\u{1DDF}',
    '\u{1DE0}',
    '\u{1DE1}',
    '\u{1DE2}',
    '\u{1DE3}',
    '\u{1DE4}',
    '\u{1DE5}',
    '\u{1DE6}',
    '\u{1DFE}',
    '\u{20D0}',
    '\u{20D1}',
    '\u{20D4}',
    '\u{20D5}',
    '\u{20D6}',
    '\u{20D7}',
    '\u{20DB}',
    '\u{20DC}',
    '\u{20E1}',
    '\u{20E7}',
    '\u{20E9}',
    '\u{20F0}',
    '\u{2CEF}',
    '\u{2CF0}',
    '\u{2CF1}',
    '\u{2DE0}',
    '\u{2DE1}',
    '\u{2DE2}',
    '\u{2DE3}',
    '\u{2DE4}',
    '\u{2DE5}',
    '\u{2DE6}',
    '\u{2DE7}',
    '\u{2DE8}',
    '\u{2DE9}',
    '\u{2DEA}',
    '\u{2DEB}',
    '\u{2DEC}',
    '\u{2DED}',
    '\u{2DEE}',
    '\u{2DEF}',
    '\u{2DF0}',
    '\u{2DF1}',
    '\u{2DF2}',
    '\u{2DF3}',
    '\u{2DF4}',
    '\u{2DF5}',
    '\u{2DF6}',
    '\u{2DF7}',
    '\u{2DF8}',
    '\u{2DF9}',
    '\u{2DFA}',
    '\u{2DFB}',
    '\u{2DFC}',
    '\u{2DFD}',
    '\u{2DFE}',
    '\u{2DFF}',
    '\u{A66F}',
    '\u{A67C}',
    '\u{A67D}',
    '\u{A6F0}',
    '\u{A6F1}',
    '\u{A8E0}',
    '\u{A8E1}',
    '\u{A8E2}',
    '\u{A8E3}',
    '\u{A8E4}',
    '\u{A8E5}',
    '\u{A8E6}',
    '\u{A8E7}',
    '\u{A8E8}',
    '\u{A8E9}',
    '\u{A8EA}',
    '\u{A8EB}',
    '\u{A8EC}',
    '\u{A8ED}',
    '\u{A8EE}',
    '\u{A8EF}',
    '\u{A8F0}',
    '\u{A8F1}',
    '\u{AAB0}',
    '\u{AAB2}',
    '\u{AAB3}',
    '\u{AAB7}',
    '\u{AAB8}',
    '\u{AABE}',
    '\u{AABF}',
    '\u{AAC1}',
    '\u{FE20}',
    '\u{FE21}',
    '\u{FE22}',
    '\u{FE23}',
    '\u{FE24}',
    '\u{FE25}',
    '\u{FE26}',
    '\u{10A0F}',
    '\u{10A38}',
    '\u{1D185}',
    '\u{1D186}',
    '\u{1D187}',
    '\u{1D188}',
    '\u{1D189}',
    '\u{1D1AA}',
    '\u{1D1AB}',
    '\u{1D1AC}',
    '\u{1D1AD}',
    '\u{1D242}',
    '\u{1D243}',
    '\u{1D244}',
];

/// Default frame cap for a protocol. Sixel and iTerm2 resend the whole
/// picture every frame and tmux drains them slowly, so they get the lowest
/// caps; Kitty frames are compressed. Half blocks are ordinary cells.
/// Take every Kitty transmit out of the frame's cells, in screen order, so
/// it can be written to the terminal ahead of them. A cell keeps only its
/// placeholder, which reads the same on the next frame: the transmit costs
/// no second update to take it away again.
#[cfg(feature = "images")]
pub(crate) fn take_kitty_transmits(buf: &mut ratatui::buffer::Buffer) -> String {
    let mut transmits = String::new();
    for cell in buf.content.iter_mut() {
        let symbol = cell.symbol();
        let Some(at) = symbol.find(KITTY_PLACEHOLDER) else {
            continue;
        };
        if at == 0 {
            continue;
        }
        transmits.push_str(&symbol[..at]);
        let rest = symbol[at..].to_string();
        cell.set_symbol(&rest);
    }
    transmits
}

#[cfg(feature = "images")]
pub(crate) fn default_max_fps(
    protocol: ratatui_image::picker::ProtocolType,
    in_tmux: bool,
) -> Option<f32> {
    use ratatui_image::picker::ProtocolType;
    match protocol {
        ProtocolType::Halfblocks => None,
        ProtocolType::Kitty => Some(30.0),
        ProtocolType::Sixel | ProtocolType::Iterm2 if in_tmux => Some(5.0),
        ProtocolType::Sixel | ProtocolType::Iterm2 => Some(15.0),
    }
}

#[cfg(feature = "images")]
mod widget {
    use std::cell::{Cell, RefCell};

    use image::{DynamicImage, RgbaImage};
    use ratatui::buffer::{Buffer, CellDiffOption};
    use ratatui::layout::Rect;
    use ratatui::widgets::StatefulWidget;
    use ratatui::widgets::Widget as _;
    use ratatui_image::picker::{Picker, ProtocolType};
    use ratatui_image::protocol::kitty::Kitty;
    use ratatui_image::protocol::sixel::Sixel;
    use ratatui_image::protocol::{Protocol, StatefulProtocol};
    use ratatui_image::{Resize, StatefulImage};

    use crate::widget::context::AppContext;
    use crate::widget::{Widget, WidgetId};

    /// A picture drawn with real pixels where the terminal supports it
    /// (Kitty, Sixel, iTerm2) and half blocks everywhere else.
    ///
    /// The image is scaled to fill the widget's area, keeping its aspect
    /// ratio. Size the widget with TCSS (`Image { width: 40; height: 10; }`).
    /// To make a crisp picture, size the pixel buffer from
    /// [`AppContext::cell_pixel_size`].
    ///
    /// The encoded image is cached until the pixels or the area change, so a
    /// still picture costs nothing per frame. Every [`Image::set_rgba`]
    /// re-encodes and resends the whole picture.
    ///
    /// Pixel pictures don't mix with text drawn on top (Sixel and iTerm2 hide
    /// it, Kitty blanks the rest of the row), so while a toast, the floating
    /// overlay (command palette, menus) or a modal screen is showing, they
    /// draw as half blocks and return to pixels after.
    pub struct Image {
        pixels: std::rc::Rc<RefCell<RgbaImage>>,
        state: RefCell<Option<StatefulProtocol>>,
        /// Half-block stand-in, used while something is drawn on top.
        covered_state: RefCell<Option<StatefulProtocol>>,
        stale: Cell<bool>,
        own_id: Cell<Option<WidgetId>>,
        /// Kitty image id, fixed for this picture's life: sending a new frame
        /// under the same id replaces the old one in the terminal instead of
        /// piling up frames until Kitty's storage quota evicts them.
        kitty_id: u32,
        /// Frame cap: `None` until set means the protocol's default; see
        /// [`Image::set_max_fps`].
        max_fps: Cell<Option<Option<f32>>>,
        last_encode: Cell<Option<std::time::Instant>>,
        /// Kitty picture at its own pixel size, and the area it was laid out
        /// for. Kitty scales it to the cells named by c= and r=.
        kitty: RefCell<Option<(Rect, Protocol)>>,
        /// Area the Sixel picture was cropped for (rows given up at the
        /// bottom of the screen depend on it).
        state_area: Cell<Option<Rect>>,
        /// Sixel picture, encoded from a canvas cut to whole 6-pixel bands
        /// (see [`Image::sixel_canvas`]).
        sixel: RefCell<Option<Protocol>>,
        /// Cell size in pixels the cached encodings were made for.
        cell_used: Cell<Option<(u16, u16)>>,
        /// Every pixel fully opaque: a new Sixel frame then hides the old one.
        opaque: Cell<bool>,
        /// Cells the last Sixel frame covered.
        last_sixel_area: Cell<Option<Rect>>,
        /// What the last render drew, for [`Image::mend`].
        drawn: RefCell<Drawn>,
        /// Hash of the last Sixel/iTerm2 escape sent, and the parity that
        /// flips when it changes.
        last_escape: Cell<(u64, bool)>,
    }

    /// What the last render put in the buffer.
    #[derive(Debug, Clone, Default)]
    enum Drawn {
        /// Nothing yet, half blocks, or the half-block stand-in.
        #[default]
        Cells,
        /// Kitty placeholders over `grid`, with the first cell's prefix (the
        /// transmit, when this frame sent one) kept for relocation.
        Kitty {
            grid: Rect,
            prefix: String,
            /// Background of each grid cell as the picture left it, row by
            /// row: text that keeps it set no background of its own.
            under: Vec<ratatui::style::Color>,
        },
        /// Sixel or iTerm2: one escape in the first cell of `grid`, the rest
        /// Skip. `parity` flips whenever the escape changes, so text cells can
        /// be made to differ and be sent again after the new picture.
        Escape {
            grid: Rect,
            escape: String,
            parity: bool,
            /// The grid's cells as the picture left them, row by row.
            cells: Vec<(String, ratatui::style::Style)>,
            /// Sixel outside tmux: send the cells Konsole blanks around the
            /// picture again after each new frame.
            neighbours: bool,
        },
    }

    fn is_opaque(img: &RgbaImage) -> bool {
        img.pixels().all(|p| p.0[3] == u8::MAX)
    }

    /// A Kitty image id that no other picture in this process uses, and that
    /// is unlikely to clash with another program's in the same terminal.
    fn next_kitty_id() -> u32 {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let seed = std::process::id().wrapping_mul(2_654_435_761);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        // Never 0: Kitty treats id 0 as "no id".
        (seed ^ n.wrapping_mul(0x9E37_79B9)).max(1)
    }

    fn to_rgba(width: u32, height: u32, rgba: Vec<u8>) -> RgbaImage {
        let expected = width as usize * height as usize * 4;
        assert_eq!(
            rgba.len(),
            expected,
            "Image: {width}x{height} pixels need {expected} RGBA bytes, got {}",
            rgba.len()
        );
        RgbaImage::from_raw(width, height, rgba).expect("length checked above")
    }

    impl Image {
        /// Build from raw RGBA bytes, row by row, 4 bytes per pixel.
        ///
        /// # Panics
        /// If `rgba.len() != width * height * 4`.
        pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Self {
            let image = Self {
                opaque: Cell::new(false),
                last_sixel_area: Cell::new(None),
                drawn: RefCell::new(Drawn::Cells),
                last_escape: Cell::new((0, false)),
                pixels: std::rc::Rc::new(RefCell::new(to_rgba(width, height, rgba))),
                state: RefCell::new(None),
                covered_state: RefCell::new(None),
                stale: Cell::new(true),
                own_id: Cell::new(None),
                kitty_id: next_kitty_id(),
                max_fps: Cell::new(None),
                last_encode: Cell::new(None),
                kitty: RefCell::new(None),
                state_area: Cell::new(None),
                sixel: RefCell::new(None),
                cell_used: Cell::new(None),
            };
            image.opaque.set(is_opaque(&image.pixels.borrow()));
            image
        }

        /// Replace the picture. Callable from handlers (`&self`); it is
        /// re-encoded on the next render.
        ///
        /// # Panics
        /// If `rgba.len() != width * height * 4`.
        pub fn set_rgba(&self, width: u32, height: u32, rgba: Vec<u8>) {
            let pixels = to_rgba(width, height, rgba);
            self.opaque.set(is_opaque(&pixels));
            *self.pixels.borrow_mut() = pixels;
            self.stale.set(true);
        }

        /// Limit how often a new picture is sent to the terminal. Frames set
        /// faster than this are held, and only the newest goes out. `None`
        /// sends every frame. The default depends on the protocol: 15 fps for
        /// Sixel and iTerm2 (5 inside tmux, which drains them slowly), 30 for
        /// Kitty, no limit for half blocks.
        pub fn set_max_fps(&self, fps: Option<f32>) {
            self.max_fps.set(Some(fps));
        }

        /// Builder form of [`Image::set_max_fps`].
        pub fn with_max_fps(self, fps: Option<f32>) -> Self {
            self.set_max_fps(fps);
            self
        }

        /// The Sixel frame's pixels: scaled to fit the whole area (so giving
        /// up rows at the bottom of the screen crops instead of narrowing),
        /// then cut to the rows allowed. Returns the canvas and its size in
        /// cells. Sixel's 6-pixel bands can spill a few pixels into the row
        /// below; those cells are sent again after the picture (see
        /// `mend_escape`).
        fn sixel_canvas(
            &self,
            img: DynamicImage,
            font: ratatui_image::FontSize,
            area: Rect,
            rows: u16,
        ) -> Option<(DynamicImage, ratatui::layout::Size)> {
            let (fw, fh) = (u32::from(font.width.max(1)), u32::from(font.height.max(1)));
            let fit = Resize::Scale(None).size_for(&img, font, area.as_size());
            let (cols, fit_rows) = (fit.width.min(area.width), fit.height.min(area.height));
            let width = u32::from(cols) * fw;
            let full = u32::from(fit_rows) * fh;
            let height = full.min(u32::from(rows) * fh);
            if width == 0 || height == 0 {
                return None;
            }
            let canvas = img
                .resize_exact(width, full, image::imageops::FilterType::Triangle)
                .crop_imm(0, 0, width, height);
            let cells = ratatui::layout::Size::new(cols, height.div_ceil(fh) as u16);
            Some((canvas, cells))
        }

        /// Kitty: send the picture at its own pixel size and let the terminal
        /// scale it onto the placeholder grid. ratatui-image's stateful path
        /// upscales to the area first, which for an animation is many times
        /// the bytes for the same result.
        fn render_kitty(
            &self,
            ctx: &AppContext,
            picker: &Picker,
            area: Rect,
            buf: &mut Buffer,
            stale: bool,
            too_soon: bool,
        ) {
            let mut kitty = self.kitty.borrow_mut();
            let rebuild = match kitty.as_ref() {
                None => true,
                Some((laid_out, _)) => *laid_out != area || (stale && !too_soon),
            };
            if rebuild {
                let img = DynamicImage::ImageRgba8(self.pixels.borrow().clone());
                let fit = Resize::Scale(None).size_for(&img, picker.font_size(), area.as_size());
                let size = ratatui::layout::Size::new(
                    fit.width.min(area.width),
                    fit.height.min(area.height),
                );
                // Always zlib: every Kitty that speaks Unicode placeholders
                // accepts o=z.
                match Kitty::new(img, size, self.kitty_id, picker.tmux_detected(), true) {
                    Ok(k) => *kitty = Some((area, Protocol::Kitty(k))),
                    Err(_) => return,
                }
                self.last_encode.set(Some(std::time::Instant::now()));
            } else if stale {
                self.stale.set(true);
            }
            if let Some((_, proto)) = kitty.as_ref() {
                ratatui_image::Image::new(proto).render(area, buf);
                let size = proto.size();
                extend_kitty_rows(buf, area, size.width, size.height, self.kitty_id);
                add_kitty_placement_size(buf, area, size.width, size.height);
                let prefix = buf
                    .cell((area.x, area.y))
                    .map(|c| {
                        let s = c.symbol();
                        s[..s.find(super::KITTY_PLACEHOLDER).unwrap_or(0)].to_string()
                    })
                    .unwrap_or_default();
                let grid = Rect::new(area.x, area.y, size.width, size.height);
                let under = grid
                    .rows()
                    .flat_map(|row| row.columns())
                    .map(|p| {
                        buf.cell((p.x, p.y))
                            .map(|c| c.bg)
                            .unwrap_or(ratatui::style::Color::Reset)
                    })
                    .collect();
                *self.drawn.borrow_mut() = Drawn::Kitty {
                    grid,
                    prefix,
                    under,
                };
                if let Some(record) = self.frame_record() {
                    ctx.frame_images.borrow_mut().push(record);
                }
            }
        }

        /// Repair the picture after drawing text over it, so the text can sit
        /// on the picture. Call it from the same `render`, after the text:
        ///
        /// ```ignore
        /// image.render(ctx, sky, buf);
        /// buf.set_string(sky.x + 2, sky.y + 1, "21°", style);
        /// image.mend(ctx, sky, buf);
        /// ```
        ///
        /// A cell with text can't show pixels too, so with Kitty each text
        /// cell is a hole in the picture. `mend` gives it the average colour
        /// of the pixels it covers (unless the text set its own background),
        /// restarts the placeholder run after it in full form so the rest of
        /// the row keeps drawing, and moves the image transmit if the text
        /// covered the picture's first cell. With half blocks the text
        /// already sits on the picture's colours and nothing changes.
        pub fn mend(&self, _ctx: &AppContext, _area: Rect, buf: &mut Buffer) {
            if let Some(record) = self.frame_record() {
                record.apply(buf);
            }
        }

        /// What this frame drew, if it needs mending after text.
        fn frame_record(&self) -> Option<FrameImage> {
            match &*self.drawn.borrow() {
                Drawn::Kitty {
                    grid,
                    prefix,
                    under,
                } => Some(FrameImage::Kitty {
                    grid: *grid,
                    prefix: prefix.clone(),
                    under: under.clone(),
                    kitty_id: self.kitty_id,
                    pixels: self.pixels.clone(),
                }),
                Drawn::Escape {
                    grid,
                    escape,
                    parity,
                    cells,
                    neighbours,
                } => Some(FrameImage::Escape {
                    grid: *grid,
                    escape: escape.clone(),
                    parity: *parity,
                    cells: cells.clone(),
                    neighbours: *neighbours,
                    pixels: self.pixels.clone(),
                }),
                Drawn::Cells => None,
            }
        }

        /// Note what a Sixel/iTerm2 frame drew and register it for mending.
        fn record_escape_frame(
            &self,
            ctx: &AppContext,
            grid: Rect,
            buf: &Buffer,
            neighbours: bool,
        ) {
            let area = grid;
            let escape = buf
                .cell((area.x, area.y))
                .map(|c| c.symbol().to_string())
                .unwrap_or_default();
            let hash = {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                escape.hash(&mut h);
                h.finish()
            };
            let (last, mut parity) = self.last_escape.get();
            if hash != last {
                parity = !parity;
            }
            self.last_escape.set((hash, parity));
            // Snapshot the cells as the picture left them, so text drawn
            // later can be told from what was there before (a panel
            // background painted under the picture, say).
            let cells = (grid.top()..grid.bottom())
                .flat_map(|y| (grid.left()..grid.right()).map(move |x| (x, y)))
                .map(|p| {
                    buf.cell(p)
                        .map(|c| (c.symbol().to_string(), c.style()))
                        .unwrap_or_default()
                })
                .collect();
            *self.drawn.borrow_mut() = Drawn::Escape {
                grid,
                escape,
                parity,
                cells,
                neighbours,
            };
            if let Some(record) = self.frame_record() {
                ctx.frame_images.borrow_mut().push(record);
            }
        }

        /// Current picture size in pixels.
        pub fn dimensions(&self) -> (u32, u32) {
            self.pixels.borrow().dimensions()
        }
    }

    impl Widget for Image {
        fn widget_type_name(&self) -> &'static str {
            "Image"
        }

        fn on_mount(&self, id: WidgetId) {
            self.own_id.set(Some(id));
        }

        fn render(&self, ctx: &AppContext, area: Rect, buf: &mut Buffer) {
            *self.drawn.borrow_mut() = Drawn::Cells;
            if area.width == 0 || area.height == 0 {
                return;
            }
            let stale = self.stale.replace(false);
            if stale {
                *self.covered_state.borrow_mut() = None;
            }
            // A font change alters the cell size: every encoding was laid out
            // for the old cells and must be rebuilt.
            let cell = ctx
                .image_picker
                .as_ref()
                .map(|p| {
                    let f = p.font_size();
                    (f.width, f.height)
                })
                .or(ctx.cell_pixel_size())
                .unwrap_or((10, 20));
            if self
                .cell_used
                .replace(Some(cell))
                .is_some_and(|old| old != cell)
            {
                *self.state.borrow_mut() = None;
                *self.kitty.borrow_mut() = None;
                *self.sixel.borrow_mut() = None;
                *self.covered_state.borrow_mut() = None;
                self.state_area.set(None);
            }
            // Sixel and iTerm2 mark covered cells Skip, so a picture would
            // paint over a toast, menu or modal: half blocks while something
            // is on top. Kitty placeholders are text cells, so whatever is
            // drawn on top simply replaces them, and the runs it breaks are
            // mended after the frame (`mend_kitty`): Kitty keeps its pixels.
            let protocol = ctx.image_protocol();
            let skip_cells = !matches!(
                protocol,
                crate::image::ImageProtocol::Halfblocks | crate::image::ImageProtocol::Kitty
            );
            if skip_cells && something_on_top(self.own_id.get(), ctx) {
                let mut covered = self.covered_state.borrow_mut();
                let proto = covered.get_or_insert_with(|| {
                    // Use the real cell size so the half-block picture has the
                    // same shape, and so the same footprint, as the pixel one.
                    let cell = ctx.cell_pixel_size().unwrap_or((10, 20));
                    #[allow(deprecated)] // only way to give a picker a cell size
                    let mut picker = Picker::from_fontsize(cell.into());
                    picker.set_protocol_type(ProtocolType::Halfblocks);
                    let img = DynamicImage::ImageRgba8(self.pixels.borrow().clone());
                    picker.new_resize_protocol(img)
                });
                // Reset the whole area first: wherever the half-block picture
                // doesn't reach, the last pixel frame would otherwise stay.
                for y in area.top()..area.bottom() {
                    for x in area.left()..area.right() {
                        if let Some(cell) = buf.cell_mut((x, y)) {
                            cell.reset();
                        }
                    }
                }
                StatefulImage::default()
                    .resize(Resize::Scale(None))
                    .render(area, buf, proto);
                return;
            }
            let mut state = self.state.borrow_mut();
            let fallback;
            let picker = match ctx.image_picker.as_ref() {
                Some(p) => p,
                None => {
                    fallback = Picker::halfblocks();
                    &fallback
                }
            };
            // A new picture waits until the frame cap allows it; the newest
            // pixels are kept, and stay pending (stale) until then.
            let cap = self.max_fps.get().unwrap_or_else(|| {
                super::default_max_fps(picker.protocol_type(), picker.tmux_detected())
            });
            let too_soon = match (cap, self.last_encode.get()) {
                (Some(fps), Some(last)) if fps > 0.0 => last.elapsed().as_secs_f32() < 1.0 / fps,
                _ => false,
            };
            if picker.protocol_type() == ProtocolType::Kitty {
                drop(state);
                self.render_kitty(ctx, picker, area, buf, stale, too_soon);
                return;
            }
            // Sixel: band-aligned rows, off the last screen row, or the
            // terminal scrolls (see sixel_rows).
            let font = picker.font_size();
            let is_sixel = picker.protocol_type() == ProtocolType::Sixel;
            let rows = if is_sixel {
                super::sixel_rows(area.height, font.height, area.y, ctx.terminal_size.1)
            } else {
                area.height
            };
            let relayout = is_sixel && self.state_area.get() != Some(area);
            let missing = if is_sixel {
                self.sixel.borrow().is_none()
            } else {
                state.is_none()
            };
            if missing || (stale && !too_soon) || relayout {
                let img = DynamicImage::ImageRgba8(self.pixels.borrow().clone());
                if is_sixel {
                    *self.sixel.borrow_mut() = self
                        .sixel_canvas(img, font, area, rows)
                        .and_then(|(canvas, size)| {
                            Sixel::new(canvas, size, picker.tmux_detected()).ok()
                        })
                        .map(Protocol::Sixel);
                } else {
                    *state = Some(picker.new_resize_protocol(img));
                }
                self.state_area.set(Some(area));
                self.last_encode.set(Some(std::time::Instant::now()));
            } else if stale {
                self.stale.set(true);
            }
            for y in area.y + rows..area.bottom() {
                for x in area.left()..area.right() {
                    if let Some(cell) = buf.cell_mut((x, y)) {
                        cell.reset();
                    }
                }
            }
            let area = Rect {
                height: rows,
                ..area
            };
            if area.height == 0 {
                return;
            }
            // The picture's own cells, for the escape-frame record below.
            let mut grid = area;
            if is_sixel {
                if let Some(proto) = self.sixel.borrow().as_ref() {
                    ratatui_image::Image::new(proto).render(area, buf);
                    let size = proto.size();
                    grid = Rect::new(
                        area.x,
                        area.y,
                        size.width.min(area.width),
                        size.height.min(area.height),
                    );
                }
            } else if let Some(proto) = state.as_mut() {
                StatefulImage::default()
                    .resize(Resize::Scale(None))
                    .render(area, buf, proto);
                let size = proto.size_for(Resize::Scale(None), area.as_size());
                grid = Rect::new(
                    area.x,
                    area.y,
                    size.width.min(area.width),
                    size.height.min(area.height),
                );
            }
            if is_sixel {
                // ratatui-image erases the cells before every Sixel frame, and
                // Konsole can paint the erased state: a black flash. An opaque
                // picture on the same cells as the last frame overdraws every
                // pixel, so the erase only adds the flash. (In tmux the erase
                // sits inside the passthrough envelope; leave it alone.)
                let repeat = self.last_sixel_area.replace(Some(area)) == Some(area);
                if repeat && self.opaque.get() && !picker.tmux_detected() {
                    drop_sixel_erase(buf, area);
                }
            } else {
                self.last_sixel_area.set(None);
            }
            if matches!(
                picker.protocol_type(),
                ProtocolType::Sixel | ProtocolType::Iterm2
            ) {
                self.record_escape_frame(ctx, grid, buf, is_sixel && !picker.tmux_detected());
            }
        }
    }

    /// Remove the cell-erasing prefix in front of a Sixel frame's DCS.
    fn drop_sixel_erase(buf: &mut Buffer, area: Rect) {
        let Some(cell) = buf.cell_mut((area.x, area.y)) else {
            return;
        };
        let symbol = cell.symbol();
        if let Some(start) = symbol.find("\x1bP") {
            if start > 0 {
                let rest = symbol[start..].to_string();
                cell.set_symbol(&rest);
            }
        }
    }

    /// A Kitty picture drawn this frame, kept so text drawn over it can be
    /// repaired after the whole frame (see [`Image::mend`]).
    #[derive(Clone)]
    pub(crate) enum FrameImage {
        Kitty {
            grid: Rect,
            prefix: String,
            under: Vec<ratatui::style::Color>,
            kitty_id: u32,
            pixels: std::rc::Rc<RefCell<RgbaImage>>,
        },
        Escape {
            grid: Rect,
            escape: String,
            parity: bool,
            cells: Vec<(String, ratatui::style::Style)>,
            neighbours: bool,
            pixels: std::rc::Rc<RefCell<RgbaImage>>,
        },
    }

    impl FrameImage {
        /// Repair text drawn over this picture. Safe to apply more than once.
        pub(crate) fn apply(&self, buf: &mut Buffer) {
            match self {
                FrameImage::Kitty {
                    grid,
                    prefix,
                    under,
                    kitty_id,
                    pixels,
                } => mend_kitty(buf, *grid, prefix, under, *kitty_id, &pixels.borrow()),
                FrameImage::Escape {
                    grid,
                    escape,
                    parity,
                    cells,
                    neighbours,
                    pixels,
                } => {
                    mend_escape(buf, *grid, escape, *parity, cells, &pixels.borrow());
                    if *neighbours && *parity {
                        resend_sixel_neighbours(buf, *grid);
                    }
                }
            }
        }
    }

    /// Sixel/iTerm2: cells under the picture are Skip, so text written there
    /// never reaches the terminal, and each new picture frame paints over
    /// text. Send text cells (after the picture: cells go out top-left
    /// first), give them a backdrop, nudge them when the picture changed so
    /// they're sent again, and keep the escape if text took its cell.
    fn mend_escape(
        buf: &mut Buffer,
        grid: Rect,
        escape: &str,
        parity: bool,
        before: &[(String, ratatui::style::Style)],
        pixels: &RgbaImage,
    ) {
        use ratatui::style::Color;
        let nudge = |c: Color| match c {
            Color::Rgb(r, g, b) if parity => Color::Rgb(r, g, b ^ 1),
            other => other,
        };
        let full = grid;
        let grid = grid.intersection(buf.area);
        for y in grid.top()..grid.bottom() {
            for x in grid.left()..grid.right() {
                let backdrop = average_colour(pixels, grid, x - grid.x, y - grid.y);
                let Some(cell) = buf.cell_mut((x, y)) else {
                    continue;
                };
                if (x, y) == (grid.x, grid.y) {
                    if escape.is_empty() || cell.symbol().contains(escape) {
                        continue;
                    }
                    // Text took the escape's cell: draw the picture from here
                    // with the cursor saved, then the text in its place.
                    let text = cell.symbol().to_string();
                    cell.set_symbol(&format!("\x1b7{escape}\x1b8{text}"));
                } else {
                    // Text is whatever changed since the picture was drawn.
                    // Comparing with "empty" instead mistook a painted panel
                    // background for text, sent every picture cell as a
                    // blank and wiped the picture (0.6.8).
                    let index =
                        usize::from(y - full.y) * usize::from(full.width) + usize::from(x - full.x);
                    let unchanged = before
                        .get(index)
                        .is_some_and(|(sym, style)| cell.symbol() == sym && cell.style() == *style);
                    let is_text = cell.diff_option == CellDiffOption::Skip && !unchanged;
                    if !is_text {
                        continue;
                    }
                    cell.set_diff_option(CellDiffOption::None);
                }
                // The text set its own background only if it differs from
                // what was under the picture (a painted panel or screen).
                let index =
                    usize::from(y - full.y) * usize::from(full.width) + usize::from(x - full.x);
                let under = before.get(index).and_then(|(_, style)| style.bg);
                let bg = if cell.bg == Color::Reset || Some(cell.bg) == under {
                    backdrop
                } else {
                    cell.bg
                };
                cell.set_bg(nudge(bg));
            }
        }
    }

    /// Konsole blanks the cells a Sixel picture touches to black, plus one
    /// column to its right, and the picture's last 6-pixel band can spill
    /// into the row below. Those neighbour cells already hold what belongs
    /// there; change them by one blue (or, failing that, foreground) level,
    /// or hide a blank in the terminal's own colours, so ratatui sends them
    /// again, after the picture. Called on frames where the
    /// parity is set; the next new frame clears it, so they change again.
    fn resend_sixel_neighbours(buf: &mut Buffer, grid: Rect) {
        use ratatui::style::Color;
        let nudge = |c: Color| match c {
            Color::Rgb(r, g, b) => Some(Color::Rgb(r, g, b ^ 1)),
            _ => None,
        };
        let right = (grid.top()..=grid.bottom()).map(|y| (grid.right(), y));
        let below = (grid.left()..grid.right()).map(|x| (x, grid.bottom()));
        for pos in right.chain(below) {
            let Some(cell) = buf.cell_mut(pos) else {
                continue;
            };
            if cell.diff_option == CellDiffOption::Skip {
                continue; // another picture's cell
            }
            if let Some(bg) = nudge(cell.bg) {
                cell.set_bg(bg);
            } else if let Some(fg) = nudge(cell.fg) {
                cell.set_fg(fg);
            } else if cell.symbol() == " " {
                // In the terminal's own colours there is no level to nudge;
                // a hidden blank looks the same and still differs.
                cell.modifier.insert(ratatui::style::Modifier::HIDDEN);
            }
        }
    }

    /// ratatui-image draws at most 297 columns, the length of Kitty's
    /// diacritic table. Past that, a bare placeholder carries on the row: it
    /// takes its row and image from the cell to its left, one column on.
    fn extend_kitty_rows(buf: &mut Buffer, area: Rect, width: u16, height: u16, kitty_id: u32) {
        let first = super::KITTY_DIACRITICS.len() as u16;
        let [_, r, g, b] = kitty_id.to_be_bytes();
        let id_fg = ratatui::style::Color::Rgb(r, g, b);
        let mut bare = [0u8; 4];
        let bare = super::KITTY_PLACEHOLDER.encode_utf8(&mut bare);
        for y in area.top()..area.top() + height.min(area.height) {
            for x in first..width.min(area.width) {
                if let Some(cell) = buf.cell_mut((area.x + x, y)) {
                    cell.set_symbol(bare)
                        .set_fg(id_fg)
                        .set_diff_option(CellDiffOption::ForcedWidth(std::num::NonZeroU16::MIN));
                }
            }
        }
    }

    /// Kitty: fill text cells with the colour under them, restart the
    /// placeholder run after each break, and move the transmit if text
    /// covered it.
    fn mend_kitty(
        buf: &mut Buffer,
        grid0: Rect,
        prefix: &str,
        under: &[ratatui::style::Color],
        kitty_id: u32,
        pixels: &RgbaImage,
    ) {
        {
            let ph = super::KITTY_PLACEHOLDER;
            let marks = &super::KITTY_DIACRITICS;
            let grid = grid0.intersection(buf.area);
            let [id_extra, r, g, b] = kitty_id.to_be_bytes();
            let id_fg = ratatui::style::Color::Rgb(r, g, b);
            // The transmit must reach the terminal once per frame it was
            // made: if text took its cell and no other cell carries it yet,
            // it moves to the first placeholder left.
            let carried = |buf: &Buffer| {
                (grid.top()..grid.bottom()).any(|y| {
                    (grid.left()..grid.right()).any(|x| {
                        buf.cell((x, y)).is_some_and(|c| {
                            c.symbol().starts_with(prefix) && c.symbol().contains(ph)
                        })
                    })
                })
            };
            let mut transmit = (!prefix.is_empty() && !carried(buf)).then(|| prefix.to_string());
            for y in grid.top()..grid.bottom() {
                let row = usize::from(y - grid0.y);
                let mut in_run = false;
                // Past the diacritic table a broken run can't restart: the
                // rest of the row shows the picture's colour instead.
                let mut unencodable = false;
                for x in grid.left()..grid.right() {
                    let col = usize::from(x - grid0.x);
                    let Some(cell) = buf.cell_mut((x, y)) else {
                        continue;
                    };
                    let placeholder = cell.symbol().contains(ph);
                    if placeholder && (unencodable || (!in_run && col >= marks.len())) {
                        unencodable = true;
                        cell.set_symbol(" ").set_bg(average_colour(
                            pixels,
                            grid0,
                            x - grid0.x,
                            y - grid0.y,
                        ));
                        continue;
                    }
                    if !placeholder {
                        let was = under.get(row * usize::from(grid0.width) + col).copied();
                        if cell.bg == ratatui::style::Color::Reset || Some(cell.bg) == was {
                            cell.set_bg(average_colour(pixels, grid0, x - grid0.x, y - grid0.y));
                        }
                        in_run = false;
                        continue;
                    }
                    if (!in_run && col > 0) || transmit.is_some() {
                        if let (Some(&rm), Some(&cm), Some(&im)) = (
                            marks.get(row),
                            marks.get(col),
                            marks.get(usize::from(id_extra)),
                        ) {
                            // Keep anything the cell already carries before its
                            // placeholder (a transmit moved here earlier).
                            let carried_here = {
                                let sym = cell.symbol();
                                sym[..sym.find(ph).unwrap_or(0)].to_string()
                            };
                            let mut symbol = transmit.take().unwrap_or(carried_here);
                            symbol.push(ph);
                            symbol.extend([rm, cm, im]);
                            cell.set_symbol(&symbol).set_fg(id_fg);
                        }
                    }
                    in_run = true;
                }
            }
        }
    }

    /// Mean colour of the pixels under cell (`col`, `row`) of a picture
    /// shown over `grid`.
    fn average_colour(px: &RgbaImage, grid: Rect, col: u16, row: u16) -> ratatui::style::Color {
        let (w, h) = px.dimensions();
        let span = |i: u16, cells: u16, len: u32| {
            let cells = u32::from(cells.max(1));
            let start = (u32::from(i) * len / cells).min(len.saturating_sub(1));
            let end = (u32::from(i + 1) * len / cells).clamp(start + 1, len.max(1));
            start..end
        };
        let (xs, ys) = (span(col, grid.width, w), span(row, grid.height, h));
        let (mut sum, mut n) = ([0u64; 3], 0u64);
        for y in ys {
            for x in xs.clone() {
                let p = px.get_pixel(x, y).0;
                for c in 0..3 {
                    sum[c] += u64::from(p[c]);
                }
                n += 1;
            }
        }
        let n = n.max(1);
        ratatui::style::Color::Rgb((sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8)
    }

    /// ratatui-image 11 transmits Kitty pictures for Unicode placeholders
    /// without `c=` and `r=`, and Kitty then squeezes the picture into one
    /// row. Name the placeholder grid's size in the transmit header.
    fn add_kitty_placement_size(buf: &mut Buffer, area: Rect, cols: u16, rows: u16) {
        const HEADER: &str = "a=T,U=1,";
        let Some(cell) = buf.cell_mut((area.x, area.y)) else {
            return;
        };
        let symbol = cell.symbol();
        if symbol.contains(HEADER) && !symbol.contains(",c=") {
            let patched = symbol.replacen(HEADER, &format!("{HEADER}c={cols},r={rows},"), 1);
            cell.set_symbol(&patched);
        }
    }

    /// True while anything may be drawn over this widget: a toast, the
    /// floating overlay, or a screen stacked above the one it lives on.
    fn something_on_top(id: Option<WidgetId>, ctx: &AppContext) -> bool {
        if ctx.active_overlay.borrow().is_some() || !ctx.toast_entries.borrow().is_empty() {
            return true;
        }
        let Some(mut node) = id else {
            return false;
        };
        while let Some(Some(parent)) = ctx.parent.get(node).copied() {
            node = parent;
        }
        ctx.screen_stack.last() != Some(&node)
    }
}

#[cfg(all(test, feature = "images"))]
mod widget_tests {
    use super::*;
    use crate::widget::context::AppContext;
    use crate::widget::Widget;
    use ratatui::buffer::{Buffer, CellDiffOption};
    use ratatui::layout::Rect;
    use ratatui_image::picker::{Picker, ProtocolType};

    fn ctx_with(protocol: ProtocolType) -> AppContext {
        let mut ctx = AppContext::new();
        let mut picker = Picker::halfblocks();
        picker.set_protocol_type(protocol);
        ctx.image_picker = Some(picker);
        ctx
    }

    fn checker() -> Image {
        let px: Vec<u8> = (0..16)
            .flat_map(|i| {
                if i % 2 == 0 {
                    [255, 255, 255, 255]
                } else {
                    [0, 0, 0, 255]
                }
            })
            .collect();
        Image::from_rgba(4, 4, px)
    }

    #[test]
    fn sixel_marks_covered_cells_skip() {
        let ctx = ctx_with(ProtocolType::Sixel);
        let area = Rect::new(0, 0, 4, 2);
        let mut buf = Buffer::empty(area);
        checker().render(&ctx, area, &mut buf);
        assert!(buf.cell((0, 0)).unwrap().symbol().contains("\x1bP"));
        let skipped = (0..2)
            .flat_map(|y| (0..4).map(move |x| (x, y)))
            .filter(|&p| p != (0, 0))
            .filter(|&p| buf.cell(p).unwrap().diff_option == CellDiffOption::Skip)
            .count();
        assert_eq!(skipped, 7, "every covered cell but the first");
    }

    #[test]
    fn encoding_is_cached_until_pixels_change() {
        let ctx = ctx_with(ProtocolType::Sixel);
        let area = Rect::new(0, 0, 4, 2);
        // About caching, not timing: no frame cap.
        let img = checker().with_max_fps(None);
        let mut a = Buffer::empty(area);
        img.render(&ctx, area, &mut a);
        let first = payload(a.cell((0, 0)).unwrap().symbol()).to_string();
        let mut b = Buffer::empty(area);
        img.render(&ctx, area, &mut b);
        assert_eq!(
            payload(b.cell((0, 0)).unwrap().symbol()),
            first,
            "same pixels, same bytes"
        );

        img.set_rgba(1, 1, vec![255, 0, 0, 255]);
        let mut c = Buffer::empty(area);
        img.render(&ctx, area, &mut c);
        assert_ne!(
            payload(c.cell((0, 0)).unwrap().symbol()),
            first,
            "new pixels, new bytes"
        );
    }

    #[test]
    fn no_picker_falls_back_to_halfblocks() {
        let ctx = AppContext::new();
        let area = Rect::new(0, 0, 1, 1);
        let mut buf = Buffer::empty(area);
        // One column: white on top, black below, so the cell needs a half block.
        let img = Image::from_rgba(1, 2, vec![255, 255, 255, 255, 0, 0, 0, 255]);
        img.render(&ctx, area, &mut buf);
        assert_eq!(buf.cell((0, 0)).unwrap().symbol(), "▀");
    }

    #[test]
    fn kitty_keeps_one_image_id_across_frames() {
        let ctx = ctx_with(ProtocolType::Kitty);
        let area = Rect::new(0, 0, 4, 2);
        let img = checker().with_max_fps(None);
        let mut a = Buffer::empty(area);
        img.render(&ctx, area, &mut a);
        // Kitty placeholders carry the image id in their foreground colour.
        let id_a = a.cell((1, 0)).unwrap().fg;

        img.set_rgba(1, 1, vec![255, 0, 0, 255]);
        let mut b = Buffer::empty(area);
        img.render(&ctx, area, &mut b);
        let id_b = b.cell((1, 0)).unwrap().fg;
        assert_eq!(id_a, id_b, "a new frame must reuse the picture's id");

        let other = checker();
        let mut c = Buffer::empty(area);
        other.render(&ctx, area, &mut c);
        assert_ne!(
            c.cell((1, 0)).unwrap().fg,
            id_a,
            "two pictures need two ids"
        );
    }

    /// The Sixel data itself, without any erase prefix in front of it.
    fn payload(sym: &str) -> &str {
        sym.find("\x1bP").map_or(sym, |i| &sym[i..])
    }

    fn first_symbol(img: &Image, ctx: &AppContext, area: Rect) -> String {
        let mut buf = Buffer::empty(area);
        img.render(ctx, area, &mut buf);
        buf.cell((area.x, area.y)).unwrap().symbol().to_string()
    }

    #[test]
    fn kitty_transmit_names_the_placement_size() {
        // Without c= and r= Kitty fits the picture into a single row.
        let ctx = ctx_with(ProtocolType::Kitty);
        let area = Rect::new(0, 0, 8, 4);
        // 8x4 cells of 10x20 px is 80x80: a square picture fills it exactly.
        let img = Image::from_rgba(8, 8, vec![200; 8 * 8 * 4]);
        let sym = first_symbol(&img, &ctx, area);
        assert!(sym.contains("a=T,U=1,"), "no transmit in first cell");
        assert!(
            sym.contains(",c=8,r=4,"),
            "placement size missing: {}",
            &sym[..sym.len().min(80)]
        );
    }

    #[test]
    fn kitty_transmit_is_compressed() {
        let ctx = ctx_with(ProtocolType::Kitty);
        let sym = first_symbol(&checker(), &ctx, Rect::new(0, 0, 4, 2));
        assert!(
            sym.contains("o=z,"),
            "expected zlib: {}",
            &sym[..sym.len().min(80)]
        );
    }

    #[test]
    fn overlay_fallback_fills_the_area_with_the_real_cell_aspect() {
        use crate::widget::toast::ToastSeverity;
        // Cells 9x20 px: a 900x560 picture is 100x28 cells. Half blocks at
        // the default 10x20 would only cover 90 columns.
        let mut ctx = ctx_with(ProtocolType::Sixel);
        ctx.terminal_caps.image_protocol = crate::image::ImageProtocol::Sixel;
        ctx.terminal_caps.cell_pixel_size = Some((9, 20));
        ctx.toast("up", ToastSeverity::Info, 10_000);
        let area = Rect::new(0, 0, 100, 28);
        let img = Image::from_rgba(90, 56, vec![255; 90 * 56 * 4]);
        let mut buf = Buffer::empty(area);
        // Stale content from an earlier Sixel frame must not survive.
        buf.cell_mut((99, 27)).unwrap().set_symbol("X");
        img.render(&ctx, area, &mut buf);
        assert_eq!(
            buf.cell((99, 0)).unwrap().bg,
            ratatui::style::Color::Rgb(255, 255, 255),
            "right edge not filled"
        );
        assert_ne!(
            buf.cell((99, 27)).unwrap().symbol(),
            "X",
            "old content left in the area"
        );
    }

    #[test]
    fn pixel_frames_are_capped_and_the_newest_wins() {
        let ctx = ctx_with(ProtocolType::Sixel);
        let area = Rect::new(0, 0, 4, 2);
        let img = checker();
        img.set_max_fps(Some(1.0));
        let first = payload(&first_symbol(&img, &ctx, area)).to_string();
        // A new frame inside the same second is held back...
        img.set_rgba(1, 1, vec![255, 0, 0, 255]);
        assert_eq!(
            payload(&first_symbol(&img, &ctx, area)),
            first,
            "frame sent too soon"
        );
        // ...and with no cap it goes out at once.
        img.set_max_fps(None);
        assert_ne!(
            payload(&first_symbol(&img, &ctx, area)),
            first,
            "held frame never sent"
        );
    }

    #[test]
    fn default_cap_is_lower_for_sixel_in_tmux() {
        assert_eq!(default_max_fps(ProtocolType::Sixel, false), Some(15.0));
        assert_eq!(default_max_fps(ProtocolType::Sixel, true), Some(5.0));
        assert_eq!(default_max_fps(ProtocolType::Iterm2, true), Some(5.0));
        assert_eq!(default_max_fps(ProtocolType::Kitty, true), Some(30.0));
        assert_eq!(default_max_fps(ProtocolType::Halfblocks, true), None);
    }

    #[test]
    fn sixel_picture_stops_above_the_last_screen_row() {
        let mut ctx = ctx_with(ProtocolType::Sixel);
        ctx.terminal_size = (4, 4);
        let area = Rect::new(0, 0, 4, 4);
        // 1:2 picture: as tall as whatever rows it is given.
        let img = Image::from_rgba(4, 8, vec![90; 4 * 8 * 4]);
        let mut buf = Buffer::empty(area);
        img.render(&ctx, area, &mut buf);
        assert!(buf.cell((0, 0)).unwrap().symbol().contains("\x1bP"));
        assert_eq!(
            buf.cell((1, 2)).unwrap().diff_option,
            CellDiffOption::Skip,
            "row 2 is picture"
        );
        assert_ne!(
            buf.cell((1, 3)).unwrap().diff_option,
            CellDiffOption::Skip,
            "last row must stay text"
        );
    }

    #[test]
    fn kitty_sends_native_pixels_and_lets_the_terminal_scale() {
        // A 4x4 picture shown over 8x4 cells: Kitty scales it with c=/r=, so
        // transmitting 80x80 upscaled pixels would be 400x the data for nothing.
        let ctx = ctx_with(ProtocolType::Kitty);
        let img = Image::from_rgba(4, 4, vec![200; 4 * 4 * 4]);
        let sym = first_symbol(&img, &ctx, Rect::new(0, 0, 8, 4));
        assert!(
            sym.contains("s=4,v=4,"),
            "expected native size: {}",
            &sym[..sym.len().min(90)]
        );
        assert!(
            sym.contains("c=8,r=4,") || sym.contains("c=8,r=4"),
            "{}",
            &sym[..sym.len().min(90)]
        );
    }

    #[test]
    fn sixel_trim_crops_rows_instead_of_shrinking_the_width() {
        let mut ctx = ctx_with(ProtocolType::Sixel);
        ctx.terminal_size = (8, 4);
        let area = Rect::new(0, 0, 8, 4);
        // Square: fills 8x4 cells of 10x20 px exactly.
        let img = Image::from_rgba(8, 8, vec![90; 8 * 8 * 4]);
        let mut buf = Buffer::empty(area);
        img.render(&ctx, area, &mut buf);
        // The last row is given up, but the picture keeps its full width.
        assert_eq!(
            buf.cell((7, 0)).unwrap().diff_option,
            CellDiffOption::Skip,
            "width shrank"
        );
        assert_eq!(buf.cell((7, 2)).unwrap().diff_option, CellDiffOption::Skip);
        assert_ne!(buf.cell((7, 3)).unwrap().diff_option, CellDiffOption::Skip);
    }

    #[test]
    fn new_cell_size_re_lays_out_the_picture() {
        // Font got bigger: 20x20 px cells instead of 10x20. The same 8x4-cell
        // area now holds 160x80 px, so a square picture fits 4x4 cells.
        let mut ctx = ctx_with(ProtocolType::Kitty);
        let area = Rect::new(0, 0, 8, 4);
        let img = Image::from_rgba(8, 8, vec![200; 8 * 8 * 4]).with_max_fps(None);
        assert!(first_symbol(&img, &ctx, area).contains("c=8,r=4,"));

        #[allow(deprecated)]
        let mut bigger = Picker::from_fontsize((20, 20).into());
        bigger.set_protocol_type(ProtocolType::Kitty);
        ctx.image_picker = Some(bigger);
        let sym = first_symbol(&img, &ctx, area);
        assert!(
            sym.contains("c=4,r=4,"),
            "still laid out for old cells: {}",
            &sym[..sym.len().min(80)]
        );
    }

    fn sixel_frame(img: &Image, ctx: &AppContext, area: Rect) -> String {
        let sym = first_symbol(img, ctx, area);
        assert!(sym.contains("\x1bP"), "not a Sixel frame");
        sym
    }

    #[test]
    fn opaque_sixel_frames_skip_the_erase_after_the_first() {
        // Erasing then drawing shows a black frame in between on Konsole.
        // An opaque picture on the same cells overdraws every pixel anyway.
        let ctx = ctx_with(ProtocolType::Sixel);
        let area = Rect::new(0, 0, 4, 2);
        let img = Image::from_rgba(4, 2, vec![255; 4 * 2 * 4]).with_max_fps(None);
        assert!(
            sixel_frame(&img, &ctx, area).starts_with("\x1b[4X"),
            "first frame erases"
        );
        img.set_rgba(4, 2, [128, 128, 128, 255].repeat(4 * 2));
        assert!(
            sixel_frame(&img, &ctx, area).starts_with("\x1bP"),
            "repeat frame should not erase"
        );
    }

    #[test]
    fn sixel_keeps_the_erase_when_it_matters() {
        let ctx = ctx_with(ProtocolType::Sixel);
        let img = Image::from_rgba(4, 2, vec![255; 4 * 2 * 4]).with_max_fps(None);
        sixel_frame(&img, &ctx, Rect::new(0, 0, 4, 2));
        // Transparent pixels would let the old frame show through.
        let mut see_through = vec![255u8; 4 * 2 * 4];
        see_through[3] = 0;
        img.set_rgba(4, 2, see_through);
        assert!(sixel_frame(&img, &ctx, Rect::new(0, 0, 4, 2)).starts_with("\x1b["));
        // A different area: the old picture's cells must be cleared.
        img.set_rgba(4, 2, vec![255; 4 * 2 * 4]);
        assert!(sixel_frame(&img, &ctx, Rect::new(0, 0, 6, 3)).starts_with("\x1b["));
    }

    const PH: char = '\u{10EEEE}';

    /// Kitty picture over a 6x2 grid: left half red, right half blue.
    fn kitty_scene() -> (AppContext, Image, Rect) {
        let mut ctx = ctx_with(ProtocolType::Kitty);
        ctx.terminal_caps.image_protocol = crate::image::ImageProtocol::Kitty;
        let mut px = Vec::new();
        for _y in 0..4 {
            for x in 0..6 {
                px.extend_from_slice(if x < 3 {
                    &[255, 0, 0, 255]
                } else {
                    &[0, 0, 255, 255]
                });
            }
        }
        // 6x4 px over 6x2 cells of 10x20: 60x40 px, aspect 3:2 like 6x4.
        let img = Image::from_rgba(6, 4, px).with_max_fps(None);
        (ctx, img, Rect::new(0, 0, 6, 2))
    }

    fn marks(sym: &str) -> Vec<char> {
        sym.chars().skip_while(|&c| c != PH).collect()
    }

    #[test]
    fn mend_restarts_a_kitty_row_after_text() {
        let (ctx, img, area) = kitty_scene();
        let mut buf = Buffer::empty(area);
        img.render(&ctx, area, &mut buf);
        buf.set_string(1, 1, "ab", ratatui::style::Style::default());
        img.mend(&ctx, area, &mut buf);
        // Text stays.
        assert_eq!(buf.cell((1, 1)).unwrap().symbol(), "a");
        // The first placeholder after the break names row 1, column 3 and
        // the image id, so Kitty can place it without a run to follow.
        let m = marks(buf.cell((3, 1)).unwrap().symbol());
        assert_eq!(m.len(), 4, "full placeholder form expected, got {m:?}");
        assert_eq!(m[1], super::KITTY_DIACRITICS[1], "row mark");
        assert_eq!(m[2], super::KITTY_DIACRITICS[3], "column mark");
        // Cells after it can keep following the run.
        assert_eq!(marks(buf.cell((4, 1)).unwrap().symbol()), vec![PH]);
        // The untouched row is unchanged.
        assert_eq!(marks(buf.cell((1, 0)).unwrap().symbol()), vec![PH]);
    }

    #[test]
    fn mend_gives_text_cells_the_picture_colour_under_them() {
        let (ctx, img, area) = kitty_scene();
        let mut buf = Buffer::empty(area);
        img.render(&ctx, area, &mut buf);
        buf.set_string(1, 0, "x", ratatui::style::Style::default());
        buf.set_string(4, 0, "y", ratatui::style::Style::default());
        img.mend(&ctx, area, &mut buf);
        assert_eq!(
            buf.cell((1, 0)).unwrap().bg,
            ratatui::style::Color::Rgb(255, 0, 0)
        );
        assert_eq!(
            buf.cell((4, 0)).unwrap().bg,
            ratatui::style::Color::Rgb(0, 0, 255)
        );
        // A background the text asked for is kept.
        buf.set_string(
            2,
            1,
            "z",
            ratatui::style::Style::default().bg(ratatui::style::Color::Green),
        );
        img.mend(&ctx, area, &mut buf);
        assert_eq!(buf.cell((2, 1)).unwrap().bg, ratatui::style::Color::Green);
    }

    #[test]
    fn mend_moves_the_transmit_when_text_covers_the_first_cell() {
        let (ctx, img, area) = kitty_scene();
        let mut buf = Buffer::empty(area);
        img.render(&ctx, area, &mut buf);
        assert!(buf.cell((0, 0)).unwrap().symbol().contains("a=T"));
        buf.set_string(0, 0, "N", ratatui::style::Style::default());
        img.mend(&ctx, area, &mut buf);
        let next = buf.cell((1, 0)).unwrap().symbol().to_string();
        assert!(next.contains("a=T"), "transmit lost with the first cell");
        assert!(next.contains("c=6,r=2"), "placement size lost");
        assert_eq!(marks(&next).len(), 4, "and it starts the row in full form");
    }

    #[test]
    fn mending_twice_sends_the_transmit_once() {
        let (ctx, img, area) = kitty_scene();
        let mut buf = Buffer::empty(area);
        img.render(&ctx, area, &mut buf);
        buf.set_string(0, 0, "N", ratatui::style::Style::default());
        img.mend(&ctx, area, &mut buf);
        img.mend(&ctx, area, &mut buf); // the framework's post-pass, after a manual call
        let transmits: usize = (0..2)
            .flat_map(|y| (0..6).map(move |x| (x, y)))
            .map(|p| buf.cell(p).unwrap().symbol().matches("a=T").count())
            .sum();
        assert_eq!(transmits, 1);
    }

    /// Escape-protocol picture over 6x2 cells, plus its frame record.
    fn escape_frame(
        img: &Image,
        ctx: &AppContext,
        area: Rect,
        text: &[(u16, u16, &str)],
    ) -> Buffer {
        let mut buf = Buffer::empty(area);
        img.render(ctx, area, &mut buf);
        for &(x, y, t) in text {
            buf.set_string(x, y, t, ratatui::style::Style::default());
        }
        img.mend(ctx, area, &mut buf);
        buf
    }

    fn escape_ctx(protocol: ProtocolType) -> AppContext {
        let mut ctx = ctx_with(protocol);
        ctx.terminal_caps.image_protocol = match protocol {
            ProtocolType::Iterm2 => crate::image::ImageProtocol::Iterm2,
            _ => crate::image::ImageProtocol::Sixel,
        };
        ctx.terminal_size = (80, 24);
        ctx
    }

    #[test]
    fn text_over_sixel_reaches_the_terminal() {
        for protocol in [ProtocolType::Sixel, ProtocolType::Iterm2] {
            let ctx = escape_ctx(protocol);
            let (_, img, area) = kitty_scene();
            let buf = escape_frame(&img, &ctx, area, &[(2, 1, "hi")]);
            let cell = buf.cell((2, 1)).unwrap();
            assert_eq!(cell.symbol(), "h");
            assert_ne!(
                cell.diff_option,
                CellDiffOption::Skip,
                "{protocol:?}: text cell still Skip"
            );
            assert!(
                matches!(cell.bg, ratatui::style::Color::Rgb(..)),
                "{protocol:?}: no backdrop"
            );
            // Cells without text stay part of the picture.
            assert_eq!(buf.cell((5, 1)).unwrap().diff_option, CellDiffOption::Skip);
        }
    }

    #[test]
    fn new_sixel_frame_resends_unchanged_text() {
        // Each new Sixel frame paints over the text, so the text cells must
        // differ from last frame's to be sent again (after the picture).
        let ctx = escape_ctx(ProtocolType::Sixel);
        let (_, img, area) = kitty_scene();
        // Frame 1 erases first, frame 2 doesn't (opaque, same cells): the
        // escape changes, so compare the still frames 2 and 3.
        escape_frame(&img, &ctx, area, &[(2, 1, "h")]);
        let a = escape_frame(&img, &ctx, area, &[(2, 1, "h")]);
        let same = escape_frame(&img, &ctx, area, &[(2, 1, "h")]);
        assert_eq!(
            a.cell((2, 1)).unwrap(),
            same.cell((2, 1)).unwrap(),
            "still picture: nothing to resend"
        );
        img.set_rgba(6, 4, [9, 9, 9, 255].repeat(24));
        let b = escape_frame(&img, &ctx, area, &[(2, 1, "h")]);
        assert_ne!(
            same.cell((2, 1)).unwrap().bg,
            b.cell((2, 1)).unwrap().bg,
            "new picture frame, text cell unchanged: it would be painted over"
        );
    }

    #[test]
    fn text_on_the_first_cell_keeps_the_picture_escape() {
        let ctx = escape_ctx(ProtocolType::Sixel);
        let (_, img, area) = kitty_scene();
        let buf = escape_frame(&img, &ctx, area, &[(0, 0, "N")]);
        let sym = buf.cell((0, 0)).unwrap().symbol().to_string();
        assert!(sym.contains("\x1bP"), "Sixel escape lost");
        assert!(
            sym.starts_with("\x1b7") && sym.ends_with("\x1b8N"),
            "cursor not restored for the text: {:?}",
            &sym[sym.len().saturating_sub(10)..]
        );
    }

    #[test]
    fn sixel_picture_over_a_painted_background_stays_skipped() {
        // weather-tui's panels paint a background over their area before the
        // picture renders. With no text at all, every picture cell must stay
        // Skip, or blanks are sent after the picture and wipe it.
        for protocol in [ProtocolType::Sixel, ProtocolType::Iterm2] {
            let ctx = escape_ctx(protocol);
            let (_, img, area) = kitty_scene();
            let mut buf = Buffer::empty(area);
            for y in 0..2 {
                for x in 0..6 {
                    buf.cell_mut((x, y))
                        .unwrap()
                        .set_bg(ratatui::style::Color::Rgb(20, 30, 60));
                }
            }
            img.render(&ctx, area, &mut buf);
            img.mend(&ctx, area, &mut buf);
            let sent: Vec<_> = (0..2)
                .flat_map(|y| (0..6).map(move |x| (x, y)))
                .filter(|&p| p != (0, 0))
                .filter(|&p| buf.cell(p).unwrap().diff_option != CellDiffOption::Skip)
                .collect();
            assert!(
                sent.is_empty(),
                "{protocol:?}: picture cells sent as text: {sent:?}"
            );
        }
    }

    #[test]
    fn text_over_a_painted_background_is_still_found() {
        let ctx = escape_ctx(ProtocolType::Sixel);
        let (_, img, area) = kitty_scene();
        let mut buf = Buffer::empty(area);
        for y in 0..2 {
            for x in 0..6 {
                buf.cell_mut((x, y))
                    .unwrap()
                    .set_bg(ratatui::style::Color::Rgb(20, 30, 60));
            }
        }
        img.render(&ctx, area, &mut buf);
        buf.set_string(3, 1, "x", ratatui::style::Style::default());
        img.mend(&ctx, area, &mut buf);
        assert_ne!(buf.cell((3, 1)).unwrap().diff_option, CellDiffOption::Skip);
        assert_eq!(buf.cell((4, 1)).unwrap().diff_option, CellDiffOption::Skip);
    }

    /// Width and height from a Sixel frame's raster attributes ("1;1;W;H).
    fn sixel_raster(sym: &str) -> (u32, u32) {
        let at = sym.find("\"1;1;").expect("no raster attributes") + 5;
        let rest: String = sym[at..]
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == ';')
            .collect();
        let mut parts = rest.split(';').map(|n| n.parse::<u32>().unwrap());
        (parts.next().unwrap(), parts.next().unwrap())
    }

    fn sixel_ctx(cell: (u16, u16)) -> AppContext {
        let mut ctx = AppContext::new();
        #[allow(deprecated)]
        let mut picker = Picker::from_fontsize(cell.into());
        picker.set_protocol_type(ProtocolType::Sixel);
        ctx.image_picker = Some(picker);
        ctx.terminal_caps.image_protocol = crate::image::ImageProtocol::Sixel;
        ctx.terminal_caps.cell_pixel_size = Some(cell);
        ctx.terminal_size = (80, 40);
        ctx
    }

    #[test]
    fn sixel_frame_spans_whole_cells() {
        // A picture narrower than its last cell left an unpainted strip.
        // 10x26 cells; a square picture over 6x2 cells fits 52x52 px, which
        // rounds up to 6 columns (60 px): the frame must be 60 px wide.
        let ctx = sixel_ctx((10, 26));
        let area = Rect::new(0, 0, 6, 2);
        let img = Image::from_rgba(52, 52, [10, 200, 10, 255].repeat(52 * 52));
        let (w, _) = sixel_raster(&first_symbol(&img, &ctx, area));
        assert_eq!(w % 10, 0, "width {w} leaves part of a cell unpainted");
    }

    /// weather-tui's hour icon: 10x4 cells of 11x26 px over a panel
    /// background, with an exact-fit 110x104 picture.
    fn hour_icon() -> (AppContext, Image, Rect, Buffer) {
        let ctx = sixel_ctx((11, 26));
        let area = Rect::new(0, 0, 12, 6);
        let mut buf = Buffer::empty(area);
        for y in 0..6 {
            for x in 0..12 {
                buf.cell_mut((x, y))
                    .unwrap()
                    .set_bg(ratatui::style::Color::Rgb(28, 32, 44));
            }
        }
        let img = Image::from_rgba(110, 104, [240, 200, 60, 255].repeat(110 * 104));
        (ctx, img, Rect::new(0, 0, 10, 4), buf)
    }

    #[test]
    fn exact_fit_icon_keeps_its_full_width() {
        let (ctx, img, area, mut buf) = hour_icon();
        img.render(&ctx, area, &mut buf);
        let (w, h) = sixel_raster(buf.cell((0, 0)).unwrap().symbol());
        assert_eq!(w, 110, "picture narrower than its 10 columns");
        assert_eq!(h, 104);
    }

    #[test]
    fn sixel_fills_its_rows_fully() {
        // No band cut: Konsole blanks the cells around a Sixel anyway, so a
        // shorter picture only leaves a black line; the neighbours are sent
        // again after the picture instead.
        let (ctx, img, area, mut buf) = hour_icon();
        img.render(&ctx, area, &mut buf);
        let (w, h) = sixel_raster(buf.cell((0, 0)).unwrap().symbol());
        assert_eq!((w, h), (110, 104));
    }

    #[test]
    fn bare_cells_under_a_sixel_are_sent_again_after_a_new_frame() {
        // A blank cell in the terminal's own colours has no RGB level to
        // nudge. Left as it was, ratatui never sends it again and the band
        // spill stays on it: a stripe of the picture's colours that changes
        // with each frame (witt's radar loop on Konsole).
        let ctx = sixel_ctx((11, 26));
        let area = Rect::new(0, 0, 12, 6);
        let buf0 = Buffer::empty(area);
        let img =
            Image::from_rgba(110, 104, [240, 200, 60, 255].repeat(110 * 104)).with_max_fps(None);
        let grid = Rect::new(0, 0, 10, 4);
        let frame = |img: &Image| {
            let mut buf = buf0.clone();
            img.render(&ctx, grid, &mut buf);
            img.mend(&ctx, grid, &mut buf);
            buf
        };
        let a = frame(&img);
        img.set_rgba(110, 104, [10, 20, 200, 255].repeat(110 * 104));
        let b = frame(&img);
        for p in [(0, 4), (5, 4), (9, 4), (10, 0), (10, 4)] {
            let (ca, cb) = (a.cell(p).unwrap(), b.cell(p).unwrap());
            assert_ne!(ca, cb, "{p:?} not re-sent after the new frame");
            // and it still looks the same: blank, in the terminal's colours
            for c in [ca, cb] {
                assert_eq!(c.symbol(), " ");
                assert_eq!(
                    (c.fg, c.bg),
                    (ratatui::style::Color::Reset, ratatui::style::Color::Reset)
                );
            }
        }
    }

    #[test]
    fn cells_konsole_blanks_are_sent_again_after_a_new_frame() {
        // Konsole blanks the cells a Sixel touches to black, plus one column
        // to the right; the band spill reaches the row below. Those cells
        // must differ from last frame whenever the picture is re-sent, so
        // they're written again after it.
        let (ctx, img, area, buf0) = hour_icon();
        let img = img.with_max_fps(None);
        let frame = |img: &Image| {
            let mut buf = buf0.clone();
            img.render(&ctx, area, &mut buf);
            img.mend(&ctx, area, &mut buf);
            buf
        };
        let a = frame(&img);
        img.set_rgba(110, 104, [10, 20, 200, 255].repeat(110 * 104));
        let b = frame(&img);
        for p in [(10, 0), (10, 3), (0, 4), (9, 4), (10, 4)] {
            assert_ne!(
                a.cell(p).unwrap().bg,
                b.cell(p).unwrap().bg,
                "{p:?} not re-sent after the new frame"
            );
        }
        // Cells further away are untouched.
        assert_eq!(a.cell((11, 5)).map(|c| c.bg), b.cell((11, 5)).map(|c| c.bg));
    }
}
