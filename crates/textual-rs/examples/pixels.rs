//! Pixel images: an animated plasma drawn with real pixels.
//!
//!     cargo run --example pixels --features images
//!
//! The status line shows which protocol was picked and the cell size in
//! pixels. Force a protocol to compare them:
//!
//!     TEXTUAL_IMAGE_PROTOCOL=sixel cargo run --example pixels --features images
//!
//! A line of text sits on the picture: drawn after it, the app mends the rest.
//!
//! Keys: t shows a toast (pictures drop to half blocks while it is up),
//! space pauses, q quits.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use crossterm::event::{KeyCode, KeyModifiers};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use textual_rs::event::keybinding::KeyBinding;
use textual_rs::widget::context::AppContext;
use textual_rs::{App, Footer, Image, Widget};

/// Frames per second for the animation. Sixel and iTerm2 resend the whole
/// picture every frame, so keep this modest.
const FPS: f32 = 15.0;

struct Plasma {
    image: Image,
    start: Instant,
    last_frame: Cell<f32>,
    /// Shared with the screen, which toggles it on space.
    paused: Rc<Cell<bool>>,
}

impl Plasma {
    fn new(paused: Rc<Cell<bool>>) -> Self {
        Self {
            image: Image::from_rgba(1, 1, vec![0, 0, 0, 255]),
            start: Instant::now(),
            last_frame: Cell::new(-1.0),
            paused,
        }
    }

    fn frame(width: u32, height: u32, t: f32) -> Vec<u8> {
        let mut px = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let (fx, fy) = (x as f32 / width as f32, y as f32 / height as f32);
                let v = (fx * 10.0 + t).sin()
                    + (fy * 8.0 - t * 1.3).sin()
                    + ((fx + fy) * 6.0 + t * 0.7).sin()
                    + ((fx * fx + fy * fy).sqrt() * 12.0 - t * 2.0).sin();
                let c = |phase: f32| {
                    ((v * std::f32::consts::PI / 2.0 + phase).sin() * 127.5 + 127.5) as u8
                };
                px.extend_from_slice(&[c(0.0), c(2.1), c(4.2), 255]);
            }
        }
        px
    }
}

impl Widget for Plasma {
    fn widget_type_name(&self) -> &'static str {
        "Plasma"
    }

    fn on_mount(&self, id: textual_rs::WidgetId) {
        // The inner Image checks for overlays via its widget id.
        self.image.on_mount(id);
    }

    fn render(&self, ctx: &AppContext, area: Rect, buf: &mut Buffer) {
        if area.height < 2 {
            return;
        }
        let status = Rect { height: 1, ..area };
        let picture = Rect {
            y: area.y + 1,
            height: area.height - 1,
            ..area
        };

        let (cw, ch) = ctx.cell_pixel_size().unwrap_or((10, 20));
        let line = format!(
            " protocol: {:?}   cell: {cw}x{ch} px   picture: {}x{} cells",
            ctx.image_protocol(),
            picture.width,
            picture.height
        );
        buf.set_string(status.x, status.y, line, Style::default());

        // New pixels at most FPS times a second, sized to the cell grid so
        // the terminal draws them 1:1. Keep the buffer modest: Sixel and
        // iTerm2 resend all of it every frame.
        let t = self.start.elapsed().as_secs_f32();
        let frame = (t * FPS).floor();
        if !self.paused.get() && frame != self.last_frame.get() {
            self.last_frame.set(frame);
            let scale = 4; // one plasma sample per 4x4 screen pixels
            let w = (picture.width as u32 * cw as u32 / scale).max(1);
            let h = (picture.height as u32 * ch as u32 / scale).max(1);
            self.image.set_rgba(w, h, Self::frame(w, h, t));
        }
        self.image.render(ctx, picture, buf);

        // Text over the picture: just draw it. After the frame, the app
        // repairs the picture around it (see Image::mend).
        let label = " textual-rs: pixels with text on top ";
        let x = picture.x + picture.width.saturating_sub(label.len() as u16) / 2;
        let y = picture.y + picture.height / 2;
        buf.set_string(
            x,
            y,
            label,
            Style::default().fg(ratatui::style::Color::White),
        );
    }
}

const KEYS: &[KeyBinding] = &[
    KeyBinding {
        key: KeyCode::Char('t'),
        modifiers: KeyModifiers::NONE,
        action: "toast",
        description: "Toast",
        show: true,
    },
    KeyBinding {
        key: KeyCode::Char(' '),
        modifiers: KeyModifiers::NONE,
        action: "pause",
        description: "Pause",
        show: true,
    },
    KeyBinding {
        key: KeyCode::Char('q'),
        modifiers: KeyModifiers::NONE,
        action: "quit",
        description: "Quit",
        show: true,
    },
];

struct PixelScreen {
    paused: Rc<Cell<bool>>,
}

impl Widget for PixelScreen {
    fn widget_type_name(&self) -> &'static str {
        "PixelScreen"
    }
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn key_bindings(&self) -> &[KeyBinding] {
        KEYS
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(Plasma::new(self.paused.clone())), Box::new(Footer)]
    }
    fn on_action(&self, action: &str, ctx: &AppContext) {
        match action {
            "toast" => ctx.toast_info("Toast over the picture: half blocks until it goes"),
            "pause" => self.paused.set(!self.paused.get()),
            "quit" => ctx.quit(),
            _ => {}
        }
    }
}

const CSS: &str = "PixelScreen { layout-direction: vertical; } Plasma { flex-grow: 1; }";

fn main() -> anyhow::Result<()> {
    App::new(|| {
        Box::new(PixelScreen {
            paused: Rc::new(Cell::new(false)),
        })
    })
    .with_css(CSS)
    .run()
}
