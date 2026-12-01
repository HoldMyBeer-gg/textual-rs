//! Internal widget-tree traversal and layout helpers.
use super::context::AppContext;
use super::{Widget, WidgetId};
use crate::css::types::{ComputedStyle, PseudoClassSet};

// ---- Helper: DFS traversal ----

fn collect_subtree_dfs(root: WidgetId, ctx: &AppContext) -> Vec<WidgetId> {
    let mut result = Vec::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        result.push(id);
        if let Some(children) = ctx.children.get(id) {
            // push in reverse so we process left-to-right
            for &child in children.iter().rev() {
                stack.push(child);
            }
        }
    }
    result
}

fn collect_focusable_dfs(root: WidgetId, ctx: &AppContext) -> Vec<WidgetId> {
    collect_subtree_dfs(root, ctx)
        .into_iter()
        .filter(|&id| ctx.arena.get(id).map(|w| w.can_focus()).unwrap_or(false))
        .collect()
}

// ---- Public API ----

/// Mount a widget into the arena. Initializes all SecondaryMap entries.
/// Calls on_mount via shared reference (no borrow conflict).
/// Returns the new WidgetId.
pub fn mount_widget(
    widget: Box<dyn Widget>,
    parent: Option<WidgetId>,
    ctx: &mut AppContext,
) -> WidgetId {
    let id = ctx.arena.insert(widget);

    // Initialize SecondaryMap entries
    ctx.children.insert(id, Vec::new());
    ctx.parent.insert(id, parent);
    ctx.computed_styles.insert(id, ComputedStyle::default());
    ctx.inline_styles.insert(id, Vec::new());
    ctx.dirty.insert(id, true);
    ctx.pseudo_classes.insert(id, PseudoClassSet::default());

    // Wire to parent
    if let Some(parent_id) = parent {
        if let Some(siblings) = ctx.children.get_mut(parent_id) {
            siblings.push(id);
        }
    }

    // Call on_mount (takes &self, no borrow conflict)
    ctx.arena[id].on_mount(id);
    let shared: &AppContext = ctx;
    shared.arena[id].on_mounted(id, shared);

    id
}

/// Unmount a widget and all its descendants recursively. Removes from arena and all SecondaryMaps.
pub fn unmount_widget(id: WidgetId, ctx: &mut AppContext) {
    if !ctx.arena.contains_key(id) {
        eprintln!("WidgetId {:?} not found in arena -- unmount is a no-op", id);
        return;
    }

    // Collect all descendants (bottom-up: children before parent)
    let all = collect_subtree_dfs(id, ctx);
    // Reverse for bottom-up removal
    let all_bottom_up: Vec<WidgetId> = all.iter().rev().copied().collect();

    // Remove id from parent's children list
    if let Some(Some(parent_id)) = ctx.parent.get(id).copied() {
        if let Some(siblings) = ctx.children.get_mut(parent_id) {
            siblings.retain(|&c| c != id);
        }
    }

    // Remove all descendants bottom-up
    for did in &all_bottom_up {
        let did = *did;
        // call on_unmount
        if let Some(w) = ctx.arena.get(did) {
            w.on_unmount(did);
        }
        // Cancel any active workers for this widget before removing it
        ctx.cancel_workers(did);
        ctx.arena.remove(did);
        ctx.children.remove(did);
        ctx.parent.remove(did);
        ctx.computed_styles.remove(did);
        ctx.inline_styles.remove(did);
        ctx.dirty.remove(did);
        ctx.pseudo_classes.remove(did);
        ctx.runtime_classes.borrow_mut().remove(did);
        ctx.focus_border_styled.remove(did);
    }

    // Clear focus if focused widget was part of the subtree
    if let Some(focused) = ctx.focused_widget {
        if all_bottom_up.contains(&focused) {
            ctx.focused_widget = None;
        }
    }
}

/// Mount all children returned by widget.compose() under parent_id (one level only).
pub fn compose_children(parent_id: WidgetId, ctx: &mut AppContext) {
    let children = ctx.arena[parent_id].compose();
    for child in children {
        mount_widget(child, Some(parent_id), ctx);
    }
}

/// Recursively compose the entire subtree rooted at `root_id`.
/// Calls compose_children on root, then on each mounted child, depth-first.
pub fn compose_subtree(root_id: WidgetId, ctx: &mut AppContext) {
    compose_children(root_id, ctx);
    // Collect child ids to avoid borrow issues while recursing
    let child_ids: Vec<WidgetId> = ctx.children.get(root_id).cloned().unwrap_or_default();
    for child_id in child_ids {
        compose_subtree(child_id, ctx);
    }
}

/// Recompose a widget: unmount all its children and recompose from scratch.
/// Used when a widget's compose() output changes dynamically (e.g. tab switching).
pub fn recompose_widget(id: WidgetId, ctx: &mut AppContext) {
    // Unmount all existing children
    let children: Vec<WidgetId> = ctx.children.get(id).cloned().unwrap_or_default();
    for child_id in children {
        unmount_widget(child_id, ctx);
    }
    // Recompose
    compose_subtree(id, ctx);
    // Mark the entire subtree dirty so the layout bridge creates new Taffy nodes
    mark_subtree_dirty(id, ctx);
    // Re-focus the first focusable child (e.g. TabBar after tab switch)
    let new_children: Vec<WidgetId> = ctx.children.get(id).cloned().unwrap_or_default();
    for child_id in new_children {
        if ctx.arena.get(child_id).is_some_and(|w| w.can_focus()) {
            ctx.focused_widget = Some(child_id);
            break;
        }
    }
}

/// Mark a widget and all its descendants as dirty.
fn mark_subtree_dirty(id: WidgetId, ctx: &mut AppContext) {
    ctx.dirty.insert(id, true);
    let children: Vec<WidgetId> = ctx.children.get(id).cloned().unwrap_or_default();
    for child_id in children {
        mark_subtree_dirty(child_id, ctx);
    }
}

/// Push a new screen onto the screen stack and compose its entire subtree.
/// Saves the current focus so it can be restored when the screen is popped.
pub fn push_screen(screen: Box<dyn Widget>, ctx: &mut AppContext) -> WidgetId {
    // Save focused widget before switching screens
    ctx.focus_history.push(ctx.focused_widget);

    // Clear Focus pseudo-class from the widget losing focus
    if let Some(old_focused) = ctx.focused_widget {
        if let Some(ps) = ctx.pseudo_classes.get_mut(old_focused) {
            ps.remove(&crate::css::types::PseudoClass::Focus);
        }
    }
    ctx.focused_widget = None;

    let id = mount_widget(screen, None, ctx);
    ctx.screen_stack.push(id);
    compose_subtree(id, ctx);

    // Focus the first focusable widget on the new screen
    advance_focus(ctx);

    // For modal screens: if nothing in the subtree is Tab-focusable, force-focus
    // the modal's first child so its key_bindings and on_event are still reachable.
    // Without this, every key event is silently dropped because the dispatch
    // fallback dispatches to the ModalScreen root, which has no on_event handler.
    if ctx.focused_widget.is_none() {
        let is_modal = ctx.arena.get(id).is_some_and(|s| s.is_modal());
        if is_modal {
            if let Some(&first_child) = ctx.children.get(id).and_then(|c| c.first()) {
                ctx.focused_widget = Some(first_child);
                if let Some(ps) = ctx.pseudo_classes.get_mut(first_child) {
                    ps.insert(crate::css::types::PseudoClass::Focus);
                }
            }
        }
    }

    id
}

/// Pop the top screen from the stack, unmount its subtree, and restore focus
/// to the widget that had focus before the screen was pushed.
pub fn pop_screen(ctx: &mut AppContext) -> Option<WidgetId> {
    if let Some(id) = ctx.screen_stack.pop() {
        unmount_widget(id, ctx);

        // Restore focus from history
        let restored = ctx.focus_history.pop().flatten();
        if let Some(restored_id) = restored {
            if ctx.arena.contains_key(restored_id) {
                ctx.focused_widget = Some(restored_id);
                if let Some(ps) = ctx.pseudo_classes.get_mut(restored_id) {
                    ps.insert(crate::css::types::PseudoClass::Focus);
                }
            } else {
                // Restored widget was removed while modal was open — advance to next available
                advance_focus(ctx);
            }
        } else {
            ctx.focused_widget = None;
        }

        Some(id)
    } else {
        None
    }
}

/// Advance focus to the next focusable widget in depth-first DOM order (wrapping).
pub fn advance_focus(ctx: &mut AppContext) {
    let root = match ctx.screen_stack.last().copied() {
        Some(r) => r,
        None => return,
    };

    let focusable = collect_focusable_dfs(root, ctx);
    if focusable.is_empty() {
        return;
    }

    let current = ctx.focused_widget;
    let next_idx = match current.and_then(|f| focusable.iter().position(|&id| id == f)) {
        Some(idx) => (idx + 1) % focusable.len(),
        None => 0,
    };

    // Remove Focus from old
    if let Some(old) = current {
        if let Some(ps) = ctx.pseudo_classes.get_mut(old) {
            ps.remove(&crate::css::types::PseudoClass::Focus);
        }
    }

    let next_id = focusable[next_idx];
    ctx.focused_widget = Some(next_id);
    if let Some(ps) = ctx.pseudo_classes.get_mut(next_id) {
        ps.insert(crate::css::types::PseudoClass::Focus);
    }
}

/// Advance focus backward (Shift+Tab) — previous focusable widget with wrapping.
pub fn advance_focus_backward(ctx: &mut AppContext) {
    let root = match ctx.screen_stack.last().copied() {
        Some(r) => r,
        None => return,
    };

    let focusable = collect_focusable_dfs(root, ctx);
    if focusable.is_empty() {
        return;
    }

    let current = ctx.focused_widget;
    let prev_idx = match current.and_then(|f| focusable.iter().position(|&id| id == f)) {
        Some(0) => focusable.len() - 1,
        Some(idx) => idx - 1,
        None => focusable.len() - 1,
    };

    // Remove Focus from old
    if let Some(old) = current {
        if let Some(ps) = ctx.pseudo_classes.get_mut(old) {
            ps.remove(&crate::css::types::PseudoClass::Focus);
        }
    }

    let prev_id = focusable[prev_idx];
    ctx.focused_widget = Some(prev_id);
    if let Some(ps) = ctx.pseudo_classes.get_mut(prev_id) {
        ps.insert(crate::css::types::PseudoClass::Focus);
    }
}

/// Mark a widget dirty and propagate the dirty flag up to all ancestors.
pub fn mark_widget_dirty(id: WidgetId, ctx: &mut AppContext) {
    let mut current = Some(id);
    while let Some(cid) = current {
        if let Some(dirty) = ctx.dirty.get_mut(cid) {
            if *dirty {
                // Already dirty — ancestors already dirty, stop bubbling
                break;
            }
            *dirty = true;
        }
        current = ctx.parent.get(cid).and_then(|p| *p);
    }
}

/// Clear dirty flag for an entire subtree starting at root.
pub fn clear_dirty_subtree(root: WidgetId, ctx: &mut AppContext) {
    let all = collect_subtree_dfs(root, ctx);
    for id in all {
        if let Some(dirty) = ctx.dirty.get_mut(id) {
            *dirty = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    struct SimpleWidget {
        focusable: bool,
    }

    impl SimpleWidget {
        fn new(focusable: bool) -> Self {
            SimpleWidget { focusable }
        }
    }

    impl Widget for SimpleWidget {
        fn render(&self, _ctx: &AppContext, _area: Rect, _buf: &mut Buffer) {}
        fn widget_type_name(&self) -> &'static str {
            "SimpleWidget"
        }
        fn can_focus(&self) -> bool {
            self.focusable
        }
        fn compose(&self) -> Vec<Box<dyn Widget>> {
            // Return pre-set children (they've been moved out, so this only works once)
            // For testing compose_children with a static list, we use a separate test widget
            vec![]
        }
    }

    /// Widget that returns 2 children from compose()
    struct ParentWidget;

    impl Widget for ParentWidget {
        fn render(&self, _ctx: &AppContext, _area: Rect, _buf: &mut Buffer) {}
        fn widget_type_name(&self) -> &'static str {
            "ParentWidget"
        }
        fn compose(&self) -> Vec<Box<dyn Widget>> {
            vec![
                Box::new(SimpleWidget::new(false)),
                Box::new(SimpleWidget::new(true)),
            ]
        }
    }

    #[test]
    fn mount_widget_inserts_into_arena() {
        let mut ctx = AppContext::new();
        let widget: Box<dyn Widget> = Box::new(SimpleWidget::new(false));
        let id = mount_widget(widget, None, &mut ctx);

        assert!(ctx.arena.contains_key(id));
        assert_eq!(ctx.arena[id].widget_type_name(), "SimpleWidget");
        assert!(ctx.children.contains_key(id));
        assert_eq!(ctx.parent[id], None);
        assert!(ctx.computed_styles.contains_key(id));
        assert!(ctx.dirty[id]);
    }

    #[test]
    fn mount_widget_wires_parent_child() {
        let mut ctx = AppContext::new();
        let parent_id = mount_widget(Box::new(SimpleWidget::new(false)), None, &mut ctx);
        let child_id = mount_widget(
            Box::new(SimpleWidget::new(false)),
            Some(parent_id),
            &mut ctx,
        );

        assert_eq!(ctx.parent[child_id], Some(parent_id));
        assert!(ctx.children[parent_id].contains(&child_id));
    }

    #[test]
    fn unmount_widget_removes_widget_and_secondarymaps() {
        let mut ctx = AppContext::new();
        let id = mount_widget(Box::new(SimpleWidget::new(false)), None, &mut ctx);
        assert!(ctx.arena.contains_key(id));

        unmount_widget(id, &mut ctx);

        assert!(!ctx.arena.contains_key(id));
        assert!(!ctx.children.contains_key(id));
        assert!(!ctx.parent.contains_key(id));
        assert!(!ctx.computed_styles.contains_key(id));
        assert!(!ctx.dirty.contains_key(id));
    }

    #[test]
    fn unmount_widget_removes_descendants_recursively() {
        let mut ctx = AppContext::new();
        let root_id = mount_widget(Box::new(SimpleWidget::new(false)), None, &mut ctx);
        let child_id = mount_widget(Box::new(SimpleWidget::new(false)), Some(root_id), &mut ctx);
        let grandchild_id =
            mount_widget(Box::new(SimpleWidget::new(false)), Some(child_id), &mut ctx);

        unmount_widget(root_id, &mut ctx);

        assert!(!ctx.arena.contains_key(root_id));
        assert!(!ctx.arena.contains_key(child_id));
        assert!(!ctx.arena.contains_key(grandchild_id));
    }

    #[test]
    fn unmount_clears_focus_if_focused_widget_removed() {
        let mut ctx = AppContext::new();
        let id = mount_widget(Box::new(SimpleWidget::new(true)), None, &mut ctx);
        ctx.focused_widget = Some(id);

        unmount_widget(id, &mut ctx);

        assert!(ctx.focused_widget.is_none());
    }

    #[test]
    fn compose_children_mounts_returned_children() {
        let mut ctx = AppContext::new();
        let parent_id = mount_widget(Box::new(ParentWidget), None, &mut ctx);
        compose_children(parent_id, &mut ctx);

        // ParentWidget.compose() returns 2 children
        assert_eq!(ctx.children[parent_id].len(), 2);
        for &child_id in &ctx.children[parent_id] {
            assert_eq!(ctx.parent[child_id], Some(parent_id));
        }
    }

    #[test]
    fn push_screen_adds_to_stack() {
        let mut ctx = AppContext::new();
        assert!(ctx.screen_stack.is_empty());

        let screen_id = push_screen(Box::new(SimpleWidget::new(false)), &mut ctx);

        assert_eq!(ctx.screen_stack.len(), 1);
        assert_eq!(ctx.screen_stack[0], screen_id);
        assert!(ctx.arena.contains_key(screen_id));
    }

    #[test]
    fn pop_screen_removes_subtree() {
        let mut ctx = AppContext::new();
        let screen_id = push_screen(Box::new(ParentWidget), &mut ctx);

        // Should have screen + its 2 children from compose
        let children_count = ctx.children[screen_id].len();
        assert_eq!(children_count, 2);

        let popped = pop_screen(&mut ctx);
        assert_eq!(popped, Some(screen_id));
        assert!(ctx.screen_stack.is_empty());
        assert!(!ctx.arena.contains_key(screen_id));
    }

    #[test]
    fn advance_focus_cycles_in_dfs_order() {
        let mut ctx = AppContext::new();

        // Create: screen -> [non-focusable, focusable1, focusable2, focusable3]
        struct ScreenWithFocusable;
        impl Widget for ScreenWithFocusable {
            fn render(&self, _ctx: &AppContext, _area: Rect, _buf: &mut Buffer) {}
            fn widget_type_name(&self) -> &'static str {
                "Screen"
            }
            fn compose(&self) -> Vec<Box<dyn Widget>> {
                vec![
                    Box::new(SimpleWidget::new(false)), // non-focusable
                    Box::new(SimpleWidget::new(true)),  // focusable1
                    Box::new(SimpleWidget::new(true)),  // focusable2
                    Box::new(SimpleWidget::new(true)),  // focusable3
                ]
            }
        }

        push_screen(Box::new(ScreenWithFocusable), &mut ctx);
        let screen_id = ctx.screen_stack[0];
        let children = ctx.children[screen_id].clone();

        // children[0] = non-focusable, [1],[2],[3] = focusable
        let f1 = children[1];
        let f2 = children[2];
        let f3 = children[3];

        // push_screen auto-focuses the first focusable widget
        assert_eq!(ctx.focused_widget, Some(f1));

        advance_focus(&mut ctx);
        assert_eq!(ctx.focused_widget, Some(f2));

        advance_focus(&mut ctx);
        assert_eq!(ctx.focused_widget, Some(f3));

        // Wrap around
        advance_focus(&mut ctx);
        assert_eq!(ctx.focused_widget, Some(f1));
    }

    #[test]
    fn advance_focus_backward_wraps_first_to_last() {
        let mut ctx = AppContext::new();

        struct TwoFocusable;
        impl Widget for TwoFocusable {
            fn render(&self, _ctx: &AppContext, _area: Rect, _buf: &mut Buffer) {}
            fn widget_type_name(&self) -> &'static str {
                "Screen"
            }
            fn compose(&self) -> Vec<Box<dyn Widget>> {
                vec![
                    Box::new(SimpleWidget::new(true)),
                    Box::new(SimpleWidget::new(true)),
                ]
            }
        }

        push_screen(Box::new(TwoFocusable), &mut ctx);
        let screen_id = ctx.screen_stack[0];
        let children = ctx.children[screen_id].clone();
        let f1 = children[0];
        let f2 = children[1];

        // push_screen auto-focuses f1
        assert_eq!(ctx.focused_widget, Some(f1));

        // Backward from f1 should wrap to f2
        advance_focus_backward(&mut ctx);
        assert_eq!(ctx.focused_widget, Some(f2));
    }

    #[test]
    fn advance_focus_skips_non_focusable() {
        let mut ctx = AppContext::new();

        struct OneFocusable;
        impl Widget for OneFocusable {
            fn render(&self, _ctx: &AppContext, _area: Rect, _buf: &mut Buffer) {}
            fn widget_type_name(&self) -> &'static str {
                "Screen"
            }
            fn compose(&self) -> Vec<Box<dyn Widget>> {
                vec![
                    Box::new(SimpleWidget::new(false)),
                    Box::new(SimpleWidget::new(false)),
                    Box::new(SimpleWidget::new(true)),
                ]
            }
        }

        push_screen(Box::new(OneFocusable), &mut ctx);
        let screen_id = ctx.screen_stack[0];
        let children = ctx.children[screen_id].clone();
        let focusable = children[2];

        advance_focus(&mut ctx);
        assert_eq!(ctx.focused_widget, Some(focusable));
        // Second advance wraps back to only focusable
        advance_focus(&mut ctx);
        assert_eq!(ctx.focused_widget, Some(focusable));
    }

    #[test]
    fn mark_widget_dirty_bubbles_to_ancestors() {
        let mut ctx = AppContext::new();
        let root_id = mount_widget(Box::new(SimpleWidget::new(false)), None, &mut ctx);
        let child_id = mount_widget(Box::new(SimpleWidget::new(false)), Some(root_id), &mut ctx);
        let leaf_id = mount_widget(Box::new(SimpleWidget::new(false)), Some(child_id), &mut ctx);

        // Clear all dirty flags first
        clear_dirty_subtree(root_id, &mut ctx);
        assert!(!ctx.dirty[root_id]);
        assert!(!ctx.dirty[child_id]);
        assert!(!ctx.dirty[leaf_id]);

        // Mark leaf dirty
        mark_widget_dirty(leaf_id, &mut ctx);
        assert!(ctx.dirty[leaf_id]);
        assert!(ctx.dirty[child_id]);
        assert!(ctx.dirty[root_id]);
    }

    #[test]
    fn clear_dirty_subtree_clears_entire_subtree() {
        let mut ctx = AppContext::new();
        let root_id = mount_widget(Box::new(SimpleWidget::new(false)), None, &mut ctx);
        let child_id = mount_widget(Box::new(SimpleWidget::new(false)), Some(root_id), &mut ctx);

        // All should be dirty after mount
        assert!(ctx.dirty[root_id]);
        assert!(ctx.dirty[child_id]);

        clear_dirty_subtree(root_id, &mut ctx);
        assert!(!ctx.dirty[root_id]);
        assert!(!ctx.dirty[child_id]);
    }

    #[test]
    fn push_screen_auto_focuses_first_focusable() {
        let mut ctx = AppContext::new();

        struct FocusableScreen;
        impl Widget for FocusableScreen {
            fn render(&self, _ctx: &AppContext, _area: Rect, _buf: &mut Buffer) {}
            fn widget_type_name(&self) -> &'static str {
                "Screen"
            }
            fn compose(&self) -> Vec<Box<dyn Widget>> {
                vec![Box::new(SimpleWidget::new(true))]
            }
        }

        push_screen(Box::new(FocusableScreen), &mut ctx);
        let screen_id = ctx.screen_stack[0];
        let focusable = ctx.children[screen_id][0];

        assert_eq!(ctx.focused_widget, Some(focusable));
    }

    #[test]
    fn pop_screen_restores_focus_to_previous_screen() {
        let mut ctx = AppContext::new();

        struct BaseScreen;
        impl Widget for BaseScreen {
            fn render(&self, _ctx: &AppContext, _area: Rect, _buf: &mut Buffer) {}
            fn widget_type_name(&self) -> &'static str {
                "Screen"
            }
            fn compose(&self) -> Vec<Box<dyn Widget>> {
                vec![Box::new(SimpleWidget::new(true))]
            }
        }

        struct ModalScreenWidget;
        impl Widget for ModalScreenWidget {
            fn render(&self, _ctx: &AppContext, _area: Rect, _buf: &mut Buffer) {}
            fn widget_type_name(&self) -> &'static str {
                "Modal"
            }
            fn is_modal(&self) -> bool {
                true
            }
            fn compose(&self) -> Vec<Box<dyn Widget>> {
                vec![Box::new(SimpleWidget::new(true))]
            }
        }

        // Push base screen — focus goes to its focusable child
        push_screen(Box::new(BaseScreen), &mut ctx);
        let base_screen_id = ctx.screen_stack[0];
        let base_focusable = ctx.children[base_screen_id][0];
        assert_eq!(ctx.focused_widget, Some(base_focusable));

        // Push modal — focus moves to modal's child; base focus is saved
        push_screen(Box::new(ModalScreenWidget), &mut ctx);
        let modal_id = ctx.screen_stack[1];
        let modal_focusable = ctx.children[modal_id][0];
        assert_eq!(ctx.focused_widget, Some(modal_focusable));
        assert_ne!(ctx.focused_widget, Some(base_focusable));

        // Pop modal — focus restored to exactly the base widget
        pop_screen(&mut ctx);
        assert_eq!(ctx.screen_stack.len(), 1);
        assert_eq!(ctx.focused_widget, Some(base_focusable));
    }

    #[test]
    fn push_screen_saves_focus_history() {
        let mut ctx = AppContext::new();

        struct AnyScreen;
        impl Widget for AnyScreen {
            fn render(&self, _ctx: &AppContext, _area: Rect, _buf: &mut Buffer) {}
            fn widget_type_name(&self) -> &'static str {
                "Screen"
            }
        }

        push_screen(Box::new(AnyScreen), &mut ctx);
        assert_eq!(ctx.focus_history.len(), 1);

        push_screen(Box::new(AnyScreen), &mut ctx);
        assert_eq!(ctx.focus_history.len(), 2);

        pop_screen(&mut ctx);
        assert_eq!(ctx.focus_history.len(), 1);

        pop_screen(&mut ctx);
        assert_eq!(ctx.focus_history.len(), 0);
    }

    #[test]
    fn unmount_widget_clears_runtime_classes() {
        let mut ctx = AppContext::new();
        let id = mount_widget(Box::new(SimpleWidget::new(false)), None, &mut ctx);
        ctx.add_class(id, "busy");
        unmount_widget(id, &mut ctx);
        assert!(!ctx.runtime_classes.borrow().contains_key(id));
    }

    #[tokio::test]
    async fn unmount_cancels_the_widgets_timers() {
        tokio::task::LocalSet::new()
            .run_until(async {
                let mut ctx = AppContext::new();
                let (tx, _rx) = flume::unbounded();
                ctx.worker_tx = Some(tx);
                let id = mount_widget(Box::new(SimpleWidget::new(false)), None, &mut ctx);
                let every = ctx.set_interval(id, std::time::Duration::from_millis(10));
                let once = ctx.set_timer(id, std::time::Duration::from_secs(60));
                tokio::task::yield_now().await;
                assert!(!every.is_finished() && !once.is_finished());
                unmount_widget(id, &mut ctx);
                tokio::task::yield_now().await;
                assert!(every.is_finished(), "interval survived unmount");
                assert!(once.is_finished(), "timer survived unmount");
            })
            .await;
    }
}
