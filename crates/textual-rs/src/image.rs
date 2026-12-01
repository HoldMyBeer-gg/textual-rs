//! Pixel images: protocol selection, and (with the `images` feature) the
//! [`Image`] widget.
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
pub use widget::Image;

#[cfg(feature = "images")]
mod widget {
    use std::cell::{Cell, RefCell};

    use image::{DynamicImage, RgbaImage};
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;
    use ratatui::widgets::StatefulWidget;
    use ratatui_image::picker::Picker;
    use ratatui_image::protocol::StatefulProtocol;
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
    /// Sixel and iTerm2 pictures can't have text drawn over them, so while a
    /// toast, the floating overlay (command palette, menus) or a modal screen
    /// is showing, they draw as half blocks and return to pixels after.
    pub struct Image {
        pixels: RefCell<RgbaImage>,
        state: RefCell<Option<StatefulProtocol>>,
        /// Half-block stand-in, used while something is drawn on top.
        covered_state: RefCell<Option<StatefulProtocol>>,
        stale: Cell<bool>,
        own_id: Cell<Option<WidgetId>>,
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
            Self {
                pixels: RefCell::new(to_rgba(width, height, rgba)),
                state: RefCell::new(None),
                covered_state: RefCell::new(None),
                stale: Cell::new(true),
                own_id: Cell::new(None),
            }
        }

        /// Replace the picture. Callable from handlers (`&self`); it is
        /// re-encoded on the next render.
        ///
        /// # Panics
        /// If `rgba.len() != width * height * 4`.
        pub fn set_rgba(&self, width: u32, height: u32, rgba: Vec<u8>) {
            *self.pixels.borrow_mut() = to_rgba(width, height, rgba);
            self.stale.set(true);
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
            if area.width == 0 || area.height == 0 {
                return;
            }
            let stale = self.stale.replace(false);
            if stale {
                *self.covered_state.borrow_mut() = None;
            }
            let pixel_protocol = matches!(
                ctx.image_protocol(),
                crate::image::ImageProtocol::Sixel | crate::image::ImageProtocol::Iterm2
            );
            if pixel_protocol && something_on_top(self.own_id.get(), ctx) {
                let mut covered = self.covered_state.borrow_mut();
                let proto = covered.get_or_insert_with(|| {
                    let img = DynamicImage::ImageRgba8(self.pixels.borrow().clone());
                    Picker::halfblocks().new_resize_protocol(img)
                });
                StatefulImage::default()
                    .resize(Resize::Scale(None))
                    .render(area, buf, proto);
                return;
            }
            let mut state = self.state.borrow_mut();
            if stale || state.is_none() {
                let fallback;
                let picker = match ctx.image_picker.as_ref() {
                    Some(p) => p,
                    None => {
                        fallback = Picker::halfblocks();
                        &fallback
                    }
                };
                let img = DynamicImage::ImageRgba8(self.pixels.borrow().clone());
                *state = Some(picker.new_resize_protocol(img));
            }
            if let Some(proto) = state.as_mut() {
                StatefulImage::default()
                    .resize(Resize::Scale(None))
                    .render(area, buf, proto);
            }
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
        let img = checker();
        let mut a = Buffer::empty(area);
        img.render(&ctx, area, &mut a);
        let first = a.cell((0, 0)).unwrap().symbol().to_string();
        let mut b = Buffer::empty(area);
        img.render(&ctx, area, &mut b);
        assert_eq!(
            b.cell((0, 0)).unwrap().symbol(),
            first,
            "same pixels, same bytes"
        );

        img.set_rgba(1, 1, vec![255, 0, 0, 255]);
        let mut c = Buffer::empty(area);
        img.render(&ctx, area, &mut c);
        assert_ne!(
            c.cell((0, 0)).unwrap().symbol(),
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
}
