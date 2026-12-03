//! Python Textual's built-in widgets declare their key bindings with
//! `show=False` (Textual 8: ToggleButton, Switch, Collapsible, Tree, Tabs,
//! ListView, Select, DataTable, RadioSet), so they appear in neither the
//! Footer nor the command palette. Seven Checkboxes must not list seven
//! identical "Toggle" commands.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use textual_rs::command::CommandRegistry;
use textual_rs::widget::checkbox::Checkbox;
use textual_rs::widget::collapsible::Collapsible;
use textual_rs::widget::context::AppContext;
use textual_rs::widget::data_table::{ColumnDef, DataTable};
use textual_rs::widget::list_view::ListView;
use textual_rs::widget::radio::{RadioButton, RadioSet};
use textual_rs::widget::select::Select;
use textual_rs::widget::switch::Switch;
use textual_rs::widget::tabs::Tabs;
use textual_rs::widget::tree::push_screen;
use textual_rs::widget::tree_view::{Tree, TreeNode};
use textual_rs::Widget;

fn builtins() -> Vec<Box<dyn Widget>> {
    vec![
        Box::new(Checkbox::new("Hours", true)),
        Box::new(Checkbox::new("Days", false)),
        Box::new(Switch::new(false)),
        Box::new(Collapsible::new("More", vec![])),
        Box::new(Tree::new(TreeNode::new("root"))),
        Box::new(Tabs::new(vec!["a".into(), "b".into()])),
        Box::new(ListView::new(vec!["x".into()])),
        Box::new(Select::new(vec!["x".into()])),
        Box::new(DataTable::new(vec![ColumnDef::new("c")])),
        Box::new(RadioButton::new("r", false)),
        Box::new(RadioSet::new(vec!["r".into()])),
    ]
}

#[test]
fn builtin_bindings_are_hidden_as_in_textual() {
    for w in builtins() {
        for b in w.key_bindings() {
            assert!(
                !b.show,
                "{}: '{}' is shown",
                w.widget_type_name(),
                b.description
            );
        }
    }
}

struct Menu;
impl Widget for Menu {
    fn render(&self, _: &AppContext, _: Rect, _: &mut Buffer) {}
    fn widget_type_name(&self) -> &'static str {
        "Menu"
    }
    fn compose(&self) -> Vec<Box<dyn Widget>> {
        builtins()
    }
}

#[test]
fn palette_lists_no_builtin_widget_bindings() {
    let mut ctx = AppContext::new();
    push_screen(Box::new(Menu), &mut ctx);
    let names: Vec<String> = CommandRegistry::new()
        .discover_all(&ctx)
        .into_iter()
        .map(|c| c.name)
        .collect();
    assert!(names.is_empty(), "palette lists {names:?}");
}
