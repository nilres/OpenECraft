- **Machine translation of project texts:** `fill_translations` takes the translations
  of a machine (an MCP agent or a translation service) for the lines without a
  translation into the project dictionary in one undo step. A translation a person made
  stays. The filled ones are marked as machine-made until a person sets them, shown in
  the warning colour in the Languages pane and listed by `list_dictionary` with
  `machine`.
