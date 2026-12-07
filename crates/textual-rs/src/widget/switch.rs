//! Animated on/off toggle switch widget.
use crossterm::event::{KeyCode, KeyModifiers};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use std::cell::{Cell, RefCell};
use std::time::Duration;

use super::context::AppContext;
use super::{Widget, WidgetId};
use crate::animation::{ease_in_out_cubic, Tween};
use crate::css::types::PseudoClass;
use crate::event::keybinding::KeyBinding;
use crate::reactive::Reactive;
use ratatui::style::Style;

/// Messages emitted by a Switch.
pub mod messages {
    use crate::event::message::Message;

    /// Emitted when the switch is toggled.
    pub struct Changed {
        /// New on/off state after the toggle.
        pub value: bool,
    }

    impl Message for Changed {}
}

/// A focusable switch (on/off toggle) that emits `messages::Changed`.
///
/// Drawn as Python Textual's Switch: a tall border around a four-cell slider
/// whose thumb is at the right when on and the left when off.
/// The knob position is animated using a Tween for smooth transitions.
pub struct Switch {
    /// Current on/off state of the switch.
    pub value: Reactive<bool>,
    own_id: Cell<Option<WidgetId>>,
    /// Animation tween for knob position (0.0 = left/off, 1.0 = right/on).
    knob_tween: RefCell<Option<Tween>>,
}

impl Switch {
    /// Create a new Switch with the given initial on/off state.
    pub fn new(value: bool) -> Self {
        Self {
            value: Reactive::new(value),
            own_id: Cell::new(None),
            knob_tween: RefCell::new(None),
        }
    }
}

static SWITCH_BINDINGS: &[KeyBinding] = &[
    KeyBinding {
        key: KeyCode::Char(' '),
        modifiers: KeyModifiers::NONE,
        action: "toggle",
        description: "Toggle",
        show: false,
    },
    KeyBinding {
        key: KeyCode::Enter,
        modifiers: KeyModifiers::NONE,
        action: "toggle",
        description: "Toggle",
        show: false,
    },
];

impl Widget for Switch {
    fn widget_type_name(&self) -> &'static str {
        "Switch"
    }

    fn can_focus(&self) -> bool {
        true
    }

    /// The slider, four cells wide, as in Textual.
    fn content_width(&self) -> Option<u16> {
        Some(4)
    }

    fn content_height(&self, _width: u16) -> Option<u16> {
        Some(1)
    }

    fn default_css() -> &'static str
    where
        Self: Sized,
    {
        "Switch { border: tall $border-blurred; background: $surface; padding: 0 2; }"
    }

    fn on_mount(&self, id: WidgetId) {
        self.own_id.set(Some(id));
    }

    fn on_unmount(&self, _id: WidgetId) {
        self.own_id.set(None);
    }

    fn key_bindings(&self) -> &[KeyBinding] {
        SWITCH_BINDINGS
    }

    fn click_action(&self) -> Option<&str> {
        Some("toggle")
    }

    fn on_action(&self, action: &str, ctx: &AppContext) {
        if action == "toggle" {
            let new_val = !self.value.get_untracked();
            // Start animation from current position to target
            let from = if new_val { 0.0 } else { 1.0 };
            let to = if new_val { 1.0 } else { 0.0 };
            *self.knob_tween.borrow_mut() = Some(Tween::new(
                from,
                to,
                Duration::from_millis(200),
                ease_in_out_cubic,
            ));
            self.value.set(new_val);
            if let Some(id) = self.own_id.get() {
                ctx.post_message(id, messages::Changed { value: new_val });
            }
        }
    }

    fn render(&self, ctx: &AppContext, area: Rect, buf: &mut Buffer) {
        if area.height == 0 || area.width == 0 {
            return;
        }
        let on = self.value.get_untracked();
        let _base_style = self
            .own_id
            .get()
            .map(|id| ctx.text_style(id))
            .unwrap_or_default();

        // Determine knob position from tween or final state.
        // When skip_animations is true (e.g. in tests), snap immediately to the
        // target position for deterministic rendering.
        let knob_fraction = {
            let tween = self.knob_tween.borrow();
            if ctx.skip_animations {
                if on {
                    1.0
                } else {
                    0.0
                }
            } else if let Some(ref tw) = *tween {
                if tw.is_complete() {
                    if on {
                        1.0
                    } else {
                        0.0
                    }
                } else {
                    tw.value()
                }
            } else {
                if on {
                    1.0
                } else {
                    0.0
                }
            }
        };

        // Clean up completed tweens
        {
            let should_clear = self
                .knob_tween
                .borrow()
                .as_ref()
                .is_some_and(|tw| tw.is_complete());
            if should_clear {
                *self.knob_tween.borrow_mut() = None;
            }
        }

        // Colours from the theme, as Textual's Switch: the thumb is
        // $success when on and $panel when off (each a shade lighter when
        // hovered), on $panel-darken-2.
        let theme = |name: &str, fallback: (u8, u8, u8)| match ctx.theme_color_over(name, None) {
            Some(Color::Rgb(r, g, b)) => (r, g, b),
            _ => fallback,
        };
        let hovered = self.own_id.get().is_some_and(|id| {
            ctx.pseudo_classes
                .get(id)
                .is_some_and(|p| p.contains(&PseudoClass::Hover))
        });
        let (on_bar, off_bar) = if hovered {
            ("success-lighten-1", "panel-lighten-1")
        } else {
            ("success", "panel")
        };
        let on_bar = theme(on_bar, (78, 191, 113));
        let off_bar = theme(off_bar, (36, 47, 56));
        let back = theme("panel-darken-2", (0, 15, 24));

        let f = knob_fraction as f32;
        let lerp = |a: u8, b: u8| -> u8 { (a as f32 + (b as f32 - a as f32) * f).round() as u8 };
        let bar = Color::Rgb(
            lerp(off_bar.0, on_bar.0),
            lerp(off_bar.1, on_bar.1),
            lerp(off_bar.2, on_bar.2),
        );
        let back = Color::Rgb(back.0, back.1, back.2);

        let row = Rect { height: 1, ..area };
        for (i, cell) in slider_cells(row.width, knob_fraction)
            .into_iter()
            .enumerate()
        {
            let style = match cell {
                SliderCell::Back => Style::default().bg(back),
                SliderCell::Thumb => Style::default().bg(bar),
                // A thumb edge part-way into a cell: the glyph's left part
                // is drawn in its foreground.
                SliderCell::Head(_) => Style::default().fg(back).bg(bar),
                SliderCell::Tail(_) => Style::default().fg(bar).bg(back),
            };
            let glyph = match cell {
                SliderCell::Head(c) | SliderCell::Tail(c) => c,
                _ => ' ',
            };
            buf.set_string(row.x + i as u16, row.y, glyph.to_string(), style);
        }
    }
}

/// One cell of the slider.
#[derive(Debug, Clone, Copy, PartialEq)]
enum SliderCell {
    /// The track behind the thumb.
    Back,
    /// A whole cell of thumb.
    Thumb,
    /// The thumb's left edge, part-way into the cell.
    Head(char),
    /// The thumb's right edge, part-way into the cell.
    Tail(char),
}

/// Eighths of a cell, from full to empty, for a thumb edge.
const BARS: [char; 8] = ['▉', '▊', '▋', '▌', '▍', '▎', '▏', ' '];

/// The slider as Textual draws it: a horizontal scrollbar whose thumb is
/// half the track, at `position` from 0 (left, off) to 1 (right, on).
/// Edges between cells are drawn in eighths, so the thumb slides smoothly.
fn slider_cells(size: u16, position: f64) -> Vec<SliderCell> {
    let size = usize::from(size);
    let mut cells = vec![SliderCell::Back; size];
    if size == 0 {
        return cells;
    }
    let thumb = (size as f64 / 2.0).max(1.0);
    let offset = (size as f64 - thumb) * position.clamp(0.0, 1.0);
    let start = (offset * 8.0) as usize;
    let end = start + (thumb * 8.0).ceil() as usize;
    let (start_index, start_eighth) = (start / 8, start % 8);
    let (end_index, end_eighth) = (end / 8, end % 8);
    for cell in cells.iter_mut().take(end_index.min(size)).skip(start_index) {
        *cell = SliderCell::Thumb;
    }
    if start_index < size && BARS[7 - start_eighth] != ' ' {
        cells[start_index] = SliderCell::Head(BARS[7 - start_eighth]);
    }
    if end_index < size && BARS[7 - end_eighth] != ' ' {
        cells[end_index] = SliderCell::Tail(BARS[7 - end_eighth]);
    }
    cells
}

#[cfg(test)]
mod slider_tests {
    use super::{slider_cells, SliderCell::*};

    #[test]
    fn the_thumb_rests_at_either_end() {
        assert_eq!(slider_cells(4, 0.0), [Thumb, Thumb, Back, Back]);
        assert_eq!(slider_cells(4, 1.0), [Back, Back, Thumb, Thumb]);
    }

    #[test]
    fn part_way_the_edges_are_drawn_in_eighths() {
        // A sixteenth of the way along, the thumb has moved an eighth of a
        // cell: Textual's own ScrollBarRender gives these same cells.
        assert_eq!(
            slider_cells(4, 1.0 / 16.0),
            [Head('▏'), Thumb, Tail('▏'), Back]
        );
    }
}
