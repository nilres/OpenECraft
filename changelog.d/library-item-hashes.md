- **Library item hashes:** the new command `list_library_items` lists the library items of
  a project (parts, symbols, title blocks, macros and the other kinds) with their kind, key,
  ID and content hash, which changes with every change of an item, a rename included where the
  item holds its name; an entry that has an empty key, shares its key with another entry, or
  has a key that gives the file name of another entry is named under `skipped`
  ([#663](https://github.com/nilres/OpenECraft/issues/663)).
