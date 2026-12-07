# Demo workarounds to remove

textual-rs bugs found while rebuilding the demos on 2026-12-07 (deck). Each one is currently hidden by a workaround in crates/textual-rs/examples/demo.rs or demo.tcss. Fix the framework, then delete the workaround named with it and regenerate the README pictures with: cargo test --test screenshots -- --ignored

1. TabbedContent never mounts its panes. compose() calls pane.compose() and mounts the pane's children directly under TabbedContent, so a rule on the pane's own type (InputsPane { padding: 1 2; }) matches nothing and is silently ignored. Textual's TabPane is a real, styleable widget. Workaround to delete: the Pane wrapper struct in demo.rs.

2. A Label or Switch with width: auto inside a Horizontal gets zero width and is not drawn. Only Button implements Widget::content_width. Textual sizes these to their content. Workaround to delete: the ".switch-row Switch" and ".switch-row Label" rules in demo.tcss.

3. DataTable, Tree and ListView with no height collapse in a column instead of taking their content's height. With seven rows of data the DataTable showed one row and the Tree three. Workaround to delete: the DataTable, Tree and ListView height rules in demo.tcss.

4. Markdown collapses the same way (it showed its heading and one line), does not wrap long lines, and prints inline-code backticks literally. Workarounds to delete: "Markdown { flex-grow: 1; }" in demo.tcss, and the ABOUT text in demo.rs, which was cut to short lines with no backticks.

Seen but not worked around:

5. Hard-coded colours that ignore the theme: Switch, RadioButton, the Tree and ListView cursor (#00ffa3), DataTable headers, the Tree scrollbar, Footer key badges. Visible in docs/images/demo-widgets-nord.svg.

6. Select, DataTable and Tree still draw the white mcgugan box. The 0.8.0 changelog says they keep it until ported.

7. TestApp writes OSC 8 hyperlink escapes to the real stdout when a screen has a Markdown link. It shows in test output.

8. walkdir is an unused dependency in crates/textual-rs/Cargo.toml (cargo warns on every build).

Already fixed on deck, uncommitted on main, each with a test. Do not redo these, pull them first:

- Tree drew every label twice (bytes used as a character count in tree_view.rs).
- text-style on a Label was ignored (label.rs).
- A :focus rule with border: none still got the default inner focus border (app.rs).
- Text in a named colour vanished under a modal's dim (render_style.rs).
- README and guide said Ctrl+T cycles themes; the key is F5.
