# Editor shell

- **Editor shell:** every function of the editor is a command of
  `crates/openecraft-shell/src/commands.rs` with a place in the ribbon, the backstage or View › Panes
  (`crates/openecraft-shell/src/ribbon.rs`); a tool is a pane (`ToolPane` in `crates/openecraft-shell/src/dock.rs`)
  shown by a command. The tests of both modules fail for a command without a place
  or a pane without a command. Icons are vector paths in `openecraft_ui::icons`
  (no new glyphs); state colours come from `crates/openecraft-shell/src/style.rs`.
