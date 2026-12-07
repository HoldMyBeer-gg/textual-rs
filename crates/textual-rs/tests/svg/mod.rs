//! Draw a terminal screen as an SVG picture, for the screenshots in the
//! README. Each cell is 10 by 20 units. Backgrounds are rectangles; block
//! elements, box-drawing lines and braille dots are drawn as shapes, so they
//! join up whatever font the viewer has; everything else is text, at a size
//! where the usual monospace advance (0.6 em) is one cell.

use std::fmt::Write;

use ratatui::buffer::{Buffer, Cell};
use ratatui::style::{Color, Modifier};

/// The size of one terminal cell in the picture.
pub const CELL_W: f32 = 10.0;
pub const CELL_H: f32 = 20.0;

/// The colours a cell in the terminal's default colours is drawn in.
#[derive(Clone, Copy)]
pub struct Defaults {
    pub fg: (u8, u8, u8),
    pub bg: (u8, u8, u8),
}

impl Defaults {
    /// textual-dark's `$foreground` on `$background`.
    pub const TEXTUAL_DARK: Self = Self {
        fg: (0xE0, 0xE0, 0xE0),
        bg: (0x12, 0x12, 0x12),
    };
}

type Rgb = (u8, u8, u8);

fn rgb(color: Color, default: Rgb) -> Rgb {
    match color {
        Color::Rgb(r, g, b) => (r, g, b),
        Color::Reset => default,
        // xterm's sixteen colours.
        Color::Black => (0, 0, 0),
        Color::Red => (205, 0, 0),
        Color::Green => (0, 205, 0),
        Color::Yellow => (205, 205, 0),
        Color::Blue => (0, 0, 238),
        Color::Magenta => (205, 0, 205),
        Color::Cyan => (0, 205, 205),
        Color::Gray => (229, 229, 229),
        Color::DarkGray => (127, 127, 127),
        Color::LightRed => (255, 0, 0),
        Color::LightGreen => (0, 255, 0),
        Color::LightYellow => (255, 255, 0),
        Color::LightBlue => (92, 92, 255),
        Color::LightMagenta => (255, 0, 255),
        Color::LightCyan => (0, 255, 255),
        Color::White => (255, 255, 255),
        Color::Indexed(i) => indexed(i),
    }
}

/// xterm's 256-colour palette.
fn indexed(i: u8) -> Rgb {
    const NAMED: [Color; 16] = [
        Color::Black,
        Color::Red,
        Color::Green,
        Color::Yellow,
        Color::Blue,
        Color::Magenta,
        Color::Cyan,
        Color::Gray,
        Color::DarkGray,
        Color::LightRed,
        Color::LightGreen,
        Color::LightYellow,
        Color::LightBlue,
        Color::LightMagenta,
        Color::LightCyan,
        Color::White,
    ];
    match i {
        0..=15 => rgb(NAMED[i as usize], (0, 0, 0)),
        16..=231 => {
            let level = |n: u8| if n == 0 { 0 } else { 55 + 40 * n };
            let i = i - 16;
            (level(i / 36), level(i / 6 % 6), level(i % 6))
        }
        _ => {
            let grey = 8 + 10 * (i - 232);
            (grey, grey, grey)
        }
    }
}

fn hex((r, g, b): Rgb) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// A number as SVG wants it: no trailing zeros.
fn num(n: f32) -> String {
    let text = format!("{n:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// How a cell's text is drawn, once reverse and dim are worked out.
#[derive(Clone, Copy, PartialEq)]
struct Look {
    fg: Rgb,
    bg: Rgb,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
}

fn look(cell: &Cell, defaults: Defaults) -> Look {
    let mut fg = rgb(cell.fg, defaults.fg);
    let mut bg = rgb(cell.bg, defaults.bg);
    if cell.modifier.contains(Modifier::REVERSED) {
        std::mem::swap(&mut fg, &mut bg);
    }
    if cell.modifier.contains(Modifier::DIM) {
        let half = |a: u8, b: u8| ((u16::from(a) + u16::from(b)) / 2) as u8;
        fg = (half(fg.0, bg.0), half(fg.1, bg.1), half(fg.2, bg.2));
    }
    Look {
        fg,
        bg,
        bold: cell.modifier.contains(Modifier::BOLD),
        italic: cell.modifier.contains(Modifier::ITALIC),
        underline: cell.modifier.contains(Modifier::UNDERLINED),
        strike: cell.modifier.contains(Modifier::CROSSED_OUT),
    }
}

/// A rectangle waiting to be written, in case the next one carries on from
/// it.
struct Bar {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    fill: Rgb,
    more: String,
}

/// The shapes of one picture, by how they are drawn.
#[derive(Default)]
struct Shapes {
    /// Rectangles with sharp edges: backgrounds, blocks and straight lines.
    rects: String,
    last: Option<Bar>,
    /// Stroked curves: round corners.
    paths: String,
    /// Braille dots.
    dots: String,
}

impl Shapes {
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, fill: Rgb) {
        self.rect_with(x, y, w, h, fill, "");
    }

    /// Add a rectangle. One that carries on to the right of the last, the
    /// same height and colour, widens it instead: a row of half blocks or a
    /// border's edge is one rectangle, not one a cell.
    fn rect_with(&mut self, x: f32, y: f32, w: f32, h: f32, fill: Rgb, more: &str) {
        if let Some(last) = &mut self.last {
            let joins = last.y == y
                && last.h == h
                && last.fill == fill
                && last.more == more
                && (last.x + last.w - x).abs() < 0.01;
            if joins {
                last.w += w;
                return;
            }
        }
        self.flush();
        self.last = Some(Bar {
            x,
            y,
            w,
            h,
            fill,
            more: more.to_string(),
        });
    }

    /// Write the rectangle that was waiting.
    fn flush(&mut self) {
        if let Some(bar) = self.last.take() {
            write!(
                self.rects,
                r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{}"{}/>"#,
                num(bar.x),
                num(bar.y),
                num(bar.w),
                num(bar.h),
                hex(bar.fill),
                bar.more
            )
            .unwrap();
        }
    }
}

/// The weight of one arm of a box-drawing character.
#[derive(Clone, Copy, PartialEq)]
enum Arm {
    None,
    Light,
    Heavy,
    Double,
}

/// The arms of a box-drawing character: up, right, down, left.
fn arms(ch: char) -> Option<[Arm; 4]> {
    let code = match ch {
        '─' => "0101",
        '│' => "1010",
        '┌' => "0110",
        '┐' => "0011",
        '└' => "1100",
        '┘' => "1001",
        '├' => "1110",
        '┤' => "1011",
        '┬' => "0111",
        '┴' => "1101",
        '┼' => "1111",
        '━' => "0202",
        '┃' => "2020",
        '┏' => "0220",
        '┓' => "0022",
        '┗' => "2200",
        '┛' => "2002",
        '┣' => "2220",
        '┫' => "2022",
        '┳' => "0222",
        '┻' => "2202",
        '╋' => "2222",
        '┿' => "1212",
        '═' => "0303",
        '║' => "3030",
        '╔' => "0330",
        '╗' => "0033",
        '╚' => "3300",
        '╝' => "3003",
        '╴' => "0001",
        '╵' => "1000",
        '╶' => "0100",
        '╷' => "0010",
        '╸' => "0002",
        '╹' => "2000",
        '╺' => "0200",
        '╻' => "0020",
        _ => return None,
    };
    let arm = |i: usize| match code.as_bytes()[i] {
        b'1' => Arm::Light,
        b'2' => Arm::Heavy,
        b'3' => Arm::Double,
        _ => Arm::None,
    };
    Some([arm(0), arm(1), arm(2), arm(3)])
}

/// The middle of a cell, where box-drawing lines meet.
const MID_X: f32 = CELL_W / 2.0;
const MID_Y: f32 = CELL_H / 2.0;

fn thickness(arm: Arm) -> f32 {
    if arm == Arm::Heavy {
        4.0
    } else {
        2.0
    }
}

/// Draw a box-drawing character whose cell has its corner at `(x, y)`.
fn box_lines(shapes: &mut Shapes, [up, right, down, left]: [Arm; 4], x: f32, y: f32, fill: Rgb) {
    if [up, right, down, left].contains(&Arm::Double) {
        return double_lines(shapes, [up, right, down, left], x, y, fill);
    }
    // Each arm runs from its edge to just past the middle, so that arms
    // meeting there make a closed joint. Two arms in a line are one bar.
    if left != Arm::None && left == right {
        let t = thickness(left);
        shapes.rect(x, y + MID_Y - t / 2.0, CELL_W, t, fill);
    } else {
        if left != Arm::None {
            let t = thickness(left);
            shapes.rect(x, y + MID_Y - t / 2.0, MID_X + t / 2.0, t, fill);
        }
        if right != Arm::None {
            let t = thickness(right);
            let from = MID_X - t / 2.0;
            shapes.rect(x + from, y + MID_Y - t / 2.0, CELL_W - from, t, fill);
        }
    }
    if up != Arm::None && up == down {
        let t = thickness(up);
        shapes.rect(x + MID_X - t / 2.0, y, t, CELL_H, fill);
    } else {
        if up != Arm::None {
            let t = thickness(up);
            shapes.rect(x + MID_X - t / 2.0, y, t, MID_Y + t / 2.0, fill);
        }
        if down != Arm::None {
            let t = thickness(down);
            let from = MID_Y - t / 2.0;
            shapes.rect(x + MID_X - t / 2.0, y + from, t, CELL_H - from, fill);
        }
    }
}

/// Double lines: two bars 2 thick, 2 apart. Straight runs and corners.
fn double_lines(shapes: &mut Shapes, [up, right, down, left]: [Arm; 4], x: f32, y: f32, fill: Rgb) {
    let on = |arm: Arm| arm != Arm::None;
    // Where the two bars sit, either side of the middle.
    let (x1, x2) = (MID_X - 3.0, MID_X + 1.0);
    let (y1, y2) = (MID_Y - 3.0, MID_Y + 1.0);
    if on(left) && on(right) {
        shapes.rect(x, y + y1, CELL_W, 2.0, fill);
        shapes.rect(x, y + y2, CELL_W, 2.0, fill);
    } else if on(up) && on(down) {
        shapes.rect(x + x1, y, 2.0, CELL_H, fill);
        shapes.rect(x + x2, y, 2.0, CELL_H, fill);
    } else {
        // A corner: the outer bars meet at the far side of the middle, the
        // inner bars at the near side.
        let (outer_x, inner_x) = if on(right) { (x1, x2) } else { (x2, x1) };
        let (outer_y, inner_y) = if on(down) { (y1, y2) } else { (y2, y1) };
        for (bar_x, bar_y) in [(outer_x, outer_y), (inner_x, inner_y)] {
            if on(right) {
                shapes.rect(x + bar_x, y + bar_y, CELL_W - bar_x, 2.0, fill);
            } else {
                shapes.rect(x, y + bar_y, bar_x + 2.0, 2.0, fill);
            }
            if on(down) {
                shapes.rect(x + bar_x, y + bar_y, 2.0, CELL_H - bar_y, fill);
            } else {
                shapes.rect(x + bar_x, y, 2.0, bar_y + 2.0, fill);
            }
        }
    }
}

/// Whether `ch` is drawn as shapes: the characters that must line up with
/// their neighbours.
fn is_shape(ch: char) -> bool {
    matches!(ch, '\u{2580}'..='\u{259F}' | '\u{2801}'..='\u{28FF}')
        || matches!(ch, '╭' | '╮' | '╯' | '╰')
        || matches!(
            ch,
            '╌' | '┄' | '┈' | '╍' | '┅' | '┉' | '╎' | '┆' | '┊' | '╏' | '┇' | '┋'
        )
        || arms(ch).is_some()
}

/// Draw `ch`, one of the [`is_shape`] characters, as shapes.
fn glyph(shapes: &mut Shapes, ch: char, x: f32, y: f32, fill: Rgb) {
    // Eighths of a cell, to the nearest whole unit: a line a fraction of a
    // unit thick is drawn blurred or not at all.
    let across = |n: u32| (n as f32 * CELL_W / 8.0).round().max(1.0);
    let down = |n: u32| (n as f32 * CELL_H / 8.0).round().max(1.0);
    match ch {
        '▀' => shapes.rect(x, y, CELL_W, MID_Y, fill),
        // Lower one eighth to full block.
        '▁'..='█' => {
            let h = down(ch as u32 - 0x2580);
            shapes.rect(x, y + CELL_H - h, CELL_W, h, fill);
        }
        // Left seven eighths down to left one eighth.
        '▉'..='▏' => {
            let w = across(0x2590 - ch as u32);
            shapes.rect(x, y, w, CELL_H, fill);
        }
        '▐' => shapes.rect(x + MID_X, y, MID_X, CELL_H, fill),
        '░' | '▒' | '▓' => {
            let opacity = (ch as u32 - 0x2590) as f32 * 0.25;
            let more = format!(r#" fill-opacity="{}""#, num(opacity));
            shapes.rect_with(x, y, CELL_W, CELL_H, fill, &more);
        }
        '▔' => shapes.rect(x, y, CELL_W, down(1), fill),
        '▕' => shapes.rect(x + CELL_W - across(1), y, across(1), CELL_H, fill),
        '▖'..='▟' => {
            // Quadrants: upper left, upper right, lower left, lower right.
            const MASKS: [u8; 10] = [
                0b0100, 0b1000, 0b0001, 0b1101, 0b1001, 0b0111, 0b1011, 0b0010, 0b0110, 0b1110,
            ];
            let mask = MASKS[(ch as u32 - 0x2596) as usize];
            for (bit, qx, qy) in [
                (1, 0.0, 0.0),
                (2, MID_X, 0.0),
                (4, 0.0, MID_Y),
                (8, MID_X, MID_Y),
            ] {
                if mask & bit != 0 {
                    shapes.rect(x + qx, y + qy, MID_X, MID_Y, fill);
                }
            }
        }
        '╭' | '╮' | '╯' | '╰' => {
            // From the top or bottom edge, round the middle, to a side.
            let (from_y, turn_y) = if matches!(ch, '╭' | '╮') {
                (y + CELL_H, y + MID_Y + 5.0)
            } else {
                (y, y + MID_Y - 5.0)
            };
            let to_x = if matches!(ch, '╭' | '╰') {
                x + CELL_W
            } else {
                x
            };
            let (mx, my) = (x + MID_X, y + MID_Y);
            write!(
                shapes.paths,
                r#"<path d="M{},{} V{} Q{},{} {},{}" stroke="{}"/>"#,
                num(mx),
                num(from_y),
                num(turn_y),
                num(mx),
                num(my),
                num(to_x),
                num(my),
                hex(fill)
            )
            .unwrap();
        }
        // Dashed lines: two, three or four dashes to a cell.
        '╌' | '┄' | '┈' | '╍' | '┅' | '┉' | '╎' | '┆' | '┊' | '╏' | '┇' | '┋' =>
        {
            let dashes = match ch {
                '╌' | '╍' | '╎' | '╏' => 2,
                '┄' | '┅' | '┆' | '┇' => 3,
                _ => 4,
            };
            let t = if matches!(ch, '╍' | '┅' | '┉' | '╏' | '┇' | '┋') {
                4.0
            } else {
                2.0
            };
            let across = matches!(ch, '╌' | '┄' | '┈' | '╍' | '┅' | '┉');
            let step = if across { CELL_W } else { CELL_H } / dashes as f32;
            for i in 0..dashes {
                let at = (i as f32 + 0.2) * step;
                if across {
                    shapes.rect(x + at, y + MID_Y - t / 2.0, step * 0.6, t, fill);
                } else {
                    shapes.rect(x + MID_X - t / 2.0, y + at, t, step * 0.6, fill);
                }
            }
        }
        '\u{2801}'..='\u{28FF}' => {
            let bits = ch as u32 - 0x2800;
            // Dots 1 to 8: down the left column, down the right, then the
            // bottom row.
            const DOTS: [(f32, f32); 8] = [
                (0.0, 0.0),
                (0.0, 1.0),
                (0.0, 2.0),
                (1.0, 0.0),
                (1.0, 1.0),
                (1.0, 2.0),
                (0.0, 3.0),
                (1.0, 3.0),
            ];
            for (i, (col, row)) in DOTS.iter().enumerate() {
                if bits & (1 << i) != 0 {
                    write!(
                        shapes.dots,
                        r#"<circle cx="{}" cy="{}" r="1.5" fill="{}"/>"#,
                        num(x + (col + 0.5) * MID_X),
                        num(y + (row + 0.5) * CELL_H / 4.0),
                        hex(fill)
                    )
                    .unwrap();
                }
            }
        }
        _ => {
            if let Some(arms) = arms(ch) {
                box_lines(shapes, arms, x, y, fill);
            }
        }
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The screen in `buf` as an SVG document.
pub fn render(buf: &Buffer, defaults: Defaults) -> String {
    let (cols, rows) = (buf.area.width, buf.area.height);
    let (w, h) = (f32::from(cols) * CELL_W, f32::from(rows) * CELL_H);
    let mut shapes = Shapes::default();
    let mut text = String::new();

    for row in 0..rows {
        let y = f32::from(row) * CELL_H;
        let looks: Vec<Look> = (0..cols)
            .map(|col| look(&buf[(col, row)], defaults))
            .collect();

        // Backgrounds, a rectangle to each run of one colour.
        let mut col = 0;
        while col < cols {
            let bg = looks[col as usize].bg;
            let start = col;
            while col < cols && looks[col as usize].bg == bg {
                col += 1;
            }
            if bg != defaults.bg {
                let x = f32::from(start) * CELL_W;
                shapes.rect(x, y, f32::from(col - start) * CELL_W, CELL_H, bg);
            }
        }

        // What is left to draw as text once the shapes are taken out: a
        // character to a cell, a space where there is nothing.
        let mut letters: Vec<char> = Vec::with_capacity(cols as usize);
        let mut wide_tail = false;
        for col in 0..cols {
            let symbol = buf[(col, row)].symbol();
            let ch = symbol.chars().next().unwrap_or(' ');
            let single = symbol.chars().count() == 1;
            let x = f32::from(col) * CELL_W;
            if wide_tail {
                // The second cell of a wide character.
                wide_tail = false;
                letters.push('\0');
            } else if single && is_shape(ch) {
                // A shape in its background's colour would not show.
                let look = looks[col as usize];
                if look.fg != look.bg {
                    glyph(&mut shapes, ch, x, y, look.fg);
                }
                letters.push(' ');
            } else {
                wide_tail = unicode_width::UnicodeWidthStr::width(symbol) > 1;
                letters.push(ch);
            }
        }

        // Text, a run to each stretch of one look. A single space takes any
        // look; a wider gap ends the run, so the next word is placed afresh.
        let mut col = 0usize;
        while col < letters.len() {
            if letters[col] == ' ' {
                col += 1;
                continue;
            }
            let start = col;
            let style = looks[col];
            let mut end = col + 1;
            let mut next = end;
            while next < letters.len() && next - end < 2 {
                if letters[next] == ' ' {
                    next += 1;
                } else if looks[next] == style {
                    next += 1;
                    end = next;
                } else {
                    break;
                }
            }
            let run: String = (start..end)
                .filter(|&i| letters[i] != '\0')
                .map(|i| {
                    // Characters of more than one code point keep them all.
                    let symbol = buf[(i as u16, row)].symbol();
                    if letters[i] == ' ' {
                        " ".to_string()
                    } else {
                        symbol.to_string()
                    }
                })
                .collect();
            write!(
                text,
                r#"<text x="{}" y="{}" textLength="{}" fill="{}""#,
                num(start as f32 * CELL_W),
                num(y + 15.0),
                num((end - start) as f32 * CELL_W),
                hex(style.fg)
            )
            .unwrap();
            if style.bold {
                text.push_str(r#" font-weight="bold""#);
            }
            if style.italic {
                text.push_str(r#" font-style="italic""#);
            }
            let lines: Vec<&str> = [
                style.underline.then_some("underline"),
                style.strike.then_some("line-through"),
            ]
            .into_iter()
            .flatten()
            .collect();
            if !lines.is_empty() {
                write!(text, r#" text-decoration="{}""#, lines.join(" ")).unwrap();
            }
            write!(text, ">{}</text>", escape(&run)).unwrap();
            col = end;
        }
    }

    shapes.flush();
    let (w, h) = (num(w), num(h));
    format!(
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" xml:space="preserve">"#,
            "\n",
            r#"<rect width="{w}" height="{h}" fill="{bg}"/>"#,
            "\n",
            r#"<g shape-rendering="crispEdges">{rects}</g>"#,
            "\n",
            r#"<g fill="none" stroke-width="2">{paths}</g>"#,
            "\n",
            "<g>{dots}</g>\n",
            r#"<g font-family="ui-monospace, 'SF Mono', Menlo, Consolas, 'DejaVu Sans Mono', 'Liberation Mono', monospace" font-size="16.6">{text}</g>"#,
            "\n</svg>\n"
        ),
        w = w,
        h = h,
        bg = hex(defaults.bg),
        rects = shapes.rects,
        paths = shapes.paths,
        dots = shapes.dots,
        text = text,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;
    use ratatui::style::Style;

    const RED: Color = Color::Rgb(255, 0, 0);
    const BLUE: Color = Color::Rgb(0, 0, 255);

    fn screen(w: u16, h: u16) -> Buffer {
        Buffer::empty(Rect::new(0, 0, w, h))
    }

    fn draw(buf: &Buffer) -> String {
        render(buf, Defaults::TEXTUAL_DARK)
    }

    #[test]
    fn picture_is_ten_by_twenty_to_a_cell_on_the_default_background() {
        let svg = draw(&screen(3, 2));
        assert!(svg.starts_with("<svg "), "{svg}");
        assert!(svg.contains(r#"viewBox="0 0 30 40""#), "{svg}");
        assert!(
            svg.contains(r##"<rect width="30" height="40" fill="#121212"/>"##),
            "{svg}"
        );
        assert!(svg.trim_end().ends_with("</svg>"));
    }

    #[test]
    fn neighbouring_cells_of_one_background_share_a_rectangle() {
        let mut buf = screen(4, 2);
        buf.set_string(0, 1, "  ", Style::default().bg(RED));
        buf.set_string(2, 1, " ", Style::default().bg(BLUE));
        let svg = draw(&buf);
        assert!(
            svg.contains(r##"<rect x="0" y="20" width="20" height="20" fill="#ff0000"/>"##),
            "{svg}"
        );
        assert!(
            svg.contains(r##"<rect x="20" y="20" width="10" height="20" fill="#0000ff"/>"##),
            "{svg}"
        );
        // The last cell is the default background: the page already is.
        assert_eq!(svg.matches("<rect").count(), 3, "{svg}");
    }

    #[test]
    fn a_word_is_one_text_run_stretched_over_its_cells() {
        let mut buf = screen(10, 1);
        buf.set_string(2, 0, "hi there", Style::default().fg(RED));
        let svg = draw(&buf);
        assert!(
            svg.contains(r##"<text x="20" y="15" textLength="80" fill="#ff0000">hi there</text>"##),
            "{svg}"
        );
    }

    #[test]
    fn a_wide_gap_starts_a_new_run_so_columns_stay_put() {
        // Not every SVG renderer honours textLength: without it a long run
        // drifts, so words two or more cells apart are placed one by one.
        let mut buf = screen(12, 1);
        buf.set_string(0, 0, "ab  cd e", Style::default());
        let svg = draw(&buf);
        assert!(
            svg.contains(r#"<text x="0" y="15" textLength="20""#),
            "{svg}"
        );
        assert!(
            svg.contains(r#"<text x="40" y="15" textLength="40""#),
            "{svg}"
        );
        assert!(svg.contains(">cd e</text>"), "{svg}");
    }

    #[test]
    fn a_change_of_style_starts_a_new_run() {
        let mut buf = screen(10, 1);
        buf.set_string(0, 0, "ab", Style::default().fg(RED));
        buf.set_string(
            2,
            0,
            "cd",
            Style::default().fg(RED).add_modifier(Modifier::BOLD),
        );
        let svg = draw(&buf);
        assert!(
            svg.contains(r##"textLength="20" fill="#ff0000">ab</text>"##),
            "{svg}"
        );
        assert!(
            svg.contains(
                r##"<text x="20" y="15" textLength="20" fill="#ff0000" font-weight="bold">cd</text>"##
            ),
            "{svg}"
        );
    }

    #[test]
    fn default_colours_and_markup_characters() {
        let mut buf = screen(5, 1);
        buf.set_string(0, 0, "<&>", Style::default());
        let svg = draw(&buf);
        assert!(
            svg.contains(r##"fill="#e0e0e0">&lt;&amp;&gt;</text>"##),
            "{svg}"
        );
    }

    #[test]
    fn reversed_text_swaps_its_colours() {
        let mut buf = screen(2, 1);
        buf.set_string(
            0,
            0,
            "x",
            Style::default()
                .fg(RED)
                .bg(BLUE)
                .add_modifier(Modifier::REVERSED),
        );
        let svg = draw(&buf);
        assert!(
            svg.contains(r##"<rect x="0" y="0" width="10" height="20" fill="#ff0000"/>"##),
            "{svg}"
        );
        assert!(svg.contains(r##"fill="#0000ff">x</text>"##), "{svg}");
    }

    #[test]
    fn dim_text_is_drawn_half_way_to_its_background() {
        let mut buf = screen(2, 1);
        buf.set_string(
            0,
            0,
            "x",
            Style::default()
                .fg(Color::Rgb(200, 100, 0))
                .bg(Color::Rgb(0, 0, 0))
                .add_modifier(Modifier::DIM),
        );
        assert!(draw(&buf).contains(r##"fill="#643200">x</text>"##));
    }

    #[test]
    fn underline_italic_and_strike() {
        let mut buf = screen(2, 1);
        buf.set_string(
            0,
            0,
            "x",
            Style::default()
                .add_modifier(Modifier::UNDERLINED | Modifier::ITALIC | Modifier::CROSSED_OUT),
        );
        let svg = draw(&buf);
        assert!(
            svg.contains(
                r#"font-style="italic" text-decoration="underline line-through">x</text>"#
            ),
            "{svg}"
        );
    }

    #[test]
    fn half_blocks_are_rectangles_not_text() {
        let mut buf = screen(2, 2);
        buf.set_string(1, 1, "▀", Style::default().fg(RED));
        buf.set_string(0, 0, "▄", Style::default().fg(BLUE));
        let svg = draw(&buf);
        assert!(
            svg.contains(r##"<rect x="10" y="20" width="10" height="10" fill="#ff0000"/>"##),
            "{svg}"
        );
        assert!(
            svg.contains(r##"<rect x="0" y="10" width="10" height="10" fill="#0000ff"/>"##),
            "{svg}"
        );
        assert!(!svg.contains("<text"), "{svg}");
    }

    #[test]
    fn a_run_of_one_shape_is_one_rectangle() {
        let mut buf = screen(4, 1);
        buf.set_string(0, 0, "───", Style::default().fg(RED));
        let svg = draw(&buf);
        assert!(
            svg.contains(r##"<rect x="0" y="9" width="30" height="2" fill="#ff0000"/>"##),
            "{svg}"
        );
        assert_eq!(svg.matches("<rect").count(), 2, "{svg}");
    }

    #[test]
    fn a_shape_in_its_own_background_colour_is_left_out() {
        let mut buf = screen(2, 1);
        buf.set_string(0, 0, "▀█", Style::default().fg(RED).bg(RED));
        let svg = draw(&buf);
        // The page, and the background the two cells share.
        assert_eq!(svg.matches("<rect").count(), 2, "{svg}");
    }

    #[test]
    fn eighth_blocks_and_quadrants() {
        let mut buf = screen(4, 1);
        buf.set_string(0, 0, "▁▊▕▚", Style::default().fg(RED));
        let svg = draw(&buf);
        // Lower one eighth, left three quarters, right one eighth: each a
        // whole number of units, so thin lines stay sharp.
        assert!(
            svg.contains(r#"<rect x="0" y="17" width="10" height="3""#),
            "{svg}"
        );
        assert!(
            svg.contains(r#"<rect x="10" y="0" width="8" height="20""#),
            "{svg}"
        );
        assert!(
            svg.contains(r#"<rect x="29" y="0" width="1" height="20""#),
            "{svg}"
        );
        // Upper left and lower right quadrants.
        assert!(
            svg.contains(r#"<rect x="30" y="0" width="5" height="10""#),
            "{svg}"
        );
        assert!(
            svg.contains(r#"<rect x="35" y="10" width="5" height="10""#),
            "{svg}"
        );
    }

    #[test]
    fn box_lines_meet_in_the_middle_of_the_cell() {
        let mut buf = screen(3, 1);
        buf.set_string(0, 0, "─│━", Style::default().fg(RED));
        let svg = draw(&buf);
        // A light line is 2 thick, a heavy one 4, through the cell's centre.
        assert!(
            svg.contains(r#"<rect x="0" y="9" width="10" height="2""#),
            "{svg}"
        );
        assert!(
            svg.contains(r#"<rect x="14" y="0" width="2" height="20""#),
            "{svg}"
        );
        assert!(
            svg.contains(r#"<rect x="20" y="8" width="10" height="4""#),
            "{svg}"
        );
        assert!(!svg.contains("<text"), "{svg}");
    }

    #[test]
    fn a_corner_has_only_its_two_arms() {
        let mut buf = screen(1, 1);
        buf.set_string(0, 0, "┌", Style::default().fg(RED));
        let svg = draw(&buf);
        // Right arm and down arm, each starting at the centre.
        assert!(
            svg.contains(r#"<rect x="4" y="9" width="6" height="2""#),
            "{svg}"
        );
        assert!(
            svg.contains(r#"<rect x="4" y="9" width="2" height="11""#),
            "{svg}"
        );
        assert_eq!(svg.matches("<rect").count(), 3, "{svg}");
    }

    #[test]
    fn round_corners_are_curves() {
        let mut buf = screen(2, 1);
        buf.set_string(1, 0, "╭", Style::default().fg(RED));
        let svg = draw(&buf);
        assert!(
            svg.contains(r##"<path d="M15,20 V15 Q15,10 20,10" stroke="#ff0000"/>"##),
            "{svg}"
        );
    }

    #[test]
    fn braille_dots_are_circles() {
        let mut buf = screen(1, 1);
        // Dots 1 and 8: top left and bottom right.
        buf.set_string(0, 0, "\u{2881}", Style::default().fg(RED));
        let svg = draw(&buf);
        assert!(
            svg.contains(r##"<circle cx="2.5" cy="2.5" r="1.5" fill="#ff0000"/>"##),
            "{svg}"
        );
        assert!(
            svg.contains(r##"<circle cx="7.5" cy="17.5" r="1.5" fill="#ff0000"/>"##),
            "{svg}"
        );
        assert_eq!(svg.matches("<circle").count(), 2, "{svg}");
    }

    #[test]
    fn named_terminal_colours_have_values() {
        let mut buf = screen(1, 1);
        buf.set_string(0, 0, "x", Style::default().fg(Color::Yellow));
        let svg = draw(&buf);
        assert!(svg.contains(r##"fill="#cdcd00">x</text>"##), "{svg}");
    }
}
