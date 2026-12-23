# Plan 4.7: Plot frames as free drawings with path areas

Roadmap item [4.7](../phase-4-parity/README.md#4-7), issue #1228. Reference row E-14-057. Cited code is `master` at
`66a30c51e`.

## Goal and done-when

A plot frame drawn freely (its `artwork`) declares where its columns and rows are, and everything that names a
position on a page (the special texts of the frame, cross references, path numbers, wire numbers, the column range of
a page, `column_numbering`) reads those path areas, on screen and in the SVG, PDF and DXF exports alike.

Done when: a plot frame drawn freely with a path area fills from the page properties on screen and in exports, in
tests.

Not in this item: the terminal strip, plug, jumper, revision and compound device areas; column and row numbering
over a structure level and the further special texts of the frame ([F14.10](../phase-4-parity/14-reports-forms.md#f14-10));
page type defaults of frames ([F02.5](../phase-4-parity/02-pages.md#f02-5)); path function texts
([F02.13](../phase-4-parity/02-pages.md#f02-13)).

## Current state (`master`)

- `openecraft_model::model::frame::PlotFrame` holds a generated border with `columns` x `rows` even path areas over
  the drawing area (`area()`), and optional authored `artwork` (paper millimetres) that replaces the border and the
  title block.
- `openecraft_model::frame`: `column_index` / `row_index` divide the drawing area evenly; `column_of`,
  `column_at`, `column_range`, `reference_named`, `cross_reference_named` and the column offsets of
  `column_numbering` (`Frames::of`) build on them and on `columns`.
- `openecraft_core::render::draw_plot_frame` draws the strips of a generated frame from `column_width` /
  `row_height`; an authored frame draws its artwork, and its texts fill `{frame.column}` / `{frame.row}` through
  `forms::fill_frame_text` with `column_index` / `row_index` at the text.
- The command `set_frame` (`openecraft-api` `builtin/sheets.rs`) edits a frame through `ctx.edit`, so undo comes from
  the recorded ops; the editor's frame dialog (`openecraft/src/app/pages_ui.rs`) edits the same fields.

## Pull requests

1. **Path areas as data, read everywhere.** `PlotFrame` gains `column_areas` and `row_areas`
   (`[start, size]` in paper mm, empty: the even grid, not written then). `column_count` / `row_count` /
   `column_span` / `row_span` replace the direct reads of `columns` / `rows`; `column_index` / `row_index` take the
   area holding a position, or the nearest. Cross references, path numbers, `column_numbering`, the frame texts
   `{frame.column}` / `{frame.row}` / `{frame.columns}` / `{frame.rows}` and the strips of a generated frame follow.
   `set_frame` takes `column_areas` / `row_areas` (`20:40,60:25`) for the command line and MCP.
   Done when: a frame with artwork and uneven areas fills its texts and references from the areas, a generated frame
   draws its strips over them, and the even grid written as areas names every position the same, in tests.
2. **Editor.** The frame dialog edits the areas (a table of start and size per column and row, with "even" to go
   back to the grid) and shows them over the preview; the plot frame library item shows them.
   Done when: areas set in the dialog undo as one step and are drawn in the preview, in a test of the dialog state.
3. **Check.** A check of the plot frames reports areas that overlap, lie outside the border or leave no area on a
   page with strips; the check is a registry entry of `project_checks`.
   Done when: the check reports each case and none for the built-in frames and the examples, in tests.

## Decisions

- Positions are paper millimetres like the artwork, not relative to the drawing area, so a free drawing and its
  areas are written in one coordinate system.
- A position in a gap between areas or outside all of them takes the nearest area (the first of equally near ones),
  as the even grid clamps to the first and last column; cross references outside the border still show no column.
- The designations still come from `column_labels` / `row_labels` and the column offsets; designations per area
  are F14.10.
