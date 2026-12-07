//! textual-rs demo: the built-in widgets, borders and theme colours.
//!
//! Every widget is drawn with its built-in defaults, which follow Python
//! Textual's. The stylesheet (`demo.tcss`) only arranges them, and builds the
//! border and colour galleries out of plain Labels.
//!
//! Run with: cargo run --example demo
//! Keys:  Tab: next widget   F5: next theme   Ctrl+P: command palette
//!        Ctrl+Q: quit

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use textual_rs::widget::context::AppContext;
use textual_rs::{
    App, Button, ButtonVariant, Checkbox, ColumnDef, DataTable, Footer, Header, Horizontal, Input,
    Label, ListView, Markdown, ProgressBar, RadioSet, Select, Sparkline, Switch, TabbedContent,
    Tree, TreeNode, Vertical, Widget,
};

/// One tab's content. TabbedContent mounts a pane's children, not the pane
/// itself, so each pane hands over a single container for the stylesheet to
/// arrange.
struct Pane(fn() -> Box<dyn Widget>);

impl Widget for Pane {
    fn widget_type_name(&self) -> &'static str {
        "Pane"
    }

    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![(self.0)()]
    }

    fn render(&self, _ctx: &AppContext, _area: Rect, _buf: &mut Buffer) {}
}

fn heading(text: &str) -> Box<dyn Widget> {
    Box::new(Label::new(text).with_class("heading"))
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

// ---- Widgets tab ----

fn widgets_pane() -> Box<dyn Widget> {
    let fields = Vertical::with_children(vec![
        heading("Input"),
        Box::new(Input::new("Type something...")),
        Box::new(Input::new("Email").with_value("ada@example.com")),
        Box::new(Input::new("Password").with_password()),
        heading("Select"),
        Box::new(Select::new(strings(&[
            "Rust",
            "Python",
            "Go",
            "TypeScript",
            "Zig",
        ]))),
    ])
    .with_class("column");

    let toggles = Vertical::with_children(vec![
        heading("Checkbox"),
        Box::new(Checkbox::new("Enable notifications", true)),
        Box::new(Checkbox::new("Send usage statistics", false)),
        heading("Switch"),
        Box::new(
            Horizontal::with_children(vec![
                Box::new(Switch::new(true)),
                Box::new(Label::new("Dark mode")),
            ])
            .with_class("switch-row"),
        ),
        Box::new(
            Horizontal::with_children(vec![
                Box::new(Switch::new(false)),
                Box::new(Label::new("Airplane mode")),
            ])
            .with_class("switch-row"),
        ),
        heading("RadioSet"),
        Box::new(RadioSet::new(strings(&["Small", "Medium", "Large"]))),
    ])
    .with_class("column");

    let buttons = Vertical::with_children(vec![
        heading("Button"),
        Box::new(Button::new("Default")),
        Box::new(Button::new("Primary").with_variant(ButtonVariant::Primary)),
        Box::new(Button::new("Success").with_variant(ButtonVariant::Success)),
        Box::new(Button::new("Warning").with_variant(ButtonVariant::Warning)),
        Box::new(Button::new("Error").with_variant(ButtonVariant::Error)),
    ])
    .with_class("column");

    Box::new(
        Horizontal::with_children(vec![Box::new(fields), Box::new(toggles), Box::new(buttons)])
            .with_class("pane")
            .with_class("thirds"),
    )
}

// ---- Borders tab ----

/// Every border style, each on a Label whose class sets it.
const BORDERS: &[(&str, &str)] = &[
    ("ascii", "b-ascii"),
    ("solid", "b-solid"),
    ("round", "b-round"),
    ("heavy", "b-heavy"),
    ("double", "b-double"),
    ("dashed", "b-dashed"),
    ("tall", "b-tall"),
    ("panel", "b-panel"),
    ("wide", "b-wide"),
    ("hkey", "b-hkey"),
    ("vkey", "b-vkey"),
    ("inner", "b-inner"),
    ("outer", "b-outer"),
    ("thick", "b-thick"),
    ("block", "b-block"),
    ("mcgugan-box", "b-mcgugan"),
];

fn borders_pane() -> Box<dyn Widget> {
    let boxes = BORDERS
        .iter()
        .map(|&(name, class)| {
            Box::new(Label::new(name).with_class("border-box").with_class(class)) as Box<dyn Widget>
        })
        .collect();
    Box::new(Vertical::with_children(boxes).with_class("border-grid"))
}

// ---- Data tab ----

fn data_pane() -> Box<dyn Widget> {
    let mut table = DataTable::new(vec![
        ColumnDef::new("Widget").with_width(14),
        ColumnDef::new("Kind").with_width(12),
        ColumnDef::new("Since").with_width(8),
    ]);
    for row in [
        ["Button", "Control", "0.1"],
        ["Input", "Control", "0.1"],
        ["DataTable", "Data", "0.2"],
        ["Tree", "Data", "0.2"],
        ["Markdown", "Display", "0.3"],
        ["Select", "Control", "0.3"],
        ["Image", "Display", "0.6"],
    ] {
        table.add_row(row.iter().map(|s| s.to_string()).collect());
    }

    let mut src = TreeNode::with_children(
        "src",
        vec![
            TreeNode::new("app.rs"),
            TreeNode::new("lib.rs"),
            TreeNode::with_children(
                "widget",
                vec![
                    TreeNode::new("button.rs"),
                    TreeNode::new("input.rs"),
                    TreeNode::new("tree_view.rs"),
                ],
            ),
        ],
    );
    src.expanded = true;
    src.children[2].expanded = true;
    let root = TreeNode::with_children(
        "textual-rs",
        vec![src, TreeNode::new("Cargo.toml"), TreeNode::new("README.md")],
    );

    let left = Vertical::with_children(vec![
        heading("DataTable"),
        Box::new(table),
        heading("ProgressBar"),
        Box::new(ProgressBar::new(0.65)),
        heading("Sparkline"),
        Box::new(Sparkline::new(vec![
            1.0, 3.0, 7.0, 2.0, 8.0, 4.0, 6.0, 5.0, 9.0, 3.0, 5.0, 7.0, 4.0, 6.0, 8.0, 3.0, 5.0,
            9.0, 2.0, 7.0, 4.0, 6.0, 3.0, 8.0, 5.0, 7.0, 2.0, 9.0, 4.0, 6.0,
        ])),
    ])
    .with_class("column");

    let right = Vertical::with_children(vec![
        heading("Tree"),
        Box::new(Tree::new(root)),
        heading("ListView"),
        Box::new(ListView::new(strings(&[
            "#general",
            "#rust",
            "#tui-dev",
            "#announcements",
            "#help",
        ]))),
    ])
    .with_class("column");

    Box::new(
        Horizontal::with_children(vec![Box::new(left), Box::new(right)])
            .with_class("pane")
            .with_class("halves"),
    )
}

// ---- Colours tab ----

/// The theme's main colours, each with a darker and a lighter shade.
const SWATCHES: &[(&str, [&str; 3])] = &[
    ("$primary", ["sw-primary-d", "sw-primary", "sw-primary-l"]),
    (
        "$secondary",
        ["sw-secondary-d", "sw-secondary", "sw-secondary-l"],
    ),
    ("$accent", ["sw-accent-d", "sw-accent", "sw-accent-l"]),
    ("$success", ["sw-success-d", "sw-success", "sw-success-l"]),
    ("$warning", ["sw-warning-d", "sw-warning", "sw-warning-l"]),
    ("$error", ["sw-error-d", "sw-error", "sw-error-l"]),
    ("$surface", ["sw-surface-d", "sw-surface", "sw-surface-l"]),
    ("$panel", ["sw-panel-d", "sw-panel", "sw-panel-l"]),
];

const ABOUT: &str = "\
# textual-rs

A **Rust** TUI framework that looks like
[Textual](https://textual.textualize.io).

## What you are looking at

- Widgets on their **built-in** styles
- Colours from the theme: *F5* changes it
- Every border style Textual has

```rust
App::new(|| Box::new(MyScreen)).run()
```
";

fn colours_pane() -> Box<dyn Widget> {
    let mut swatches: Vec<Box<dyn Widget>> = Vec::new();
    for (name, [darker, base, lighter]) in SWATCHES {
        swatches.push(Box::new(Label::new("-darken-2").with_class(darker)));
        swatches.push(Box::new(Label::new(*name).with_class(base)));
        swatches.push(Box::new(Label::new("-lighten-2").with_class(lighter)));
    }

    let colours = Vertical::with_children(vec![
        heading("Theme colours"),
        Box::new(Vertical::with_children(swatches).with_class("swatch-grid")),
        heading("text-style"),
        Box::new(
            Horizontal::with_children(vec![
                Box::new(Label::new("bold").with_class("t-bold")),
                Box::new(Label::new("italic").with_class("t-italic")),
                Box::new(Label::new("underline").with_class("t-underline")),
                Box::new(Label::new("strike").with_class("t-strike")),
                Box::new(Label::new("reverse").with_class("t-reverse")),
            ])
            .with_class("text-styles"),
        ),
    ])
    .with_class("column");

    let about = Vertical::with_children(vec![heading("Markdown"), Box::new(Markdown::new(ABOUT))])
        .with_class("column");

    Box::new(
        Horizontal::with_children(vec![Box::new(colours), Box::new(about)])
            .with_class("pane")
            .with_class("halves"),
    )
}

// ---- Top-level screen ----

/// Root screen: Header, the four tabs, Footer.
struct DemoScreen;

impl Widget for DemoScreen {
    fn widget_type_name(&self) -> &'static str {
        "DemoScreen"
    }

    fn compose(&self) -> Vec<Box<dyn Widget>> {
        let tabbed = TabbedContent::new(
            strings(&["Widgets", "Borders", "Data", "Colours"]),
            vec![
                Box::new(Pane(widgets_pane)),
                Box::new(Pane(borders_pane)),
                Box::new(Pane(data_pane)),
                Box::new(Pane(colours_pane)),
            ],
        );

        vec![
            Box::new(Header::new("textual-rs demo").with_subtitle("F5 changes the theme")),
            Box::new(tabbed),
            Box::new(Footer),
        ]
    }

    fn render(&self, _ctx: &AppContext, _area: Rect, _buf: &mut Buffer) {}
}

/// The demo app, as `main` runs it and as the README's pictures are taken.
pub fn app() -> App {
    App::new(|| Box::new(DemoScreen)).with_css(include_str!("demo.tcss"))
}

fn main() -> anyhow::Result<()> {
    app().run()
}
