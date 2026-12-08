- **Library item hashes:** the new command `list_library_items` lists the library items of
  a project (parts, symbols, title blocks, macros and the other kinds) with their kind, key,
  ID and content hash, which changes with every change of an item, a rename included; entries
  with an empty or repeated key are named under `skipped`
  ([#663](https://github.com/nilres/OpenECraft/issues/663)).
