- **Checks in a worker of the web page:** in the web editor the project check runs in a
  worker beside the page after a project was opened, after an edit and after a change of
  the language, so the page keeps answering while it runs, and *Cancel* beside
  *Checking the project* in the status bar stops it at once; the results shown stay
  those of the state before until the next change; after pages, devices or wires were
  added or deleted, messages that point at a place are hidden until the project is
  checked again; after *Cancel* the counts of the status bar are marked as those of an
  earlier state, with *Check again* beside them, as are the title of *Messages*, the
  pane itself, whose CSV export waits for the next check, the counts of the backstage
  and of the assistant, and the messages the assistant sends along
  ([#771](https://github.com/nilres/OpenECraft/issues/771)).
- **Accepted messages while checking:** while the project is being checked or after a
  check was cancelled (on every platform), *Check settings* neither offers to remove
  accepted messages that the results of the earlier state lack nor shows them as still
  reported.
- **Check again:** *Project data › Check › Check again* (command `check_again`) checks
  the project as it is now, on every platform.
- **Translated status of the check:** *Checking the project* in the status bar and its
  tooltip are translated into the further languages.
