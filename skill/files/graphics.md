# Graphics of a page: `pages/<id>.graphics.json`

## What it holds

What a page only draws: shapes, images, dimensions and reference drawings, with their
layers. Nothing in it is read by a check, report or connection. A page that never had drawn
content has no graphics file.

## Rules

- The file belongs to the page file of the same ID (`pages/<id>.json`); a graphics file
  without its page is reported by `check_files`.
- Its objects have IDs like every other object: unique in the whole project.
- An image names its embedded file as `file:<name>` ([project.md](project.md)).

## Code

`crates/openecraft-core/src/storage/graphics.rs`, `crates/openecraft-model/src/graphics.rs`.

## Commands

- `add_shape`: draw a shape
- `update_shape`: change a shape
- `move_layer`: move objects to another layer
- `check_files`: problems of the files with file and line
