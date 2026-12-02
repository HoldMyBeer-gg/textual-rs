//! Borders drawn the way Python Textual draws them: its BORDER_CHARS and
//! BORDER_LOCATIONS tables (textual/_border.py), cell by cell.
//!
//! A location says whose colours a border cell uses: 0 the widget's
//! background, 1 the parent's background, 2 and 3 reversed blends of the two.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use textual_rs::css::{paint_chrome, BorderStyle, ComputedStyle, Stylesheet, TcssColor};

const PARENT: Color = Color::Rgb(10, 10, 10);
const WIDGET: Color = Color::Rgb(30, 30, 30);
const BORDER: Color = Color::Rgb(1, 120, 212);

/// Paint a 6x3 widget at (1, 1) on an 8x5 parent filled with PARENT.
fn draw(border: BorderStyle) -> (Buffer, Rect) {
    let mut buf = Buffer::empty(Rect::new(0, 0, 8, 5));
    for cell in buf.content.iter_mut() {
        cell.set_bg(PARENT);
    }
    let cs = ComputedStyle {
        background: TcssColor::Rgb(30, 30, 30),
        color: TcssColor::Rgb(224, 224, 224),
        border,
        border_color: Some(TcssColor::Rgb(1, 120, 212)),
        ..ComputedStyle::default()
    };
    let inner = paint_chrome(&cs, Rect::new(1, 1, 6, 3), &mut buf);
    (buf, inner)
}

/// Symbol, foreground and background at (x, y).
fn at(buf: &Buffer, x: u16, y: u16) -> (String, Color, Color) {
    let c = buf.cell((x, y)).unwrap();
    (c.symbol().to_string(), c.fg, c.bg)
}

fn s(sym: &str, fg: Color, bg: Color) -> (String, Color, Color) {
    (sym.to_string(), fg, bg)
}

#[test]
fn tall_matches_textual() {
    let (buf, inner) = draw(BorderStyle::Tall);
    // Left column, location 2: the parent's colour in front, the border
    // colour behind, so a thin bar sits on the inside edge, all rows.
    for y in 1..=3 {
        assert_eq!(at(&buf, 1, y), s("▊", PARENT, BORDER), "left at row {y}");
        // Right column, location 1: border colour on the parent.
        assert_eq!(at(&buf, 6, y), s("▎", BORDER, PARENT), "right at row {y}");
    }
    // Top and bottom, location 0: thin lines on the widget's own colour.
    for x in 2..=5 {
        assert_eq!(at(&buf, x, 1), s("▔", BORDER, WIDGET), "top at {x}");
        assert_eq!(at(&buf, x, 3), s("▁", BORDER, WIDGET), "bottom at {x}");
    }
    assert_eq!(inner, Rect::new(2, 2, 4, 1));
}

#[test]
fn inner_matches_textual() {
    let (buf, _) = draw(BorderStyle::Inner);
    // Every cell location 1: quadrant blocks in the border colour on the parent.
    assert_eq!(at(&buf, 1, 1), s("▗", BORDER, PARENT));
    assert_eq!(at(&buf, 3, 1), s("▄", BORDER, PARENT));
    assert_eq!(at(&buf, 6, 1), s("▖", BORDER, PARENT));
    assert_eq!(at(&buf, 1, 2), s("▐", BORDER, PARENT));
    assert_eq!(at(&buf, 6, 2), s("▌", BORDER, PARENT));
    assert_eq!(at(&buf, 1, 3), s("▝", BORDER, PARENT));
    assert_eq!(at(&buf, 3, 3), s("▀", BORDER, PARENT));
    assert_eq!(at(&buf, 6, 3), s("▘", BORDER, PARENT));
}

#[test]
fn wide_matches_textual() {
    let (buf, _) = draw(BorderStyle::Wide);
    assert_eq!(at(&buf, 1, 1), s("▁", BORDER, PARENT));
    assert_eq!(at(&buf, 1, 2), s("▎", BORDER, WIDGET));
    // Location 3: the widget's colour in front, the border colour behind.
    assert_eq!(at(&buf, 6, 2), s("▊", WIDGET, BORDER));
    assert_eq!(at(&buf, 3, 3), s("▔", BORDER, PARENT));
}

#[test]
fn box_drawing_borders_sit_on_the_widget() {
    let (buf, _) = draw(BorderStyle::Rounded);
    assert_eq!(at(&buf, 1, 1), s("╭", BORDER, WIDGET));
    let (buf, _) = draw(BorderStyle::Dashed);
    assert_eq!(at(&buf, 3, 1), s("╍", BORDER, WIDGET));
    assert_eq!(at(&buf, 1, 2), s("╏", BORDER, WIDGET));
}

#[test]
fn every_textual_border_name_parses() {
    for name in [
        "ascii", "blank", "dashed", "double", "heavy", "hidden", "hkey", "inner", "none", "outer",
        "panel", "round", "solid", "tall", "thick", "vkey", "wide", "block", "tab",
    ] {
        let (_, errors) = Stylesheet::parse(&format!("Label {{ border: {name} red; }}"));
        assert!(errors.is_empty(), "{name}: {errors:?}");
    }
}

#[test]
fn top_and_bottom_edges_alone_span_the_full_width() {
    // Textual's Button: border: none; border-top: tall A; border-bottom: tall B.
    // With no side borders, the top and bottom rows are the edge's middle
    // character all the way across, each in its own colour.
    let (sheet, errors) = Stylesheet::parse(
        "Label { border: none; border-top: tall #FF0000; border-bottom: tall #0000FF; }",
    );
    assert!(errors.is_empty(), "{errors:?}");
    let mut cs = ComputedStyle {
        background: TcssColor::Rgb(30, 30, 30),
        ..ComputedStyle::default()
    };
    for rule in &sheet.rules {
        cs.apply_declarations(&rule.declarations);
    }
    let mut buf = Buffer::empty(Rect::new(0, 0, 8, 5));
    for cell in buf.content.iter_mut() {
        cell.set_bg(PARENT);
    }
    let inner = paint_chrome(&cs, Rect::new(1, 1, 6, 3), &mut buf);
    let red = Color::Rgb(255, 0, 0);
    let blue = Color::Rgb(0, 0, 255);
    for x in 1..=6 {
        assert_eq!(at(&buf, x, 1), s("▔", red, WIDGET), "top at {x}");
        assert_eq!(at(&buf, x, 3), s("▁", blue, WIDGET), "bottom at {x}");
    }
    // No side borders: the middle row is all content.
    assert_eq!(inner, Rect::new(1, 2, 6, 1));
}

#[test]
fn border_shorthand_resets_the_edges() {
    // A later `border` replaces earlier per-edge borders, as in CSS.
    let (sheet, errors) =
        Stylesheet::parse("Label { border-top: tall #FF0000; border: round #00FF00; }");
    assert!(errors.is_empty(), "{errors:?}");
    let mut cs = ComputedStyle::default();
    for rule in &sheet.rules {
        cs.apply_declarations(&rule.declarations);
    }
    let mut buf = Buffer::empty(Rect::new(0, 0, 8, 5));
    paint_chrome(&cs, Rect::new(1, 1, 6, 3), &mut buf);
    assert_eq!(buf.cell((1, 1)).unwrap().symbol(), "╭");
    assert_eq!(buf.cell((3, 1)).unwrap().fg, Color::Rgb(0, 255, 0));
}
