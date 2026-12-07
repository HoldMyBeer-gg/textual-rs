# textual-rs User Guide

textual-rs is a Rust port of the [Textual](https://textual.textualize.io) Python TUI framework. It lets you build beautiful terminal UIs by declaring widgets, styling them with CSS, and reacting to events -- all in safe Rust.

## Getting Started

Add textual-rs to your `Cargo.toml`:

```toml
[dependencies]
textual-rs = "0.10"
```

### Minimal Application

Every textual-rs application needs three things: a root screen widget, an `App`, and a call to `run()`.

```rust
use textual_rs::{App, Widget, Header, Footer, Label};
use textual_rs::widget::context::AppContext;
use ratatui::{buffer::Buffer, layout::Rect};

struct MyScreen;

impl Widget for MyScreen {
    fn widget_type_name(&self) -> &'static str { "MyScreen" }

    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![
            Box::new(Header::new("My App")),
            Box::new(Label::new("Hello, world!")),
            Box::new(Footer),
        ]
    }

    fn render(&self, _ctx: &AppContext, _area: Rect, _buf: &mut Buffer) {}
}

fn main() -> anyhow::Result<()> {
    App::new(|| Box::new(MyScreen)).run()
}
```

`App::new` takes a factory closure that returns the root screen. The framework calls it once during startup.

### Adding CSS

Style your application with TCSS (Textual CSS):

```rust
let mut app = App::new(|| Box::new(MyScreen))
    .with_css("MyScreen { background: #0a0a0f; color: #e0e0e0; }");
app.run()?;
```

Or load from a file with hot-reload support (re-parsed every 2 seconds during development):

```rust
let mut app = App::new(|| Box::new(MyScreen))
    .with_css_file("styles/app.tcss");
app.run()?;
```

You can also embed CSS at compile time:

```rust
let mut app = App::new(|| Box::new(MyScreen))
    .with_css(include_str!("app.tcss"));
```

---

## Widget System

Widgets are the building blocks of every textual-rs UI. They form a tree: `App > Screen > Widget hierarchy`.

### The Widget Trait

Every widget implements the `Widget` trait:

```rust
pub trait Widget: 'static {
    /// Paint this widget into the terminal buffer.
    fn render(&self, ctx: &AppContext, area: Rect, buf: &mut Buffer);

    /// CSS type selector name (e.g. "Button", "MyWidget").
    fn widget_type_name(&self) -> &'static str;

    /// Declare child widgets. Called once at mount time.
    fn compose(&self) -> Vec<Box<dyn Widget>> { vec![] }

    /// Called when inserted into the widget tree.
    fn on_mount(&self, _id: WidgetId) {}

    /// Called right after on_mount, with the AppContext (start workers here).
    fn on_mounted(&self, _id: WidgetId, _ctx: &AppContext) {}

    /// Whether this widget participates in Tab focus cycling.
    fn can_focus(&self) -> bool { false }

    /// CSS class names (e.g. &["primary", "active"]).
    fn classes(&self) -> &[&str] { &[] }

    /// Element ID for #id CSS selectors.
    fn id(&self) -> Option<&str> { None }

    /// Handle a dispatched event/message.
    fn on_event(&self, _event: &dyn std::any::Any, _ctx: &AppContext)
        -> EventPropagation { EventPropagation::Continue }

    /// Declare key bindings for this widget.
    fn key_bindings(&self) -> &[KeyBinding] { &[] }

    /// Handle a key binding action.
    fn on_action(&self, _action: &str, _ctx: &AppContext) {}

    /// Context menu items for right-click.
    fn context_menu_items(&self) -> Vec<ContextMenuItem> { Vec::new() }

    /// Action triggered on mouse click.
    fn click_action(&self) -> Option<&str> { None }
}
```

### compose() -- Building the Widget Tree

Container widgets return their children from `compose()`. The framework calls this once at mount time and inserts the children into the arena.

```rust
struct Dashboard;

impl Widget for Dashboard {
    fn widget_type_name(&self) -> &'static str { "Dashboard" }

    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![
            Box::new(Header::new("Dashboard")),
            Box::new(Horizontal::with_children(vec![
                Box::new(sidebar()),
                Box::new(main_content()),
            ])),
            Box::new(Footer),
        ]
    }

    fn render(&self, _ctx: &AppContext, _area: Rect, _buf: &mut Buffer) {}
}
```

### render() -- Custom Painting

Leaf widgets paint their content in `render()`. The `area` parameter is pre-clipped to the widget's computed layout rectangle. Use `ctx.text_style(id)` to get the CSS-computed foreground/background style.

```rust
fn render(&self, ctx: &AppContext, area: Rect, buf: &mut Buffer) {
    let style = ctx.text_style(self.my_id.get());
    buf.set_string(area.x, area.y, "Hello!", style);
}
```

**Important:** Use `get_untracked()` on reactive values inside `render()` to avoid creating tracking dependencies that would cause infinite re-render loops.

### Derive Macro

For simple widgets, use `#[derive(Widget)]` to scaffold the trait:

```rust
use textual_rs::Widget;

#[derive(Widget)]
struct MyWidget;
```

---

## CSS / TCSS Styling

textual-rs uses TCSS (Textual CSS), a subset of CSS designed for terminal UIs. Stylesheets are parsed and applied via a specificity-based cascade, just like web CSS.

### Selectors

| Selector | Syntax | Example |
|----------|--------|---------|
| Type | `WidgetTypeName` | `Button { ... }` |
| Class | `.classname` | `.primary { ... }` |
| ID | `#id` | `#sidebar { ... }` |
| Universal | `*` | `* { color: white; }` |
| Pseudo-class | `:pseudo` | `Button:focus { ... }` |

Supported pseudo-classes: `:focus`, `:hover`, `:disabled`.

### Example Stylesheet

```css
Screen {
    background: $background;
    color: $foreground;
}

Header {
    background: $panel;
    color: $primary;
    height: 1;
}

*:focus {
    border: tall #00ffa3;
}

Button {
    border: mcgugan-box;
    min-width: 16;
    height: 3;
    color: $foreground;
    background: $surface;
}

Button.primary {
    background: $primary;
    color: #ffffff;
}

Input {
    border: tall #4a4a5a;
    height: 3;
    background: $panel;
}
```

### Specificity

Rules are applied in specificity order (lowest to highest):

1. Built-in widget defaults (framework-provided)
2. User stylesheets (`.with_css()` / `.with_css_file()`)
3. Pseudo-class rules (`:focus`, `:hover`) override base rules

### Responsive Layouts

Two ways to react to terminal size. Use `@media` for one-off rules:

```css
#sidebar { width: 30; }

@media (width < 70) {
    #sidebar { display: none; }
}
```

Or let the app put a size class on the screen and style against it:

```rust
let app = App::new(|| Box::new(MainScreen))
    .with_horizontal_breakpoints(&[(0, "-narrow"), (90, "-wide")])
    .with_css("MainScreen.-narrow #sidebar { display: none; }");
```

Both follow resizes. See the [CSS Reference](css-reference.md#media-queries-breakpoints) for the full syntax.

### Runtime Classes

Toggle classes from handlers with `ctx.add_class(id, "name")`, `ctx.remove_class`, `ctx.toggle_class` and `ctx.has_class`. `.name` selectors pick them up on the next render:

```rust
fn on_action(&self, action: &str, ctx: &AppContext) {
    if action == "focus_mode" {
        if let Some(&screen) = ctx.screen_stack.last() {
            ctx.toggle_class(screen, "focus-mode");
        }
    }
}
```

```css
MainScreen.focus-mode #sidebar { display: none; }
```

### Drop Shadows

`shadow: <color>` gives a widget a drop shadow that falls two columns right and one row down, darkening whatever is behind it. It reads best on mid or light backgrounds:

```css
Dialog { background: $surface; border: round $accent; shadow: #000000; }
```

### Theme Variables

Use `$variable` syntax to reference the active theme's color palette. Variables resolve to RGB values at cascade time.

```css
MyWidget {
    background: $primary;
    color: $foreground;
    border: tall $accent;
}
```

See the [CSS Reference](css-reference.md) for all available variables and properties.

---

## Layout System

textual-rs uses [Taffy](https://github.com/DioxusLabs/taffy) for flexbox layout.

### Layout Direction

By default, widgets stack vertically. Set `layout-direction: horizontal` for side-by-side layout:

```css
MainRegion {
    layout-direction: horizontal;
    flex-grow: 1;
}
```

Or use the built-in container widgets:

```rust
// Vertical stacking (default)
Vertical::with_children(vec![...])

// Horizontal side-by-side
Horizontal::with_children(vec![...])
```

### Flex Grow

Distribute remaining space proportionally with `flex-grow`:

```css
ChatLog { flex-grow: 1; }    /* Takes all remaining space */
Sidebar { width: 20; }       /* Fixed 20-column sidebar */
```

When there isn't enough room, widgets shrink by their `flex-shrink` (default `1`). Set `flex-shrink: 0` to keep a widget's size; `Header` and `Footer` do this by default so they never get squeezed out:

```css
StatusBar { height: 1; flex-shrink: 0; }
```

### Sizing

```css
MyWidget {
    width: 40;          /* Fixed columns */
    height: 10;         /* Fixed rows */
    min-width: 20;      /* Minimum size */
    max-height: 50%;    /* Percentage of parent */
}
```

Dimension values: plain numbers (columns/rows), percentages (`50%`), fractional units (`1fr`), or `auto`.

### Padding and Margin

```css
MyWidget {
    padding: 1;         /* All sides */
    padding: 1 2;       /* Vertical Horizontal */
    padding: 1 2 3 4;   /* Top Right Bottom Left */
    margin: 1;
}
```

### Dock Layout

Pin widgets to edges of their parent:

```css
Header { dock: top; }
Footer { dock: bottom; }
Sidebar { dock: left; }
```

### Grid Layout

```css
GridContainer {
    display: grid;
    grid-template-columns: 1fr 2fr 1fr;
    grid-template-rows: auto 1fr;
    keyline: $primary;       /* Separator lines between cells */
}
```

---

## Events and Messages

### Key Bindings

Declare keyboard shortcuts by implementing `key_bindings()`:

```rust
use crossterm::event::{KeyCode, KeyModifiers};
use textual_rs::event::keybinding::KeyBinding;

fn key_bindings(&self) -> &[KeyBinding] {
    &[
        KeyBinding {
            key: KeyCode::Char('s'),
            modifiers: KeyModifiers::CONTROL,
            action: "save",
            description: "Save",
            show: true,     // Show in Footer
        },
        KeyBinding {
            key: KeyCode::Enter,
            modifiers: KeyModifiers::NONE,
            action: "submit",
            description: "Submit",
            show: false,
        },
    ]
}

fn on_action(&self, action: &str, ctx: &AppContext) {
    match action {
        "save" => { /* handle save */ }
        "submit" => { /* handle submit */ }
        _ => {}
    }
}
```

A key is checked against the focused widget's bindings first, then each of its ancestors' up to the screen, nearest first, as in Python Textual: a dialog can bind Esc on itself while a list inside it has focus. Bindings with `show: true` appear in the `Footer` widget and the command palette. The Footer lists the focused widget's bindings, then its screen's (a Footer beneath a modal keeps its own screen's keys); a screen binding on a key the focused widget also binds is hidden, because the focused widget gets that key first. Built-in widgets' bindings (Checkbox's space, DataTable's arrows and so on) are `show: false`, as in Python Textual, so neither lists them. Footer keys are clickable, as in Textual: a click presses the key (Tab and Ctrl+P included), and the key under the pointer is highlighted (a lighter badge, bright text on `$block-hover-background`). Only the top screen's Footer takes clicks.

### Event Bubbling

Events bubble up the widget tree from child to parent. Return `EventPropagation::Stop` to consume an event:

```rust
fn on_event(&self, event: &dyn std::any::Any, ctx: &AppContext) -> EventPropagation {
    if let Some(msg) = event.downcast_ref::<MyMessage>() {
        // Handle the message
        return EventPropagation::Stop;
    }
    EventPropagation::Continue
}
```

### Posting Messages

Send typed messages between widgets:

```rust
// From on_action or on_event (takes &self):
ctx.post_message(my_id, MyCustomMessage { value: 42 });

// Alias:
ctx.notify(my_id, MyCustomMessage { value: 42 });
```

Messages bubble up from the source widget, and parent widgets can handle them in `on_event()`.

### Mouse Events

Widgets that respond to clicks implement `click_action()`:

```rust
fn click_action(&self) -> Option<&str> {
    Some("toggle")  // Same action as Space/Enter key binding
}
```

The framework handles click-to-focus automatically. Right-click triggers context menus (see below).

The app captures the mouse, so to select text on screen the way the terminal normally does, hold Shift while you drag.

### Copy and Paste

Copying works as in Python Textual. `ctx.copy_to_clipboard(text)` keeps the text in the app (`ctx.clipboard()`) and sends it to the terminal with OSC 52, which sets the terminal's clipboard even over ssh and with no display server; most terminals support it (macOS Terminal does not). In a real terminal it also goes on the system clipboard, held for the life of the app so it stays there on Linux, Wayland included. `App::with_system_clipboard(false)` turns that off: OSC 52 only, and paste uses the app's own clipboard. Input and TextArea copy with Ctrl+C and cut with Ctrl+X.

Ctrl+V pastes the system clipboard, or the app's own when there is none. A paste from the terminal (Ctrl+Shift+V, a middle click) arrives whole, as bracketed paste: the focused widget gets an `event::Paste` in `on_event`, bubbling up like any event. Input takes its first line, as Textual's does; TextArea takes all of it.

```rust
fn on_event(&self, event: &dyn std::any::Any, ctx: &AppContext) -> EventPropagation {
    if let Some(paste) = event.downcast_ref::<textual_rs::event::Paste>() {
        // paste.text
        return EventPropagation::Stop;
    }
    EventPropagation::Continue
}
```

### Context Menus

Provide right-click menu items:

```rust
fn context_menu_items(&self) -> Vec<ContextMenuItem> {
    vec![
        ContextMenuItem::new("Copy", "copy").with_shortcut("Ctrl+C"),
        ContextMenuItem::new("Paste", "paste").with_shortcut("Ctrl+V"),
        ContextMenuItem::new("Delete", "delete"),
    ]
}
```

---

## Reactive State

`Reactive<T>` wraps a value that triggers automatic re-renders when changed. It is built on `reactive_graph` signals.

```rust
use textual_rs::reactive::Reactive;

struct Counter {
    count: Reactive<i32>,
}

impl Counter {
    fn new() -> Self {
        Self { count: Reactive::new(0) }
    }
}

impl Widget for Counter {
    // ...

    fn on_action(&self, action: &str, _ctx: &AppContext) {
        match action {
            "increment" => self.count.update(|v| *v += 1),
            "decrement" => self.count.update(|v| *v -= 1),
            _ => {}
        }
    }

    fn render(&self, ctx: &AppContext, area: Rect, buf: &mut Buffer) {
        // IMPORTANT: use get_untracked() in render() to avoid tracking loops
        let value = self.count.get_untracked();
        let text = format!("Count: {}", value);
        buf.set_string(area.x, area.y, &text, Style::default());
    }
}
```

### API

| Method | Description |
|--------|-------------|
| `Reactive::new(value)` | Create a new reactive value |
| `.get()` | Read with tracking (creates dependency) |
| `.get_untracked()` | Read without tracking (use in render!) |
| `.set(value)` | Set new value, notify dependents |
| `.update(\|v\| ...)` | Mutate in-place, notify dependents |
| `.signal()` | Get inner `ArcRwSignal<T>` for use in closures |

### Computed Values

Derive values from reactive sources:

```rust
use textual_rs::reactive::{Reactive, ComputedReactive};

let count = Reactive::new(3);
let sig = count.signal();
let doubled = ComputedReactive::new(move |_| sig.get() * 2);
assert_eq!(doubled.get_untracked(), 6);
```

---

## Screen Stack

textual-rs supports a screen stack for modal flows (settings panels, dialogs, etc.):

```rust
// Push a new screen (from on_action with &self):
ctx.push_screen_deferred(Box::new(SettingsScreen));

// Pop back to previous screen:
ctx.pop_screen_deferred();
```

---

## Testing

textual-rs includes a headless testing harness for automated UI tests.

### TestApp

`TestApp` creates an `App` with a `TestBackend` (no real terminal needed):

```rust
use textual_rs::TestApp;

#[test]
fn test_my_widget() {
    let test_app = TestApp::new(80, 24, || Box::new(MyScreen));
    // Assert on the rendered buffer
}
```

For tests that need proper CSS styling:

```rust
let test_app = TestApp::new_styled(80, 24, "Button { height: 3; }", || Box::new(MyScreen));
```

To test a fully configured `App` (breakpoints, theme, several stylesheets), and to simulate a terminal resize:

```rust
let app = App::new(|| Box::new(MyScreen))
    .with_css(CSS)
    .with_horizontal_breakpoints(&[(0, "-narrow"), (90, "-wide")]);
let mut test_app = TestApp::from_app(100, 24, app);
test_app.resize(60, 24); // @media and breakpoint classes follow
```

### Pilot -- Simulating Input

`Pilot` lets you simulate user interaction:

```rust
#[tokio::test]
async fn test_typing() {
    let mut test_app = TestApp::new(80, 24, || Box::new(MyScreen));
    let mut pilot = test_app.pilot();

    pilot.press(KeyCode::Tab).await;          // Press a key
    pilot.type_text("hello").await;           // Type a string
    pilot.click(10, 5).await;                 // Click at (col, row)
    pilot.press_with_modifiers(               // Key + modifiers
        KeyCode::Char('s'),
        KeyModifiers::CONTROL,
    ).await;
    pilot.settle().await;                     // Wait for quiescence
}
```

`settle()` returns as soon as nothing is pending inside the app. Work that finishes elsewhere, such as a worker blocked in `spawn_blocking`, may still be running. Wait for the result itself with `settle_until`, which returns whether the condition came true before the timeout:

```rust
let loaded = pilot
    .settle_until(|app| format!("{}", app.backend()).contains("Sunny"), Duration::from_secs(2))
    .await;
assert!(loaded);
```

### Buffer Assertions

Assert on rendered terminal content:

```rust
use textual_rs::testing::assertions::{assert_buffer_lines, assert_cell};

// Check entire rows
assert_buffer_lines(test_app.buffer(), &[
    "Hello",
    "World",
]);

// Check a single cell
assert_cell(test_app.buffer(), 0, 0, "H");
```

### Snapshot Testing

Use the `TestBackend`'s `Display` implementation with [insta](https://insta.rs):

```rust
insta::assert_display_snapshot!(test_app.backend());
```

---

## Themes

textual-rs ships with Python Textual's built-in themes (all but `textual-ansi`), generated from Textual's own definitions. Press **F5** at runtime to cycle through them (`App::with_theme_cycle_key` changes the key).

### Built-in Themes

| Name | Style |
|------|-------|
| `textual-dark` | Default dark theme (Textual's signature palette) |
| `textual-light` | Light variant |
| `nord` | Arctic, north-bluish palette |
| `gruvbox` | Retro groove with warm earth tones |
| `catppuccin-mocha` | Soothing pastel, dark (`catppuccin` also works) |
| `catppuccin-latte` | Soothing pastel, light |
| `catppuccin-frappe` | Soothing pastel, muted dark |
| `catppuccin-macchiato` | Soothing pastel, medium dark |
| `dracula` | Dark theme with vibrant colors |
| `tokyo-night` | Clean dark, inspired by Tokyo Night |
| `monokai` | The classic editor palette |
| `flexoki` | Warm, ink-on-paper colours |
| `solarized-light` | Solarized, light |
| `solarized-dark` | Solarized, dark |
| `rose-pine` | Rosé Pine |
| `rose-pine-moon` | Rosé Pine, moon variant |
| `rose-pine-dawn` | Rosé Pine, light |
| `atom-one-dark` | Atom One, dark |
| `atom-one-light` | Atom One, light |

### Theme Variables

All themes provide the same set of semantic color variables, computed exactly as Textual's `ColorSystem` computes them:

| Variable | Default (textual-dark) |
|----------|----------------------|
| `$primary` | `#0178D4` |
| `$secondary` | `#004578` |
| `$accent` | `#FEA62B` |
| `$surface` | `#1E1E1E` |
| `$panel` | `#242F38` (surface blended toward primary, plus boost) |
| `$background` | `#121212` |
| `$foreground` | `#E0E0E0` |
| `$success` | `#4EBF71` |
| `$warning` | `#FEA62B` |
| `$error` | `#B93C5B` |

Each variable supports lighten/darken modifiers: `$primary-lighten-1` through `$primary-lighten-3`, `$primary-darken-1` through `$primary-darken-3`. Textual's other colour variables work too: `$text-primary`, `$primary-muted`, `$border`, `$border-blurred`, `$surface-active`, `$scrollbar`, `$block-cursor-background`, `$footer-background` and the rest.

### Custom Themes

Set a custom theme on the `AppContext`:

```rust
use textual_rs::css::theme::Theme;

let mut theme = Theme {
    name: "my-theme".to_string(),
    primary: (0, 200, 100),
    secondary: (50, 100, 150),
    accent: (255, 100, 50),
    surface: (30, 30, 30),
    panel: (40, 40, 50),
    background: (20, 20, 20),
    foreground: (230, 230, 230),
    success: (0, 200, 100),
    warning: (255, 200, 0),
    error: (255, 50, 50),
    dark: true,
    luminosity_spread: 0.15,
    variables: HashMap::new(),
};

// Override individual variables:
theme.variables.insert("primary".to_string(), TcssColor::Rgb(100, 200, 255));
```

---

## Workers

Run background tasks without blocking the UI. Workers execute on the Tokio runtime and deliver results as messages.

### Basic Worker

```rust
fn on_mount(&self, id: WidgetId) {
    self.my_id.set(id);
}

fn on_action(&self, action: &str, ctx: &AppContext) {
    if action == "fetch" {
        ctx.run_worker(self.my_id.get(), async {
            // Do async work...
            tokio::time::sleep(Duration::from_secs(2)).await;
            "result data".to_string()
        });
    }
}

fn on_event(&self, event: &dyn Any, _ctx: &AppContext) -> EventPropagation {
    if let Some(result) = event.downcast_ref::<WorkerResult<String>>() {
        // Handle the result
        self.data.set(result.value.clone());
        return EventPropagation::Stop;
    }
    EventPropagation::Continue
}
```

To start work as soon as a widget appears (a first fetch, say), use `on_mounted`, which receives the context:

```rust
fn on_mounted(&self, id: WidgetId, ctx: &AppContext) {
    self.my_id.set(id);
    ctx.run_worker(id, async { fetch_forecast().await });
}
```

Workers also run under `TestApp`, which carries its own tokio `LocalSet`, so a plain `#[tokio::test]` is enough. Call `pilot.settle().await` (or `settle_until` for work that finishes off the event loop); finished results are delivered as messages:

```rust
#[tokio::test]
async fn loads_on_mount() {
    let mut app = TestApp::new_styled(80, 24, CSS, || Box::new(MyScreen));
    app.pilot().settle().await;
    // assert on app.buffer()
}
```

A synchronous `#[test]` can build a `TestApp` whose widgets start workers or timers at mount too; they just don't run until something settles.

### Timers

Run something on a schedule without polling the clock from `render`. `ctx.set_interval(id, every)` delivers a `TimerTick` to the widget every period; `ctx.set_timer(id, after)` delivers one. The app re-renders after each tick, and timers stop when the widget unmounts:

```rust
use textual_rs::event::timer::{TimerHandle, TimerTick};

fn on_mounted(&self, id: WidgetId, ctx: &AppContext) {
    // Refresh the forecast every 15 minutes.
    *self.refresh.borrow_mut() = Some(ctx.set_interval(id, Duration::from_secs(15 * 60)));
}

fn on_event(&self, event: &dyn Any, ctx: &AppContext) -> EventPropagation {
    if let Some(tick) = event.downcast_ref::<TimerTick>() {
        if self.refresh.borrow().as_ref().map(|h| h.id()) == Some(tick.timer) {
            ctx.run_worker(self.my_id.get(), fetch_forecast());
            return EventPropagation::Stop;
        }
    }
    EventPropagation::Continue
}
```

`TimerHandle::cancel()` stops a timer early. Missed ticks (after a slow frame) are skipped, not delivered in a burst. Under `TestApp`, wait for ticks with `pilot.settle_until(...)`.

### Worker with Progress

Stream incremental updates during long-running tasks:

```rust
ctx.run_worker_with_progress(my_id, |progress_tx| {
    Box::pin(async move {
        for i in 0..100 {
            let _ = progress_tx.send(i as f32 / 100.0);
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        "complete"
    })
});

// Handle progress in on_event:
if let Some(progress) = event.downcast_ref::<WorkerProgress<f32>>() {
    self.progress.set(progress.progress);
}
```

Workers are automatically cancelled when their owning widget is unmounted.

---

## Command Palette

Press **Ctrl+P** to open the command palette -- a fuzzy-search overlay that lists all visible key bindings and registered commands.

Register app-level commands:

```rust
let mut app = App::new(|| Box::new(MyScreen));
app.register_command("Reload Config", "reload-config");
app.register_command("Toggle Debug", "toggle-debug");
```

---

## ScrollRegion — Direct Buffer Scrolling

`ScrollView` is for composed child widgets. When your widget does its own buffer writes (custom styling, per-cell colors), use `ScrollRegion` + `ScrollContent` instead:

```rust
use textual_rs::{ScrollContent, ScrollRegion};
use textual_rs::widget::context::AppContext;
use ratatui::{buffer::Buffer, layout::Rect, style::{Color, Style}};

struct MessagePane {
    lines: Vec<(String, Color)>,
}

impl ScrollContent for MessagePane {
    fn content_height(&self) -> usize {
        self.lines.len()
    }

    fn render_content(&self, _ctx: &AppContext, buf: &mut Buffer, area: Rect, scroll_offset: usize) {
        for (i, (text, color)) in self.lines.iter().enumerate().skip(scroll_offset).take(area.height as usize) {
            let row = (i - scroll_offset) as u16;
            let style = Style::default().fg(*color);
            buf.set_string(area.x, area.y + row, text, style);
        }
    }
}

// In compose():
Box::new(ScrollRegion::new(Box::new(MessagePane { lines: vec![] })))
```

`ScrollRegion` handles Up/Down/PageUp/PageDown/Home/End key bindings, mouse wheel, and draws a sub-cell vertical scrollbar automatically. The `render_content` callback receives the already-clipped viewport rect and the scroll offset — draw only what's visible.

---

## Pixel Images

With the `images` feature, the `Image` widget draws real pixels over the Kitty, Sixel or iTerm2 graphics protocols, and half blocks (two pixels per cell) everywhere else.

```toml
textual-rs = { version = "0.10", features = ["images"] }
```

```rust
use textual_rs::Image;

// RGBA bytes, row by row, 4 per pixel.
let image = Image::from_rgba(width, height, pixels);
```

```css
Image { width: 40; height: 12; }
```

The picture is scaled to fill the widget's area, keeping its aspect ratio. When the user changes the font size, the cell size is re-read on the resize that follows and pictures re-encode for the new cells; if your app builds pixel buffers from `ctx.cell_pixel_size()`, rebuild them when it changes. For a crisp picture, size the pixel buffer from the cell size: an area of `w x h` cells holds `w * cw` by `h * ch` pixels, where `(cw, ch) = ctx.cell_pixel_size()`. `ctx.image_protocol()` says which protocol is in use.

### Choosing the protocol

Highest priority first:

1. `TEXTUAL_IMAGE_PROTOCOL=kitty|sixel|iterm2|halfblocks` in the environment, so users can correct it for their terminal.
2. `App::with_image_protocol(ImageProtocol::Sixel)`, set by the app.
3. The terminal's own answer to a query at startup.

Some terminals get special handling. Konsole and WezTerm are refused Kitty and Sixel by default because their implementations are incomplete; force a protocol to try anyway. Konsole 26.04 and newer gets Sixel by itself (outside tmux, where `KONSOLE_VERSION` can't be trusted). On Windows, Windows Terminal (1.22 and newer, found by `WT_SESSION`) gets Sixel; set `TEXTUAL_IMAGE_PROTOCOL=halfblocks` on an older one. Inside tmux, the attached terminal is asked for directly, so a stale `KONSOLE_VERSION` from the session's first terminal doesn't block Kitty. The query is skipped when a protocol is forced and on Windows: a terminal that never answers would otherwise swallow the first keypress.

### Animation

`image.set_rgba(width, height, pixels)` replaces the picture from any handler or `render`. A still picture is encoded once. Each `Image` caps how often a new picture goes to the terminal; frames set faster are held and only the newest is sent. Defaults: 15 fps for Sixel and iTerm2 (5 inside tmux, which drains them slowly), 30 for Kitty, no cap for half blocks. Change it with `image.set_max_fps(Some(10.0))`, or `None` for no cap.

Kitty frames are zlib-compressed and keep one image id per `Image`, so new frames replace the old one in the terminal.

### Text over a picture

Draw the picture, then the text, in the same `render`:

```rust
fn render(&self, ctx: &AppContext, area: Rect, buf: &mut Buffer) {
    self.sky.render(ctx, area, buf);
    buf.set_string(area.x + 2, area.y + 1, "21°  light rain", style);
}
```

With half blocks the text sits on the picture's colours. With a pixel protocol a cell shows text or pixels, not both, so each text cell is a small hole in the picture. After the frame the app gives each one the average colour of the pixels it covers (unless your text set its own background), and keeps the rest of the picture whole:

- Kitty: the picture restarts after the text so the rest of the row keeps drawing.
- Sixel and iTerm2: text cells are sent after the picture, and again whenever the picture changes, so a new frame never paints over them.

`Image::mend` does the same by hand, for rendering outside the app.

### Overlays

Kitty pictures keep their pixels under a toast, the command palette, a context menu or a modal screen: Kitty's placeholders are text cells, so whatever is drawn on top takes their place. Sixel and iTerm2 pictures paint over text, so while one of those is showing they draw as half blocks and return to pixels after.

Try it:

```bash
cargo run --example pixels --features images
TEXTUAL_IMAGE_PROTOCOL=sixel cargo run --example pixels --features images
```

---

## Built-in Widgets

textual-rs ships with 22+ ready-to-use widgets:

### Layout

| Widget | Description |
|--------|-------------|
| `Vertical` | Stacks children vertically (default layout direction) |
| `Horizontal` | Arranges children side-by-side horizontally |
| `ScrollView` | Scrollable container for composed child widgets |
| `ScrollRegion` | Scrollable viewport for direct buffer rendering — implement `ScrollContent` |

### Display

| Widget | Description |
|--------|-------------|
| `Label` | Static text display |
| `Placeholder` | Bordered placeholder with optional label |
| `ProgressBar` | Determinate progress indicator (0.0 to 1.0) |
| `Sparkline` | Inline sparkline chart from a Vec of f64 values |
| `Markdown` | Inline Markdown renderer (headers, lists, code blocks, emphasis) |
| `Log` | Append-only scrolling log (push_line to add text) |
| `Image` | Pixels over Kitty, Sixel or iTerm2, half blocks elsewhere (`images` feature) |

### Form Controls

| Widget | Description |
|--------|-------------|
| `Button` | Clickable button with variants (Default, Primary, Success, Warning, Error) |
| `Input` | Single-line text input with optional validation |
| `TextArea` | Multi-line text editor |
| `Checkbox` | Toggle checkbox with label |
| `Switch` | On/off toggle switch |
| `RadioButton` | Single radio option (usually used inside RadioSet) |
| `RadioSet` | Group of mutually exclusive radio buttons |
| `Select` | Dropdown selection with popup overlay |

### Data Display

| Widget | Description |
|--------|-------------|
| `DataTable` | Sortable, scrollable data table with column definitions |
| `ListView` | Scrollable list of selectable items |
| `Tree` | Hierarchical tree with expand/collapse |

### Navigation

| Widget | Description |
|--------|-------------|
| `Header` | Application header bar with title and optional subtitle |
| `Footer` | Shows key bindings from the focused widget and the active screen |
| `Tabs` / `TabbedContent` | Tab bar with switchable panes |
| `Collapsible` | Expandable/collapsible content section |

### System

| Widget | Description |
|--------|-------------|
| `CommandPalette` | Fuzzy-search command overlay (Ctrl+P) |

---

## Global Key Bindings

These work everywhere in a textual-rs application:

| Key | Action |
|-----|--------|
| `Tab` | Cycle focus to next focusable widget |
| `Shift+Tab` | Cycle focus backward |
| `Ctrl+Q` | Quit the application, from any screen (a priority App binding, as in Textual) |
| `Ctrl+C` (twice) | Quit the application |
| `F5` | Cycle through built-in themes (`App::with_theme_cycle_key`) |
| `Ctrl+P` | Open command palette |
| Right-click | Open context menu (if widget provides items) |

### App bindings

A widget's bindings reach it only through the focus chain of the screen on top, so a key bound on one screen does nothing while a modal is open. Keys that must always work go on the App itself, as Textual's `App.BINDINGS`:

```rust
static APP_KEYS: &[KeyBinding] = &[KeyBinding {
    key: KeyCode::Char('r'),
    modifiers: KeyModifiers::CONTROL,
    action: "refresh",
    description: "Refresh",
    show: true,
}];

App::new(|| Box::new(MainScreen))
    .with_bindings(APP_KEYS)
    .on_app_action(|action, ctx| {
        if action == "refresh" {
            ctx.toast_info("Refreshing");
        }
    })
```

- `with_bindings`: checked after the focused widget and its ancestors find no binding for the key, whichever screen is on top. Bindings with `show: true` appear in every Footer.
- `with_priority_bindings`: checked before the focused widget, as Textual's `priority=True`. They replace the default, Ctrl+Q to quit (`DEFAULT_PRIORITY_BINDINGS`); pass `&[]` to have none, or include that binding to keep it. Those with `show: true` appear in every Footer, so to list Ctrl+Q, pass it again with `show: true`.
- The action `"quit"` quits; every other action goes to `on_app_action`.

### Quitting programmatically

Call `ctx.quit()` from any `on_action` handler to exit cleanly:

```rust
fn on_action(&self, action: &str, ctx: &AppContext) {
    if action == "quit" {
        ctx.quit();
    }
}
```

---

## Debugging

### Dispatch tracing

Set `TEXTUAL_RS_DEBUG=1` to log every message dispatch, and to print the detected terminal capabilities (including the image protocol and cell size) when the app exits. While the app owns the screen, these lines go to a log file in the temp directory (its path is printed on exit) so they don't scroll the UI; redirect stderr (`2>debug.log`) to get them in a file of your choosing:

```
TEXTUAL_RS_DEBUG=1 cargo run
```

Output shows the message type, the full widget bubble chain, where `Stop` was returned, or a dead-letter warning when the message reaches the root unhandled:

```
[textual-rs dispatch] myapp::workers::RefreshResult → [DataTable, Screen]
[textual-rs dispatch]   no handler matched: message bubbled to root unhandled
```

This is particularly useful when worker results go silent — the most common cause is a type mismatch in `downcast_ref` inside `on_event`.

---

## Full Example: IRC Client Layout

Here is a complete example showing a weechat-style IRC client with sidebars, chat log, and input bar:

```rust
use textual_rs::{App, Widget, Header, Footer, ListView, Log, Input};
use textual_rs::widget::context::AppContext;
use ratatui::{buffer::Buffer, layout::Rect};

struct ChannelPane;
impl Widget for ChannelPane {
    fn widget_type_name(&self) -> &'static str { "ChannelPane" }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(ListView::new(vec![
            "#general".into(), "#rust".into(), "#help".into(),
        ]))]
    }
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
}

struct ChatLog;
impl Widget for ChatLog {
    fn widget_type_name(&self) -> &'static str { "ChatLog" }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        let log = Log::new();
        log.push_line("[12:01] <alice> hello everyone".into());
        log.push_line("[12:02] <bob> hey alice!".into());
        vec![Box::new(log)]
    }
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
}

struct MainRegion;
impl Widget for MainRegion {
    fn widget_type_name(&self) -> &'static str { "MainRegion" }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(ChannelPane), Box::new(ChatLog)]
    }
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
}

struct IrcScreen;
impl Widget for IrcScreen {
    fn widget_type_name(&self) -> &'static str { "IrcScreen" }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![
            Box::new(Header::new("IRC Client")),
            Box::new(MainRegion),
            Box::new(Input::new("Type a message...")),
            Box::new(Footer),
        ]
    }
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
}

fn main() -> anyhow::Result<()> {
    App::new(|| Box::new(IrcScreen))
        .with_css("
            MainRegion { layout-direction: horizontal; flex-grow: 1; }
            ChannelPane { width: 20; border: tall #4a4a5a; background: $panel; }
            ChatLog { flex-grow: 1; background: $background; color: $success; }
        ")
        .run()
}
```
