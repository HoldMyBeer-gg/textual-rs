//! Pixel images through the `Image` widget. Run with `--features images`.
#![cfg(feature = "images")]

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use textual_rs::image::ImageProtocol;
use textual_rs::testing::TestApp;
use textual_rs::widget::context::AppContext;
use textual_rs::{App, Image, Widget};

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

/// 4 x 4 pixels: top half red, bottom half blue.
fn red_over_blue() -> Image {
    let mut px = Vec::new();
    for y in 0..4 {
        for _ in 0..4 {
            px.extend_from_slice(if y < 2 { &RED } else { &BLUE });
        }
    }
    Image::from_rgba(4, 4, px)
}

struct PicScreen;
impl Widget for PicScreen {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "PicScreen"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(red_over_blue())]
    }
}

const CSS: &str = "PicScreen { layout-direction: vertical; } Image { width: 4; height: 2; }";

/// The protocol env var is process-wide; tests that read or set it take this.
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn app_with(protocol: Option<ImageProtocol>) -> TestApp {
    // Tests must not depend on the developer's shell.
    std::env::remove_var(textual_rs::image::PROTOCOL_ENV);
    let mut app = App::new(|| Box::new(PicScreen)).with_css(CSS);
    if let Some(p) = protocol {
        app = app.with_image_protocol(p);
    }
    TestApp::from_app(10, 4, app)
}

#[test]
fn rejects_wrong_pixel_count() {
    let r = std::panic::catch_unwind(|| Image::from_rgba(2, 2, vec![0; 3]));
    assert!(r.is_err(), "4 pixels need 16 bytes");
}

#[test]
fn headless_default_is_halfblocks_with_real_colors() {
    let _env = env_lock();
    let app = app_with(None);
    assert_eq!(app.ctx().image_protocol(), ImageProtocol::Halfblocks);
    let buf = app.buffer();
    // 4x4 pixels fill 4x2 cells: the top row is red, the bottom row blue.
    let top = buf.cell((1, 0)).unwrap();
    let bottom = buf.cell((1, 1)).unwrap();
    assert_eq!(top.symbol(), "▀", "{}", app.backend());
    assert_eq!(top.fg, Color::Rgb(255, 0, 0));
    // Scaling blends a little across the red/blue edge; it must be mostly blue.
    let Color::Rgb(r, _, b) = bottom.fg else {
        panic!("expected an RGB colour, got {:?}", bottom.fg)
    };
    assert!(b > 200 && r < 64, "bottom row not blue: {:?}", bottom.fg);
}

#[test]
fn forced_sixel_sends_the_escape_and_leaves_the_area_alone() {
    let _env = env_lock();
    let app = app_with(Some(ImageProtocol::Sixel));
    assert_eq!(app.ctx().image_protocol(), ImageProtocol::Sixel);
    let buf = app.buffer();
    let first = buf.cell((0, 0)).unwrap();
    // ratatui-image erases the area first, then opens the Sixel DCS (ESC P).
    assert!(
        first.symbol().contains("\x1bP"),
        "first cell should carry a Sixel DCS, got {:?}",
        &first.symbol()[..first.symbol().len().min(40)]
    );
    // Skip-marked cells never reach the backend, so nothing overwrote the
    // picture: the rest of its area is still blank. (The Skip marks
    // themselves are checked in the image module's unit tests.)
    for x in 1..4 {
        assert_eq!(buf.cell((x, 0)).unwrap().symbol(), " ");
    }
}

#[test]
fn env_override_beats_app_choice() {
    let _env = env_lock();
    std::env::set_var(textual_rs::image::PROTOCOL_ENV, "halfblocks");
    let app = TestApp::from_app(
        10,
        4,
        App::new(|| Box::new(PicScreen))
            .with_css(CSS)
            .with_image_protocol(ImageProtocol::Sixel),
    );
    std::env::remove_var(textual_rs::image::PROTOCOL_ENV);
    assert_eq!(app.ctx().image_protocol(), ImageProtocol::Halfblocks);
}

#[test]
fn cell_pixel_size_is_known_headless() {
    let _env = env_lock();
    let app = app_with(Some(ImageProtocol::Kitty));
    let (w, h) = app.ctx().cell_pixel_size().expect("headless default size");
    assert!(w > 0 && h > 0);
}

#[test]
fn set_rgba_replaces_the_picture() {
    let img = red_over_blue();
    img.set_rgba(1, 1, vec![0, 255, 0, 255]);
    assert_eq!(img.dimensions(), (1, 1));
}
