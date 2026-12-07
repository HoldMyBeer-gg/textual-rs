//! The pictures in the README, drawn from the examples' own screens.
//!
//! `cargo test --test screenshots -- --ignored` writes them to
//! `docs/images/`. Each example is opened as it runs, driven with keys and
//! clicks, and its screen is drawn as SVG (see `svg`).

mod svg;

use std::time::Duration;

use crossterm::event::KeyCode;
use textual_rs::{App, TestApp};

#[allow(dead_code)]
#[path = "../examples/demo.rs"]
mod demo;
#[allow(dead_code)]
#[path = "../examples/irc_demo.rs"]
mod irc_demo;
#[allow(dead_code)]
#[path = "../examples/life.rs"]
mod life;
#[allow(dead_code)]
#[path = "../examples/screen_stack.rs"]
mod screen_stack;

const IMAGES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/images");

/// Where the first `text` on screen is.
fn find(app: &TestApp, text: &str) -> (u16, u16) {
    let buf = app.buffer();
    for y in 0..buf.area.height {
        let row: String = (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect();
        if let Some(i) = row.find(text) {
            return (row[..i].chars().count() as u16, y);
        }
    }
    panic!("{text:?} is not on screen");
}

async fn click(app: &mut TestApp, text: &str) {
    let (x, y) = find(app, text);
    app.pilot().click(x, y).await;
}

/// Write the screen to `docs/images/<name>.svg`. Cells in the terminal's
/// default colours are drawn in the theme's.
fn save(app: &TestApp, name: &str) {
    let theme = &app.ctx().theme;
    let defaults = svg::Defaults {
        fg: theme.foreground,
        bg: theme.background,
    };
    std::fs::create_dir_all(IMAGES).unwrap();
    let picture = svg::render(app.buffer(), defaults);
    std::fs::write(format!("{IMAGES}/{name}.svg"), picture).unwrap();
}

fn open(app: App) -> TestApp {
    TestApp::from_app(100, 30, app)
}

#[tokio::test]
#[ignore = "writes docs/images/demo-*.svg"]
async fn demo_pictures() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let mut app = open(demo::app());
            app.pilot().settle().await;
            save(&app, "demo-widgets");
            for tab in ["Borders", "Data", "Colours"] {
                click(&mut app, tab).await;
                save(&app, &format!("demo-{}", tab.to_lowercase()));
            }

            // The same widgets in another of the built-in themes.
            click(&mut app, "Widgets").await;
            for _ in 0..40 {
                if app.ctx().theme.name == "nord" {
                    break;
                }
                app.pilot().press(KeyCode::F(5)).await;
            }
            assert_eq!(app.ctx().theme.name, "nord");
            save(&app, "demo-widgets-nord");
        })
        .await;
}

#[tokio::test]
#[ignore = "writes docs/images/irc.svg"]
async fn irc_picture() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let mut app = TestApp::from_app(120, 30, irc_demo::app());
            app.pilot().settle().await;
            save(&app, "irc");
        })
        .await;
}

#[tokio::test]
#[ignore = "writes docs/images/modal.svg"]
async fn modal_picture() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let mut app = open(screen_stack::app());
            app.pilot().press(KeyCode::Char('m')).await;
            save(&app, "modal");
        })
        .await;
}

#[tokio::test]
#[ignore = "writes docs/images/life.svg"]
async fn life_picture() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let mut app = TestApp::from_app(120, 36, life::app_seeded(0x5EED));
            // Paused before the first tick, the board is seeded and then
            // only moves when stepped: the same picture every time.
            app.pilot().press(KeyCode::Char(' ')).await;
            let seeded = app
                .pilot()
                .settle_until(
                    |app| (0..120).any(|x| app.buffer()[(x, 5)].fg != app.buffer()[(0, 35)].bg),
                    Duration::from_secs(2),
                )
                .await;
            assert!(seeded, "the board stayed empty");
            for _ in 0..90 {
                app.pilot().press(KeyCode::Char('n')).await;
            }
            find(&app, "gen 90");
            save(&app, "life");
        })
        .await;
}
