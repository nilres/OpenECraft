### Changed

- Symbol editor: the list shows the built-in symbols the pages use too (read only, with *Copy into project and edit all N placements*), the number of placements of every symbol, a filter *All* / *Used* / *Unused* and a quick filter of the list (emptied when the pane is left, reset by its button); a built-in symbol leaves the list with its last placement
- Insert center: the symbols a part puts into the project to place it are taken back when the placing ends without placing it, so that looking at parts no longer fills the project with symbols
- Symbol editor: *Copy into project and edit all N placements* on a built-in symbol copies it into the project and draws all its placements with the copy, so that a change shows on them; the copy remembers the built-in symbol it is based on and the Insert center lists it beside that one; the Properties of a placed symbol name its key
- Copies of a symbol get a name of their own (`Heating element (copy) 2`) instead of the name of an earlier copy
- Symbol editor: a name another symbol of the same library has is refused (a warning tells it for 3 seconds, in which it can be changed; then, or when the pane is closed, the name is what it was); a project that already has two symbols of one name in a library is told
