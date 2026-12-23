### Added

- Plugins can check a deletion before it is made and refuse it with a message (`before_removal`), in the editor, on the
  command line and for AI agents. A check that fails or takes longer than 2 seconds refuses nothing and is named.
