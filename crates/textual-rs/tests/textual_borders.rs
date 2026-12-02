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
