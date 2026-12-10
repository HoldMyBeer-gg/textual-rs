# Changelog

All notable changes to textual-rs will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

## [0.11.1] - 2026-12-10

### Fixed
- A Sixel picture over a blank row in the terminal's own colours no longer leaves a stripe under it. Sixel draws in 6-pixel bands, and the last band spills into the row below; that row is sent again after each new frame so its text covers the spill, but a blank cell with no colour of its own was never sent again and kept a line of the picture's colours that changed with each frame (Konsole)

## [0.11.0] - 2026-12-09

### Added
- `Widget::content_height(width)`, the height-wise twin of `content_width`: a widget with `height: auto` is that tall at the width the layout gives it, plus padding and border. Taffy measures it, so wrapped text can make a widget taller. `AppContext::request_layout` asks for the layout to be worked out again when it changes
- `life` example: Conway's Game of Life on a board with no edges (only live cells are stored), drawn with half blocks and tinted by age. Arrows pan, `i`/`o` or the mouse wheel zoom, a click toggles a cell, `g` places a Gosper glider gun
- Screenshots in the README, drawn from the examples themselves: `cargo test --test screenshots -- --ignored` opens each example under `TestApp`, drives it with keys and clicks, and writes its screen to `docs/images/` as SVG. Block, box-drawing and braille characters are drawn as shapes, so they join up in any font

### Changed
- Dropped the unused `walkdir` dependency (cargo warned about it on every build)
- The `demo` example shows the widgets on their built-in styles, in four tabs: Widgets, Borders (every border style), Data, and Colours (theme variables with their shades, `text-style`, Markdown). Its old stylesheet restyled every widget, which hid the Textual look, and its `*:focus` rule left the tab bar blank
- `TabbedContent::panes` is an `Rc<Vec<Box<dyn Widget>>>` (was a `Vec`), so the mounted pane can share it. `TabbedContent::new` takes the same arguments
- The `irc_demo` and `screen_stack` examples no longer restyle the built-in widgets: panes have titled borders, and the modal dims the screen beneath (`screen_stack` set `ModalScreen { background: transparent; }` before)

### Fixed
- A Label or Switch with `width: auto` in a Horizontal is sized to its content, as in Textual. It got zero width and was not drawn, since only Button reported a content width
- TabbedContent mounts the active pane itself, as Textual mounts a TabPane, so a rule on the pane's type (`InputsPane { padding: 1 2; }`) styles it. Only the pane's children were mounted, and the rule matched nothing
- Markdown wraps long lines at its width (a wrapped list item lines up under its text), takes the height of its wrapped text instead of collapsing to its min-height, and draws inline code on the code background without the backticks
- DataTable, Tree and ListView with no height take their content's height, as in Textual. They collapsed to their min-height (a seven-row DataTable showed one row). A Tree grows and shrinks as its nodes open and close
- `TestApp` no longer writes OSC 8 hyperlink escapes to the real stdout, where they showed up in test output. Only a live terminal gets them; a test frame leaves them queued for `drain_frame_hyperlinks()`, and each frame starts with an empty queue
- Switch looks like Textual's: a `tall` border on `$surface` with two cells of padding each side, around a four-cell slider drawn as a scrollbar thumb that fills half of it (`$success` at the right when on, `$panel` at the left when off, on `$panel-darken-2`, a shade lighter when hovered). It was a one-row pill in a fixed mint green whatever the theme. Its default height is now 3, as in Textual
- Tree drew every label twice (`├── app.rsapp.rs`): the guide was cut by its length in bytes, and its line-drawing characters are three bytes each
- `text-style` on a Label does something: `Label { text-style: bold; }` was ignored, as Label took only its colours from the stylesheet
- A `:focus` rule can turn off the default focus border of a widget with room for one (`MyView:focus { border: none; }`): the inner border was drawn regardless
- Text in one of the terminal's named colours (`Color::Gray` and the rest) no longer vanishes under a modal's dim: it was replaced by the dim colour, and now dims from its usual value
- The README and guide said Ctrl+T cycles themes. The key is F5 (Ctrl+T never reaches the app on macOS or Windows Terminal)

## [0.10.8] - 2026-12-04

### Security
- Control characters in a hyperlink's URL or label, or in a Tabs, TabBar or TabbedContent label, no longer reach the terminal. An ESC there could end the OSC 8 sequence or start an escape sequence of the text's choosing. Everything else draws through ratatui's `set_string`, which already drops them

## [0.10.7] - 2026-12-03

### Changed
- A new Kitty picture costs one synchronized update, not two: its transmit is written to the terminal ahead of the frame's cells instead of inside the first placeholder cell, so the next frame has nothing to take back out. Kitty 0.51.1 can blank its pictures for a frame when an update lands while the pointer moves (kitty#11003)

## [0.10.6] - 2026-12-03

### Changed
- A frame identical to the last one sends nothing: an idle app writes no bytes. Every tick sent an empty synchronized update before (about 30 a second), and Kitty could blank its pictures for a frame inside one

## [0.10.5] - 2026-12-03

### Fixed
- Moving the mouse no longer draws a frame per motion report: a move that changes neither the hovered widget nor the Footer key under the pointer draws nothing. Every frame rewrote a Kitty picture's first cell after each new picture, and drawing at mouse rate (about 140 frames a second) showed as flicker on animated pictures
- The 30 fps render tick keeps running while the mouse moves; it restarted on every event before, so a stream of motion reports stopped it

## [0.10.4] - 2026-12-03

### Fixed
- A hovered Footer key no longer looks disabled: its badge keeps its colour, lightened, and the description's text turns bright on `$block-hover-background` (the badge went grey before)

## [0.10.3] - 2026-12-03

### Added
- Footer keys are clickable, as Textual's FooterKey: a click presses the key, so it runs the same binding (Tab moves focus, Ctrl+P opens the palette), and the key under the pointer takes `$block-hover-background`. A Footer beneath a modal takes no clicks

## [0.10.2] - 2026-12-03

### Changed
- A shown priority binding takes the Footer place of a listed binding on the same key instead of moving to the end, so an app keeps its order (and what a narrow Footer cuts off)

## [0.10.1] - 2026-12-03

### Added
- `App::with_system_clipboard(false)`: copy goes to the terminal as OSC 52 only, paste uses the app's own clipboard (for apps run over ssh, and tests that must not touch the machine's clipboard)
- The Footer lists priority App bindings with `show: true`, in place of any other binding on the same key. To show Ctrl+Q, pass it with `show: true` to `App::with_priority_bindings`

## [0.10.0] - 2026-12-03

Copy and paste as Python Textual does them, and bindings on the App. Minor bump: `AppEvent` has a new `Paste` variant, and Ctrl+Q now quits by default.

### Added
- `AppContext::copy_to_clipboard`, `clipboard` and `paste_text`: copied text is kept by the app and sent to the terminal with OSC 52 (Textual's `copy_to_clipboard`), which works over ssh and needs no display server
- Bracketed paste: a terminal paste arrives whole as `event::Paste`, sent to the focused widget and bubbled up, instead of one key event per character. Input takes the first line (as Textual's does), so a pasted newline no longer submits it part way; TextArea takes all of it
- `AppEvent::Paste`
- Bindings on the App itself, as Textual's `App.BINDINGS`: `App::with_bindings` (checked after the focus chain, whichever screen is on top, so modals included; `show: true` ones appear in every Footer), `App::with_priority_bindings` (checked before it) and `App::on_app_action` for their actions. `TestApp::quit_requested`

### Fixed
- Copy on Linux: the system clipboard handle is now kept for the life of the app (the clipboard is served by the process that set it, so text copied with a short-lived handle could vanish), and arboard's Wayland support is on
- Ctrl+V pastes the app's own clipboard when there is no system clipboard

### Changed
- Input and TextArea copy and cut through `copy_to_clipboard` instead of creating a clipboard handle each time
- Ctrl+Q quits from any screen by default, a priority App binding as in Textual. Replace it with `App::with_priority_bindings`

## [0.9.7] - 2026-12-03

### Fixed
- A focused Checkbox, RadioButton, Switch, Select or Tabs now shows its focus. The fallback accent bar was drawn before the widget, which then drew over it, and Tabs had no height in a column

### Changed
- The default focus look (for widgets no `:focus` rule styles) follows the theme: a bordered widget's border takes `$border` (no more accent green or switch to heavy), a borderless widget with room gets an inner round border in `$border`, and a one-row widget gets its label on `$block-cursor-background`, as Textual's ToggleButton does
- `Tabs { height: 1; }` is a built-in default

### Added
- `Widget::label_area`: where a one-row widget's label is, for the focus highlight. Checkbox, RadioButton and Tabs (the active tab) use it

## [0.9.6] - 2026-12-03

### Fixed
- Key bindings on an ancestor of the focused widget (0.9.4) now fire in a real terminal too. The running app had its own copy of the key and mouse handling, separate from the one tests drive, and only the tested copy was fixed; the event loop now calls the same `handle_key_event` and `handle_mouse_event`

### Added
- End-to-end tests that run the app in a real pseudo-terminal, send it bytes and read its screen back (Unix)

## [0.9.5] - 2026-12-03

### Fixed
- Text in the terminal's default colour vanished under a modal's dim (it was blended into the dim colour). It now dims from the theme's `$foreground`, as Textual's Screen is `color: $foreground`
- A modal with `background: transparent` darkened default-colour text on the screen beneath; a transparent background now leaves it untouched
- A late reply to the startup image query (Kitty's `ESC _ G i=31;OK ESC \`, seen about one launch in twelve on a busy machine) was read as keys and typed `Gi=31;OK` into the focused Input. Kitty graphics replies are now dropped before they reach any widget

## [0.9.4] - 2026-12-03

Modal popups over pictures, as found building witt's saved-places list.

### Fixed
- Kitty pictures keep their pixels under a modal screen, a toast, the command palette or a context menu instead of turning into half blocks. Sixel and iTerm2 still use half blocks while something is on top
- An opaque background now covers what is beneath it: a popup's background no longer lets the glyphs of the screen under it show through
- Key bindings on any ancestor of the focused widget fire, nearest first, as in Python Textual. Before, only the focused widget's and the screen root's were checked, so a dialog's Esc binding never fired while a list inside it had focus
- The Footer of a screen beneath a modal shows that screen's keys, not the modal's

### Changed
- `ModalScreen` has Textual's `background: $background 60%`: the screen beneath stays visible, dimmed. Background colours with alpha blend over what is beneath (#E0E0E0 text on #121212 under a modal shows as #646464, checked against Textual 8) instead of drawing opaque

## [0.9.3] - 2026-12-03

### Fixed
- The command palette no longer lists one unlabelled "Toggle" per Checkbox (or Switch, Collapsible, RadioButton). Built-in widgets' key bindings are now `show: false`, as they are in Python Textual 8, so they appear in neither the palette nor the Footer: Checkbox, Switch, Collapsible, Tree, Tabs, ListView, Select, DataTable, RadioButton and RadioSet. The keys still work; your own widgets' `show: true` bindings are listed as before

## [0.9.2] - 2026-12-02

Input selects its value on focus and draws selections in Textual's colour.

### Added
- `Input::with_value`: start the field with a value, the cursor at its end (Textual's `Input(value=...)`)

### Changed
- Input selects its whole value when it gains focus, as Textual's `select_on_focus` does; typing replaces it
- Selected text is drawn on `$input-selection-background` (`$primary-lighten-1` at 40% over the field: `#2D4E74` in textual-dark) instead of reversed, and only while the Input has focus. The cursor is drawn over the selection. Checked against Textual 8

## [0.9.1] - 2026-12-02

Input's placeholder and cursor take Textual's colours.

### Added
- `AppContext::theme_color_over`: a theme colour variable as it shows over a given background, with `auto N%` and alpha blended as Textual does

### Changed
- Input's placeholder is `$text-disabled` (textual-dark: `#737373` over `$surface`, `#797979` over the focused field), not the dimmed foreground. Checked against Textual 8
- Input's cursor is drawn in `$input-cursor-foreground` on `$input-cursor-background` instead of reversed text, on the placeholder and on typed text. Themes without those colours, and invalid input, still reverse

## [0.9.0] - 2026-12-02

Theme colours are now Python Textual's, computed the way Textual computes them, and Button looks like Textual's. Minor bump: most themes' colours change, some a level and some (textual-light, panels) visibly; Button's look and focus change.

### Added
- Button follows Textual's DEFAULT_CSS: a light tall line above and a dark one below instead of a box, bold label, `width: auto` with `min-width: 16`, hover and the primary, success, warning and error variants with Textual's shades and text colours, checked cell by cell against Textual
- `text-style` (`bold`, `italic`, `underline`, `reverse`, `strike`, `dim`, `blink`, `none`, `not ...`), including theme style variables such as `$button-focus-text-style`
- `auto` colours (`color: auto 87%`): white or black, whichever contrasts with the background. `$text`, `$text-muted`, `$text-disabled` and `$button-color-foreground` now resolve. Text colours with alpha are blended over the background, as Textual does
- `Widget::content_width`, so `width: auto` can size a widget to its content plus padding and border, as Textual does; Button uses it
- `border-top`, `border-right`, `border-bottom` and `border-left`, each with its own style and colour, drawn edge by edge as Textual draws them (a lone top or bottom edge spans the full width). `border` resets all four. Textual's Button uses these
- All 19 of Textual's built-in themes (all but `textual-ansi`), generated from Textual's own definitions by `scripts/gen_textual_themes.py`: adds monokai, flexoki, the catppuccin latte, frappe and macchiato variants, solarized light and dark, the three rose-pine themes and atom-one dark and light
- Every colour variable Textual's `ColorSystem` generates: `$text-primary` and its family, `$primary-muted` and its family, `$foreground-muted`, `$boost`, `$surface-active`, `$block-cursor-*`, `$scrollbar*`, `$footer-*`, `$input-*`, `$markdown-h1-color` and the rest, plus theme overrides such as catppuccin's `$border`
- `css::design`, a port of Textual's colour system (`Color`, `ColorSystem`), and `Theme::from_color_system` / `Theme::color_system` to go between the two

### Changed
- A widget any `:focus` rule applies to, built-in ones included, is drawn exactly as the stylesheets say when focused, as in Textual. So `Input { border: ... }` keeps its colour when focused, and a focused Button shows Textual's bold reverse label instead of a green heavy border. The green fallback remains for widgets no `:focus` rule applies to
- Button's label is bold because of `text-style: bold` in its defaults, not hard-coded, so a stylesheet can turn it off
- Shades (`-lighten-N`, `-darken-N`) move lightness in CIE-Lab as Textual does, not in HSL, and every variable matches Textual's value exactly for every built-in theme (checked against Textual's own output)
- `$panel` adds Textual's boost on dark themes (textual-dark `#242F38`, was `#1B2730`), and the built-in themes take Textual's definitions: textual-light is Textual's (primary `#004578`, background `#E0E0E0`), tokyo-night, gruvbox and catppuccin-mocha change primary
- `catppuccin` is now named `catppuccin-mocha`; `theme_by_name("catppuccin")` still finds it

## [0.8.0] - 2026-12-02

Widgets start to look like Python Textual's, beginning with Input. Minor bump: border colours, `inner`, padding and the defaults tier all change what existing stylesheets draw.

### Added
- Every Textual border style, drawn from Textual's own border tables cell by cell, each cell on the widget's background or its parent's: `blank`, `hidden`, `dashed`, `inner`, `outer`, `thick`, `block`, `hkey`, `vkey`, `panel`, `tab`, `wide`, and `round` as a name for `rounded`
- `background-tint: <colour> <percent>`, blending the background toward a colour as Textual does
- `$border` and `$border-blurred` theme variables, computed as Textual's ColorSystem does (`$border-blurred` is `$surface` darkened in Lab)
- `ComputedStyle::border_color` and `ComputedStyle::background_tint`, `Stylesheet::defaults`

### Changed
- Input looks like Textual's: one solid `$surface` field with `padding: 0 2`, a `tall $border-blurred` border, `tall $border` and a 5% tint when focused. MaskedInput matches
- `tall` is Textual's (sides that run the full height, no gaps at the corners) rather than half blocks
- `inner` is Textual's quadrant border. The old look is `mcgugan-box`; Button, DataTable, Select, TextArea and Tree keep it until they are ported
- `border: <style> <colour>` sets only the border's colour; it used to set the text colour too
- `padding` insets the widget's own content, not only its children
- Widget defaults are a tier below app stylesheets: any app rule wins over them, whatever the specificity, as with Textual's DEFAULT_CSS
- Screens get `background: $background` by default (with the built-in CSS), as in Textual
- The placeholder shows while an empty Input is focused, with the cursor on its first character

### Fixed
- Text over a Kitty or Sixel picture on a painted background (a panel or the screen) kept a box of that background instead of the picture's colour behind it. A text cell now counts as having its own background only if it differs from what was under the picture

## [0.7.5] - 2026-12-02

### Fixed
- Kitty pictures stopped at 297 columns, the length of Kitty's row and column diacritic table, leaving the rest of a wide picture blank (a full-width banner at a very small font). Columns past 297 now carry on as bare placeholders. Text drawn over such a picture past column 297 can't restart the run after it, so the rest of that row shows the picture's colour instead

## [0.7.4] - 2026-12-02

### Added
- Windows Terminal on Windows gets Sixel pictures without `TEXTUAL_IMAGE_PROTOCOL`, found by `WT_SESSION`. It draws Sixel from 1.22; on an older one, set `TEXTUAL_IMAGE_PROTOCOL=halfblocks`. Adds `image::windows_terminal_draws_sixel`

## [0.7.3] - 2026-12-02

### Added
- Konsole 26.04 and newer gets Sixel pictures without `TEXTUAL_IMAGE_PROTOCOL`, outside tmux (where `KONSOLE_VERSION` may belong to another terminal). Its Kitty reply is still not trusted. Adds `image::konsole_draws_sixel`

## [0.7.2] - 2026-12-01

### Fixed
- The install lines in the README and guide named 0.3, 0.2 and 0.6. They say 0.7 now, and a test keeps them on the current version

## [0.7.1] - 2026-12-01

### Fixed
- `border: mcgugan-box ...` is parsed. The CSS reference documents `mcgugan-box` and four examples use it, but the parser only knew `mcgugan` and `inner`, so those borders were silently dropped
- The `screen_stack` example's modal dialog drew its title and message in `render` while its children were laid out over the same rows, so the text overlapped ("YoPress Enter or Esc to dismissn screen."). They are children now

## [0.7.0] - 2026-12-01

Minor bump because `ComputedStyle` gained a public field.

### Added
- `shadow` CSS property: `shadow: <color>` (or a `$variable`) gives a widget a drop shadow two columns right and one row down, blending what's behind it 60% toward the colour; `shadow: none` is the default. It shows on mid and light backgrounds; over a near-black background a dark shadow changes little. Adds `ComputedStyle::shadow`

## [0.6.10] - 2026-12-01

### Fixed
- Sixel pictures in Konsole no longer hide the cells around them. Konsole blanks every cell a Sixel touches to black, plus one column to the right, and the picture's last 6-pixel band reaches into the row below (with 26-pixel cells a 4-row picture is drawn 108 px tall), which hid that row's text. After each new Sixel frame those neighbour cells are now sent again, after the picture, so they're drawn over it. Not needed inside tmux, which draws the picture itself
- Sixel frames are encoded at exactly the picture's cell grid (ratatui-image's stateless Sixel); scaling to the whole area before trimming rows at the bottom of the screen crops the picture instead of narrowing it

## [0.6.9] - 2026-12-01

### Fixed
- Sixel and iTerm2 pictures drawn over a painted background (a panel with `background` set) showed only a thin strip in 0.6.8. The text-over-picture repair compared cells with an empty cell, so the panel's background looked like text and every picture cell was sent as a blank right after the picture, wiping it. It now compares with the cells as the picture left them
- The startup graphics query no longer swallows the first keypress when the terminal never answers (bare ptys, CI, scripted runs). textual-rs sends ratatui-image's query itself and polls stdin with a deadline instead of leaving a reader thread blocked on it. Detection rules are unchanged

### Changed
- `TestApp` carries its own tokio `LocalSet`, entered while mounting, rendering and handling events and driven by `Pilot::settle`. Tests whose widgets start timers or workers at mount no longer need to wrap themselves in a `LocalSet`; ones that still do keep working

## [0.6.8] - 2026-12-01

### Added
- Text over Sixel and iTerm2 pictures. Cells under those pictures are marked Skip, so text drawn there never reached the terminal, and each new picture frame painted over text. After the frame, text cells are sent (after the picture) with a backdrop from the pixels under them, and sent again whenever the picture changes; text in the picture's first cell keeps the picture escape, wrapped in cursor save and restore

## [0.6.7] - 2026-12-01

### Added
- Text over Kitty pictures: draw the picture, then text, in the same render. After the frame the app gives each text cell the average colour of the pixels under it (unless the text set its own background), restarts the placeholder run after the text, and moves the image transmit if the text covered the picture's first cell. `Image::mend` does the same by hand. Sixel and iTerm2 still hide text drawn over a picture
- The `pixels` example draws a line of text on the plasma

## [0.6.6] - 2026-12-01

### Added
- `AppContext::set_interval(id, every)` and `set_timer(id, after)`: deliver `TimerTick` messages to a widget on a schedule, re-rendering after each. They return a `TimerHandle` (`id()`, `cancel()`, `is_finished()`) and stop when the widget unmounts. Missed ticks are skipped, not bunched

## [0.6.5] - 2026-12-01

### Added
- `Pilot::settle_until(condition, timeout)`: settle repeatedly until a condition holds or the timeout passes, for work that finishes outside the event loop (a worker in `spawn_blocking`). Returns whether the condition came true

## [0.6.4] - 2026-12-01

### Fixed
- A `:focus` rule can set a focused widget's border (`Input:focus { border: inner #8fa0d8; }`, also in descendant form). The border was repainted in a hardcoded accent green after the cascade, so no rule could change it; without such a rule the accent stays

## [0.6.3] - 2026-12-01

### Changed
- Frames sent to a real terminal are wrapped in synchronized output (`CSI ? 2026 h/l`), so supporting terminals present each frame at once. Others ignore the mode
- An opaque Sixel picture drawn on the same cells as its last frame skips ratatui-image's erase-before-draw (outside tmux), removing the window in which a terminal could paint the erased cells. This was aimed at a black flash seen in Konsole; in testing the flash did not reproduce on 0.6.1 from a fresh start, and its likely cause was the stale cell size after a font change, fixed in 0.6.2

## [0.6.2] - 2026-12-01

### Fixed
- Pictures follow a font change: the cell size is re-read from the window-size ioctl on every resize, and each `Image` re-encodes when the cell size it was laid out for changes. Before, pictures stayed sized for the old cells and could overrun their widget until restart

### Added
- `App::set_cell_pixel_size` and `TestApp::set_cell_pixel_size`

## [0.6.1] - 2026-12-01

### Fixed
- Kitty pictures are sent at their own pixel size and scaled by the terminal onto the placeholder grid, instead of upscaled first: far fewer bytes, and in tmux the picture no longer shows squeezed into one row for a few seconds after a toast
- A Sixel picture that gives up rows at the bottom of the screen is cropped instead of rescaled, so it keeps its full width
- Footer labels include modifiers ("Ctrl+R", not "r") for screen and widget bindings
- Diagnostic output (`TEXTUAL_RS_DEBUG` dispatch tracing, CSS hot-reload messages) no longer prints onto the app's screen while it runs: it goes to a log file in the temp directory, whose path is printed on exit. Redirected stderr still gets every line

## [0.6.0] - 2026-12-01

Real pixel images. Minor bump because `TerminalCaps` gained public fields.

### Added
- `images` cargo feature with an `Image` widget: RGBA pixels drawn over Kitty, Sixel or iTerm2 through ratatui-image, half blocks elsewhere
- Protocol choice: `TEXTUAL_IMAGE_PROTOCOL` env var, then `App::with_image_protocol`, then a terminal query at startup
- `AppContext::image_protocol()` and `AppContext::cell_pixel_size()`; `TerminalCaps::image_protocol` and `cell_pixel_size`
- `textual_rs::image::ImageProtocol` and helpers, available without the feature
- `Image::set_max_fps` / `with_max_fps`: frame cap per picture, newest frame wins; defaults 15 fps for Sixel and iTerm2 (5 in tmux), 30 for Kitty
- `pixels` example (animated plasma, protocol readout, toast to test overlays)
- CI tests and lints with the `images` feature

### Changed
- Kitty is used when the attached terminal is Kitty, even if a stale `KONSOLE_VERSION` or `WEZTERM_EXECUTABLE` remains from a tmux session's first terminal
- Pixel pictures draw as half blocks while a toast, overlay or modal screen is on top (text drawn over them would be hidden or blank the row)
- Each `Image` keeps one Kitty image id, so animation frames replace each other instead of filling Kitty's storage
- The graphics query is skipped when a protocol is forced and on Windows, where an unanswered query swallows the first keypress
- Kitty transmits name the placeholder grid size (`c=`, `r=`); without them Kitty squeezed the picture into one row
- Kitty frames are always zlib-compressed
- The half-block stand-in under overlays uses the real cell size and clears the area, so it fills the widget and leaves no old pixels behind
- The startup terminal-capabilities line prints after exit under `TEXTUAL_RS_DEBUG=1`, instead of on top of the app's first row in debug builds
- Sixel pictures stop above the last screen row: a picture whose 6-pixel bands reached it moved the cursor below the screen after drawing, and Konsole scrolled
- ratatui minimum is now 0.30.1

### Fixed
- Toasts expire by wall-clock time instead of counting 33 ms frames, so they no longer outlive their timeout when frames are slow; `ToastEntry::elapsed_ticks` is replaced by `shown_at`

## [0.5.0] - 2026-12-01

Fixes from building a weather app on 0.4.0. Minor bump because `ComputedStyle` gained a public field.

### Added
- `Widget::on_mounted(id, ctx)`: called right after `on_mount`, with the `AppContext`, so a widget can start a worker or read state when it appears
- `flex-shrink` CSS property (default `1`); `ComputedStyle::flex_shrink`

### Fixed
- `Footer` shows the active screen's key bindings, not only the focused widget's; a screen binding on a key the focused widget also binds is hidden
- `ctx.run_worker` no longer panics under `TestApp`; `Pilot::settle` delivers worker results as messages
- `App::run` creates the worker channel before mounting the root screen, so workers can start at mount
- `Header` and `Footer` default to `flex-shrink: 0` and keep their row in short terminals

## [0.4.0] - 2026-12-01

Minor bump because a few public CSS types changed shape (see Changed).

### Added
- `@media` queries on terminal size: `(width < 70)`, `<=`, `>`, `>=`, `=`, `min-`/`max-width`/`height`, joined with `and`, nestable
- `App::with_horizontal_breakpoints` / `with_vertical_breakpoints` put a size class (e.g. `-narrow`, `-wide`) on the active screen
- Runtime classes: `AppContext::add_class`, `remove_class`, `toggle_class`, `has_class`; `.class` selectors match them
- `AppContext::terminal_size`, updated before each cascade
- `TestApp::from_app` and `TestApp::resize` for testing configured apps and resizes

### Changed
- `css::parser::Rule` has a new public `media` field; code that builds a `Rule` by hand must set it
- `TcssParseError` has new variants `InvalidMediaQuery` and `UnsupportedAtRule`
- `TcssRuleParser` is no longer a unit struct; build it with `TcssRuleParser::default()`
- `AppContext` has a private field, so it can only be built with `AppContext::new()` / `default()`

## [0.3.16] - 2026-04-11

### Fixed
- CI: formatting, clippy errors, and broken intra-doc links in `hyperlink.rs`

### Changed
- README: accurate widget list, Screens and Hyperlinks sections, missing examples
- `textual-rs-macros` version aligned with `textual-rs`

## [0.3.15] - 2026-04-11

### Changed
- `textual-rs` and `textual-rs-macros` published at the same version

## [0.3.14] - 2026-04-11 [YANKED]

### Added
- `Label::with_class`, `Vertical::with_class`, `Horizontal::with_class` for per-instance CSS classes
- `Button` reports its variant as a class (`.primary`, `.warning`, `.error`, `.success`)
- `RenderingQuality` and graphics protocol detection (Kitty, Sixel, iTerm2) in terminal capabilities
- `paint_chrome_with_caps` / `draw_border_with_caps`: Tall and McGugan borders fall back to ASCII on terminals without Unicode

### Changed
- `Vertical` and `Horizontal` hand their children to the tree through `compose()`; the public `children` field is gone
- Crates split into `crates/textual-rs` and `crates/textual-rs-macros` with their own package metadata

## [0.3.13] - 2026-03-30 [YANKED]

### Added
- `Command` description field, shown on a second line in the command palette

## [0.3.12] - 2026-03-30 [YANKED]

### Added
- `LinkedSpan` / `LinkedLine` high-level API for OSC 8 hyperlinks

### Fixed
- OSC 8 hyperlinks are flushed from a side table after each frame instead of patched into cells
- `Button` responds to mouse clicks

## [0.3.11] - 2026-03-29 [YANKED]

### Fixed
- Modal screens focus their inner child when nothing inside is focusable

## [0.3.10] - 2026-03-29 [YANKED]

### Added
- OSC 8 hyperlink support: `render_hyperlink` and clickable links in `Markdown`

## [0.3.9] - 2026-03-28 [YANKED]

### Fixed
- Only modal screens render the screen stack beneath them; regular pushed screens fully replace the previous one

### Changed
- Guide covers `ScrollRegion`, `ctx.quit()`, and dispatch debugging


## [0.3.8] - 2026-03-28 [YANKED]

### Fixed
- README doc links now use absolute GitHub URLs so they resolve correctly from crates.io
- `lib.rs` rustdoc links pointed to `github.com/user/textual-rs` — corrected to `jabberwock/textual-rs`

## [0.3.7] - 2026-03-28 [YANKED]

### Added
- `ScrollRegion` widget + `ScrollContent` trait — scrollable viewport for direct buffer rendering. Implement `ScrollContent` (two methods: `content_height` and `render_content`) to get keyboard/mouse scrolling and a sub-cell scrollbar without losing per-cell style control. Fills the gap where `ScrollView` only works for composed child widgets.

## [0.3.6] - 2026-03-28 [YANKED]

### Added
- `TEXTUAL_RS_DEBUG=1` enables dispatch tracing to stderr: logs the message type, the full widget bubble chain, where `Stop` was returned, or a dead-letter warning when no handler matched

## [0.3.5] - 2026-03-28 [YANKED]

### Added
- `AppContext::quit()` — request a clean exit from any widget or screen `on_action` handler
- `AppEvent::Quit` variant consumed by the event loop

### Migration
0.3.3 removed the hardcoded `q` global quit. To restore quit behaviour, add a key binding on your root screen and call `ctx.quit()` from `on_action`:
```rust
KeyBinding { key: KeyCode::Char('q'), modifiers: KeyModifiers::NONE, action: "quit", ... }

fn on_action(&self, action: &str, ctx: &AppContext) {
    if action == "quit" { ctx.quit(); }
}
```

## [0.3.4] - 2026-03-28 [YANKED]

### Fixed
- `Button` no longer collapses to height=2 under vertical space pressure — `min-height: 3` is now set alongside `height: 3` so Taffy enforces the floor

## [0.3.3] - 2026-03-28 [YANKED]

### Changed
- Removed hardcoded `q` → quit global key intercept from the event loop — quit behaviour is now the application's responsibility
- Removed hardcoded `q Quit` hint from the `Footer` widget

## [0.3.2] - 2026-03-28 [YANKED]

### Fixed
- Screen-level key bindings (`key_bindings()` + `on_action`) now fire correctly in the live event loop — `run_async` was missing the screen-stack check present in `handle_key_event`, causing Esc/? and other screen bindings to be silently dropped unless screens also implemented `on_event`

## [0.3.1] - 2026-03-28 [YANKED]

### Fixed
- Corrected `repository` URL in crates.io metadata (both crates)

## [0.3.0] - 2026-03-28 (v1.3 milestone) [YANKED]

### Added
- GitHub Actions CI (test on Linux, Windows, macOS; clippy + fmt checks)
- CSS unknown-property warnings in debug builds
- CHANGELOG.md and crates.io metadata
- **Widget parity** -- MaskedInput, DirectoryTree, Toast, RichLog, LoadingIndicator, OptionList, SelectionList, ContentSwitcher, Static, Rule, Link, Pretty, Digits
- **Screen stack** -- push/pop/modal screen navigation with focus save/restore
- **Rustdoc coverage** -- all public API items documented; `#![deny(missing_docs)]` enforced
- **Cross-platform CI** -- test matrix on Linux, macOS, Windows with docs and lint jobs

## [0.2.0] - 2026-03-26 (v1.1 milestone)

### Added
- **Theme variables** -- `$primary`, `$accent`, `$surface`, `$background`, `$foreground`, `$panel`, `$text`
  with automatic lighten/darken modifiers (e.g. `$primary-lighten-2`)
- **McGugan Box borders** -- one-eighth-block ultra-thin border style (`border: mcgugan-box`)
- **Tall borders** -- half-block border rendering with interior background fill
- **Hatch patterns** -- cross, horizontal, vertical, diagonal background fills
- **Grid layout** -- `display: grid`, `grid-template-columns`, `grid-template-rows`, fractional units
- **Keyline separators** -- `keyline: $primary` for grid child dividers
- **TabbedContent / Tabs** -- tab bar with click-to-switch and dynamic pane composition
- **Collapsible** -- expandable/collapsible content sections
- **Markdown** -- inline Markdown rendering widget (headers, lists, code blocks, emphasis)
- **DataTable** -- sortable, scrollable data table with column definitions
- **Tree view** -- hierarchical tree widget with expand/collapse
- **ListView** -- scrollable list of selectable items
- **Log** -- append-only scrolling log widget
- **ScrollView** -- generic scrollable container with scrollbar gutter
- **CommandPalette** -- fuzzy-search command palette overlay
- **ProgressBar** -- determinate progress indicator
- **Sparkline** -- inline sparkline chart widget
- **Select** -- dropdown selection widget with popup overlay
- **Context menus** -- right-click context menu support
- **Animation / Tweens** -- property animation with easing functions at 30fps render tick
- **TestApp** -- headless testing harness with `Pilot` for simulating input
- **`#[derive(Widget)]`** -- proc macro for automatic `Widget` trait scaffolding
- **Multi-value padding/margin** -- `padding: 1 2` and `padding: 1 2 3 4` shorthand
- **Dock layout** -- `dock: top | bottom | left | right` edge docking
- **CSS cascade** -- specificity-based rule resolution with pseudo-class support (`:focus`, `:hover`, `:disabled`)
- **Worker progress** -- `WorkerProgress<T>` for streaming updates from background tasks

### Fixed
- Horizontal layout fractional units now promote to flex_grow correctly
- Tall border corners preserve parent background instead of black gap
- Multi-value padding/margin was silently ignored
- Select dropdown anchors near widget instead of screen center
- RadioSet shows all options; Checkbox starts unchecked

## [0.1.0] - 2026-03-01 (v1.0 milestone)

### Added
- **Core framework** -- `App`, `Widget` trait, widget arena, event loop
- **CSS engine** -- TCSS parser, selector matching, computed styles
- **Flex layout** -- Taffy-powered flexbox with `layout-direction`, `flex-grow`
- **Reactive signals** -- `Reactive<T>` with automatic re-render on change
- **Key bindings** -- declarative `KeyBinding` slices, `on_action()` dispatch
- **Event bubbling** -- `on_event()` with `EventPropagation::Stop/Continue`
- **Workers** -- `ctx.run_worker()` for async background tasks
- **Built-in widgets** -- Label, Button, Input, Checkbox, Switch, RadioButton/RadioSet, TextArea, Header, Footer, Placeholder, Vertical/Horizontal containers
- **Border styles** -- solid, rounded, heavy, double, ascii
- **Focus management** -- Tab cycling, `can_focus()`, `:focus` pseudo-class
- **Inline CSS** -- `App::with_css()` and `App::with_css_file()`
