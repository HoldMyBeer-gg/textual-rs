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

// ---------------------------------------------------------------------------
// Overlays over pictures. Sixel and iTerm2 mark covered cells Skip, and text
// drawn on a Skip cell never reaches the terminal, so anything drawn on top
// must still show.
// ---------------------------------------------------------------------------

struct FullScreenPic;
impl Widget for FullScreenPic {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "FullScreenPic"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        // 40x12 cells of 10x20 pixels is 400x240: a 5:3 picture fills it.
        let px: Vec<u8> = std::iter::repeat_n([0u8, 128, 0, 255], 50 * 30)
            .flatten()
            .collect();
        vec![Box::new(Image::from_rgba(50, 30, px))]
    }
}

fn full_screen(protocol: ImageProtocol) -> TestApp {
    std::env::remove_var(textual_rs::image::PROTOCOL_ENV);
    TestApp::from_app(
        40,
        12,
        App::new(|| Box::new(FullScreenPic))
            .with_css(
                "FullScreenPic { layout-direction: vertical; } Image { width: 40; height: 12; }",
            )
            .with_image_protocol(protocol),
    )
}

#[test]
fn full_screen_picture_covers_the_toast_corner() {
    let _env = env_lock();
    let app = full_screen(ImageProtocol::Halfblocks);
    let buf = app.buffer();
    for (x, y) in [(39, 11), (20, 11), (39, 0)] {
        // A solid colour is a space with that background.
        assert_eq!(
            buf.cell((x, y)).unwrap().bg,
            Color::Rgb(0, 128, 0),
            "({x},{y}) not covered"
        );
    }
}

#[test]
fn toast_over_sixel_picture_is_visible() {
    let _env = env_lock();
    let mut app = full_screen(ImageProtocol::Sixel);
    app.ctx().toast_info("Rain at 3pm");
    app.process_event(textual_rs::event::AppEvent::RenderRequest);
    let text = format!("{}", app.backend());
    assert!(
        text.contains("Rain at 3pm"),
        "toast hidden under the picture:\n{text}"
    );
}

#[test]
fn toast_over_iterm2_picture_is_visible() {
    let _env = env_lock();
    let mut app = full_screen(ImageProtocol::Iterm2);
    app.ctx().toast_info("Rain at 3pm");
    app.process_event(textual_rs::event::AppEvent::RenderRequest);
    let text = format!("{}", app.backend());
    assert!(
        text.contains("Rain at 3pm"),
        "toast hidden under the picture:\n{text}"
    );
}

#[test]
fn sixel_picture_is_real_pixels_with_nothing_on_top() {
    let _env = env_lock();
    let app = full_screen(ImageProtocol::Sixel);
    // No overlay: the picture is real Sixel, not the half-block stand-in.
    let first = app.buffer().cell((0, 0)).unwrap().symbol().to_string();
    assert!(
        first.contains("\x1bP"),
        "expected Sixel, got {:?}",
        &first[..first.len().min(20)]
    );
}

#[test]
fn command_palette_over_sixel_picture_is_visible() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let _env = env_lock();
    let mut app = full_screen(ImageProtocol::Sixel);
    app.process_event(textual_rs::event::AppEvent::Key(KeyEvent::new(
        KeyCode::Char('p'),
        KeyModifiers::CONTROL,
    )));
    assert!(
        app.ctx().active_overlay.borrow().is_some(),
        "palette did not open"
    );
    // The palette clears its area (which resets Skip) before drawing, so it
    // shows even over Sixel; this guards that. Toasts don't clear, which is
    // what the toast tests above cover.
    let text = format!("{}", app.backend());
    assert!(text.contains("Command Palette"), "palette hidden:\n{text}");
}

#[test]
fn toast_over_kitty_picture_keeps_pixels_and_mends_its_rows() {
    let _env = env_lock();
    let mut app = full_screen(ImageProtocol::Kitty);
    // Before: real Kitty placeholders (U+10EEEE).
    let placeholders = |app: &TestApp| {
        let buf = app.buffer();
        (0..12)
            .flat_map(|y| (0..40).map(move |x| (x, y)))
            .filter(|&p| buf.cell(p).unwrap().symbol().starts_with('\u{10EEEE}'))
            .count()
    };
    assert!(
        placeholders(&app) > 0,
        "expected Kitty placeholders before the toast"
    );

    app.ctx().toast_info("Rain at 3pm");
    app.process_event(textual_rs::event::AppEvent::RenderRequest);
    let text = format!("{}", app.backend());
    assert!(text.contains("Rain at 3pm"), "toast hidden:\n{text}");
    // The picture keeps its pixels around the toast.
    assert!(placeholders(&app) > 0, "picture lost its pixels");
    // Text breaks a placeholder run, and Kitty blanks the rest of the row
    // unless the run restarts: every placeholder after a non-placeholder cell
    // carries its full row, column and id marks.
    let buf = app.buffer();
    for y in 0..12 {
        for x in 1..40 {
            let before = buf.cell((x - 1, y)).unwrap().symbol();
            let here = buf.cell((x, y)).unwrap().symbol();
            if here.contains('\u{10EEEE}') && !before.contains('\u{10EEEE}') {
                let marks = here.chars().skip_while(|&c| c != '\u{10EEEE}').count();
                assert_eq!(marks, 4, "broken run at ({x},{y})");
            }
        }
    }
}

#[test]
fn cell_size_change_reaches_context_and_picker() {
    let _env = env_lock();
    let mut app = app_with(Some(ImageProtocol::Kitty));
    let before = app.ctx().cell_pixel_size().unwrap();
    // As after a font change: the window-size ioctl reports new pixels per cell.
    app.set_cell_pixel_size((before.0 + 3, before.1 + 6));
    assert_eq!(
        app.ctx().cell_pixel_size(),
        Some((before.0 + 3, before.1 + 6))
    );
    assert_eq!(
        app.ctx().image_protocol(),
        ImageProtocol::Kitty,
        "protocol kept"
    );
}

// ---------------------------------------------------------------------------
// Text over a picture, repaired by the framework after the frame.
// ---------------------------------------------------------------------------

/// Draws its picture, then text over it, like a weather panel. No mend call.
struct SkyWithReading(Image);
impl Widget for SkyWithReading {
    fn render(&self, ctx: &AppContext, area: Rect, buf: &mut Buffer) {
        self.0.render(ctx, area, buf);
        buf.set_string(area.x + 1, area.y, "21", ratatui::style::Style::default());
    }
    fn widget_type_name(&self) -> &'static str {
        "Sky"
    }
    fn on_mount(&self, id: textual_rs::WidgetId) {
        self.0.on_mount(id);
    }
}

struct SkyScreen;
impl Widget for SkyScreen {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "SkyScreen"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        // 3:1 picture over 6x1 cells of 10x20 px (60x20).
        vec![Box::new(SkyWithReading(Image::from_rgba(
            6,
            2,
            vec![200; 6 * 2 * 4],
        )))]
    }
}

#[test]
fn framework_mends_text_over_a_kitty_picture() {
    let _env = env_lock();
    std::env::remove_var(textual_rs::image::PROTOCOL_ENV);
    let app = TestApp::from_app(
        6,
        1,
        App::new(|| Box::new(SkyScreen))
            .with_css("SkyScreen { layout-direction: vertical; } Sky { width: 6; height: 1; }")
            .with_image_protocol(ImageProtocol::Kitty),
    );
    let buf = app.buffer();
    assert_eq!(buf.cell((1, 0)).unwrap().symbol(), "2");
    // The placeholder after the text restarts in full form: placeholder plus
    // row, column and id marks.
    let after: Vec<char> = buf
        .cell((3, 0))
        .unwrap()
        .symbol()
        .chars()
        .skip_while(|&c| c != '\u{10EEEE}')
        .collect();
    assert_eq!(
        after.len(),
        4,
        "run not restarted after the text: {after:?}"
    );
    // The text cell got the picture's colour behind it.
    assert_eq!(buf.cell((1, 0)).unwrap().bg, Color::Rgb(200, 200, 200));
}

/// A banner 320 columns wide: more than Kitty's 297 row/column diacritics.
struct WideBanner;
impl Widget for WideBanner {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "WideBanner"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        // 10x20 px cells: 320 x 2 cells is 3200 x 40 px, an 80:1 picture.
        let px = [RED; 320 * 4].concat();
        vec![Box::new(Image::from_rgba(320, 4, px))]
    }
}

#[test]
fn kitty_picture_wider_than_297_columns_reaches_its_edge() {
    let _env = env_lock();
    std::env::remove_var(textual_rs::image::PROTOCOL_ENV);
    let app = TestApp::from_app(
        330,
        4,
        App::new(|| Box::new(WideBanner))
            .with_css("WideBanner { layout-direction: vertical; } Image { width: 320; height: 2; }")
            .with_image_protocol(ImageProtocol::Kitty),
    );
    let buf = app.buffer();
    for y in 0..2 {
        for x in [0, 296, 297, 319] {
            assert!(
                buf.cell((x, y)).unwrap().symbol().contains('\u{10EEEE}'),
                "no placeholder at ({x}, {y})"
            );
        }
        // Past the picture: nothing.
        assert!(!buf.cell((320, y)).unwrap().symbol().contains('\u{10EEEE}'));
    }
}

/// The wide banner with a reading drawn at column 300, past the diacritics.
struct WideSky(Image);
impl Widget for WideSky {
    fn render(&self, ctx: &AppContext, area: Rect, buf: &mut Buffer) {
        self.0.render(ctx, area, buf);
        buf.set_string(area.x + 300, area.y, "21", ratatui::style::Style::default());
    }
    fn widget_type_name(&self) -> &'static str {
        "Sky"
    }
    fn on_mount(&self, id: textual_rs::WidgetId) {
        self.0.on_mount(id);
    }
}

struct WideSkyScreen;
impl Widget for WideSkyScreen {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "WideSkyScreen"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        let px = [RED; 320 * 4].concat();
        vec![Box::new(WideSky(Image::from_rgba(320, 4, px)))]
    }
}

#[test]
fn text_past_column_297_leaves_the_rest_of_the_row_in_colour() {
    let _env = env_lock();
    std::env::remove_var(textual_rs::image::PROTOCOL_ENV);
    let app = TestApp::from_app(
        320,
        2,
        App::new(|| Box::new(WideSkyScreen))
            .with_css(
                "WideSkyScreen { layout-direction: vertical; } Sky { width: 320; height: 2; }",
            )
            .with_image_protocol(ImageProtocol::Kitty),
    );
    let buf = app.buffer();
    assert_eq!(buf.cell((300, 0)).unwrap().symbol(), "2");
    // A placeholder after the text can't say which column it is (no
    // diacritic that far), and a bare one would continue from the text. So
    // the rest of the row shows the picture's colour instead.
    for x in 302..320 {
        let cell = buf.cell((x, 0)).unwrap();
        assert!(
            !cell.symbol().contains('\u{10EEEE}'),
            "stray placeholder at {x}"
        );
        assert_eq!(cell.bg, Color::Rgb(255, 0, 0), "colour at {x}");
    }
    // The row below has no text and stays pixels to the end.
    assert!(buf.cell((319, 1)).unwrap().symbol().contains('\u{10EEEE}'));
}

#[test]
fn text_over_a_sixel_picture_on_a_painted_screen_gets_the_picture_colour() {
    // The screen is painted ($background), so the cells under the picture
    // aren't the terminal default. Text that sets no background of its own
    // must still sit on the picture's colour, not on a box of the screen's.
    // (Three rows: Sixel keeps off the screen's last row.)
    let _env = env_lock();
    std::env::remove_var(textual_rs::image::PROTOCOL_ENV);
    let app = TestApp::from_app(
        6,
        3,
        App::new(|| Box::new(SkyScreen))
            .with_css("SkyScreen { layout-direction: vertical; } Sky { width: 6; height: 1; }")
            .with_image_protocol(ImageProtocol::Sixel),
    );
    let cell = app.buffer().cell((1, 0)).unwrap();
    assert_eq!(cell.symbol(), "2");
    let Color::Rgb(r, g, b) = cell.bg else {
        panic!("expected RGB, got {:?}", cell.bg)
    };
    // 200, give or take the one-level nudge that resends text.
    assert!(r >= 199 && g >= 199 && b >= 199, "bg {:?}", cell.bg);
}

struct Places;
impl Widget for Places {
    fn render(&self, _: &AppContext, area: Rect, buf: &mut Buffer) {
        buf.set_string(area.x, area.y, "Places", ratatui::style::Style::default());
    }
    fn widget_type_name(&self) -> &'static str {
        "Places"
    }
}

/// A Kitty picture keeps its pixels under a modal popup: placeholders are
/// text cells, the popup's cells replace them, and the runs the popup
/// breaks are mended. (Half blocks are only needed where the picture sits
/// on top of text: Sixel and iTerm2.)
#[test]
fn kitty_picture_keeps_its_pixels_under_a_modal() {
    let _env = env_lock();
    std::env::remove_var(textual_rs::image::PROTOCOL_ENV);
    let mut app = TestApp::from_app(
        40,
        12,
        App::new(|| Box::new(FullScreenPic))
            .with_css(
                "FullScreenPic { layout-direction: vertical; } Image { width: 40; height: 12; } \
                 Places { width: 10; height: 3; }",
            )
            .with_image_protocol(ImageProtocol::Kitty),
    );
    app.ctx()
        .push_screen_deferred(Box::new(textual_rs::widget::screen::ModalScreen::new(
            Box::new(Places),
        )));
    app.process_event(textual_rs::event::AppEvent::RenderRequest);
    assert_eq!(app.ctx().screen_stack.len(), 2, "modal not pushed");
    let text = format!("{}", app.backend());
    assert!(text.contains("Places"), "popup hidden:\n{text}");
    let buf = app.buffer();
    let placeholders = (0..12)
        .flat_map(|y| (0..40).map(move |x| (x, y)))
        .filter(|&p| buf.cell(p).unwrap().symbol().contains('\u{10EEEE}'))
        .count();
    assert!(
        placeholders > 400,
        "picture turned to half blocks under the modal ({placeholders} placeholders)"
    );
}
