//! Converts ComputedStyle → ratatui visual output.
//! Called by the render loop to paint backgrounds, borders, and provide text styles.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use super::types::{BorderStyle, ComputedStyle, TcssColor};

/// Convert a TcssColor to a ratatui Color.
pub fn to_ratatui_color(c: &TcssColor) -> Option<Color> {
    match c {
        TcssColor::Reset => None,
        TcssColor::Rgb(r, g, b) => Some(Color::Rgb(*r, *g, *b)),
        TcssColor::Rgba(r, g, b, _a) => Some(Color::Rgb(*r, *g, *b)),
        TcssColor::Named(name) => named_color(name),
        // Resolved against the background in the cascade; unresolved (no
        // background to contrast with) it is the terminal's default.
        TcssColor::Auto(_) => None,
    }
}

fn named_color(name: &str) -> Option<Color> {
    match name {
        "black" => Some(Color::Black),
        "red" => Some(Color::Red),
        "green" => Some(Color::Green),
        "yellow" => Some(Color::Yellow),
        "blue" => Some(Color::Blue),
        "magenta" => Some(Color::Magenta),
        "cyan" => Some(Color::Cyan),
        "white" => Some(Color::White),
        "gray" | "grey" => Some(Color::Gray),
        "darkgray" | "darkgrey" => Some(Color::DarkGray),
        _ => None,
    }
}

/// Build a ratatui Style from a ComputedStyle's color and background.
pub fn text_style(cs: &ComputedStyle) -> Style {
    let mut s = Style::default();
    if let Some(fg) = to_ratatui_color(&cs.color) {
        s = s.fg(fg);
    }
    if let Some(bg) = to_ratatui_color(&cs.background) {
        s = s.bg(bg);
    }
    if let Some(ts) = cs.text_style {
        s = s.add_modifier(ts.on).remove_modifier(ts.off);
    }
    s
}

/// Fill the entire area with the background color from a ComputedStyle.
pub fn fill_background(cs: &ComputedStyle, area: Rect, buf: &mut Buffer) {
    // An opaque background owns its cells, as in Textual: whatever was drawn
    // beneath (a screen under a modal, a sibling) is cleared, not only
    // recoloured. A translucent one keeps what's under it.
    let opaque = matches!(
        cs.background,
        TcssColor::Rgb(..) | TcssColor::Named(_) | TcssColor::Rgba(.., 255)
    );
    if let TcssColor::Rgba(r, g, b, a) = cs.background {
        if a < 255 {
            let text = match cs.color {
                TcssColor::Rgb(r, g, b) => Some(Color::Rgb(r, g, b)),
                _ => None,
            };
            blend_over(Color::Rgb(r, g, b), f64::from(a) / 255.0, text, area, buf);
            return;
        }
    }
    if let Some(bg) = to_ratatui_color(&cs.background) {
        for y in area.y..area.y + area.height {
            for x in area.x..area.x + area.width {
                if let Some(cell) = buf.cell_mut((x, y)) {
                    if opaque {
                        cell.reset();
                    }
                    cell.set_bg(bg);
                }
            }
        }
    }
}

/// A translucent background over what is already drawn, as Textual's
/// compositor does: each cell's colours move `alpha` of the way toward
/// `color` (Textual's truncating blend), and its symbol stays. Kitty
/// placeholder cells keep their foreground, which names the picture. Text
/// in the terminal's default colour is blended from `text` (the widget's
/// own colour) when there is one, and left alone when there isn't.
fn blend_over(color: Color, alpha: f64, text: Option<Color>, area: Rect, buf: &mut Buffer) {
    use super::design::Color as C;
    let Color::Rgb(r, g, b) = color else {
        return;
    };
    if alpha <= 0.0 {
        return;
    }
    let over = C::rgb(i64::from(r), i64::from(g), i64::from(b));
    let mix = |c: Color| {
        let (cr, cg, cb) = match c {
            Color::Rgb(cr, cg, cb) => (cr, cg, cb),
            // The terminal's default colour: nothing to blend from.
            Color::Reset => return color,
            // A named or indexed colour is the terminal's to pick: blend
            // from its usual value, so the text dims instead of vanishing.
            named => crate::canvas::color_to_rgb(named),
        };
        let m = C::rgb(i64::from(cr), i64::from(cg), i64::from(cb)).blend(over, alpha, None);
        Color::Rgb(m.r as u8, m.g as u8, m.b as u8)
    };
    for y in area.y..area.y + area.height {
        for x in area.x..area.x + area.width {
            if let Some(cell) = buf.cell_mut((x, y)) {
                cell.bg = mix(cell.bg);
                if !cell.symbol().contains('\u{10EEEE}') {
                    cell.fg = match (cell.fg, text) {
                        (Color::Reset, Some(text)) => mix(text),
                        (Color::Reset, None) => Color::Reset,
                        (fg, _) => mix(fg),
                    };
                }
            }
        }
    }
}

/// Python Textual's `BORDER_CHARS` and `BORDER_LOCATIONS` for a style
/// (textual/_border.py): the characters for the top, middle and bottom rows
/// (left, middle, right), and for each, whose colours it uses:
///
/// - 0: border colour on the widget's background
/// - 1: border colour on the parent's background
/// - 2: the parent's background in front of the border colour
/// - 3: the widget's background in front of the border colour
type BorderTable = ([[&'static str; 3]; 3], [[u8; 3]; 3]);

fn textual_border(style: BorderStyle) -> Option<BorderTable> {
    const ON_WIDGET: [[u8; 3]; 3] = [[0; 3]; 3];
    const ON_PARENT: [[u8; 3]; 3] = [[1; 3]; 3];
    const SIDE_BARS: [[u8; 3]; 3] = [[2, 0, 1]; 3];
    const WIDE: [[u8; 3]; 3] = [[1, 1, 1], [0, 1, 3], [1, 1, 1]];
    let blank = [[" "; 3]; 3];
    Some(match style {
        BorderStyle::None | BorderStyle::McguganBox => return None,
        BorderStyle::Blank | BorderStyle::Hidden => (blank, ON_WIDGET),
        BorderStyle::Ascii => (
            [["+", "-", "+"], ["|", " ", "|"], ["+", "-", "+"]],
            ON_WIDGET,
        ),
        BorderStyle::Rounded => (
            [["╭", "─", "╮"], ["│", " ", "│"], ["╰", "─", "╯"]],
            ON_WIDGET,
        ),
        BorderStyle::Solid => (
            [["┌", "─", "┐"], ["│", " ", "│"], ["└", "─", "┘"]],
            ON_WIDGET,
        ),
        BorderStyle::Double => (
            [["╔", "═", "╗"], ["║", " ", "║"], ["╚", "═", "╝"]],
            ON_WIDGET,
        ),
        BorderStyle::Dashed => (
            [["┏", "╍", "┓"], ["╏", " ", "╏"], ["┗", "╍", "┛"]],
            ON_WIDGET,
        ),
        BorderStyle::Heavy => (
            [["┏", "━", "┓"], ["┃", " ", "┃"], ["┗", "━", "┛"]],
            ON_WIDGET,
        ),
        BorderStyle::Inner => (
            [["▗", "▄", "▖"], ["▐", " ", "▌"], ["▝", "▀", "▘"]],
            ON_PARENT,
        ),
        BorderStyle::Outer => (
            [["▛", "▀", "▜"], ["▌", " ", "▐"], ["▙", "▄", "▟"]],
            ON_WIDGET,
        ),
        BorderStyle::Thick => (
            [["█", "▀", "█"], ["█", " ", "█"], ["█", "▄", "█"]],
            ON_WIDGET,
        ),
        BorderStyle::Block => (
            [["▄", "▄", "▄"], ["█", " ", "█"], ["▀", "▀", "▀"]],
            [[1, 1, 1], [0, 0, 0], [1, 1, 1]],
        ),
        BorderStyle::Hkey => (
            [["▔", "▔", "▔"], [" ", " ", " "], ["▁", "▁", "▁"]],
            ON_WIDGET,
        ),
        BorderStyle::Vkey => (
            [["▏", " ", "▕"], ["▏", " ", "▕"], ["▏", " ", "▕"]],
            ON_WIDGET,
        ),
        BorderStyle::Tall => (
            [["▊", "▔", "▎"], ["▊", " ", "▎"], ["▊", "▁", "▎"]],
            SIDE_BARS,
        ),
        BorderStyle::Panel => (
            [["▊", "█", "▎"], ["▊", " ", "▎"], ["▊", "▁", "▎"]],
            SIDE_BARS,
        ),
        BorderStyle::Tab | BorderStyle::Wide => {
            ([["▁", "▁", "▁"], ["▎", " ", "▊"], ["▔", "▔", "▔"]], WIDE)
        }
    })
}

/// Whether a border needs block characters, which a terminal without
/// Unicode can't show; those fall back to ASCII.
fn needs_unicode_blocks(style: BorderStyle) -> bool {
    !matches!(
        style,
        BorderStyle::None
            | BorderStyle::Ascii
            | BorderStyle::Blank
            | BorderStyle::Hidden
            | BorderStyle::Solid
            | BorderStyle::Rounded
            | BorderStyle::Heavy
            | BorderStyle::Double
    )
}

/// Draw a border around the area using the ComputedStyle's border and color settings.
/// Returns the inner content area (shrunk by 1 on each bordered side).
///
/// Borders that need block characters degrade to ASCII (+--|) when
/// `unicode` is false; see [`draw_border_with_caps`].
pub fn draw_border(cs: &ComputedStyle, area: Rect, buf: &mut Buffer) -> Rect {
    draw_border_with_caps(cs, area, buf, true)
}

/// Draw a border with explicit unicode capability flag. The parent's colour
/// for each border cell is whatever is in the buffer there now.
pub fn draw_border_with_caps(
    cs: &ComputedStyle,
    area: Rect,
    buf: &mut Buffer,
    unicode: bool,
) -> Rect {
    let outer = BackgroundSnapshot::take(buf, area);
    draw_border_on(cs, area, buf, unicode, &outer)
}

/// The background colours under an area, read before a widget paints over
/// them, so its border can stand on its parent's colour.
struct BackgroundSnapshot {
    area: Rect,
    colours: Vec<Color>,
}

impl BackgroundSnapshot {
    fn take(buf: &Buffer, area: Rect) -> Self {
        let area = area.intersection(buf.area);
        let colours = area
            .rows()
            .flat_map(|row| row.columns())
            .map(|p| buf.cell((p.x, p.y)).map(|c| c.bg).unwrap_or(Color::Reset))
            .collect();
        BackgroundSnapshot { area, colours }
    }

    fn at(&self, x: u16, y: u16) -> Color {
        if !self.area.contains(ratatui::layout::Position::new(x, y)) {
            return Color::Reset;
        }
        let i = usize::from(y - self.area.y) * usize::from(self.area.width)
            + usize::from(x - self.area.x);
        self.colours[i]
    }
}

fn draw_border_on(
    cs: &ComputedStyle,
    area: Rect,
    buf: &mut Buffer,
    unicode: bool,
    outer: &BackgroundSnapshot,
) -> Rect {
    if !cs.has_border() || area.width < 2 || area.height < 2 {
        return area;
    }
    let degrade = |style: BorderStyle| {
        if !unicode && needs_unicode_blocks(style) {
            BorderStyle::Ascii
        } else {
            style
        }
    };
    let style = degrade(cs.border);
    if style == BorderStyle::McguganBox && cs.border_edges.iter().all(Option::is_none) {
        return draw_mcgugan_border(cs, area, buf);
    }
    // Each edge drawn from its own table, as Textual's render_line does:
    // the top and bottom rows from their edge (corners only where that side
    // has a border), the side columns from theirs.
    let edges = cs.edges().map(|e| {
        let style = match degrade(e.style) {
            // McGugan's box draws as its own pass; as one edge among others
            // it draws as Textual's `tall`.
            BorderStyle::McguganBox => BorderStyle::Tall,
            s => s,
        };
        let table = textual_border(style);
        let colour = to_ratatui_color(&e.color.unwrap_or(cs.color)).unwrap_or(Color::White);
        (table, colour)
    });
    let [top, right, bottom, left] = edges;
    let (has_top, has_right, has_bottom, has_left) = (
        top.0.is_some(),
        right.0.is_some(),
        bottom.0.is_some(),
        left.0.is_some(),
    );
    let widget_bg = to_ratatui_color(&cs.background);
    let (x1, y1) = (area.x, area.y);
    let (x2, y2) = (area.right() - 1, area.bottom() - 1);
    let mut put = |x: u16, y: u16, edge: &(Option<BorderTable>, Color), row: usize, col: usize| {
        let Some((chars, locations)) = edge.0 else {
            return;
        };
        let border = edge.1;
        let parent = outer.at(x, y);
        let inside = widget_bg.unwrap_or(parent);
        let (fg, bg) = match locations[row][col] {
            0 => (border, inside),
            1 => (border, parent),
            2 => (parent, border),
            _ => (inside, border),
        };
        if let Some(cell) = buf.cell_mut((x, y)) {
            cell.set_symbol(chars[row][col]).set_fg(fg).set_bg(bg);
        }
    };
    for (has, y, edge, row) in [(has_top, y1, &top, 0), (has_bottom, y2, &bottom, 2)] {
        if !has {
            continue;
        }
        for x in x1..=x2 {
            let col = if x == x1 && has_left {
                0
            } else if x == x2 && has_right {
                2
            } else {
                1
            };
            put(x, y, edge, row, col);
        }
    }
    let first = if has_top { y1 + 1 } else { y1 };
    let last = if has_bottom { y2.saturating_sub(1) } else { y2 };
    for y in first..=last {
        if has_left {
            put(x1, y, &left, 1, 0);
        }
        if has_right {
            put(x2, y, &right, 1, 2);
        }
    }
    let border = top.1;
    let locations = top.0.map(|t| t.1).unwrap_or([[0; 3]; 3]);

    // Border title on the top edge, in the colours of the top row (reversed
    // where the top row is solid, as Textual does for `panel`).
    if let (true, Some(ref title)) = (has_top, &cs.border_title) {
        let max_len = (area.width as usize).saturating_sub(4);
        let display: String = title.chars().take(max_len).collect();
        if !display.is_empty() {
            let parent = outer.at(x1 + 1, y1);
            let inside = widget_bg.unwrap_or(parent);
            let (fg, bg) = match (style, locations[0][1]) {
                (BorderStyle::Panel, _) => (inside, border),
                (_, 1) => (border, parent),
                _ => (border, inside),
            };
            let title_style = Style::default()
                .fg(fg)
                .bg(bg)
                .add_modifier(ratatui::style::Modifier::BOLD);
            buf.set_string(x1 + 2, y1, format!(" {} ", display), title_style);
        }
    }

    let (l, r, t, b) = (
        u16::from(has_left),
        u16::from(has_right),
        u16::from(has_top),
        u16::from(has_bottom),
    );
    Rect {
        x: x1 + l,
        y: y1 + t,
        width: area.width.saturating_sub(l + r),
        height: area.height.saturating_sub(t + b),
    }
}

/// Draw a McGugan Box — 1/8-cell-thick borders using one-eighth block characters.
/// This is the signature Textual rendering technique with independent inside/outside colors.
fn draw_mcgugan_border(cs: &ComputedStyle, area: Rect, buf: &mut Buffer) -> Rect {
    if area.width < 2 || area.height < 2 {
        return area;
    }

    let border_color =
        to_ratatui_color(&cs.border_color.unwrap_or(cs.color)).unwrap_or(Color::White);
    let inside_color = to_ratatui_color(&cs.background).unwrap_or(Color::Reset);
    // Outside color: use the parent's background. Since we don't have parent context here,
    // use Reset (transparent) which lets the parent's fill show through.
    let outside_color = Color::Reset;

    let (ix, iy, iw, ih) = crate::canvas::mcgugan_box(
        buf,
        area.x,
        area.y,
        area.width,
        area.height,
        border_color,
        inside_color,
        outside_color,
    );

    // Fill inside with background color
    if let Some(bg) = to_ratatui_color(&cs.background) {
        for cy in iy..iy + ih {
            for cx in ix..ix + iw {
                if let Some(cell) = buf.cell_mut((cx, cy)) {
                    cell.set_bg(bg);
                }
            }
        }
    }

    // Border title on top edge
    if let Some(ref title) = cs.border_title {
        let max_len = (area.width as usize).saturating_sub(4);
        let display: String = title.chars().take(max_len).collect();
        if !display.is_empty() {
            let title_style = Style::default()
                .fg(border_color)
                .bg(outside_color)
                .add_modifier(ratatui::style::Modifier::BOLD);
            buf.set_string(area.x + 2, area.y, format!(" {} ", display), title_style);
        }
    }

    Rect {
        x: ix,
        y: iy,
        width: iw,
        height: ih,
    }
}

/// Paint background and borders for a widget. Returns the content area for the widget to render into.
pub fn paint_chrome(cs: &ComputedStyle, area: Rect, buf: &mut Buffer) -> Rect {
    paint_chrome_with_caps(cs, area, buf, true)
}

/// Paint background and borders with explicit unicode capability.
/// Non-unicode terminals get ASCII fallback for Tall/McGugan borders.
pub fn paint_chrome_with_caps(
    cs: &ComputedStyle,
    area: Rect,
    buf: &mut Buffer,
    unicode: bool,
) -> Rect {
    // The parent's colours, before this widget's background covers them.
    let outer = BackgroundSnapshot::take(buf, area);
    fill_background(cs, area, buf);
    draw_border_on(cs, area, buf, unicode, &outer)
}

/// Align text within a given width according to the text-align CSS property.
///
/// Returns a new string with leading spaces to achieve the desired alignment.
/// For Left alignment, returns the text unchanged.
pub fn align_text(text: &str, width: usize, align: super::types::TextAlign) -> String {
    use super::types::TextAlign;
    let text_width = text.chars().count();
    if text_width >= width {
        return text.to_string();
    }
    match align {
        TextAlign::Left => text.to_string(),
        TextAlign::Center => {
            let pad = (width - text_width) / 2;
            format!("{}{}", " ".repeat(pad), text)
        }
        TextAlign::Right => {
            let pad = width - text_width;
            format!("{}{}", " ".repeat(pad), text)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    #[test]
    fn tall_border_uses_textual_blocks() {
        let area = Rect::new(0, 0, 6, 4);
        let mut buf = Buffer::empty(area);
        let cs = ComputedStyle {
            border: BorderStyle::Tall,
            color: TcssColor::Rgb(255, 255, 255),
            ..Default::default()
        };

        let inner = draw_border(&cs, area, &mut buf);
        assert_eq!(inner, Rect::new(1, 1, 4, 2));
        // Sides run the full height, corners included: no gap where they
        // meet the top and bottom lines.
        for y in 0..4 {
            assert_eq!(buf.cell((0, y)).unwrap().symbol(), "▊", "left at {y}");
            assert_eq!(buf.cell((5, y)).unwrap().symbol(), "▎", "right at {y}");
        }
        for x in 1..5 {
            assert_eq!(buf.cell((x, 0)).unwrap().symbol(), "▔", "top at {x}");
            assert_eq!(buf.cell((x, 3)).unwrap().symbol(), "▁", "bottom at {x}");
        }
    }

    #[test]
    fn tall_border_too_small_returns_full_area() {
        let area = Rect::new(0, 0, 1, 1);
        let mut buf = Buffer::empty(Rect::new(0, 0, 2, 2));
        let cs = ComputedStyle {
            border: BorderStyle::Tall,
            ..Default::default()
        };

        let inner = draw_border(&cs, area, &mut buf);
        assert_eq!(inner, area); // too small, returns unchanged
    }

    #[test]
    fn align_text_left() {
        use crate::css::types::TextAlign;
        let result = align_text("hello", 10, TextAlign::Left);
        assert_eq!(result, "hello");
    }

    #[test]
    fn align_text_center() {
        use crate::css::types::TextAlign;
        let result = align_text("hi", 10, TextAlign::Center);
        assert_eq!(result, "    hi");
    }

    #[test]
    fn align_text_right() {
        use crate::css::types::TextAlign;
        let result = align_text("hi", 10, TextAlign::Right);
        assert_eq!(result, "        hi");
    }

    #[test]
    fn align_text_wider_than_width() {
        use crate::css::types::TextAlign;
        // When text is wider than width, return unchanged
        let result = align_text("hello world", 5, TextAlign::Center);
        assert_eq!(result, "hello world");
    }
}
