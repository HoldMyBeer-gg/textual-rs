# textual-rs CSS Property Reference

textual-rs uses TCSS (Textual CSS) for styling. Stylesheets are parsed and applied via a specificity-based cascade. This document covers every supported property, value format, and theme variable.

## Selectors

### Type Selector

Matches widgets by their `widget_type_name()`. Convention is PascalCase.

```css
Button { color: white; }
MyCustomWidget { background: #1e1e1e; }
```

### Class Selector

Matches widgets that return the class name from `classes()`.

```css
.primary { background: #0178d4; }
.error { color: #ba3c5b; }
```

### ID Selector

Matches a single widget by the value returned from `id()`.

```css
#sidebar { width: 20; }
#main-content { flex-grow: 1; }
```

### Universal Selector

Matches all widgets.

```css
* { color: white; }
```

### Pseudo-class Selector

Matches widgets in a specific state. Append to any other selector.

```css
Button:focus { border: tall #00ffa3; }
Input:hover { background: #2a2a3a; }
*:disabled { opacity: 0.5; }
```

Supported pseudo-classes:

| Pseudo-class | When active |
|-------------|-------------|
| `:focus` | Widget has keyboard focus |
| `:hover` | Mouse cursor is over the widget |
| `:disabled` | Widget is in disabled state |

### Focused borders

A focused widget is drawn with the border of the winning `:focus` rule, style and colour. Input's own default is one (`Input:focus { border: tall $border; }`):

```css
Input { border: inner #5c6686; }
Input:focus { border: inner #8fa0d8; }   /* drawn exactly like this */
```

Descendant forms count too (`Screen Input:focus`). Any `:focus` rule that applies to a widget, the built-in ones included (Input, Button), means its focus looks exactly as the stylesheets say, as in Textual: so `Input { border: inner #5c6686; }` alone keeps that border when focused, since an app rule beats the built-in `Input:focus`. A widget no `:focus` rule applies to gets the default focus look, in theme colours:

- with a border, the border keeps its style and takes `$border`;
- without a border but with room for one (at least 3x3), an inner `round` border in `$border`, with the content inside it;
- one or two rows, its label on `$block-cursor-background` in `$block-cursor-foreground` and `$block-cursor-text-style`, as Textual's ToggleButton label. Checkbox and RadioButton highlight the label only, Tabs the active tab; any other widget, everything it drew. A widget names its label with `Widget::label_area`.

---

## Media Queries (Breakpoints)

Rules inside `@media` only apply while the terminal size matches. Sizes are in cells, and a resize re-styles on the next render.

```css
#sidebar { width: 30; }

@media (width < 70) {
    #sidebar { display: none; }
}

@media (min-width: 70) and (max-width: 119) {
    #sidebar { width: 20; }
}
```

| Condition | Meaning |
|-----------|---------|
| `(width < N)`, `<=`, `>`, `>=`, `=` | compare terminal columns to N |
| `(height < N)` etc. | compare terminal rows to N |
| `(min-width: N)` / `(max-width: N)` | same as `width >= N` / `width <= N` |
| `(min-height: N)` / `(max-height: N)` | same for rows |

Join conditions with `and`. Nested `@media` blocks must all match. Media rules keep their normal specificity; at equal specificity the later rule wins, so put breakpoints after the base rules.

### Breakpoint Classes

Instead of `@media`, the app can put a size class on the active screen and you style against it:

```rust
App::new(|| Box::new(MainScreen))
    .with_horizontal_breakpoints(&[(0, "-narrow"), (90, "-wide")])
    .with_vertical_breakpoints(&[(0, "-short"), (20, "-tall")])
```

```css
MainScreen.-narrow #sidebar { display: none; }
MainScreen.-wide #sidebar { width: 40; }
```

Each entry is `(min_cells, class)`. The screen gets the class of the highest threshold the terminal reaches, and the other classes in that list are removed. Width and height lists are independent.

### Runtime Classes

Classes from `Widget::classes()` are fixed. To toggle classes while the app runs, use the `AppContext` methods (all take `&self`, so they work from `on_action` and event handlers):

| Method | Effect |
|--------|--------|
| `ctx.add_class(id, "busy")` | add a class |
| `ctx.remove_class(id, "busy")` | remove a runtime class |
| `ctx.toggle_class(id, "busy")` | flip it; returns true if now present |
| `ctx.has_class(id, "busy")` | check static or runtime classes |

`.class` selectors match both kinds. Styles and layout update on the next render.

---

## Layout Properties

### display

Controls the layout algorithm.

| Value | Description |
|-------|-------------|
| `flex` | Flexbox layout (default) |
| `grid` | CSS Grid layout |
| `block` | Block layout |
| `none` | Widget is not rendered |

```css
MyWidget { display: flex; }
GridContainer { display: grid; }
```

### layout-direction

Controls the main axis for flex children.

| Value | Description |
|-------|-------------|
| `vertical` | Stack children top-to-bottom (default) |
| `horizontal` | Arrange children left-to-right |

```css
Sidebar { layout-direction: vertical; }
Toolbar { layout-direction: horizontal; }
```

### flex-grow

Proportion of remaining space this widget should consume. Default: `0`.

```css
ChatLog { flex-grow: 1; }
Sidebar { flex-grow: 0; }   /* Does not grow */
```

Multiple siblings with `flex-grow` share space proportionally (e.g., `1` and `2` gives 1/3 and 2/3).

### flex-shrink

How much a widget gives up when its parent is too small. Default: `1`. `0` keeps its size.

```css
StatusBar { height: 1; flex-shrink: 0; }
```

`Header` and `Footer` default to `flex-shrink: 0`.

### width / height

Set explicit dimensions.

| Value | Description |
|-------|-------------|
| `auto` | Determined by content and layout (default). A widget that knows its content width (Button) is sized to it, plus padding and border, as in Textual |
| `30` | Fixed columns/rows |
| `50%` | Percentage of parent |
| `1fr` | Fractional unit (grid/flex) |

```css
Sidebar { width: 20; }
Header { height: 1; }
Panel { width: 50%; }
```

### min-width / min-height / max-width / max-height

Constrain dimensions.

```css
Button { min-width: 16; }
DataTable { min-height: 5; }
Panel { max-height: 50%; }
```

### padding

Space between the widget's border and its content, in character cells. It insets both the widget's own drawing (Input's text starts after `padding: 0 2`) and its children.

```css
/* All sides */
MyWidget { padding: 1; }

/* Vertical Horizontal */
MyWidget { padding: 1 2; }

/* Top Right Bottom Left */
MyWidget { padding: 1 2 3 4; }
```

### margin

Space outside the widget's border.

```css
MyWidget { margin: 1; }
MyWidget { margin: 0 1; }
MyWidget { margin: 1 2 1 2; }
```

### dock

Pin a widget to an edge of its parent container. Docked widgets are removed from normal flow.

| Value | Description |
|-------|-------------|
| `top` | Pin to top edge |
| `bottom` | Pin to bottom edge |
| `left` | Pin to left edge |
| `right` | Pin to right edge |

```css
Header { dock: top; height: 1; }
Footer { dock: bottom; height: 1; }
```

### overflow

Controls content overflow behavior.

| Value | Description |
|-------|-------------|
| `visible` | Content is not clipped (default) |
| `hidden` | Content is clipped |
| `scroll` | Scrollbars are always shown |
| `auto` | Scrollbars shown when content overflows |

```css
ScrollView { overflow: auto; }
```

### scrollbar-gutter

Reserve space for scrollbar even when not scrolling.

```css
ScrollView { scrollbar-gutter: true; }
```

---

## Grid Properties

### grid-template-columns / grid-template-rows

Define grid track sizes. Accepts space-separated dimension values.

```css
GridContainer {
    display: grid;
    grid-template-columns: 1fr 2fr 1fr;
    grid-template-rows: auto 1fr;
}
```

Fractional units (`fr`) distribute remaining space proportionally.

### keyline

Draw separator lines between grid children.

```css
GridContainer {
    display: grid;
    keyline: $primary;
}
```

Accepts any color value (hex, rgb, theme variable).

---

## Visual Properties

### shadow

A drop shadow: the cells two columns to the right of the widget (from its second row down) and the row below it (shifted two columns right) are blended 60% toward the shadow colour, text and background both. Default: `none`.

```css
Dialog { shadow: #000000; }
Dialog { shadow: $background-darken-3; }
Panel  { shadow: none; }
```

The shadow is drawn right after the widget, over what was drawn before it, so it looks best on widgets drawn last: dialogs, modals and floating panels. It needs something to darken: over a near-black background (most dark themes) a dark shadow is barely visible.

### color

Foreground text color.

```css
Label { color: #e0e0e0; }
Button { color: $foreground; }
Button { color: auto 87%; }   /* white or black, whichever contrasts, at 87% */
```

As in Textual, a colour with alpha is blended over the widget's background, and `auto` picks white on a dark background or black on a light one, then blends it in. `$text` and `$button-color-foreground` are `auto 87%`.

### text-style

Bold, italic and the rest, in Textual's words: `bold` (`b`), `italic` (`i`), `underline` (`u`), `reverse` (`r`), `strike` (`s`), `dim` (`d`), `blink`, `none`, and `not` before any of them to take it away. A theme style variable works too.

```css
Button { text-style: bold; }
Button:focus { text-style: $button-focus-text-style; }   /* b reverse */
Label.quiet { text-style: italic not bold; }
```

### background

Background fill color.

```css
Panel { background: #1e1e1e; }
Screen { background: $background; }
```

A screen gets `background: $background` by default, as in Textual.

### background-tint

Blend the background toward a colour by a percentage, as Textual does (a focused Input is tinted 5% toward the text colour):

```css
Input:focus { background-tint: $foreground 5%; }
```

### border

Border style around the widget, and optionally its colour. The colour is the border's own; the text colour (`color`) is left alone. Without one, the border uses `color`.

```css
/* Style only */
Input { border: round; }

/* Style + color */
Input { border: tall #4a4a5a; }
Input { border: tall $border-blurred; }
```

`border-top`, `border-right`, `border-bottom` and `border-left` set one edge each, with the same values. Each edge is drawn from its own style; a top or bottom edge without side borders runs the full width. A later `border` resets all four.

```css
/* Textual's Button: a light line above, a dark one below */
Button { border: none; border-top: tall $surface-lighten-1; border-bottom: tall $surface-darken-1; }
```

### Border Styles

The styles are Python Textual's, drawn from its border tables cell by cell. Some cells stand on the widget's background and some on its parent's (what was painted under the widget), so `tall`, `wide`, `inner` and the other block borders join the widget to its surroundings without gaps.

| Style | Characters | Description |
|-------|-----------|-------------|
| `none` | (none) | No border |
| `blank`, `hidden` | (spaces) | Takes a border's space, draws nothing |
| `ascii` | `+-\|` | Plain ASCII characters |
| `solid` | `┌┐└┘│─` | Single-line box drawing |
| `round` (or `rounded`) | `╭╮╰╯│─` | Rounded corners |
| `heavy` | `┏┓┗┛┃━` | Heavy lines |
| `double` | `╔╗╚╝║═` | Double-line box drawing |
| `dashed` | `┏┓┗┛╏╍` | Heavy dashed lines |
| `tall` | `▊▔▎▁` | Eighth-block lines top and bottom, quarter-block bars at the sides that run the full height. Input's border |
| `panel` | `▊█▎▁` | Like `tall`, with a solid top row for a title |
| `wide` (or `tab`) | `▁▎▊▔` | Eighth-block lines above and below the widget |
| `hkey` | `▔▁` | Lines above and below only |
| `vkey` | `▏▕` | Lines at the sides only |
| `inner` | `▗▄▖▐▌▝▀▘` | Quadrant blocks just inside the edge, on the parent's colour |
| `outer` | `▛▀▜▌▐▙▄▟` | Quadrant blocks along the edge |
| `thick` | `█▀▄` | Full blocks at the sides |
| `block` | `▄█▀` | Half blocks above and below on the parent's colour, full blocks at the sides |
| `mcgugan-box` (or `mcgugan`) | `▁▔▎` | One-eighth lines with separate inside and outside colours. A textual-rs border |

Without Unicode, the block styles fall back to `ascii`.

### border-title

Text displayed in the border's top edge.

```css
Input { border: rounded; border-title: "Username"; }
```

### text-align

Horizontal text alignment within the widget.

| Value | Description |
|-------|-------------|
| `left` | Left-aligned (default) |
| `center` | Centered |
| `right` | Right-aligned |

```css
Button { text-align: center; }
```

### visibility

Toggle widget visibility.

| Value | Description |
|-------|-------------|
| `visible` | Rendered normally (default) |
| `hidden` | Space reserved but not painted |

```css
.hidden { visibility: hidden; }
```

### opacity

Widget opacity from `0.0` (fully transparent) to `1.0` (fully opaque). Default: `1.0`.

```css
*:disabled { opacity: 0.5; }
```

### hatch

Background fill pattern using Unicode characters.

| Value | Description |
|-------|-------------|
| `cross` | Cross-hatch pattern (braille dots) |
| `horizontal` | Horizontal lines |
| `vertical` | Vertical lines |
| `left` | Diagonal lines (top-right to bottom-left) |
| `right` | Diagonal lines (top-left to bottom-right) |

```css
Placeholder { hatch: cross; }
```

---

## Color Formats

### Hex Colors

```css
MyWidget {
    color: #ffffff;       /* 6-digit hex */
    background: #1e1e1e;
}
```

### RGB Function

```css
MyWidget {
    color: rgb(255, 255, 255);
    background: rgb(30, 30, 30);
}
```

### Named Colors

Standard terminal color names:

```css
MyWidget { color: red; }
MyWidget { color: white; }
```

### Theme Variables

Reference the active theme's color palette with `$`:

```css
MyWidget {
    color: $foreground;
    background: $primary;
}
```

### Lighten / Darken Modifiers

Adjust theme colors by appending `-lighten-N` or `-darken-N` (N = 1, 2, or 3):

```css
MyWidget {
    background: $primary-lighten-1;   /* Slightly lighter */
    color: $primary-lighten-2;        /* Lighter still */
    border: tall $accent-darken-1;    /* Slightly darker accent */
}
```

The step size is controlled by the theme's `luminosity_spread` (default 0.15). Each level moves lightness (L* in CIE-Lab, as Textual does) by `spread / 2`.

---

## Theme Variables Reference

All built-in themes provide these variables:

| Variable | Semantic Role | textual-dark Default |
|----------|---------------|---------------------|
| `$primary` | Primary brand color, active elements | `rgb(1, 120, 212)` |
| `$secondary` | Secondary/muted variant of primary | `rgb(0, 69, 120)` |
| `$accent` | Accent/highlight color for emphasis | `rgb(254, 166, 43)` |
| `$surface` | Elevated surface (cards, panels base) | `rgb(30, 30, 30)` |
| `$panel` | Panel background (surface blended toward primary, plus boost) | `rgb(36, 47, 56)` |
| `$background` | Page/screen background | `rgb(18, 18, 18)` |
| `$foreground` | Default text color | `rgb(224, 224, 224)` |
| `$success` | Success state color | `rgb(78, 191, 113)` |
| `$warning` | Warning state color | `rgb(254, 166, 43)` |
| `$error` | Error/danger state color | `rgb(185, 60, 91)` |
| `$border` | Border of a focused widget (`$primary`) | `rgb(1, 120, 212)` |
| `$border-blurred` | Border of an unfocused widget (`$surface` darkened, as Textual computes it) | `rgb(25, 25, 25)` |

Each variable also supports shade suffixes:

- `$primary-lighten-1`, `$primary-lighten-2`, `$primary-lighten-3`
- `$primary-darken-1`, `$primary-darken-2`, `$primary-darken-3`

This applies to all 10 base variables (e.g., `$accent-lighten-2`, `$error-darken-1`).

Every other colour variable Textual's `ColorSystem` generates resolves too, with Textual's values: `$text-primary` (and `-secondary`, `-accent`, `-success`, `-warning`, `-error`), `$primary-muted` (and the same family), `$foreground-muted`, `$foreground-disabled`, `$boost`, `$surface-active`, `$block-cursor-background`, `$block-hover-background`, `$scrollbar` and its states, `$link-background-hover`, `$footer-background`, `$input-cursor-background`, `$input-selection-background`, `$markdown-h1-color` through `$markdown-h6-color`, `$button-foreground`. `$text`, `$text-muted` and `$text-disabled` are `auto` contrast colours (87%, 60%, 38%), blended over the widget's background. Text colours with alpha are blended over the background as Textual does; background colours with alpha are blended over whatever is beneath the widget, colours only, so its text shows through dimmed (a `ModalScreen` is `$background 60%`, as in Textual). The blend can't reach pixel pictures, which stay at full brightness, so over a screen with pictures `ModalScreen { background: transparent; }` looks better: a transparent background changes nothing beneath it. An opaque background replaces what is beneath it, text included.

---

## Built-in Widget Defaults

The framework applies these defaults in a tier below your stylesheets: any rule of yours wins over them, whatever its specificity (Textual's DEFAULT_CSS works the same way). Input and Button follow Textual's DEFAULT_CSS; the other widgets are being brought in line.

```css
Button { width: auto; min-width: 16; height: 3; text-align: center; text-style: bold; color: $button-foreground; background: $surface; border: none; border-top: tall $surface-lighten-1; border-bottom: tall $surface-darken-1; }
Button:focus { text-style: $button-focus-text-style; background-tint: $foreground 5%; }
Button:hover { border-top: tall $surface; background: $surface-darken-1; }
Button.primary { color: $button-color-foreground; background: $primary; border-top: tall $primary-lighten-3; border-bottom: tall $primary-darken-3; }
Button.primary:hover { background: $primary-darken-2; border-top: tall $primary; }
Button.success { color: $button-color-foreground; background: $success; border-top: tall $success-lighten-2; border-bottom: tall $success-darken-3; }
Button.success:hover { background: $success-darken-2; border-top: tall $success; }
Button.warning { color: $button-color-foreground; background: $warning; border-top: tall $warning-lighten-2; border-bottom: tall $warning-darken-3; }
Button.warning:hover { background: $warning-darken-2; border-top: tall $warning; }
Button.error { color: $button-color-foreground; background: $error; border-top: tall $error-lighten-2; border-bottom: tall $error-darken-3; }
Button.error:hover { background: $error-darken-1; border-top: tall $error; }
Checkbox { height: 1; }
Collapsible { min-height: 1; }
DataTable { border: mcgugan-box; min-height: 5; }
DirectoryTree { border: rounded; min-height: 5; flex-grow: 1; }
Footer { height: 1; flex-shrink: 0; }
Header { height: 1; flex-shrink: 0; }
Horizontal { layout-direction: horizontal; }
Input { background: $surface; color: $foreground; padding: 0 2; border: tall $border-blurred; width: 100%; height: 3; }
Input:focus { border: tall $border; background-tint: $foreground 5%; }
Label { min-height: 1; }
ListView { min-height: 3; flex-grow: 1; }
Log { min-height: 3; flex-grow: 1; }
Markdown { min-height: 3; }
MaskedInput { background: $surface; color: $foreground; padding: 0 2; border: tall $border-blurred; width: 100%; height: 3; }
MaskedInput:focus { border: tall $border; background-tint: $foreground 5%; }
Placeholder { border: rounded; min-height: 3; min-width: 10; }
ProgressBar { height: 1; }
RadioButton { height: 1; }
RadioSet { layout-direction: vertical; }
ScrollView { overflow: auto; }
Select { border: mcgugan-box; height: 3; }
Sparkline { height: 1; }
Switch { border: tall $border-blurred; background: $surface; padding: 0 2; }
Switch:focus { border: tall $border; background-tint: $foreground 5%; }
Tabs { height: 1; }
TabbedContent { min-height: 3; layout-direction: vertical; }
TabBar { height: 1; }
TextArea { border: mcgugan-box; min-height: 5; }
Tree { border: mcgugan-box; min-height: 5; }
Vertical { layout-direction: vertical; }
```
