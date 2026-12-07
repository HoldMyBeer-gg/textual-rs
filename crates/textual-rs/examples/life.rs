//! Conway's Game of Life for textual-rs.
//!
//! The board has no edges: only live cells are stored, and the terminal is a
//! window onto it that the arrow keys move. Each terminal cell holds two
//! board cells, drawn with half blocks so they come out square. Cells are
//! tinted by age: newborn cells are bright, old ones cool down.
//!
//! Run with: cargo run --release --example life
//! Controls:  Space: pause   N: step   R: random   C: clear   G: glider gun
//!            Arrows: move the view   H: back to the start   + / -: speed
//!            I / O or the mouse wheel: zoom in and out
//!            Click: toggle a cell   Ctrl+Q: quit

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::Duration;

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use textual_rs::canvas::{blend_color, half_block_cell};
use textual_rs::event::keybinding::KeyBinding;
use textual_rs::event::timer::{TimerHandle, TimerTick};
use textual_rs::reactive::Reactive;
use textual_rs::widget::context::AppContext;
use textual_rs::widget::{EventPropagation, WidgetId};
use textual_rs::{App, Footer, Widget};

// The board

/// A cell's place on the board: x grows to the right, y downwards.
type Pos = (i32, i32);

/// A Life board without edges. Only live cells are stored, each with its age
/// in generations: 1 is newborn, and a survivor grows one older each step.
#[derive(Clone, Debug, Default, PartialEq)]
struct Life {
    cells: HashMap<Pos, u16>,
    generation: u64,
}

impl Life {
    /// Build a board from rows of text, where `O` is a live cell.
    #[cfg(test)]
    fn from_rows(rows: &[&str]) -> Self {
        let mut life = Self::default();
        life.stamp(rows, 0, 0);
        life
    }

    /// Draw a pattern (rows of text, `O` is alive) with its corner at `(x, y)`.
    fn stamp(&mut self, rows: &[&str], x: i32, y: i32) {
        for (dy, row) in rows.iter().enumerate() {
            for (dx, ch) in row.chars().enumerate() {
                if ch == 'O' {
                    self.set(x + dx as i32, y + dy as i32, true);
                }
            }
        }
    }

    /// The age of the cell at `(x, y)`: 0 when it is dead.
    #[cfg(test)]
    fn age(&self, x: i32, y: i32) -> u16 {
        self.cells.get(&(x, y)).copied().unwrap_or(0)
    }

    fn alive(&self, x: i32, y: i32) -> bool {
        self.cells.contains_key(&(x, y))
    }

    fn set(&mut self, x: i32, y: i32, alive: bool) {
        if alive {
            self.cells.insert((x, y), 1);
        } else {
            self.cells.remove(&(x, y));
        }
    }

    fn toggle(&mut self, x: i32, y: i32) {
        let alive = self.alive(x, y);
        self.set(x, y, !alive);
    }

    fn population(&self) -> usize {
        self.cells.len()
    }

    fn clear(&mut self) {
        self.cells.clear();
        self.generation = 0;
    }

    /// Start over with a random `w` by `h` patch whose corner is at
    /// `(x, y)`, about one cell in three alive.
    fn randomize(&mut self, seed: u64, x: i32, y: i32, w: i32, h: i32) {
        self.clear();
        let mut state = seed | 1;
        for cy in y..y + h {
            for cx in x..x + w {
                // xorshift64
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                if state.is_multiple_of(3) {
                    self.cells.insert((cx, cy), 1);
                }
            }
        }
    }

    /// Advance one generation: a live cell with two or three neighbours
    /// survives, a dead cell with exactly three is born, the rest are dead.
    fn step(&mut self) {
        // Count live neighbours, for the cells that have any: every live
        // cell adds one to each of the eight around it.
        let mut neighbours: HashMap<Pos, u8> = HashMap::with_capacity(self.cells.len() * 4);
        for &(x, y) in self.cells.keys() {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if (dx, dy) != (0, 0) {
                        *neighbours.entry((x + dx, y + dy)).or_default() += 1;
                    }
                }
            }
        }
        let mut next = HashMap::with_capacity(self.cells.len());
        for (pos, count) in neighbours {
            match (self.cells.get(&pos), count) {
                (Some(age), 2 | 3) => next.insert(pos, age.saturating_add(1)),
                (None, 3) => next.insert(pos, 1),
                _ => None,
            };
        }
        self.cells = next;
        self.generation += 1;
    }
}

/// The Gosper glider gun: it fires a glider every 30 generations.
const GOSPER_GUN: &[&str] = &[
    "........................O...........",
    "......................O.O...........",
    "............OO......OO............OO",
    "...........O...O....OO............OO",
    "OO........O.....O...OO..............",
    "OO........O...O.OO....O.O...........",
    "..........O.....O.......O...........",
    "...........O...O....................",
    "............OO......................",
];

// The widget

/// Milliseconds between generations, slowest first.
const SPEEDS_MS: &[u64] = &[500, 250, 120, 60, 30];
const START_SPEED: usize = 2;

const DEAD: Color = Color::Rgb(8, 10, 16);
const NEWBORN: Color = Color::Rgb(190, 255, 190);
const ELDER: Color = Color::Rgb(0, 110, 170);
/// The age at which a cell has fully cooled to [`ELDER`].
const ELDER_AGE: u16 = 24;

fn cell_color(age: u16) -> Color {
    match age {
        0 => DEAD,
        age => blend_color(
            NEWBORN,
            ELDER,
            f64::from(age.min(ELDER_AGE) - 1) / f64::from(ELDER_AGE - 1),
        ),
    }
}

/// The closest and the furthest zoom. Zoom 0 shows one board cell to a pixel
/// (half a terminal cell); zoom `n` above it packs a square of 2^n cells a
/// side into each pixel, and zoom `-n` spreads each cell over 2^n pixels a
/// side.
const ZOOM_IN: i8 = -2;
const ZOOM_OUT: i8 = 4;

/// How many board cells `pixels` pixels span at `zoom`.
fn cells(zoom: i8, pixels: i32) -> i32 {
    if zoom >= 0 {
        pixels << zoom
    } else {
        pixels >> -zoom
    }
}

/// What one pixel of the view shows: how many live cells, and the age of
/// the youngest.
#[derive(Clone, Copy, Default)]
struct Pixel {
    count: u32,
    youngest: u16,
}

impl Pixel {
    fn add(&mut self, age: u16) {
        self.youngest = if self.count == 0 {
            age
        } else {
            self.youngest.min(age)
        };
        self.count += 1;
    }

    /// The colour of the youngest cell. A zoomed-out pixel that is only
    /// partly alive is dimmer, but never so dim that a lone cell is lost.
    fn color(self, zoom: i8) -> Color {
        if self.count == 0 {
            return DEAD;
        }
        let color = cell_color(self.youngest);
        if zoom <= 0 {
            return color;
        }
        let full = f64::from(1u32 << (2 * zoom));
        blend_color(DEAD, color, 0.45 + 0.55 * f64::from(self.count) / full)
    }
}

#[derive(Clone, PartialEq)]
struct Sim {
    life: Life,
    paused: bool,
    speed: usize,
    /// The board cell in the top-left corner of the view.
    origin: Pos,
    zoom: i8,
    /// Still waiting for a first frame, to know how big a patch to seed.
    unseeded: bool,
}

impl Sim {
    /// The view as a `w` by `h` grid of pixels, row by row.
    fn pixels(&self, w: i32, h: i32) -> Vec<Pixel> {
        let mut grid = vec![Pixel::default(); (w * h).max(0) as usize];
        // A cell covers one pixel, or a square of them when zoomed in.
        let side = if self.zoom < 0 { 1i64 << -self.zoom } else { 1 };
        for (&(x, y), &age) in &self.life.cells {
            let dx = i64::from(x) - i64::from(self.origin.0);
            let dy = i64::from(y) - i64::from(self.origin.1);
            let (px, py) = if self.zoom >= 0 {
                (dx >> self.zoom, dy >> self.zoom)
            } else {
                (dx << -self.zoom, dy << -self.zoom)
            };
            for qy in py.max(0)..(py + side).min(i64::from(h)) {
                for qx in px.max(0)..(px + side).min(i64::from(w)) {
                    grid[(qy * i64::from(w) + qx) as usize].add(age);
                }
            }
        }
        grid
    }

    /// Zoom by `by` levels, keeping the board cell under pixel `anchor`
    /// where it is.
    fn zoom_by(&mut self, by: i8, anchor: (i32, i32)) {
        let zoom = (self.zoom + by).clamp(ZOOM_IN, ZOOM_OUT);
        self.origin.0 += cells(self.zoom, anchor.0) - cells(zoom, anchor.0);
        self.origin.1 += cells(self.zoom, anchor.1) - cells(zoom, anchor.1);
        self.zoom = zoom;
    }

    /// Move the view by `PAN` pixels a step, whatever the zoom.
    fn pan(&mut self, dx: i32, dy: i32) {
        let step = cells(self.zoom, PAN).max(1);
        self.origin.0 += dx * step;
        self.origin.1 += dy * step;
    }

    fn zoom_label(&self) -> String {
        match self.zoom {
            0 => "1x".into(),
            out @ 1.. => format!("1/{}x", 1 << out),
            close => format!("{}x", 1 << -close),
        }
    }
}

/// How far one arrow key moves the view, in pixels.
const PAN: i32 = 4;

struct LifeView {
    sim: Reactive<Sim>,
    own_id: Cell<Option<WidgetId>>,
    timer: RefCell<Option<TimerHandle>>,
    /// Where the board was last drawn, for seeding it and placing clicks.
    board_area: Cell<Rect>,
    /// The seed for every random fill, where the same board is wanted each
    /// time. Otherwise the clock picks.
    fixed_seed: Option<u64>,
}

impl LifeView {
    /// A view that fills itself at random once the first frame has been
    /// laid out.
    fn new(fixed_seed: Option<u64>) -> Self {
        let mut view = Self::with(Life::default(), false);
        view.fixed_seed = fixed_seed;
        view.sim.update(|sim| sim.unseeded = true);
        view
    }

    fn with(life: Life, paused: bool) -> Self {
        Self {
            sim: Reactive::new(Sim {
                life,
                paused,
                speed: START_SPEED,
                origin: (0, 0),
                zoom: 0,
                unseeded: false,
            }),
            own_id: Cell::new(None),
            timer: RefCell::new(None),
            board_area: Cell::new(Rect::default()),
            fixed_seed: None,
        }
    }

    /// The size of the view in pixels: two to a terminal row.
    fn view_size(&self) -> (i32, i32) {
        let area = self.board_area.get();
        (i32::from(area.width), i32::from(area.height) * 2)
    }

    /// Fill the part of the board the view shows at random.
    fn randomize(&self, sim: &mut Sim) {
        let (w, h) = self.view_size();
        let view = (cells(sim.zoom, w).max(1), cells(sim.zoom, h).max(1));
        let (x, y, w, h) = seed_patch(sim.origin, view);
        sim.life
            .randomize(self.fixed_seed.unwrap_or_else(seed), x, y, w, h);
    }

    /// Zoom about the middle of the view.
    fn zoom(&self, by: i8) {
        let (w, h) = self.view_size();
        self.sim.update(|sim| sim.zoom_by(by, (w / 2, h / 2)));
    }

    /// Change the simulation. A view that is still waiting to be seeded is
    /// seeded first, once it knows its size.
    fn edit(&self, f: impl FnOnce(&mut Sim)) {
        self.sim.update(|sim| {
            if sim.unseeded && self.view_size() != (0, 0) {
                self.randomize(sim);
                sim.unseeded = false;
            }
            f(sim);
        });
    }

    fn start_timer(&self, ctx: &AppContext) {
        let Some(id) = self.own_id.get() else { return };
        if let Some(old) = self.timer.borrow_mut().take() {
            old.cancel();
        }
        let every = Duration::from_millis(SPEEDS_MS[self.sim.get_untracked().speed]);
        *self.timer.borrow_mut() = Some(ctx.set_interval(id, every));
    }

    fn change_speed(&self, faster: bool, ctx: &AppContext) {
        let speed = self.sim.get_untracked().speed;
        let new = if faster {
            (speed + 1).min(SPEEDS_MS.len() - 1)
        } else {
            speed.saturating_sub(1)
        };
        if new != speed {
            self.sim.update(|sim| sim.speed = new);
            self.start_timer(ctx);
        }
    }
}

/// The largest patch a random fill covers, in board cells.
const MAX_SEED: (i32, i32) = (400, 240);

/// The patch to fill at random for a view of `view` board cells with its
/// corner at `origin`: the whole view, or its middle when it is too big.
fn seed_patch(origin: Pos, view: (i32, i32)) -> (i32, i32, i32, i32) {
    let (w, h) = (view.0.min(MAX_SEED.0), view.1.min(MAX_SEED.1));
    (
        origin.0 + (view.0 - w) / 2,
        origin.1 + (view.1 - h) / 2,
        w,
        h,
    )
}

fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0x9E37_79B9_7F4A_7C15, |d| d.as_nanos() as u64)
}

const fn key(key: KeyCode, action: &'static str, description: &'static str) -> KeyBinding {
    KeyBinding {
        key,
        modifiers: KeyModifiers::NONE,
        action,
        description,
        show: true,
    }
}

/// A binding the Footer leaves out.
const fn quiet(key: KeyCode, action: &'static str) -> KeyBinding {
    KeyBinding {
        key,
        modifiers: KeyModifiers::NONE,
        action,
        description: "",
        show: false,
    }
}

static BINDINGS: &[KeyBinding] = &[
    key(KeyCode::Char(' '), "pause", "Pause"),
    key(KeyCode::Char('n'), "step", "Step"),
    key(KeyCode::Char('r'), "random", "Random"),
    key(KeyCode::Char('c'), "clear", "Clear"),
    key(KeyCode::Char('g'), "gun", "Gun"),
    quiet(KeyCode::Left, "left"),
    quiet(KeyCode::Right, "right"),
    quiet(KeyCode::Up, "up"),
    quiet(KeyCode::Down, "down"),
    key(KeyCode::Char('h'), "home", "Home"),
    // The mouse wheel runs a widget's `scroll_up` and `scroll_down` actions,
    // so naming the zoom actions that makes the wheel zoom too.
    key(KeyCode::Char('i'), "scroll_up", "Zoom in"),
    key(KeyCode::Char('o'), "scroll_down", "Zoom out"),
    key(KeyCode::Char('+'), "faster", "Faster"),
    quiet(KeyCode::Char('='), "faster"),
    key(KeyCode::Char('-'), "slower", "Slower"),
];

impl Widget for LifeView {
    fn widget_type_name(&self) -> &'static str {
        "LifeView"
    }

    fn can_focus(&self) -> bool {
        true
    }

    fn on_mount(&self, id: WidgetId) {
        self.own_id.set(Some(id));
    }

    fn on_mounted(&self, _id: WidgetId, ctx: &AppContext) {
        self.start_timer(ctx);
    }

    fn on_unmount(&self, _id: WidgetId) {
        if let Some(timer) = self.timer.borrow_mut().take() {
            timer.cancel();
        }
        self.own_id.set(None);
    }

    fn key_bindings(&self) -> &[KeyBinding] {
        BINDINGS
    }

    fn on_action(&self, action: &str, ctx: &AppContext) {
        match action {
            "pause" => self.sim.update(|sim| sim.paused = !sim.paused),
            "step" => self.edit(|sim| sim.life.step()),
            "random" => self.edit(|sim| self.randomize(sim)),
            "clear" => self.edit(|sim| sim.life.clear()),
            "gun" => self.edit(|sim| {
                sim.life.clear();
                sim.life
                    .stamp(GOSPER_GUN, sim.origin.0 + 2, sim.origin.1 + 2);
            }),
            "left" => self.sim.update(|sim| sim.pan(-1, 0)),
            "right" => self.sim.update(|sim| sim.pan(1, 0)),
            "up" => self.sim.update(|sim| sim.pan(0, -1)),
            "down" => self.sim.update(|sim| sim.pan(0, 1)),
            "home" => self.sim.update(|sim| {
                sim.origin = (0, 0);
                sim.zoom = 0;
            }),
            "scroll_up" => self.zoom(-1),
            "scroll_down" => self.zoom(1),
            "faster" => self.change_speed(true, ctx),
            "slower" => self.change_speed(false, ctx),
            _ => {}
        }
    }

    fn on_event(&self, event: &dyn std::any::Any, _ctx: &AppContext) -> EventPropagation {
        if event.downcast_ref::<TimerTick>().is_some() {
            let sim = self.sim.get_untracked();
            // A paused board has nothing to redraw.
            if !sim.paused || sim.unseeded {
                self.edit(|sim| {
                    if !sim.paused {
                        sim.life.step();
                    }
                });
            }
            return EventPropagation::Stop;
        }
        if let Some(mouse) = event.downcast_ref::<MouseEvent>() {
            let area = self.board_area.get();
            let inside = (area.left()..area.right()).contains(&mouse.column)
                && (area.top()..area.bottom()).contains(&mouse.row);
            if inside && matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left)) {
                // A click cannot tell the two halves of a terminal cell
                // apart, so it goes to the upper one.
                let x = i32::from(mouse.column - area.x);
                let y = i32::from(mouse.row - area.y) * 2;
                self.edit(|sim| {
                    let cell = (
                        sim.origin.0 + cells(sim.zoom, x),
                        sim.origin.1 + cells(sim.zoom, y),
                    );
                    sim.life.toggle(cell.0, cell.1);
                });
                return EventPropagation::Stop;
            }
        }
        EventPropagation::Continue
    }

    fn render(&self, _ctx: &AppContext, area: Rect, buf: &mut Buffer) {
        // The last row says how the board is doing; the board gets the rest.
        let board = Rect {
            height: area.height.saturating_sub(1),
            ..area
        };
        self.board_area.set(board);

        let sim = self.sim.get_untracked();
        let life = &sim.life;
        let (w, h) = self.view_size();
        let pixels = sim.pixels(w, h);
        let color = |col: u16, y: usize| pixels[y * w as usize + col as usize].color(sim.zoom);
        for row in 0..board.height {
            for col in 0..board.width {
                let y = row as usize * 2;
                half_block_cell(
                    buf,
                    board.x + col,
                    board.y + row,
                    color(col, y),
                    color(col, y + 1),
                );
            }
        }

        if area.height == 0 {
            return;
        }
        let status = format!(
            " {}  gen {}  alive {}  {} ms  at {},{}  zoom {}   arrows move the view",
            if sim.paused { "PAUSED " } else { "RUNNING" },
            life.generation,
            life.population(),
            SPEEDS_MS[sim.speed],
            sim.origin.0,
            sim.origin.1,
            sim.zoom_label(),
        );
        let status_y = area.bottom() - 1;
        let style = Style::default().fg(Color::Gray).bg(Color::Rgb(24, 28, 40));
        buf.set_string(area.x, status_y, " ".repeat(area.width as usize), style);
        buf.set_stringn(area.x, status_y, status, area.width as usize, style);
    }
}

/// The board over a Footer listing its keys.
struct LifeScreen {
    fixed_seed: Option<u64>,
}

impl Widget for LifeScreen {
    fn widget_type_name(&self) -> &'static str {
        "LifeScreen"
    }

    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![Box::new(LifeView::new(self.fixed_seed)), Box::new(Footer)]
    }

    fn render(&self, _ctx: &AppContext, _area: Rect, _buf: &mut Buffer) {}
}

const CSS: &str = r#"
LifeScreen {
    layout-direction: vertical;
}
LifeView {
    flex-grow: 1;
}
/* The view is the whole app: no border to mark it as focused. */
LifeView:focus {
    border: none;
}
"#;

fn app_with(fixed_seed: Option<u64>) -> App {
    App::new(move || Box::new(LifeScreen { fixed_seed })).with_css(CSS)
}

/// The app with the same random board every time, as the README's picture
/// is taken.
pub fn app_seeded(seed: u64) -> App {
    app_with(Some(seed))
}

fn main() -> anyhow::Result<()> {
    app_with(None).run()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `w` by `h` patch of the board whose corner is at `(x, y)`.
    fn patch(life: &Life, x: i32, y: i32, w: i32, h: i32) -> Vec<String> {
        (y..y + h)
            .map(|cy| {
                (x..x + w)
                    .map(|cx| if life.alive(cx, cy) { 'O' } else { '.' })
                    .collect()
            })
            .collect()
    }

    fn live(life: &Life) -> std::collections::BTreeSet<Pos> {
        life.cells.keys().copied().collect()
    }

    const GLIDER: &[&str] = &[".O.", "..O", "OOO"];

    #[test]
    fn blinker_flips_between_two_phases() {
        let mut life = Life::from_rows(&[".....", "..O..", "..O..", "..O..", "....."]);
        life.step();
        assert_eq!(
            patch(&life, 0, 0, 5, 5),
            [".....", ".....", ".OOO.", ".....", "....."]
        );
        life.step();
        assert_eq!(
            patch(&life, 0, 0, 5, 5),
            [".....", "..O..", "..O..", "..O..", "....."]
        );
        assert_eq!(life.generation, 2);
    }

    #[test]
    fn block_stays_put() {
        let mut life = Life::from_rows(&["OO", "OO"]);
        let before = live(&life);
        life.step();
        assert_eq!(live(&life), before);
    }

    #[test]
    fn lone_cell_dies() {
        let mut life = Life::from_rows(&["O"]);
        life.step();
        assert_eq!(life.population(), 0);
    }

    #[test]
    fn glider_moves_one_cell_diagonally_every_four_steps() {
        let mut life = Life::from_rows(GLIDER);
        for _ in 0..4 {
            life.step();
        }
        let mut moved = Life::default();
        moved.stamp(GLIDER, 1, 1);
        assert_eq!(live(&life), live(&moved));
    }

    #[test]
    fn glider_flies_on_with_no_edge_to_stop_it() {
        let mut life = Life::from_rows(GLIDER);
        for _ in 0..400 {
            life.step();
        }
        let mut moved = Life::default();
        moved.stamp(GLIDER, 100, 100);
        assert_eq!(live(&life), live(&moved));
    }

    #[test]
    fn life_spreads_to_either_side_of_the_start() {
        // A blinker standing in column 0 lies down across x = -1..=1.
        let mut life = Life::from_rows(&["O", "O", "O"]);
        life.step();
        assert_eq!(live(&life), [(-1, 1), (0, 1), (1, 1)].into());
    }

    #[test]
    fn survivors_age_and_newborns_start_at_one() {
        let mut life = Life::from_rows(&["O", "O", "O"]);
        life.step();
        assert_eq!(life.age(0, 1), 2, "the middle cell survived");
        assert_eq!(life.age(-1, 1), 1, "the arm was just born");
        assert_eq!(life.age(0, 0), 0, "the old arm died");
    }

    #[test]
    fn gosper_gun_never_stops_firing() {
        let mut life = Life::from_rows(GOSPER_GUN);
        assert_eq!(life.population(), 36);
        for _ in 0..300 {
            life.step();
        }
        assert_eq!(life.population(), 36 + 10 * 5, "the gun plus ten gliders");
    }

    #[test]
    fn randomize_fills_only_the_patch_it_is_given() {
        let mut life = Life::from_rows(GLIDER);
        life.randomize(7, -20, 10, 40, 30);
        assert!(life
            .cells
            .keys()
            .all(|&(x, y)| (-20..20).contains(&x) && (10..40).contains(&y)));
        let share = life.population() as f64 / (40.0 * 30.0);
        assert!(
            (0.2..0.45).contains(&share),
            "{share} of the patch is alive"
        );
    }

    // The widget, driven through a 10x4 terminal: a view of 10x6 board
    // cells over a status line.

    struct TestScreen(RefCell<Option<LifeView>>);

    impl Widget for TestScreen {
        fn widget_type_name(&self) -> &'static str {
            "LifeScreen"
        }
        fn compose(&self) -> Vec<Box<dyn Widget>> {
            vec![Box::new(self.0.borrow_mut().take().unwrap())]
        }
        fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    }

    fn paused_app(rows: &[&str]) -> textual_rs::TestApp {
        paused_app_sized(Life::from_rows(rows), 10, 4)
    }

    fn paused_app_sized(life: Life, cols: u16, rows: u16) -> textual_rs::TestApp {
        let view = LifeView::with(life, true);
        textual_rs::TestApp::new_styled(cols, rows, CSS, move || {
            Box::new(TestScreen(RefCell::new(Some(view))))
        })
    }

    /// The colours of the upper and lower board cells at a terminal cell.
    fn halves(app: &textual_rs::TestApp, col: u16, row: u16) -> (Color, Color) {
        let cell = &app.buffer()[(col, row)];
        assert_eq!(cell.symbol(), "▀");
        (cell.fg, cell.bg)
    }

    const BLINKER: &[&str] = &[
        "..........",
        ".O........",
        ".O........",
        ".O........",
        "..........",
        "..........",
    ];

    #[tokio::test]
    async fn board_is_drawn_two_cells_to_a_row() {
        tokio::task::LocalSet::new()
            .run_until(async {
                let mut app = paused_app(BLINKER);
                app.pilot().settle().await;
                assert_eq!(halves(&app, 1, 0), (DEAD, NEWBORN));
                assert_eq!(halves(&app, 1, 1), (NEWBORN, NEWBORN));
                assert_eq!(halves(&app, 0, 1), (DEAD, DEAD));
            })
            .await;
    }

    #[tokio::test]
    async fn paused_board_holds_still_until_stepped() {
        tokio::task::LocalSet::new()
            .run_until(async {
                let mut app = paused_app(BLINKER);
                // Longer than a tick at the starting speed.
                tokio::time::sleep(Duration::from_millis(2 * SPEEDS_MS[START_SPEED])).await;
                app.pilot().settle().await;
                assert_eq!(halves(&app, 1, 0), (DEAD, NEWBORN), "moved while paused");

                app.pilot().press(KeyCode::Char('n')).await;
                // The blinker now lies along board row 2: the top half of
                // terminal row 1.
                assert_eq!(halves(&app, 1, 0), (DEAD, DEAD));
                assert_eq!(halves(&app, 0, 1), (NEWBORN, DEAD));
                assert_eq!(halves(&app, 2, 1), (NEWBORN, DEAD));
                assert_ne!(halves(&app, 1, 1).0, DEAD, "the middle cell survived");
            })
            .await;
    }

    #[tokio::test]
    async fn space_starts_the_clock() {
        tokio::task::LocalSet::new()
            .run_until(async {
                let mut app = paused_app(BLINKER);
                app.pilot().press(KeyCode::Char(' ')).await;
                let stepped = app
                    .pilot()
                    .settle_until(
                        |app| app.buffer()[(0, 1)].fg == NEWBORN,
                        Duration::from_secs(2),
                    )
                    .await;
                assert!(stepped, "the board never advanced after unpausing");
            })
            .await;
    }

    #[tokio::test]
    async fn click_toggles_the_upper_cell() {
        tokio::task::LocalSet::new()
            .run_until(async {
                let mut app = paused_app(BLINKER);
                app.pilot().settle().await;
                app.pilot().click(5, 2).await;
                assert_eq!(halves(&app, 5, 2), (NEWBORN, DEAD));
                app.pilot().click(5, 2).await;
                assert_eq!(halves(&app, 5, 2), (DEAD, DEAD));
            })
            .await;
    }

    #[tokio::test]
    async fn arrows_move_the_view_and_h_brings_it_back() {
        tokio::task::LocalSet::new()
            .run_until(async {
                // A blinker standing in board column 5, rows 1 to 3.
                let mut life = Life::default();
                life.stamp(&["O", "O", "O"], 5, 1);
                let mut app = paused_app_sized(life, 10, 4);
                app.pilot().settle().await;
                assert_eq!(halves(&app, 5, 1), (NEWBORN, NEWBORN));

                // The view goes right, so the board slides left under it.
                app.pilot().press(KeyCode::Right).await;
                assert_eq!(halves(&app, 1, 1), (NEWBORN, NEWBORN));
                assert_eq!(halves(&app, 5, 1), (DEAD, DEAD));

                // A click lands on the board cell now under it: (4, 0).
                app.pilot().click(0, 0).await;
                app.pilot().press(KeyCode::Left).await;
                assert_eq!(halves(&app, 4, 0), (NEWBORN, DEAD));
                assert_eq!(halves(&app, 5, 1), (NEWBORN, NEWBORN));

                // Up by four board cells: only the top of the blinker is
                // still in view, in the last board row.
                app.pilot().press(KeyCode::Up).await;
                assert_eq!(halves(&app, 5, 2), (DEAD, NEWBORN));
                app.pilot().press(KeyCode::Down).await;
                app.pilot().press(KeyCode::Down).await;
                assert_eq!(
                    halves(&app, 5, 0),
                    (DEAD, DEAD),
                    "the blinker is above the view"
                );

                app.pilot().press(KeyCode::Char('h')).await;
                assert_eq!(halves(&app, 5, 1), (NEWBORN, NEWBORN));
            })
            .await;
    }

    /// A 2x2 block with its corner at (5, 3), the cell in the middle of a
    /// 10x6 view, and a lone cell four to its right.
    fn block_and_dot() -> Life {
        let mut life = Life::default();
        life.stamp(&["OO..O", "OO..."], 5, 3);
        life
    }

    fn scroll(app: &mut textual_rs::TestApp, kind: MouseEventKind) {
        app.process_event(textual_rs::AppEvent::Mouse(MouseEvent {
            kind,
            column: 2,
            row: 1,
            modifiers: KeyModifiers::NONE,
        }));
    }

    #[tokio::test]
    async fn zooming_out_packs_cells_into_a_pixel_and_back() {
        tokio::task::LocalSet::new()
            .run_until(async {
                let mut app = paused_app_sized(block_and_dot(), 10, 4);
                app.pilot().settle().await;
                assert_eq!(halves(&app, 5, 1), (DEAD, NEWBORN));
                assert_eq!(halves(&app, 5, 2), (NEWBORN, DEAD));

                // Two cells a side to a pixel, about the middle of the view:
                // the whole block is now the one pixel it started in.
                app.pilot().press(KeyCode::Char('o')).await;
                assert_eq!(halves(&app, 5, 1), (DEAD, NEWBORN));
                assert_eq!(halves(&app, 6, 1), (DEAD, DEAD));
                assert_eq!(halves(&app, 5, 2), (DEAD, DEAD));
                // The lone cell fills a quarter of its pixel: lit, but dimmer.
                let dot = halves(&app, 7, 1).1;
                assert!(dot != DEAD && dot != NEWBORN, "{dot:?}");

                app.pilot().press(KeyCode::Char('i')).await;
                assert_eq!(halves(&app, 5, 1), (DEAD, NEWBORN));
                assert_eq!(halves(&app, 6, 2), (NEWBORN, DEAD));
                assert_eq!(halves(&app, 9, 1), (DEAD, NEWBORN));
            })
            .await;
    }

    #[tokio::test]
    async fn zooming_in_spreads_a_cell_over_four_pixels() {
        tokio::task::LocalSet::new()
            .run_until(async {
                let mut life = Life::default();
                life.set(5, 3, true);
                let mut app = paused_app_sized(life, 10, 4);
                app.pilot().press(KeyCode::Char('i')).await;
                // The cell stays under the middle pixel and grows to the left
                // and up from it.
                assert_eq!(halves(&app, 4, 1), (NEWBORN, NEWBORN));
                assert_eq!(halves(&app, 5, 1), (NEWBORN, NEWBORN));
                assert_eq!(halves(&app, 3, 1), (DEAD, DEAD));
                assert_eq!(halves(&app, 6, 1), (DEAD, DEAD));
                assert_eq!(halves(&app, 4, 0), (DEAD, DEAD));
                assert_eq!(halves(&app, 4, 2), (DEAD, DEAD));

                // A click on either of its columns is a click on that cell.
                app.pilot().click(4, 1).await;
                assert_eq!(halves(&app, 4, 1), (DEAD, DEAD));
                assert_eq!(halves(&app, 5, 1), (DEAD, DEAD));
            })
            .await;
    }

    #[tokio::test]
    async fn mouse_wheel_zooms() {
        tokio::task::LocalSet::new()
            .run_until(async {
                let mut app = paused_app_sized(block_and_dot(), 10, 4);
                app.pilot().settle().await;
                scroll(&mut app, MouseEventKind::ScrollDown);
                app.pilot().settle().await;
                assert_eq!(halves(&app, 5, 1), (DEAD, NEWBORN), "wheel down zooms out");
                assert_eq!(halves(&app, 5, 2), (DEAD, DEAD));
                scroll(&mut app, MouseEventKind::ScrollUp);
                app.pilot().settle().await;
                assert_eq!(
                    halves(&app, 5, 2),
                    (NEWBORN, DEAD),
                    "wheel up zooms back in"
                );
            })
            .await;
    }

    #[tokio::test]
    async fn arrows_move_a_zoomed_out_view_by_the_same_distance_on_screen() {
        tokio::task::LocalSet::new()
            .run_until(async {
                let mut app = paused_app_sized(block_and_dot(), 10, 4);
                app.pilot().press(KeyCode::Char('o')).await;
                app.pilot().press(KeyCode::Right).await;
                assert_eq!(halves(&app, 1, 1), (DEAD, NEWBORN));
                assert_eq!(halves(&app, 5, 1), (DEAD, DEAD));
            })
            .await;
    }

    #[tokio::test]
    async fn zoom_stops_at_its_limits() {
        tokio::task::LocalSet::new()
            .run_until(async {
                let mut app = paused_app_sized(block_and_dot(), 10, 4);
                for _ in 0..12 {
                    app.pilot().press(KeyCode::Char('o')).await;
                }
                // Everything is inside the middle pixel by now.
                assert_ne!(halves(&app, 5, 1).1, DEAD);
                for _ in 0..24 {
                    app.pilot().press(KeyCode::Char('i')).await;
                }
                // And the middle cell fills a good part of the view.
                assert_eq!(halves(&app, 5, 1), (NEWBORN, NEWBORN));
                assert_eq!(halves(&app, 4, 1), (NEWBORN, NEWBORN));
            })
            .await;
    }

    #[test]
    fn random_fill_of_a_huge_view_keeps_to_its_middle() {
        assert_eq!(seed_patch((10, 20), (100, 60)), (10, 20, 100, 60));
        let (w, h) = MAX_SEED;
        assert_eq!(
            seed_patch((0, 0), (w + 200, h + 100)),
            (100, 50, w, h),
            "a view bigger than the limit is filled in the middle only"
        );
    }

    #[tokio::test]
    async fn empty_view_fills_the_screen_at_random() {
        tokio::task::LocalSet::new()
            .run_until(async {
                let mut app = textual_rs::TestApp::from_app(40, 12, app_with(None));
                let seeded = app
                    .pilot()
                    .settle_until(
                        |app| {
                            let buf = app.buffer();
                            (0..40).any(|x| buf[(x, 0)].fg != DEAD && buf[(x, 0)].symbol() == "▀")
                                && (0..40).any(|x| buf[(x, 9)].bg != DEAD)
                        },
                        Duration::from_secs(2),
                    )
                    .await;
                assert!(seeded, "the board stayed empty");
            })
            .await;
    }
}
