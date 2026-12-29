- **Project server: a save no longer replaces files it did not change:** when a file of the project could not be read for a
  moment, or another program had changed one the save changed too, the server wrote the whole project again and lost what
  other programs had changed in other files. Now it replaces only the files changed by both, and administrators see their
  names in the *Overview*. A file that cannot be read or written is tried again; if that does not help, the save fails and
  changes nothing. Notes on a save that was stopped earlier are no longer lost.
- **Project server: a save another program held up is finished on its own:** until now it waited for the next save or
  start. Administrators see in the *Overview* that a confirmed save is not in the files yet, that one failed, or that
  another program's version stayed. Notes there have a date, so the same file is told again on another day.
