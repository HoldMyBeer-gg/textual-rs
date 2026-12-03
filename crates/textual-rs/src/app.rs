//! Core application runtime: event loop, widget tree management, and rendering.

use anyhow::Result;
use crossterm::event::{Event, EventStream, KeyCode, KeyEventKind, KeyModifiers};
use futures::StreamExt;
use ratatui::backend::{Backend, CrosstermBackend, TestBackend};
use ratatui::{Frame, Terminal};
use reactive_graph::owner::Owner;
use tokio::runtime::Builder;
use tokio::task;
use tokio::task::LocalSet;

use crate::css::cascade::{apply_cascade_to_tree, Stylesheet};

/// Built-in default CSS for all framework widgets. Loaded at lowest priority
/// so user stylesheets always win. This replaces the per-widget default_css()
/// static method which was never actually collected by the framework.
const BUILTIN_CSS: &str = r#"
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
Switch { height: 1; }
TabbedContent { min-height: 3; layout-direction: vertical; }
TabBar { height: 1; }
TextArea { border: mcgugan-box; min-height: 5; }
Tree { border: mcgugan-box; min-height: 5; }
Vertical { layout-direction: vertical; }
"#;
use crate::css::render_style::paint_chrome_with_caps;
use crate::event::dispatch::dispatch_message;
use crate::event::AppEvent;
use crate::layout::bridge::TaffyBridge;
use crate::layout::hit_map::MouseHitMap;
use crate::terminal::{init_panic_hook, TerminalGuard};
use crate::widget::context::AppContext;
use crate::widget::tree::{
    advance_focus, advance_focus_backward, clear_dirty_subtree, pop_screen, push_screen,
};
use crate::widget::{Widget, WidgetId};

/// Root application entry point for a textual-rs TUI application.
///
/// `App` owns the widget arena, layout engine, stylesheets, and event loop.
/// Create with [`App::new`], optionally add CSS with [`App::with_css`],
/// then call [`App::run`] to start the terminal UI.
///
/// # Example
///
/// ```no_run
/// # use textual_rs::{App, Widget};
/// # use textual_rs::widget::context::AppContext;
/// # use ratatui::{buffer::Buffer, layout::Rect};
/// # struct MyScreen;
/// # impl Widget for MyScreen {
/// #     fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
/// #     fn widget_type_name(&self) -> &'static str { "MyScreen" }
/// # }
/// let mut app = App::new(|| Box::new(MyScreen))
///     .with_css("MyScreen { background: #0a0a0f; }");
/// // app.run().unwrap();
/// ```
pub struct App {
    ctx: AppContext,
    bridge: TaffyBridge,
    stylesheets: Vec<Stylesheet>,
    hit_map: Option<MouseHitMap>,
    root_screen_factory: Option<Box<dyn FnOnce() -> Box<dyn Widget>>>,
    /// Reactive graph owner — keeps signals and effects alive.
    /// Must be `Some` while the app is running. Stored as Option because
    /// it is initialized in run_async(), not in new().
    _owner: Option<Owner>,
    /// Receiver end of the dedicated worker result channel.
    /// The sender is stored on AppContext so widgets can spawn workers.
    worker_rx: Option<flume::Receiver<(WidgetId, Box<dyn std::any::Any + Send>)>>,
    /// Registry for app-level commands. Discover all commands via discover_all().
    command_registry: crate::command::CommandRegistry,
    /// Set after recomposition — forces full bridge sync on next render pass.
    needs_full_sync: bool,
    /// Timestamp of last Ctrl+C press for double-tap quit detection.
    last_ctrl_c: Option<std::time::Instant>,
    /// Current theme index in the builtin_themes list (for theme cycling).
    theme_index: usize,
    /// CSS files being watched for hot-reload. Polled every 2 seconds.
    watched_css: Vec<WatchedCss>,
    /// Tracks the last mouse-capture state sent to the terminal.
    /// Initialized to `true` because TerminalGuard enables mouse capture on creation.
    mouse_capture_active: bool,
    /// Key binding for cycling themes. Default: F5.
    /// Override with [`App::with_theme_cycle_key`] if needed.
    theme_cycle_key: (KeyCode, KeyModifiers),
    /// True inside `App::run`, when frames go to a real terminal.
    live_terminal: bool,
    /// Protocol the app asked for; see [`App::with_image_protocol`].
    image_protocol: Option<crate::image::ImageProtocol>,
    /// `(min_columns, class)` pairs; see [`App::with_horizontal_breakpoints`].
    horizontal_breakpoints: Vec<(u16, String)>,
    /// `(min_rows, class)` pairs; see [`App::with_vertical_breakpoints`].
    vertical_breakpoints: Vec<(u16, String)>,
    /// Optional callback invoked whenever the active theme changes.
    /// Receives the new theme name (e.g. `"tokyo-night"`).
    /// Use this to persist the user's theme choice across sessions.
    #[allow(clippy::type_complexity)]
    theme_changed_cb: Option<Box<dyn Fn(&str)>>,
    /// When `true`, skip flushing OSC 8 hyperlinks to stdout after each frame.
    /// Set by test harnesses that use TestBackend.
    skip_hyperlink_flush: bool,
}

/// A CSS file being watched for changes (hot-reload support).
struct WatchedCss {
    path: std::path::PathBuf,
    last_modified: std::time::SystemTime,
    /// Index into App::stylesheets where this file's parsed rules live.
    stylesheet_index: usize,
}

impl App {
    /// Create a new App instance with a screen factory closure.
    ///
    /// The factory is called once during `run()` to create the root screen widget.
    ///
    /// # Example
    /// ```no_run
    /// # use textual_rs::{App, Widget, WidgetId};
    /// # use textual_rs::widget::context::AppContext;
    /// # use ratatui::{buffer::Buffer, layout::Rect};
    /// # struct MyScreen;
    /// # impl Widget for MyScreen {
    /// #     fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    /// #     fn widget_type_name(&self) -> &'static str { "MyScreen" }
    /// # }
    /// let mut app = App::new(|| Box::new(MyScreen));
    /// ```
    pub fn new<F>(screen_factory: F) -> Self
    where
        F: FnOnce() -> Box<dyn Widget> + 'static,
    {
        // Parse built-in default CSS at lowest priority
        let (mut builtin_sheet, _) = Stylesheet::parse(BUILTIN_CSS);
        builtin_sheet.defaults = true;
        let mut ctx = AppContext::new();
        ctx.stylesheets.push(builtin_sheet.clone());

        App {
            ctx,
            bridge: TaffyBridge::new(),
            stylesheets: vec![builtin_sheet],
            hit_map: None,
            root_screen_factory: Some(Box::new(screen_factory)),
            _owner: None,
            worker_rx: None,
            command_registry: crate::command::CommandRegistry::new(),
            needs_full_sync: false,
            last_ctrl_c: None,
            theme_index: 0,
            watched_css: Vec::new(),
            mouse_capture_active: true,
            theme_cycle_key: (KeyCode::F(5), KeyModifiers::NONE),
            theme_changed_cb: None,
            image_protocol: None,
            live_terminal: false,
            horizontal_breakpoints: Vec::new(),
            vertical_breakpoints: Vec::new(),
            skip_hyperlink_flush: false,
        }
    }

    /// Register an app-level command in the command palette.
    /// Registered commands appear in the palette alongside widget key bindings.
    pub fn register_command(&mut self, name: &str, description: &str, action: &str) {
        self.command_registry.register(name, description, action);
    }

    /// Create an App without built-in CSS. Used by TestApp so widget tests get raw rendering
    /// without framework-default borders/sizes interfering with assertions.
    pub fn new_bare<F>(screen_factory: F) -> Self
    where
        F: FnOnce() -> Box<dyn Widget> + 'static,
    {
        App {
            ctx: AppContext::new(),
            bridge: TaffyBridge::new(),
            stylesheets: Vec::new(),
            hit_map: None,
            root_screen_factory: Some(Box::new(screen_factory)),
            _owner: None,
            worker_rx: None,
            command_registry: crate::command::CommandRegistry::new(),
            needs_full_sync: false,
            last_ctrl_c: None,
            theme_index: 0,
            watched_css: Vec::new(),
            mouse_capture_active: true,
            theme_cycle_key: (KeyCode::F(5), KeyModifiers::NONE),
            theme_changed_cb: None,
            image_protocol: None,
            live_terminal: false,
            horizontal_breakpoints: Vec::new(),
            vertical_breakpoints: Vec::new(),
            skip_hyperlink_flush: true,
        }
    }

    /// Builder: draw images with this protocol instead of the detected one.
    ///
    /// The `TEXTUAL_IMAGE_PROTOCOL` environment variable still wins, so a user
    /// can correct it for their terminal. Needs the `images` feature to draw
    /// anything but half blocks.
    pub fn with_image_protocol(mut self, protocol: crate::image::ImageProtocol) -> Self {
        self.image_protocol = Some(protocol);
        self
    }

    /// Settle the image protocol without asking the terminal (tests). Cells
    /// get a nominal pixel size, which only matters for pixel protocols.
    pub(crate) fn init_images_headless(&mut self) {
        #[cfg(feature = "images")]
        let cell = {
            let picker = ratatui_image::picker::Picker::halfblocks();
            let font = picker.font_size();
            self.ctx.image_picker = Some(picker);
            (font.width, font.height)
        };
        #[cfg(not(feature = "images"))]
        let cell = (10, 20);
        self.set_image_protocol(crate::image::ImageProtocol::Halfblocks, cell);
    }

    /// Ask the terminal which image protocol it speaks and how big a cell is.
    /// Must run after raw mode is on and before the input reader starts.
    #[cfg(feature = "images")]
    fn init_images_live(&mut self) {
        use crate::image::{should_query_terminal, ImageProtocol};
        use ratatui_image::picker::{Picker, ProtocolType};

        let forced = ImageProtocol::from_env().or(self.image_protocol);
        if !should_query_terminal(forced, cfg!(windows)) {
            // Nothing to ask, or nobody to answer: take the cell size from
            // the window-size ioctl and let set_image_protocol apply `forced`.
            // On Windows, Windows Terminal is known to draw Sixel.
            let cell = crossterm::terminal::window_size()
                .ok()
                .and_then(|w| {
                    crate::image::cell_size_from_window(w.columns, w.rows, w.width, w.height)
                })
                .unwrap_or((10, 20));
            #[allow(deprecated)] // the only way to give a picker a known cell size
            let picker = Picker::from_fontsize(cell.into());
            self.ctx.image_picker = Some(picker);
            let detected = if crate::image::windows_terminal_draws_sixel(
                std::env::var("WT_SESSION").ok().as_deref(),
                cfg!(windows),
            ) {
                ImageProtocol::Sixel
            } else {
                ImageProtocol::Halfblocks
            };
            self.set_image_protocol(detected, cell);
            return;
        }

        // Ask the terminal ourselves: ratatui-image's query leaves a reader
        // thread blocked on stdin when nothing answers, which then eats the
        // user's first keypress. Ours polls with a deadline and stops there.
        let window_cell = crossterm::terminal::window_size().ok().and_then(|w| {
            crate::image::cell_size_from_window(w.columns, w.rows, w.width, w.height)
        });
        #[allow(deprecated)] // the only way to give a picker a known cell size
        let base = Picker::from_fontsize(window_cell.unwrap_or((10, 20)).into());
        #[cfg(unix)]
        let replies =
            crate::image::query_terminal(base.tmux_detected(), std::time::Duration::from_secs(2));
        #[cfg(not(unix))]
        let replies = crate::image::QueryReplies::default();
        let cell = replies.cell.or(window_cell).unwrap_or((10, 20));
        #[allow(deprecated)]
        let mut picker = Picker::from_fontsize(cell.into());
        let distrusted = ["KONSOLE_VERSION", "WEZTERM_EXECUTABLE"]
            .iter()
            .any(|v| std::env::var(v).is_ok_and(|s| !s.is_empty()));
        // Konsole 26.04 and newer draws Sixel well; older ones don't.
        let konsole_sixel = crate::image::konsole_draws_sixel(
            std::env::var("KONSOLE_VERSION").ok().as_deref(),
            base.tmux_detected(),
        );
        // ratatui-image trusts KONSOLE_VERSION / WEZTERM_EXECUTABLE, which go
        // stale in tmux. If the attached terminal is really Kitty, use Kitty.
        let (term, client) = crate::image::attached_terminal_names();
        let attached_kitty =
            crate::image::attached_terminal_is_kitty(term.as_deref(), client.as_deref());
        let chosen = crate::image::choose_protocol(
            &replies,
            distrusted,
            konsole_sixel,
            base.protocol_type(),
            attached_kitty,
        );
        picker.set_protocol_type(chosen);
        let detected = match chosen {
            ProtocolType::Halfblocks => ImageProtocol::Halfblocks,
            ProtocolType::Sixel => ImageProtocol::Sixel,
            ProtocolType::Kitty => ImageProtocol::Kitty,
            ProtocolType::Iterm2 => ImageProtocol::Iterm2,
        };
        let font = picker.font_size();
        self.ctx.image_picker = Some(picker);
        self.set_image_protocol(detected, (font.width, font.height));
    }

    /// Set the size of one terminal cell in pixels, as after a font change.
    ///
    /// `App::run` does this itself on every resize, from the window-size
    /// ioctl; call it when you know better, or in tests. Pictures re-encode
    /// for the new cells on the next render.
    pub fn set_cell_pixel_size(&mut self, cell: (u16, u16)) {
        self.ctx.terminal_caps.cell_pixel_size = Some(cell);
        #[cfg(feature = "images")]
        if let Some(old) = self.ctx.image_picker.as_ref() {
            let protocol = old.protocol_type();
            #[allow(deprecated)] // the only way to give a picker a known cell size
            let mut picker = ratatui_image::picker::Picker::from_fontsize(cell.into());
            picker.set_protocol_type(protocol);
            self.ctx.image_picker = Some(picker);
        }
    }

    /// After a resize: a font change alters the cell size as well as the
    /// column and row count. Re-read it from the window-size ioctl.
    fn refresh_cell_size(&mut self) {
        let Ok(w) = crossterm::terminal::window_size() else {
            return;
        };
        if let Some(cell) =
            crate::image::cell_size_from_window(w.columns, w.rows, w.width, w.height)
        {
            if self.ctx.terminal_caps.cell_pixel_size != Some(cell) {
                self.set_cell_pixel_size(cell);
            }
        }
    }

    /// Apply the override order to `detected` and record the result.
    fn set_image_protocol(&mut self, detected: crate::image::ImageProtocol, cell: (u16, u16)) {
        use crate::image::{resolve_protocol, ImageProtocol};
        let chosen = if cfg!(feature = "images") {
            resolve_protocol(ImageProtocol::from_env(), self.image_protocol, detected)
        } else {
            ImageProtocol::Halfblocks
        };
        self.ctx.terminal_caps.image_protocol = chosen;
        self.ctx.terminal_caps.cell_pixel_size = Some(cell);
        #[cfg(feature = "images")]
        {
            use ratatui_image::picker::{Picker, ProtocolType};
            let picker = self.ctx.image_picker.get_or_insert_with(Picker::halfblocks);
            picker.set_protocol_type(match chosen {
                ImageProtocol::Halfblocks => ProtocolType::Halfblocks,
                ImageProtocol::Sixel => ProtocolType::Sixel,
                ImageProtocol::Kitty => ProtocolType::Kitty,
                ImageProtocol::Iterm2 => ProtocolType::Iterm2,
            });
        }
    }

    /// Builder: put a width-dependent class on the active screen.
    ///
    /// Each entry is `(min_columns, class)`. The screen gets the class of the
    /// entry with the largest `min_columns` that the terminal width reaches;
    /// the other classes are removed. Style against it in TCSS:
    ///
    /// ```no_run
    /// # use textual_rs::App;
    /// # struct S;
    /// # impl textual_rs::Widget for S {
    /// #     fn widget_type_name(&self) -> &'static str { "S" }
    /// #     fn render(&self, _: &textual_rs::widget::context::AppContext, _: ratatui::layout::Rect, _: &mut ratatui::buffer::Buffer) {}
    /// # }
    /// let app = App::new(|| Box::new(S))
    ///     .with_horizontal_breakpoints(&[(0, "-narrow"), (90, "-wide")])
    ///     .with_css("S.-narrow #sidebar { display: none; }");
    /// ```
    pub fn with_horizontal_breakpoints(mut self, breakpoints: &[(u16, &str)]) -> Self {
        self.horizontal_breakpoints = owned_breakpoints(breakpoints);
        self
    }

    /// Builder: put a height-dependent class on the active screen.
    ///
    /// Same rules as [`App::with_horizontal_breakpoints`], keyed on terminal rows.
    pub fn with_vertical_breakpoints(mut self, breakpoints: &[(u16, &str)]) -> Self {
        self.vertical_breakpoints = owned_breakpoints(breakpoints);
        self
    }

    /// Set the terminal size seen by `@media` queries and swap the active
    /// screen's breakpoint classes to match.
    fn apply_terminal_size(&mut self, screen_id: WidgetId, cols: u16, rows: u16) {
        if self.ctx.terminal_size != (cols, rows) {
            self.ctx.terminal_size = (cols, rows);
            self.needs_full_sync = true;
        }
        apply_breakpoints(&self.ctx, screen_id, &self.horizontal_breakpoints, cols);
        apply_breakpoints(&self.ctx, screen_id, &self.vertical_breakpoints, rows);
        // Classes may have changed here or in an event handler: either can
        // move layout properties, so re-sync the whole tree.
        if self.ctx.take_classes_changed() {
            self.needs_full_sync = true;
        }
    }

    /// Builder: parse and add a TCSS stylesheet. Parse errors are logged to stderr.
    pub fn with_css(mut self, css: &str) -> Self {
        let (stylesheet, errors) = Stylesheet::parse(css);
        for err in &errors {
            eprintln!("[textual-rs] CSS parse error: {}", err);
        }
        self.stylesheets.push(stylesheet.clone());
        self.ctx.stylesheets.push(stylesheet);
        self
    }

    /// Builder: load a TCSS file, parse it, and watch for changes (hot-reload).
    ///
    /// The file is read and parsed immediately. During `run()`, the file is polled
    /// every 2 seconds for changes. If modified, the CSS is re-parsed and styles
    /// are re-cascaded to all widgets.
    ///
    /// # Example
    /// ```no_run
    /// # use textual_rs::App;
    /// # struct S;
    /// # impl textual_rs::Widget for S {
    /// #     fn widget_type_name(&self) -> &'static str { "S" }
    /// #     fn render(&self, _: &textual_rs::widget::context::AppContext, _: ratatui::layout::Rect, _: &mut ratatui::buffer::Buffer) {}
    /// # }
    /// let app = App::new(|| Box::new(S))
    ///     .with_css_file("styles/app.tcss");
    /// ```
    pub fn with_css_file(mut self, path: impl AsRef<std::path::Path>) -> Self {
        let path = path.as_ref().to_path_buf();
        match std::fs::read_to_string(&path) {
            Ok(css_text) => {
                let (stylesheet, errors) = Stylesheet::parse(&css_text);
                for err in &errors {
                    eprintln!("[textual-rs] CSS parse error in {:?}: {}", path, err);
                }
                let index = self.stylesheets.len();
                self.stylesheets.push(stylesheet.clone());
                self.ctx.stylesheets.push(stylesheet);

                // Record for hot-reload polling
                let last_modified = std::fs::metadata(&path)
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                self.watched_css.push(WatchedCss {
                    path,
                    last_modified,
                    stylesheet_index: index,
                });
            }
            Err(e) => {
                eprintln!("[textual-rs] Failed to read CSS file {:?}: {}", path, e);
            }
        }
        self
    }

    /// Set the active theme, triggering a full re-cascade of all widget styles.
    pub fn set_theme(&mut self, theme: crate::css::theme::Theme) {
        self.ctx.set_theme(theme);
        self.needs_full_sync = true;
    }

    /// Override the key binding used to cycle through built-in themes.
    ///
    /// The default is **F5** (`KeyCode::F(5)`, no modifiers). The previous default
    /// of Ctrl+T was changed because it is intercepted at the OS/terminal level on
    /// two common platforms before the application ever sees the keypress:
    /// - **macOS**: Ctrl+T is the `stty status` character — the terminal driver
    ///   sends `SIGINFO` to the process instead of forwarding the key.
    /// - **Windows Terminal**: Ctrl+T opens a new tab.
    ///
    /// ```no_run
    /// # use textual_rs::App;
    /// # use crossterm::event::{KeyCode, KeyModifiers};
    /// # struct MyScreen;
    /// # impl textual_rs::Widget for MyScreen {
    /// #     fn render(&self, _: &textual_rs::widget::context::AppContext, _: ratatui::layout::Rect, _: &mut ratatui::buffer::Buffer) {}
    /// #     fn widget_type_name(&self) -> &'static str { "MyScreen" }
    /// # }
    /// let app = App::new(|| Box::new(MyScreen))
    ///     .with_theme_cycle_key(KeyCode::Char('t'), crossterm::event::KeyModifiers::CONTROL);
    /// ```
    pub fn with_theme_cycle_key(mut self, code: KeyCode, modifiers: KeyModifiers) -> Self {
        self.theme_cycle_key = (code, modifiers);
        self
    }

    /// Register a callback invoked whenever the active theme changes.
    ///
    /// The callback receives the new theme name (e.g. `"tokyo-night"`).
    /// Use this to persist the user's theme choice across sessions.
    ///
    /// ```no_run
    /// # use textual_rs::App;
    /// # struct MyScreen;
    /// # impl textual_rs::Widget for MyScreen {
    /// #     fn render(&self, _: &textual_rs::widget::context::AppContext, _: ratatui::layout::Rect, _: &mut ratatui::buffer::Buffer) {}
    /// #     fn widget_type_name(&self) -> &'static str { "MyScreen" }
    /// # }
    /// let app = App::new(|| Box::new(MyScreen))
    ///     .on_theme_changed(|name| {
    ///         // e.g. write name to a config file
    ///         eprintln!("theme changed to: {name}");
    ///     });
    /// ```
    pub fn on_theme_changed<F: Fn(&str) + 'static>(mut self, f: F) -> Self {
        self.theme_changed_cb = Some(Box::new(f));
        self
    }

    /// Cycle to the next built-in theme (wraps around). Used by the theme cycle key.
    fn cycle_theme(&mut self) {
        let themes = crate::css::theme::builtin_themes();
        self.theme_index = (self.theme_index + 1) % themes.len();
        let theme = themes.into_iter().nth(self.theme_index).unwrap();
        let name = theme.name.clone();
        self.set_theme(theme);
        if let Some(ref cb) = self.theme_changed_cb {
            cb(&name);
        }
    }

    /// Run the application. Blocks the calling thread until the user quits.
    /// Creates its own single-threaded Tokio runtime internally.
    pub fn run(&mut self) -> Result<()> {
        init_panic_hook();
        let rt = Builder::new_current_thread().enable_all().build()?;
        let local = LocalSet::new();
        let result = local.block_on(&rt, self.run_async());
        crate::diag::set_screen_owned(false);
        if let Some(path) = crate::diag::log_path() {
            eprintln!(
                "[textual-rs] diagnostics written while the app ran: {}",
                path.display()
            );
        }
        // After the terminal is restored, so it lands in the shell, not on top
        // of the app's first row. Includes the image protocol detected at start.
        if std::env::var_os("TEXTUAL_RS_DEBUG").is_some() {
            eprintln!("[textual-rs] Terminal: {:?}", self.ctx.terminal_caps);
        }
        result
    }

    async fn run_async(&mut self) -> Result<()> {
        // Initialize reactive_graph's executor (uses tokio::task::spawn_local under the hood).
        // Safe to call multiple times — returns Err on subsequent calls which we ignore.
        let _ = any_spawner::Executor::init_tokio();
        // Create reactive Owner scope — all signals/effects created during app lifetime
        // are tied to this owner. Dropping it cancels all effects.
        self._owner = Some(Owner::new());

        let _guard = TerminalGuard::new()?;
        // From here until the guard drops, stderr is the app's screen.
        crate::diag::set_screen_owned(true);
        self.live_terminal = true;

        // Ask about image support while nothing else is reading stdin.
        #[cfg(feature = "images")]
        self.init_images_live();
        #[cfg(not(feature = "images"))]
        self.init_images_headless();
        let backend = CrosstermBackend::new(std::io::stdout());
        let mut terminal = Terminal::new(backend)?;

        let (tx, rx) = flume::unbounded::<AppEvent>();

        // Store event sender on AppContext so widgets and effects can post events.
        self.ctx.event_tx = Some(tx.clone());

        // Worker channel before mounting, so on_mounted can start workers.
        self.init_worker_channel();

        // Mount root screen
        if let Some(factory) = self.root_screen_factory.take() {
            let root_screen = factory();
            push_screen(root_screen, &mut self.ctx);
        }

        // Initial render
        self.full_render_pass(&mut terminal)?;

        // Spawn EventStream reader task on LocalSet (does not need Send)
        task::spawn_local(async move {
            let mut stream = EventStream::new();
            // A late reply to the startup image query must not become keys.
            let mut apc = crate::event::apc::ApcFilter::default();
            'read: while let Some(Ok(raw)) = stream.next().await {
                for event in apc.push(raw) {
                    let app_event = match event {
                        Event::Key(k) => Some(AppEvent::Key(k)),
                        Event::Mouse(m) => Some(AppEvent::Mouse(m)),
                        Event::Resize(c, r) => Some(AppEvent::Resize(c, r)),
                        _ => None,
                    };
                    if let Some(e) = app_event {
                        if tx.send(e).is_err() {
                            break 'read;
                        }
                    }
                }
            }
        });

        // Take worker_rx out of self to avoid borrow issues in select!
        let worker_rx = self.worker_rx.take().expect("worker_rx not initialized");

        // CSS hot-reload polling interval (only active if watching files)
        let mut css_poll = tokio::time::interval(std::time::Duration::from_secs(2));
        css_poll.tick().await; // consume the immediate first tick

        // Main event loop — select! between app events, worker results, and CSS poll
        loop {
            tokio::select! {
                // Render tick — drives animations and CSS hot-reload checks.
                // 30fps is sufficient for smooth tweens while keeping CPU usage low.
                // ratatui's diff engine means unchanged frames have near-zero terminal I/O.
                _ = tokio::time::sleep(std::time::Duration::from_millis(33)) => {
                    self.full_render_pass(&mut terminal)?;
                }

                event = rx.recv_async() => {
                    match event {
                        // Ignore non-press key events (release, repeat on some platforms)
                        Ok(AppEvent::Key(k)) if k.kind != KeyEventKind::Press => {}

                        Ok(AppEvent::Key(k)) => {
                            // 0a. If overlay is active, route key event to it
                            if self.ctx.active_overlay.borrow().is_some() {
                                {
                                    let overlay = self.ctx.active_overlay.borrow();
                                    if let Some(ref widget) = *overlay {
                                        // First try key bindings
                                        let mut binding_handled = false;
                                        for binding in widget.key_bindings() {
                                            if binding.matches(k.code, k.modifiers) {
                                                widget.on_action(binding.action, &self.ctx);
                                                binding_handled = true;
                                                break;
                                            }
                                        }
                                        if !binding_handled {
                                            // Then try on_event (for char input, etc.)
                                            widget.on_event(&k as &dyn std::any::Any, &self.ctx);
                                        }
                                    }
                                }
                                // Drain deferred dismiss
                                if self.ctx.pending_overlay_dismiss.get() {
                                    self.ctx.pending_overlay_dismiss.set(false);
                                    *self.ctx.active_overlay.borrow_mut() = None;
                                }
                                self.full_render_pass(&mut terminal)?;
                                continue;
                            }

                            // 0. Ctrl+P: open command palette
                            if k.code == KeyCode::Char('p')
                                && k.modifiers.contains(KeyModifiers::CONTROL)
                            {
                                let commands = self.command_registry.discover_all(&self.ctx);
                                let palette = crate::command::CommandPalette::new(commands);
                                *self.ctx.active_overlay.borrow_mut() = Some(Box::new(palette));
                                self.full_render_pass(&mut terminal)?;
                                continue;
                            }

                            // 0b. theme cycle key (default F5, configurable via with_theme_cycle_key)
                            if k.code == self.theme_cycle_key.0
                                && k.modifiers.contains(self.theme_cycle_key.1)
                            {
                                self.cycle_theme();
                                self.full_render_pass(&mut terminal)?;
                                continue;
                            }

                            // Ctrl+C: route to copy if focused widget has text selection,
                            // otherwise use double-tap-to-quit pattern.
                            if k.code == KeyCode::Char('c')
                                && k.modifiers.contains(KeyModifiers::CONTROL)
                            {
                                let widget_has_selection = self.ctx.focused_widget
                                    .and_then(|id| self.ctx.arena.get(id))
                                    .map(|w| w.has_text_selection())
                                    .unwrap_or(false);

                                if widget_has_selection {
                                    // Route to widget's copy action via key bindings
                                    if let Some(focused_id) = self.ctx.focused_widget {
                                        if let Some(widget) = self.ctx.arena.get(focused_id) {
                                            for binding in widget.key_bindings() {
                                                if binding.matches(k.code, k.modifiers) {
                                                    widget.on_action(binding.action, &self.ctx);
                                                    break;
                                                }
                                            }
                                        }
                                    }
                                    self.last_ctrl_c = None;
                                    self.full_render_pass(&mut terminal)?;
                                    continue;
                                }

                                // No selection: double-tap to quit (within 500ms)
                                let now = std::time::Instant::now();
                                if let Some(last) = self.last_ctrl_c {
                                    if now.duration_since(last).as_millis() < 500 {
                                        break; // Double-tap -- quit
                                    }
                                }
                                self.last_ctrl_c = Some(now);
                                self.full_render_pass(&mut terminal)?;
                                continue;
                            }

                            // 2. Check focused widget's key bindings
                            let mut handled = false;
                            if let Some(focused_id) = self.ctx.focused_widget {
                                if let Some(widget) = self.ctx.arena.get(focused_id) {
                                    for binding in widget.key_bindings() {
                                        if binding.matches(k.code, k.modifiers) {
                                            widget.on_action(binding.action, &self.ctx);
                                            handled = true;
                                            break;
                                        }
                                    }
                                }
                            }

                            // 2b. Check active screen's key bindings (screens can't be focused
                            //     directly, so their bindings are never reached via step 2).
                            if !handled {
                                if let Some(&screen_id) = self.ctx.screen_stack.last() {
                                    if let Some(screen) = self.ctx.arena.get(screen_id) {
                                        for binding in screen.key_bindings() {
                                            if binding.matches(k.code, k.modifiers) {
                                                screen.on_action(binding.action, &self.ctx);
                                                handled = true;
                                                break;
                                            }
                                        }
                                    }
                                }
                            }

                            // 3. If not handled by binding, dispatch as key event to focused widget, then bubble.
                            //    If no widget is focused, fall back to dispatching to the screen root.
                            if !handled {
                                if let Some(focused_id) = self.ctx.focused_widget {
                                    dispatch_message(focused_id, &k, &self.ctx);
                                    handled = true;
                                } else if let Some(&screen_id) = self.ctx.screen_stack.last() {
                                    dispatch_message(screen_id, &k, &self.ctx);
                                    handled = true;
                                }
                            }

                            // 3.5. Shift+F10 or Menu key → open context menu
                            if !handled {
                                let is_context_key = matches!(k.code, KeyCode::F(10) if k.modifiers.contains(KeyModifiers::SHIFT))
                                    || matches!(k.code, KeyCode::Menu);
                                if is_context_key {
                                    if let Some(focused_id) = self.ctx.focused_widget {
                                        if let Some(widget) = self.ctx.arena.get(focused_id) {
                                            let items = widget.context_menu_items();
                                            if !items.is_empty() {
                                                // Position at widget's top-left (approximate)
                                                let (ax, ay) = self.hit_map.as_ref()
                                                    .and({
                                                        // Use first cell of focused widget as anchor
                                                        None::<(u16, u16)> // fallback below
                                                    })
                                                    .unwrap_or((0, 0));
                                                let overlay = crate::widget::context_menu::ContextMenuOverlay::new(
                                                    items, Some(focused_id), ax, ay,
                                                );
                                                *self.ctx.active_overlay.borrow_mut() = Some(Box::new(overlay));
                                                handled = true;
                                            }
                                        }
                                    }
                                }
                            }

                            // 4. App-level key handling (Tab for focus cycling)
                            if !handled || matches!(k.code, KeyCode::Tab) {
                                match k.code {
                                    KeyCode::Tab if k.modifiers.contains(KeyModifiers::SHIFT) => {
                                        advance_focus_backward(&mut self.ctx);
                                    }
                                    KeyCode::Tab => {
                                        advance_focus(&mut self.ctx);
                                    }
                                    _ => {}
                                }
                            }

                            // 5. Drain message queue + process deferred screens
                            self.drain_message_queue();
                            self.drain_mouse_capture_changes();
                            self.process_deferred_screens();
                            self.full_render_pass(&mut terminal)?;
                        }

                        Ok(AppEvent::Mouse(m)) => {
                            use crossterm::event::{MouseEventKind, MouseButton};

                            // Shift+mouse bypasses capture -- let terminal handle native text selection.
                            // When Shift is held, crossterm still delivers the event but we ignore it,
                            // allowing the terminal emulator to handle selection natively.
                            if m.modifiers.contains(KeyModifiers::SHIFT) {
                                continue;
                            }

                            // If mouse capture is disabled (stack top = false), skip all mouse handling.
                            // Events may still arrive briefly after DisableMouseCapture is sent.
                            if !self.ctx.mouse_capture_stack.is_enabled() {
                                continue;
                            }

                            // Route to overlay if active
                            if self.ctx.active_overlay.borrow().is_some() {
                                {
                                    let overlay = self.ctx.active_overlay.borrow();
                                    if let Some(ref widget) = *overlay {
                                        widget.on_event(&m as &dyn std::any::Any, &self.ctx);
                                    }
                                }
                                if self.ctx.pending_overlay_dismiss.get() {
                                    self.ctx.pending_overlay_dismiss.set(false);
                                    *self.ctx.active_overlay.borrow_mut() = None;
                                }
                                self.full_render_pass(&mut terminal)?;
                                continue;
                            }

                            match m.kind {
                                MouseEventKind::Down(MouseButton::Right) => {
                                    // Right-click: walk parent chain to find context menu items
                                    if let Some(ref hit_map) = self.hit_map {
                                        if let Some(target_id) = hit_map.hit_test(m.column, m.row) {
                                            let chain = crate::event::dispatch::collect_parent_chain(target_id, &self.ctx);
                                            for &id in &chain {
                                                if let Some(widget) = self.ctx.arena.get(id) {
                                                    let items = widget.context_menu_items();
                                                    if !items.is_empty() {
                                                        let overlay = crate::widget::context_menu::ContextMenuOverlay::new(
                                                            items, Some(id), m.column, m.row,
                                                        );
                                                        *self.ctx.active_overlay.borrow_mut() = Some(Box::new(overlay));
                                                        self.process_deferred_screens();
                                                        self.full_render_pass(&mut terminal)?;
                                                        break;
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                MouseEventKind::Down(_) => {
                                    // Left/middle click: focus + activate
                                    if let Some(ref hit_map) = self.hit_map {
                                        if let Some(target_id) = hit_map.hit_test(m.column, m.row) {
                                            if let Some(widget) = self.ctx.arena.get(target_id) {
                                                if widget.can_focus() {
                                                    self.ctx.focused_widget = Some(target_id);
                                                }
                                                if let Some(action) = widget.click_action() {
                                                    widget.on_action(action, &self.ctx);
                                                }
                                            }
                                            dispatch_message(target_id, &m, &self.ctx);
                                            self.drain_message_queue();
                                            self.drain_mouse_capture_changes();
                                            self.process_deferred_screens();
                                            self.full_render_pass(&mut terminal)?;
                                        }
                                    }
                                }
                                MouseEventKind::ScrollDown
                                | MouseEventKind::ScrollUp
                                | MouseEventKind::ScrollLeft
                                | MouseEventKind::ScrollRight => {
                                    let action = match m.kind {
                                        MouseEventKind::ScrollUp => "scroll_up",
                                        MouseEventKind::ScrollDown => "scroll_down",
                                        MouseEventKind::ScrollLeft => "scroll_left",
                                        MouseEventKind::ScrollRight => "scroll_right",
                                        _ => unreachable!(),
                                    };
                                    if let Some(ref hit_map) = self.hit_map {
                                        if let Some(target_id) = hit_map.hit_test(m.column, m.row) {
                                            // Dispatch as action, bubbling up the parent chain
                                            // so scrollable containers (Log, ScrollView, ListView)
                                            // respond to mouse wheel.
                                            dispatch_scroll_action(target_id, action, &self.ctx);
                                            self.drain_message_queue();
                                            self.drain_mouse_capture_changes();
                                            self.process_deferred_screens();
                                            self.full_render_pass(&mut terminal)?;
                                        }
                                    }
                                }
                                MouseEventKind::Moved => {
                                    if let Some(ref hit_map) = self.hit_map {
                                        let new_hover = hit_map.hit_test(m.column, m.row);
                                        let old_hover = self.ctx.hovered_widget;
                                        if new_hover != old_hover {
                                            // Clear old hover pseudo-class
                                            if let Some(old_id) = old_hover {
                                                if let Some(pcs) = self.ctx.pseudo_classes.get_mut(old_id) {
                                                    pcs.remove(&crate::css::types::PseudoClass::Hover);
                                                }
                                            }
                                            // Set new hover pseudo-class
                                            if let Some(new_id) = new_hover {
                                                if let Some(pcs) = self.ctx.pseudo_classes.get_mut(new_id) {
                                                    pcs.insert(crate::css::types::PseudoClass::Hover);
                                                }
                                            }
                                            self.ctx.hovered_widget = new_hover;
                                            self.full_render_pass(&mut terminal)?;
                                        }
                                    }
                                }
                                _ => {} // Ignore drag for now
                            }
                        }

                        Ok(AppEvent::Resize(_, _)) => {
                            self.needs_full_sync = true;
                            self.refresh_cell_size();
                            // Re-sync mouse capture state after resize to prevent
                            // terminal state from desynchronizing.
                            {
                                use crossterm::event::{DisableMouseCapture, EnableMouseCapture};
                                use crossterm::execute;
                                if self.ctx.mouse_capture_stack.is_enabled() {
                                    let _ = execute!(std::io::stdout(), EnableMouseCapture);
                                } else {
                                    let _ = execute!(std::io::stdout(), DisableMouseCapture);
                                }
                                self.mouse_capture_active = self.ctx.mouse_capture_stack.is_enabled();
                            }
                            self.full_render_pass(&mut terminal)?;
                        }
                        Ok(AppEvent::RenderRequest) => {
                            // Coalesce: drain any additional RenderRequests queued in the same tick
                            while let Ok(AppEvent::RenderRequest) = rx.try_recv() {}
                            self.full_render_pass(&mut terminal)?;
                        }
                        Ok(AppEvent::Quit) => break,
                        Ok(_) => {}
                        Err(_) => break, // channel closed
                    }
                }

                result = worker_rx.recv_async() => {
                    if let Ok((source_id, payload)) = result {
                        self.ctx.message_queue.borrow_mut().push((source_id, payload));
                        self.drain_message_queue();
                        self.drain_mouse_capture_changes();
                        self.process_deferred_screens();
                        self.full_render_pass(&mut terminal)?;
                    }
                }

                _ = css_poll.tick(), if !self.watched_css.is_empty() => {
                    // Check watched CSS files for changes
                    let mut any_changed = false;
                    for watch in &mut self.watched_css {
                        if let Ok(meta) = std::fs::metadata(&watch.path) {
                            if let Ok(modified) = meta.modified() {
                                if modified > watch.last_modified {
                                    watch.last_modified = modified;
                                    if let Ok(css_text) = std::fs::read_to_string(&watch.path) {
                                        let (new_sheet, errors) = Stylesheet::parse(&css_text);
                                        for err in &errors {
                                            crate::diag::diag!("[textual-rs] CSS hot-reload parse error in {:?}: {}", watch.path, err);
                                        }
                                        // Replace the stylesheet at the stored index
                                        if watch.stylesheet_index < self.stylesheets.len() {
                                            self.stylesheets[watch.stylesheet_index] = new_sheet.clone();
                                        }
                                        if watch.stylesheet_index < self.ctx.stylesheets.len() {
                                            self.ctx.stylesheets[watch.stylesheet_index] = new_sheet;
                                        }
                                        any_changed = true;
                                        #[cfg(debug_assertions)]
                                        crate::diag::diag!("[textual-rs] Hot-reloaded CSS from {:?}", watch.path);
                                    }
                                }
                            }
                        }
                    }
                    if any_changed {
                        self.needs_full_sync = true;
                        self.full_render_pass(&mut terminal)?;
                    }
                }
            }
        }

        Ok(())
    }

    /// Core render integration: cascade → layout → clear dirty → hit map → draw.
    fn full_render_pass<B: Backend>(&mut self, terminal: &mut Terminal<B>) -> Result<()>
    where
        B::Error: Send + Sync + 'static,
    {
        let screen_id = match self.ctx.screen_stack.last().copied() {
            Some(id) => id,
            None => return Ok(()),
        };

        // a. Apply CSS cascade (top screen only; background screens are frozen).
        //    Size first: @media queries are evaluated against it.
        let size = terminal.size()?;
        self.apply_terminal_size(screen_id, size.width, size.height);
        apply_cascade_to_tree(screen_id, &self.stylesheets, &mut self.ctx);

        // b. Sync layout tree (top screen only)
        if self.needs_full_sync {
            self.bridge.sync_subtree(screen_id, &self.ctx);
            self.needs_full_sync = false;
        } else {
            self.bridge.sync_dirty_subtree(screen_id, &self.ctx);
        }

        // c. Compute layout (top screen only; background screen layouts are preserved in cache)
        self.bridge
            .compute_layout(screen_id, size.width, size.height, &self.ctx);

        // d. Clear dirty flags (top screen only)
        clear_dirty_subtree(screen_id, &mut self.ctx);

        // e. Build hit map from top screen only (ensures mouse is blocked from background screens)
        let dfs_ids = collect_subtree_dfs(screen_id, &self.ctx);
        self.hit_map = Some(MouseHitMap::build(&dfs_ids, self.bridge.layout_cache()));

        // f. Render screens bottom-to-top.
        //    Only render the full stack when the top screen is a modal — that's when
        //    we intentionally want background content to show through.
        //    For regular (non-modal) sub-screens, render only the top screen so it
        //    fully replaces the previous one and background content doesn't bleed through.
        let top_is_modal = self
            .ctx
            .arena
            .get(screen_id)
            .map(|s| s.is_modal())
            .unwrap_or(false);
        let screens_to_render: Vec<WidgetId> = if top_is_modal {
            self.ctx.screen_stack.clone()
        } else {
            vec![screen_id]
        };
        let ctx_ref = &self.ctx;
        let bridge_ref = &self.bridge;
        // Synchronized output: terminals that support it (Kitty, Konsole,
        // WezTerm, iTerm2, foot, tmux 3.4+) show the whole frame at once, so
        // a picture's erase-then-draw never shows as a black flash. Others
        // ignore the mode.
        if self.live_terminal {
            let _ = crossterm::execute!(
                std::io::stdout(),
                crossterm::terminal::BeginSynchronizedUpdate
            );
        }
        #[cfg(feature = "images")]
        ctx_ref.frame_images.borrow_mut().clear();
        let drawn = terminal.draw(|frame| {
            for &sid in &screens_to_render {
                ctx_ref.rendering_screen.set(Some(sid));
                render_widget_tree(sid, ctx_ref, bridge_ref, frame);
            }
            ctx_ref.rendering_screen.set(None);
            mend_frame_images(ctx_ref, frame);
        });
        if self.live_terminal {
            let _ = crossterm::execute!(
                std::io::stdout(),
                crossterm::terminal::EndSynchronizedUpdate
            );
        }
        drawn?;

        // Flush OSC 8 hyperlink overlays to the terminal after the frame is complete.
        // Skipped for TestBackend paths (skip_hyperlink_flush = true) so the
        // hyperlink queue remains readable by tests via drain_frame_hyperlinks().
        if !self.skip_hyperlink_flush {
            let _ = crate::hyperlink::flush_frame_hyperlinks_to_stdout();
        }

        // Advance spinner tick for next frame (all loading overlays animate in sync)
        self.ctx
            .spinner_tick
            .set(self.ctx.spinner_tick.get().wrapping_add(1));

        // Advance toast countdowns and remove expired toasts
        {
            let mut toasts = self.ctx.toast_entries.borrow_mut();
            crate::widget::toast::tick_toasts(&mut toasts);
        }

        Ok(())
    }

    /// Render one frame to a TestBackend and return the resulting buffer.
    /// This is the Phase 2 test entry point for layout geometry assertions.
    pub fn render_to_test_backend(&mut self, cols: u16, rows: u16) -> ratatui::buffer::Buffer {
        let backend = TestBackend::new(cols, rows);
        let mut terminal = Terminal::new(backend).expect("failed to create TestBackend terminal");

        // Mount root screen if not yet mounted
        if self.ctx.screen_stack.is_empty() {
            if let Some(factory) = self.root_screen_factory.take() {
                let root_screen = factory();
                push_screen(root_screen, &mut self.ctx);
            }
        }

        let screen_id = match self.ctx.screen_stack.last().copied() {
            Some(id) => id,
            None => return ratatui::buffer::Buffer::empty(ratatui::layout::Rect::default()),
        };

        // Cascade + layout
        self.apply_terminal_size(screen_id, cols, rows);
        apply_cascade_to_tree(screen_id, &self.stylesheets, &mut self.ctx);
        if self.needs_full_sync {
            self.bridge.sync_subtree(screen_id, &self.ctx);
            self.needs_full_sync = false;
        } else {
            self.bridge.sync_dirty_subtree(screen_id, &self.ctx);
        }
        self.bridge.compute_layout(screen_id, cols, rows, &self.ctx);
        clear_dirty_subtree(screen_id, &mut self.ctx);

        // Build hit map
        let dfs_ids = collect_subtree_dfs(screen_id, &self.ctx);
        self.hit_map = Some(MouseHitMap::build(&dfs_ids, self.bridge.layout_cache()));

        // Draw
        let ctx_ref = &self.ctx;
        let bridge_ref = &self.bridge;
        #[cfg(feature = "images")]
        ctx_ref.frame_images.borrow_mut().clear();
        terminal
            .draw(|frame| {
                render_widget_tree(screen_id, ctx_ref, bridge_ref, frame);
                mend_frame_images(ctx_ref, frame);
            })
            .expect("failed to draw to TestBackend");

        // Advance spinner tick for next frame (all loading overlays animate in sync)
        self.ctx
            .spinner_tick
            .set(self.ctx.spinner_tick.get().wrapping_add(1));

        terminal.backend().buffer().clone()
    }

    /// Expose AppContext for test assertions (e.g., finding widget IDs, inspecting focus).
    pub fn ctx(&self) -> &AppContext {
        &self.ctx
    }

    /// Expose TaffyBridge for test assertions (e.g., verifying computed Rects).
    pub fn bridge(&self) -> &TaffyBridge {
        &self.bridge
    }

    /// Create the worker result channel: the sender goes on AppContext for
    /// `run_worker`, the receiver stays here. Must run before any widget mounts.
    pub(crate) fn init_worker_channel(&mut self) {
        let (worker_tx, worker_rx) =
            flume::unbounded::<(WidgetId, Box<dyn std::any::Any + Send>)>();
        self.ctx.worker_tx = Some(worker_tx);
        self.worker_rx = Some(worker_rx);
    }

    /// Move finished worker results into the message queue. Returns true if any
    /// arrived. Used by `TestApp`; `App::run` polls the receiver directly.
    pub(crate) fn drain_worker_results(&mut self) -> bool {
        let Some(rx) = self.worker_rx.as_ref() else {
            return false;
        };
        let mut any = false;
        while let Ok((source_id, payload)) = rx.try_recv() {
            self.ctx
                .message_queue
                .borrow_mut()
                .push((source_id, payload));
            any = true;
        }
        any
    }

    /// Set the event sender on AppContext. Used by TestApp for headless testing.
    pub fn set_event_tx(&mut self, tx: flume::Sender<AppEvent>) {
        self.ctx.event_tx = Some(tx);
    }

    /// Enable or disable animation snapping. When true, animations snap to their
    /// target value instead of interpolating. Used by TestApp for deterministic rendering.
    pub fn set_skip_animations(&mut self, skip: bool) {
        self.ctx.skip_animations = skip;
    }

    /// Mount the root screen. Calls the stored factory and pushes the screen onto the stack.
    /// No-op if the factory was already consumed (screen already mounted).
    pub fn mount_root_screen(&mut self) {
        if let Some(factory) = self.root_screen_factory.take() {
            let root_screen = factory();
            push_screen(root_screen, &mut self.ctx);
        }
    }

    /// Render one frame to the provided terminal. Public for TestApp.
    pub fn render_to_terminal<B: Backend>(&mut self, terminal: &mut Terminal<B>) -> Result<()>
    where
        B::Error: Send + Sync + 'static,
    {
        self.full_render_pass(terminal)
    }

    /// Handle a key event: check bindings, dispatch to focused widget, advance focus on Tab.
    /// Returns true if the event was handled by a binding or on_event handler.
    pub fn handle_key_event(&mut self, k: crossterm::event::KeyEvent) -> bool {
        // 0a. If overlay is active, route keys to it
        if self.ctx.active_overlay.borrow().is_some() {
            {
                let overlay = self.ctx.active_overlay.borrow();
                if let Some(ref widget) = *overlay {
                    // First try key bindings
                    let mut binding_handled = false;
                    for binding in widget.key_bindings() {
                        if binding.matches(k.code, k.modifiers) {
                            widget.on_action(binding.action, &self.ctx);
                            binding_handled = true;
                            break;
                        }
                    }
                    if !binding_handled {
                        // Then try on_event (for char input, etc.)
                        widget.on_event(&k as &dyn std::any::Any, &self.ctx);
                    }
                }
            }
            // Drain deferred dismiss
            if self.ctx.pending_overlay_dismiss.get() {
                self.ctx.pending_overlay_dismiss.set(false);
                *self.ctx.active_overlay.borrow_mut() = None;
            }
            return true;
        }

        // 0. Ctrl+P: open command palette
        if k.code == KeyCode::Char('p') && k.modifiers.contains(KeyModifiers::CONTROL) {
            let commands = self.command_registry.discover_all(&self.ctx);
            let palette = crate::command::CommandPalette::new(commands);
            *self.ctx.active_overlay.borrow_mut() = Some(Box::new(palette));
            return true;
        }

        // 0b. theme cycle key (default F5, configurable via with_theme_cycle_key)
        if k.code == self.theme_cycle_key.0 && k.modifiers.contains(self.theme_cycle_key.1) {
            self.cycle_theme();
            return true;
        }

        // 1. Key bindings along the focus chain: the focused widget, then
        //    each ancestor up to the screen root, nearest first (Textual).
        //    With nothing focused, the screen's own bindings.
        let mut handled = false;
        let start = self
            .ctx
            .focused_widget
            .or_else(|| self.ctx.screen_stack.last().copied());
        if let Some(start) = start {
            let chain = crate::event::dispatch::collect_parent_chain(start, &self.ctx);
            'chain: for id in chain {
                if let Some(widget) = self.ctx.arena.get(id) {
                    for binding in widget.key_bindings() {
                        if binding.matches(k.code, k.modifiers) {
                            widget.on_action(binding.action, &self.ctx);
                            handled = true;
                            break 'chain;
                        }
                    }
                }
            }
        }

        // 2. If not handled by binding, dispatch as key event to focused widget, then bubble.
        //    If no widget is focused (e.g. screen has only non-focusable children), fall back
        //    to dispatching directly to the screen root so it still receives key events.
        if !handled {
            if let Some(focused_id) = self.ctx.focused_widget {
                dispatch_message(focused_id, &k, &self.ctx);
                handled = true;
            } else if let Some(&screen_id) = self.ctx.screen_stack.last() {
                dispatch_message(screen_id, &k, &self.ctx);
                handled = true;
            }
        }

        // 3. App-level key handling (Tab for focus cycling)
        if !handled || matches!(k.code, KeyCode::Tab) {
            match k.code {
                KeyCode::Tab if k.modifiers.contains(KeyModifiers::SHIFT) => {
                    advance_focus_backward(&mut self.ctx);
                }
                KeyCode::Tab => {
                    advance_focus(&mut self.ctx);
                }
                _ => {}
            }
        }

        handled
    }

    /// Handle a mouse event: hit-test and dispatch to target widget.
    pub fn handle_mouse_event(&mut self, m: crossterm::event::MouseEvent) {
        use crossterm::event::{MouseButton, MouseEventKind};

        // Shift+mouse bypasses capture -- native text selection passthrough.
        if m.modifiers.contains(KeyModifiers::SHIFT) {
            return;
        }

        // If mouse capture is disabled via stack, skip all mouse handling.
        if !self.ctx.mouse_capture_stack.is_enabled() {
            return;
        }

        // If an overlay is active, route events to it first
        if self.ctx.active_overlay.borrow().is_some() {
            let overlay = self.ctx.active_overlay.borrow();
            if let Some(ref widget) = *overlay {
                widget.on_event(&m as &dyn std::any::Any, &self.ctx);
            }
            drop(overlay);
            // Drain deferred overlay dismiss
            if self.ctx.pending_overlay_dismiss.get() {
                self.ctx.pending_overlay_dismiss.set(false);
                *self.ctx.active_overlay.borrow_mut() = None;
            }
            return;
        }
        match m.kind {
            MouseEventKind::Down(MouseButton::Right) => {
                // Right-click: spawn context menu. Walk parent chain to find items.
                if let Some(ref hit_map) = self.hit_map {
                    if let Some(target_id) = hit_map.hit_test(m.column, m.row) {
                        let chain =
                            crate::event::dispatch::collect_parent_chain(target_id, &self.ctx);
                        for &id in &chain {
                            if let Some(widget) = self.ctx.arena.get(id) {
                                let items = widget.context_menu_items();
                                if !items.is_empty() {
                                    let overlay =
                                        crate::widget::context_menu::ContextMenuOverlay::new(
                                            items,
                                            Some(id),
                                            m.column,
                                            m.row,
                                        );
                                    *self.ctx.active_overlay.borrow_mut() = Some(Box::new(overlay));
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            MouseEventKind::Down(_) => {
                if let Some(ref hit_map) = self.hit_map {
                    if let Some(target_id) = hit_map.hit_test(m.column, m.row) {
                        if let Some(widget) = self.ctx.arena.get(target_id) {
                            if widget.can_focus() {
                                self.ctx.focused_widget = Some(target_id);
                            }
                            if let Some(action) = widget.click_action() {
                                widget.on_action(action, &self.ctx);
                            }
                        }
                        dispatch_message(target_id, &m, &self.ctx);
                    }
                }
            }
            MouseEventKind::ScrollDown
            | MouseEventKind::ScrollUp
            | MouseEventKind::ScrollLeft
            | MouseEventKind::ScrollRight => {
                let action = match m.kind {
                    MouseEventKind::ScrollUp => "scroll_up",
                    MouseEventKind::ScrollDown => "scroll_down",
                    MouseEventKind::ScrollLeft => "scroll_left",
                    MouseEventKind::ScrollRight => "scroll_right",
                    _ => unreachable!(),
                };
                if let Some(ref hit_map) = self.hit_map {
                    if let Some(target_id) = hit_map.hit_test(m.column, m.row) {
                        dispatch_scroll_action(target_id, action, &self.ctx);
                    }
                }
            }
            MouseEventKind::Moved => {
                if let Some(ref hit_map) = self.hit_map {
                    let new_hover = hit_map.hit_test(m.column, m.row);
                    let old_hover = self.ctx.hovered_widget;
                    if new_hover != old_hover {
                        if let Some(old_id) = old_hover {
                            if let Some(pcs) = self.ctx.pseudo_classes.get_mut(old_id) {
                                pcs.remove(&crate::css::types::PseudoClass::Hover);
                            }
                        }
                        if let Some(new_id) = new_hover {
                            if let Some(pcs) = self.ctx.pseudo_classes.get_mut(new_id) {
                                pcs.insert(crate::css::types::PseudoClass::Hover);
                            }
                        }
                        self.ctx.hovered_widget = new_hover;
                    }
                }
            }
            _ => {}
        }
    }

    /// Drain pending screen pushes and pops scheduled by widgets via
    /// push_screen_deferred() / pop_screen_deferred(). Called after each event cycle.
    pub fn process_deferred_screens(&mut self) {
        // Process pops first, then pushes (pop old modal before pushing new one).
        // Guard: never pop the last screen (pop_screen_deferred is a no-op on last screen).
        let pops = self.ctx.pending_screen_pops.get();
        if pops > 0 {
            self.ctx.pending_screen_pops.set(0);
            for _ in 0..pops {
                // Refuse to pop if only one screen remains
                if self.ctx.screen_stack.len() <= 1 {
                    break;
                }
                // Grab the top screen id before popping so we can match its result sender.
                let top_screen_id = self.ctx.screen_stack.last().copied();
                // Take the result value (set by pop_screen_with, if any).
                let result = self.ctx.pending_pop_result.borrow_mut().take();

                pop_screen(&mut self.ctx);

                // If there was a pending result and a registered sender for the popped screen,
                // deliver the result through the oneshot channel now.
                if let (Some(top_id), Some(value)) = (top_screen_id, result) {
                    if let Some(sender) =
                        self.ctx.screen_result_senders.borrow_mut().remove(&top_id)
                    {
                        let _ = sender.send(value);
                    }
                }
            }
            self.needs_full_sync = true;
        }

        let pushes: Vec<Box<dyn Widget>> = self
            .ctx
            .pending_screen_pushes
            .borrow_mut()
            .drain(..)
            .collect();
        for screen in pushes {
            push_screen(screen, &mut self.ctx);
        }

        // Process push_screen_wait requests: push the screen and record the sender keyed by the new screen id.
        #[allow(clippy::type_complexity)]
        let wait_pushes: Vec<(
            Box<dyn Widget>,
            tokio::sync::oneshot::Sender<Box<dyn std::any::Any + Send>>,
        )> = self
            .ctx
            .pending_screen_wait_pushes
            .borrow_mut()
            .drain(..)
            .collect();
        for (screen, sender) in wait_pushes {
            let screen_id = push_screen(screen, &mut self.ctx);
            self.ctx
                .screen_result_senders
                .borrow_mut()
                .insert(screen_id, sender);
            self.needs_full_sync = true;
        }

        // Process pending recompositions (e.g. tab switching)
        let recompose_ids: Vec<WidgetId> =
            self.ctx.pending_recompose.borrow_mut().drain(..).collect();
        if !recompose_ids.is_empty() {
            for id in recompose_ids {
                crate::widget::tree::recompose_widget(id, &mut self.ctx);
            }
            // Flag that next render pass needs a full sync (not dirty-only)
            self.needs_full_sync = true;
        }
    }

    /// Drain the message queue, dispatching each message through bubbling.
    /// Handles recursive message posting (widget handlers posting new messages)
    /// up to a depth of 100 iterations to prevent infinite loops.
    pub fn drain_message_queue(&self) {
        // Take all messages out of the RefCell (avoids borrow conflict during dispatch)
        let messages: Vec<_> = self.ctx.message_queue.borrow_mut().drain(..).collect();
        for (source, message) in messages {
            dispatch_message(source, message.as_ref(), &self.ctx);
        }
        // Check if dispatching produced new messages (recursive drain, bounded)
        for _ in 0..100 {
            let more: Vec<_> = self.ctx.message_queue.borrow_mut().drain(..).collect();
            if more.is_empty() {
                break;
            }
            for (source, message) in more {
                dispatch_message(source, message.as_ref(), &self.ctx);
            }
        }
    }

    /// Drain deferred mouse capture pushes/pops from widgets and sync terminal state.
    /// Called after drain_message_queue() in the event loop.
    fn drain_mouse_capture_changes(&mut self) {
        use crossterm::event::{DisableMouseCapture, EnableMouseCapture};
        use crossterm::execute;

        // Drain pending pushes
        let pushes: Vec<bool> = self.ctx.pending_mouse_push.borrow_mut().drain(..).collect();
        for enabled in pushes {
            self.ctx.mouse_capture_stack.push(enabled);
        }

        // Drain pending pops
        let pop_count = self.ctx.pending_mouse_pops.get();
        if pop_count > 0 {
            for _ in 0..pop_count {
                self.ctx.mouse_capture_stack.pop();
            }
            self.ctx.pending_mouse_pops.set(0);
        }

        // Sync terminal state if changed
        let desired = self.ctx.mouse_capture_stack.is_enabled();
        if desired != self.mouse_capture_active {
            if desired {
                let _ = execute!(std::io::stdout(), EnableMouseCapture);
            } else {
                let _ = execute!(std::io::stdout(), DisableMouseCapture);
            }
            self.mouse_capture_active = desired;
        }
    }
}

// ---- Internal helpers ----

/// Dispatch a scroll action (scroll_up/scroll_down) to a widget and bubble up the parent chain.
/// Stops when a widget handles the action (has it in key_bindings).
fn owned_breakpoints(breakpoints: &[(u16, &str)]) -> Vec<(u16, String)> {
    let mut v: Vec<(u16, String)> = breakpoints
        .iter()
        .map(|&(min, class)| (min, class.to_string()))
        .collect();
    v.sort_by_key(|&(min, _)| min);
    v
}

/// Give `screen_id` the class of the last breakpoint `size` reaches and strip
/// the rest. `breakpoints` is sorted by threshold.
fn apply_breakpoints(
    ctx: &AppContext,
    screen_id: WidgetId,
    breakpoints: &[(u16, String)],
    size: u16,
) {
    let active = breakpoints
        .iter()
        .rev()
        .find(|(min, _)| size >= *min)
        .map(|(_, class)| class.as_str());
    for (_, class) in breakpoints {
        if Some(class.as_str()) == active {
            ctx.add_class(screen_id, class);
        } else {
            ctx.remove_class(screen_id, class);
        }
    }
}

/// Darken the cells a widget's drop shadow falls on: two columns to the
/// right from its second row down, and the row below shifted two columns
/// right. Colours blend 60% toward `shadow`, so what's behind stays readable.
fn paint_shadow(
    rect: ratatui::layout::Rect,
    shadow: crate::css::types::TcssColor,
    buf: &mut ratatui::buffer::Buffer,
) {
    use ratatui::style::Color;
    let Some(Color::Rgb(sr, sg, sb)) = crate::css::to_ratatui_color(&shadow) else {
        return;
    };
    let blend = |c: Color| match c {
        Color::Rgb(r, g, b) => {
            let mix = |a: u8, s: u8| ((u16::from(a) * 2 + u16::from(s) * 3) / 5) as u8;
            Color::Rgb(mix(r, sr), mix(g, sg), mix(b, sb))
        }
        // Unknown colours (terminal default, palette) become the shadow.
        _ => Color::Rgb(sr, sg, sb),
    };
    let right = (rect.right()..rect.right().saturating_add(2))
        .flat_map(|x| (rect.y + 1..rect.bottom().saturating_add(1)).map(move |y| (x, y)));
    let below = (rect.x.saturating_add(2)..rect.right()).map(|x| (x, rect.bottom()));
    for pos in right.chain(below) {
        if let Some(cell) = buf.cell_mut(pos) {
            let (fg, bg) = (blend(cell.fg), blend(cell.bg));
            cell.set_fg(fg).set_bg(bg);
        }
    }
}

/// After every screen and overlay has drawn, repair pictures that had text
/// drawn over them (see `Image::mend`).
fn mend_frame_images(_ctx: &AppContext, _frame: &mut ratatui::Frame) {
    #[cfg(feature = "images")]
    for image in _ctx.frame_images.borrow().iter() {
        image.apply(_frame.buffer_mut());
    }
}

fn dispatch_scroll_action(target: WidgetId, action: &str, ctx: &AppContext) {
    use crate::event::dispatch::collect_parent_chain;
    let chain = collect_parent_chain(target, ctx);
    for &id in &chain {
        if let Some(widget) = ctx.arena.get(id) {
            // Check if this widget has a scroll action binding
            if widget.key_bindings().iter().any(|kb| kb.action == action) {
                widget.on_action(action, ctx);
                return;
            }
        }
    }
}

/// DFS traversal of widget subtree (pre-order).
fn collect_subtree_dfs(root: WidgetId, ctx: &AppContext) -> Vec<WidgetId> {
    let mut result = Vec::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        result.push(id);
        if let Some(children) = ctx.children.get(id) {
            for &child in children.iter().rev() {
                stack.push(child);
            }
        }
    }
    result
}

/// Shrink `area` by padding, in whole cells.
fn inset(
    area: ratatui::layout::Rect,
    padding: &crate::css::types::Sides<f32>,
) -> ratatui::layout::Rect {
    let cells = |v: f32| v.max(0.0).round() as u16;
    let (l, r) = (cells(padding.left), cells(padding.right));
    let (t, b) = (cells(padding.top), cells(padding.bottom));
    ratatui::layout::Rect {
        x: area.x.saturating_add(l),
        y: area.y.saturating_add(t),
        width: area.width.saturating_sub(l + r),
        height: area.height.saturating_sub(t + b),
    }
}

/// Walk the active screen subtree in DFS order and call each widget's render().
fn render_widget_tree(
    screen_id: WidgetId,
    ctx: &AppContext,
    bridge: &TaffyBridge,
    frame: &mut Frame,
) {
    use crate::css::types::{BorderStyle as TcssBorder, TcssColor};

    let buf_area = frame.area();
    let dfs_ids = collect_subtree_dfs(screen_id, ctx);
    for id in dfs_ids {
        if let Some(raw_rect) = bridge.rect_for(id) {
            // Clamp to terminal buffer bounds — Taffy may compute rects that extend
            // beyond the screen (e.g. content overflow), which would panic in ratatui.
            let rect = raw_rect.intersection(buf_area);
            if rect.width > 0 && rect.height > 0 {
                // Overlay widgets (context menu, tooltips) skip paint_chrome
                // to avoid erasing the underlying screen content.
                let is_overlay = ctx.arena.get(id).map(|w| w.is_overlay()).unwrap_or(false);
                if is_overlay {
                    if let Some(widget) = ctx.arena.get(id) {
                        widget.render(ctx, rect, frame.buffer_mut());
                    }
                    continue;
                }

                // Paint background + borders from computed CSS, get inner content area
                let content_area = if let Some(cs) = ctx.computed_styles.get(id) {
                    let is_focused = ctx.focused_widget == Some(id);
                    let is_hovered = ctx.hovered_widget == Some(id);

                    // Check widget-driven border color override (e.g. Input invalid → red)
                    let widget_border_override =
                        ctx.arena.get(id).and_then(|w| w.border_color_override());

                    let has_unicode = ctx.terminal_caps.unicode;

                    if let Some((r, g, b)) = widget_border_override {
                        // Widget override takes highest priority (invalid state)
                        let mut override_cs = cs.clone();
                        override_cs.set_border_color(TcssColor::Rgb(r, g, b));
                        paint_chrome_with_caps(&override_cs, rect, frame.buffer_mut(), has_unicode)
                    } else if is_focused
                        && cs.has_border()
                        && ctx.focus_border_styled.get(id).copied().unwrap_or(false)
                    {
                        // A :focus rule set this border: draw it as styled.
                        paint_chrome_with_caps(cs, rect, frame.buffer_mut(), has_unicode)
                    } else if is_focused && cs.has_border() {
                        // Focused widget WITH border — upgrade border color to accent
                        let mut focused_cs = cs.clone();
                        focused_cs.set_border_color(TcssColor::Rgb(0, 255, 163)); // accent green
                                                                                  // Keep tall/mcgugan borders as-is; upgrade others to heavy
                        if cs.border != TcssBorder::Tall && cs.border != TcssBorder::McguganBox {
                            focused_cs.border = TcssBorder::Heavy;
                        }
                        paint_chrome_with_caps(&focused_cs, rect, frame.buffer_mut(), has_unicode)
                    } else if is_focused && !cs.has_border() {
                        // Focused widget WITHOUT border — subtle left-edge accent bar.
                        // Don't tint the entire foreground (jarring on large content areas like Log).
                        let content =
                            paint_chrome_with_caps(cs, rect, frame.buffer_mut(), has_unicode);
                        if rect.height > 0 && has_unicode {
                            let fg = ratatui::style::Color::Rgb(0, 255, 163);
                            for y in rect.y..rect.y + rect.height {
                                if let Some(cell) = frame.buffer_mut().cell_mut((rect.x, y)) {
                                    cell.set_symbol("\u{258E}"); // ▎ left quarter block
                                    cell.set_fg(fg);
                                }
                            }
                        }
                        content
                    } else if is_hovered && cs.has_border() {
                        // Hovered widget — lighten the border color for subtle feedback
                        let mut hover_cs = cs.clone();
                        hover_cs.set_border_color(TcssColor::Rgb(100, 180, 255)); // light blue hover tint
                        paint_chrome_with_caps(&hover_cs, rect, frame.buffer_mut(), has_unicode)
                    } else {
                        paint_chrome_with_caps(cs, rect, frame.buffer_mut(), has_unicode)
                    }
                } else {
                    rect
                };
                // Padding insets the widget's own content, as in Textual.
                let content_area = match ctx.computed_styles.get(id) {
                    Some(cs) => inset(content_area, &cs.padding),
                    None => content_area,
                };
                if let Some(widget) = ctx.arena.get(id) {
                    widget.render(ctx, content_area, frame.buffer_mut());
                }
                // Draw loading overlay if this widget is in loading state
                if ctx.loading_widgets.borrow().contains_key(id) {
                    crate::widget::loading_indicator::draw_loading_spinner_overlay(
                        rect, // Use full rect (including borders) for overlay
                        frame.buffer_mut(),
                        ctx.spinner_tick.get(),
                        ctx.skip_animations,
                    );
                }
                if let Some(shadow) = ctx.computed_styles.get(id).and_then(|cs| cs.shadow) {
                    paint_shadow(rect, shadow, frame.buffer_mut());
                }
            }
        }
    }

    // Render toast notifications (below active_overlay so CommandPalette wins z-order)
    {
        let toasts = ctx.toast_entries.borrow();
        if !toasts.is_empty() {
            crate::widget::toast::render_toasts(&toasts, buf_area, frame.buffer_mut(), &ctx.theme);
        }
    }

    // Paint the floating overlay (context menu, etc.) last, on top of everything
    if let Some(ref overlay) = *ctx.active_overlay.borrow() {
        overlay.render(ctx, buf_area, frame.buffer_mut());
    }
}
