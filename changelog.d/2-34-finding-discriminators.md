- **Accepted messages survive renames and moves:** the built-in checks name the objects of their
  messages and tell them apart by what does not change with a name or a place (a connection
  point, a part number, a core), so an accepted message stays accepted after its device is
  renamed or moved. Messages accepted in an earlier version are matched once and get their new
  key in the step before. A project with messages accepted by such a key is saved in file
  format 11, so that a version before this one refuses it instead of showing them as open again.
