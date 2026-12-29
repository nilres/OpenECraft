- **Commands leave a symbol off the grid where it is:** on the command line and the MCP server, `update_symbol` moved a
  symbol to the 4 mm grid even when only its tag or text was changed, on pages without a grid size of their own. It and
  `update_text` now leave a coordinate alone that is not given (#2535).
