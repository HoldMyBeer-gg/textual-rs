//! Footer widget that displays the active key bindings.
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::context::AppContext;
use super::Widget;

/// A footer widget that shows the key bindings that are live right now: the
/// focused widget's, then the active screen's, filtered by `show == true`.
///
/// Footer reads `ctx.focused_widget`, `ctx.screen_stack` and `key_bindings()` during render. This is safe as render holds only `&AppContext` (shared borrow).
pub struct Footer;

impl Widget for Footer {
    fn widget_type_name(&self) -> &'static str {
        "Footer"
    }

    fn can_focus(&self) -> bool {
        false
    }

    fn default_css() -> &'static str
    where
        Self: Sized,
    {
        "Footer { height: 1; flex-shrink: 0; background: $primary; color: $text; }"
    }

    fn render(&self, ctx: &AppContext, area: Rect, buf: &mut Buffer) {
        use ratatui::style::{Color, Modifier};

        if area.height == 0 || area.width == 0 {
            return;
        }

        let base_style = buf
            .cell((area.x, area.y))
            .map(|c| c.style())
            .unwrap_or_default();
        // Key badge: accent bg with dark text
        let key_style = base_style
            .fg(Color::Rgb(15, 15, 25))
            .bg(Color::Rgb(0, 212, 255))
            .add_modifier(Modifier::BOLD);
        // Description: muted text
        let desc_style = base_style.fg(Color::Rgb(120, 120, 140));

        // Collect key bindings as (key, description) pairs
        // Same order as key dispatch: the focused widget's bindings, then the
        // active screen's. A screen binding on a key the focused widget already
        // binds never fires, so it isn't shown.
        // The keys are those of the screen this Footer sits on: beneath a
        // modal, that screen and the focus it saved, not the modal's.
        let (screen_id, focused_id) = own_screen(ctx);
        let mut bindings: Vec<(String, String, KeyEvent)> = Vec::new();
        let focused = focused_id
            .and_then(|id| ctx.arena.get(id))
            .map(|w| w.key_bindings())
            .unwrap_or(&[]);
        for kb in focused.iter().filter(|kb| kb.show) {
            bindings.push((
                format_binding(&kb.key, kb.modifiers),
                kb.description.to_string(),
                KeyEvent::new(kb.key, kb.modifiers),
            ));
        }
        let screen = screen_id
            .and_then(|id| ctx.arena.get(id))
            .map(|w| w.key_bindings())
            .unwrap_or(&[]);
        for kb in screen.iter().filter(|kb| kb.show) {
            let shadowed = focused
                .iter()
                .any(|f| f.key == kb.key && f.modifiers == kb.modifiers);
            if !shadowed {
                bindings.push((
                    format_binding(&kb.key, kb.modifiers),
                    kb.description.to_string(),
                    KeyEvent::new(kb.key, kb.modifiers),
                ));
            }
        }
        for kb in ctx.app_bindings.iter().filter(|kb| kb.show) {
            let key = format_binding(&kb.key, kb.modifiers);
            if !bindings.iter().any(|(k, _, _)| *k == key) {
                bindings.push((
                    key,
                    kb.description.to_string(),
                    KeyEvent::new(kb.key, kb.modifiers),
                ));
            }
        }
        // Priority bindings fire before any widget's: a shown one replaces a
        // listed binding on its key where it stands (so the app's order, and
        // what a narrow Footer cuts off, stays as the app made it), else
        // goes at the end.
        for kb in ctx.priority_bindings.iter().filter(|kb| kb.show) {
            let key = format_binding(&kb.key, kb.modifiers);
            let entry = (
                key.clone(),
                kb.description.to_string(),
                KeyEvent::new(kb.key, kb.modifiers),
            );
            match bindings.iter().position(|(k, _, _)| *k == key) {
                Some(i) => {
                    bindings[i] = entry;
                    let mut n = 0;
                    bindings.retain(|(k, _, _)| {
                        n += usize::from(*k == key);
                        *k != key || n == 1
                    });
                }
                None => bindings.push(entry),
            }
        }
        bindings.push((
            "Tab".to_string(),
            "Focus".to_string(),
            KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE),
        ));
        bindings.push((
            "Ctrl+P".to_string(),
            "Palette".to_string(),
            KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL),
        ));
        // Only the top screen's Footer takes clicks: a modal covers the rest.
        let clickable = ctx.rendering_screen.get().is_none()
            || ctx.rendering_screen.get() == ctx.screen_stack.last().copied();
        // Textual's FooterKey:hover: $block-hover-background behind the key.
        let hover_bg = ctx.theme_color_over("block-hover-background", base_style.bg);
        let pointer = ctx.pointer.get();

        // Render each binding as: [key badge] description  [key badge] description ...
        let mut x = area.x + 1;
        for (key, desc, event) in &bindings {
            if x >= area.x + area.width {
                break;
            }
            let key_text = format!(" {} ", key);
            let key_len = key_text.chars().count() as u16;
            if x + key_len >= area.x + area.width {
                break;
            }
            let desc_text = format!(" {} ", desc);
            let remaining = (area.x + area.width).saturating_sub(x + key_len);
            let display: String = desc_text.chars().take(remaining as usize).collect();
            let chip = Rect::new(x, area.y, key_len + display.chars().count() as u16, 1);
            let hovered = pointer
                .is_some_and(|(px, py)| chip.contains(ratatui::layout::Position::new(px, py)));
            let (mut ks, mut ds) = (key_style, desc_style);
            if hovered && clickable {
                // Emphasis, not a greyed look: the badge keeps its colour,
                // lightened, and the description's text turns bright on
                // Textual's $block-hover-background.
                ks = ks.bg(Color::Rgb(102, 229, 255));
                ds = ds.fg(ctx
                    .theme_color_over("foreground", None)
                    .unwrap_or(Color::Rgb(224, 224, 224)));
                if let Some(bg) = hover_bg {
                    ds = ds.bg(bg);
                }
            }
            buf.set_string(x, area.y, &key_text, ks);
            buf.set_string(x + key_len, area.y, &display, ds);
            if clickable {
                ctx.footer_keys.borrow_mut().push((chip, *event));
            }
            x = chip.right() + 1;
        }
    }
}

/// A binding's label as shown in the footer: modifiers first ("Ctrl+R").
/// A control or alt letter is shown upper-case, matching "Ctrl+P".
fn format_binding(
    key: &crossterm::event::KeyCode,
    modifiers: crossterm::event::KeyModifiers,
) -> String {
    use crossterm::event::{KeyCode, KeyModifiers};
    let mut label = String::new();
    if modifiers.contains(KeyModifiers::CONTROL) {
        label.push_str("Ctrl+");
    }
    if modifiers.contains(KeyModifiers::ALT) {
        label.push_str("Alt+");
    }
    // BackTab already reads "Shift+Tab".
    if modifiers.contains(KeyModifiers::SHIFT) && *key != KeyCode::BackTab {
        label.push_str("Shift+");
    }
    match key {
        KeyCode::Char(' ') => label.push_str("Space"),
        KeyCode::Char(c) if !label.is_empty() => label.extend(c.to_uppercase()),
        _ => label.push_str(&format_key_code(key)),
    }
    label
}

fn format_key_code(key: &crossterm::event::KeyCode) -> String {
    use crossterm::event::KeyCode;
    match key {
        KeyCode::Char(c) => c.to_string(),
        KeyCode::Enter => "Enter".to_string(),
        KeyCode::Esc => "Esc".to_string(),
        KeyCode::Tab => "Tab".to_string(),
        KeyCode::BackTab => "Shift+Tab".to_string(),
        KeyCode::Backspace => "Backspace".to_string(),
        KeyCode::Delete => "Del".to_string(),
        KeyCode::Up => "Up".to_string(),
        KeyCode::Down => "Down".to_string(),
        KeyCode::Left => "Left".to_string(),
        KeyCode::Right => "Right".to_string(),
        KeyCode::Home => "Home".to_string(),
        KeyCode::End => "End".to_string(),
        KeyCode::PageUp => "PgUp".to_string(),
        KeyCode::PageDown => "PgDn".to_string(),
        KeyCode::F(n) => format!("F{}", n),
        _ => format!("{:?}", key),
    }
}

/// The screen being drawn and that screen's focused widget: the live focus
/// on the top screen, the saved one on a screen beneath.
fn own_screen(ctx: &AppContext) -> (Option<super::WidgetId>, Option<super::WidgetId>) {
    let top = (ctx.screen_stack.last().copied(), ctx.focused_widget);
    let Some(screen) = ctx.rendering_screen.get() else {
        return top;
    };
    match ctx.screen_stack.iter().position(|&s| s == screen) {
        Some(i) if i + 1 < ctx.screen_stack.len() => (
            Some(screen),
            ctx.focus_history.get(i + 1).copied().flatten(),
        ),
        _ => top,
    }
}

#[cfg(test)]
mod label_tests {
    use super::format_binding;
    use crossterm::event::{KeyCode, KeyModifiers};

    #[test]
    fn labels_carry_their_modifiers() {
        assert_eq!(
            format_binding(&KeyCode::Char('r'), KeyModifiers::CONTROL),
            "Ctrl+R"
        );
        assert_eq!(format_binding(&KeyCode::Char('q'), KeyModifiers::NONE), "q");
        assert_eq!(
            format_binding(
                &KeyCode::Char('s'),
                KeyModifiers::CONTROL | KeyModifiers::ALT
            ),
            "Ctrl+Alt+S"
        );
        assert_eq!(
            format_binding(&KeyCode::Up, KeyModifiers::SHIFT),
            "Shift+Up"
        );
        assert_eq!(format_binding(&KeyCode::F(5), KeyModifiers::NONE), "F5");
        assert_eq!(
            format_binding(&KeyCode::Char(' '), KeyModifiers::NONE),
            "Space"
        );
        // BackTab already means Shift+Tab.
        assert_eq!(
            format_binding(&KeyCode::BackTab, KeyModifiers::SHIFT),
            "Shift+Tab"
        );
    }
}
