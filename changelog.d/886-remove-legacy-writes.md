- **Undo of report pages that follow the project:** the pages that report blocks add or remove after a change are
  logged as `follow_report_blocks` and joined to the undo step of that change. A change in the editor that cannot be
  made an undo step (a part that holds a value that is no number) is now told instead of being left without a word
  ([#886](https://github.com/nilres/OpenECraft/issues/886)).
