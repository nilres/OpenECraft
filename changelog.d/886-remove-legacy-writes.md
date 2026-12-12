- **Report pages that follow the project in the history log:** the pages that report blocks add or remove after a
  change in the editor are now logged as `follow_report_blocks` within the undo step of that change. A change in the
  editor that cannot be made an undo step (a part that holds a value that is no number) is now told instead of being
  left without a word ([#886](https://github.com/nilres/OpenECraft/issues/886)).
