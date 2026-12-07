//! DataTable, Tree and ListView with no height take their content's height,
//! as in Textual, instead of collapsing to their min-height.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use textual_rs::testing::TestApp;
use textual_rs::widget::context::AppContext;
use textual_rs::{ColumnDef, DataTable, Label, ListView, Tree, TreeNode, Widget};

struct Screen(fn() -> Box<dyn Widget>);
impl Widget for Screen {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Screen"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        vec![(self.0)(), Box::new(Label::new("below"))]
    }
}

/// The row "below" lands on, under the widget made by `make`.
fn row_below(css: &str, make: fn() -> Box<dyn Widget>) -> u16 {
    let css = format!("Screen {{ layout-direction: vertical; }} {css}");
    let app = TestApp::new_styled(40, 30, &css, move || Box::new(Screen(make)));
    let buf = app.buffer();
    (0..buf.area.height)
        .find(|&y| {
            let row: String = (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect();
            row.starts_with("below")
        })
        .expect("label drawn")
}

#[test]
fn data_table_takes_the_height_of_its_rows() {
    let below = row_below("", || {
        let mut t = DataTable::new(vec![ColumnDef::new("Name").with_width(10)]);
        for i in 0..7 {
            t.add_row(vec![format!("row {i}")]);
        }
        Box::new(t)
    });
    // Border (2), header and its rule (2), seven rows.
    assert_eq!(below, 11);
}

#[test]
fn tree_takes_the_height_of_its_open_nodes() {
    let below = row_below("", || {
        let mut src = TreeNode::with_children(
            "src",
            vec![TreeNode::new("a"), TreeNode::new("b"), TreeNode::new("c")],
        );
        src.expanded = true;
        let root = TreeNode::with_children(
            "root",
            vec![
                src,
                TreeNode::new("d"),
                TreeNode::new("e"),
                TreeNode::new("f"),
            ],
        );
        Box::new(Tree::new(root))
    });
    // Border (2), seven visible nodes.
    assert_eq!(below, 9);
}

#[test]
fn list_view_takes_the_height_of_its_items() {
    let below = row_below("ListView { flex-grow: 0; }", || {
        Box::new(ListView::new(
            ["a", "b", "c", "d", "e", "f"].map(String::from).to_vec(),
        ))
    });
    assert_eq!(below, 6);
}

#[tokio::test]
async fn opening_a_tree_node_makes_room_for_its_children() {
    let css = "Screen { layout-direction: vertical; }";
    let mut app = TestApp::new_styled(40, 30, css, || {
        Box::new(Screen(|| {
            let files = ["a", "b", "c", "d", "e"].map(TreeNode::new).to_vec();
            let src = TreeNode::with_children("src", files);
            Box::new(Tree::new(TreeNode::with_children("root", vec![src])))
        }))
    });
    let below = |app: &TestApp| {
        let buf = app.buffer();
        (0..buf.area.height).find(|&y| {
            let row: String = (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect();
            row.starts_with("below")
        })
    };
    // One node and the border, held up to the Tree's min-height of 5.
    assert_eq!(below(&app), Some(5));
    {
        let mut pilot = app.pilot();
        pilot.press(crossterm::event::KeyCode::Tab).await;
        pilot.press(crossterm::event::KeyCode::Right).await;
        pilot.settle().await;
    }
    // Six nodes and the border.
    assert_eq!(below(&app), Some(8));
}
