- **Renaming in the forms pane:** fixed typing a new name for a report scheme (the
  field went back to the old name with every key). A title block or scheme is renamed
  once its name field is left, and before the project is saved; a refused name, empty
  or taken, is told then instead of being dropped. Renaming or deleting a title block,
  in the pane or with the commands `rename_title_block` (new) and `delete_title_block`,
  also follows the plot frames, page templates, parked pages and title blocks by page
  type that chose it. Deleting a report scheme gives the report blocks and pages that
  chose it the report's form, and renaming one also follows parked pages.
