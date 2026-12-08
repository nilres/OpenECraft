- **Report pages, coordination tables and KiCad imports as one undo step each from the command line and MCP:** `set_report_page`, `continue_report_page`, `coordination_table`, `import_kicad_board` and `import_kicad_symbols` are each one named undo step that keeps the ids of what they change, and a call that fails changes nothing
  ([#698](https://github.com/nilres/OpenECraft/issues/698)).
