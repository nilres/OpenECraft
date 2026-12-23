# Part: `library/<standard>/part/<prefix>/<rest>.json`

## What it holds

One part of the project's parts list, in the envelope of a library item
([library-item.md](library-item.md)) with the part record as `item`: `number`
(`SIE.3RT2015-1BB41`), type and order number, manufacturer, description, product groups,
price, technical data and the function templates. A split project (`.oecp`) keeps the record
alone in `data/parts/<prefix>/<rest>.json`.

The name is a safe form of the number: `<prefix>` is the text before the first `.` of the
number (`_` without one), in upper case; `<rest>` the text after it, characters a file system
refuses escaped as `%` and two hex digits, and `~` with eight hex digits of a hash when the
number has lower-case letters or is long. Read the number from the file, never from its name.
The order of the parts is `library/<standard>/part.order.json` (`<prefix>/<rest>` per part).

## Rules

- The part number inside the file is the identity; two numbers that differ only in case
  are two parts.
- A device names its part by `number` ([record.md](record.md)); a number no part has is
  reported by the checks.

## Code

`crates/openecraft-core/src/storage/part_file.rs`, `crates/openecraft-parts/src/lib.rs`.

## Commands

- `parts_get`: a part from the parts server
- `assign_part`: give a device a part
- `check_parts`: the checks of the parts
- `check_files`: problems of the files with file and line
