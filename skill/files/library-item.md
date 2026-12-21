# Library item: `library/<standard>/<kind>/<stem>.json`

## What it holds

One item of the project's library in a small envelope: `id` (a UUID, hidden and permanent),
`name`, `format`, `kind`, `standard`, `key` and the item itself as `item`. The kinds are the
folder names: `part`, `symbol`, `title_block`, `plot_frame`, `macro`, `property`,
`function_definition`, `report_scheme`, `page_template`, `layer`, `dictionary` and more
(`KINDS` in the code). `library/<standard>/<kind>.order.json` is the order of the items of a
kind. The standard is `general` until a project uses standards.

## Rules

- The `key` is the item's name within its kind; the `id` follows the item through a rename.
  Keep the `id` when you change an item; a new item gets a new UUID or none (the engine
  derives one).
- An item's revisions are lines of `history/`, written by the engine when it reads a
  changed file: a file holds no hash, revision or date.
- A file not in the canonical form merges badly in git: run `fmt`.

## Code

`crates/openecraft-core/src/storage/library.rs`.

## Commands

- `library_history`: the items with their hash and revisions
- `sync_library`: take newer items from another folder
- `list_symbols`: the symbols
- `list_macros`: the macros
- `check_files`: problems of the files with file and line
