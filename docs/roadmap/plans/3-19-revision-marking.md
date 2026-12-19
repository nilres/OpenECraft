# Plan 3.19: Revision marking by style, snapshots of file hashes

Roadmap item [3.19](../phase-3-project-file.md#3-19) (M, needs [2.3](../phase-2-object-model.md#2-3) and
[3.1](../phase-3-project-file.md#3-1), both done). Design: [drawing-output.md#revision-marking](../../architecture/drawing-output.md#revision-marking),
[operations.md#revisions](../../architecture/operations.md#revisions) and the snapshots of
[operations.md](../../architecture/operations.md#operations-and-history); the EPLAN rows are those of
[19 Revisions](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/19-revisions.md).
Issue #1144. Cited code is `master` at `555e23083`.

## Done-when

Changes since a revision are marked by the style rules on screen and in exports, and a snapshot stores only the files
that changed.

## What exists today

- **Revisions** (`openecraft-model/src/model/revision.rs`, `openecraft-core/src/revision.rs`): name, date, author,
  description, state (draft, in review, released), review round, and `pages: Snapshot`, an `Arc<Vec<Page>>` of every
  page with its rows (`properties::pages_with_rows`). `create`, `submit` and `finish_release` take the snapshot again;
  `start_next` adds pages the last release does not hold yet. Releasing also stores a **baseline** of the whole
  project (`compare::add_baseline`, "Revision A").
- **On disk the snapshot is a whole copy.** `data/revisions.json` is one file (`storage.rs`, `Rule::Whole`) with every
  page of every revision; `Page::serialize` inlines the drawing of each page (only the page files of the folder are
  written `graphics_apart`). The release baseline is a second whole copy in `data/baselines/`. A project with ten
  revisions holds its pages about twenty times.
- **Changes since a revision:** `revision::pending` compares the last released revision with the current pages
  (`compare_drawn`), a query of the analysis (`analysis/queries.rs`); a drawing on disk is compared by hash and loaded
  only when it differs (plan [3.27](3-27-open-cache.md), section 6). `Change` has kind, kind of object, id, label,
  `pos` and the changed properties; `overview` lists them. Only against the last released revision.
- **The project comparison of 2.25** (`compare/changes.rs`, PR #1097) builds its page records on `revision::compare`
  and compares devices, strips, cables, parts and settings by ID: there is one differ for pages and one for the rest.
- **Marks:** `render::draw_revision_marks` draws a triangle with the next revision name at `Change::pos` in
  `Ink::Highlight`, at the title block for page changes. It goes through `Draw`, and the SVG, PDF and DXF exports call
  `draw_page` with the analysis, so the triangle is in the exports already; `Opts::hide_revision_marks` and the
  command `revision_marks` switch it off. No colour, line type, cloud, deleted outline or page marker, and no setting.
- **Pieces to reuse:** BLAKE3 file hashes (`storage::stamps`, `journal/folded.json` of 3.17a), `store::layout::read_files`
  (a project from its files by path, as a git commit holds them), `Opts::symbol_inks` / `wire_inks` (colours per object,
  filled by the simulation), the line types of `render::patterned`, the revision cloud of `review::cloud`, and
  `Ink::Ghost`.
- **Readers of `Revision.pages`:** `revision.rs` (`pending` and its `RELEASED` cache by `Arc` pointer, `start_next`),
  `maintenance.rs` (what revisions still use), `page_graphics::keep_drawings_of` (external plugins),
  `storage/merge.rs` (`through::<Vec<Revision>>`), `storage/file_check.rs` (copies that repeat IDs), `collab::copy_of`,
  `archive`, `report_queries` and the `revisions` input of the analysis.

EPLAN marks a change by a marker text stored on the object and a graphic set per kind of change (E-19-033, E-19-048);
it replaces deleted objects with deletion-marker objects (E-19-036) and configures this in project settings
(E-19-046). The reference already records the OpenECraft difference for each: marks are computed from the snapshot and
drawn by a revision style, never stored on objects.

## Design decisions

- **A snapshot is a list of file hashes.** `revisions/<snapshot>.json` maps each path of what it keeps, as the split
  format names them (`project.oecp`, `files/`, with `models/` beside them), to the BLAKE3 hash of the file. The files go
  to `revisions/files/<h2>/<hash>.<ext>` (the extension of the file's name), written only when that hash is not there
  yet: the first snapshot stores every file, each later one only the files that
  changed, once each. The snapshot's own name is the hash of its list, so taking the same state twice costs nothing.
  Left out: `journal/`, `.cache/`, `history/`, `output/`, `backup.oecz`, `revisions/` itself and the revision and
  baseline files. Hashes come from the stamps where a file is unchanged, so a release hashes only what it writes.
- **What a snapshot holds** is what the revision keeps: for a released revision the whole project at release, which
  replaces both the inline pages and the release baseline; for a draft its pages until it is submitted or released.
  Every baseline, released or hand-made, is held by a snapshot too. The records in `data/revisions.json` and
  `data/baselines/` keep their fields and gain `snapshot` instead of the pages or the project; operations.md's
  `revision` record names a snapshot ID the same way. PR 1 gives each revision and baseline its own snapshot (sharing
  the files by hash); PR 2 drops the release baseline record and points the released revision at the whole-project
  snapshot.
- **Reading a snapshot** is `store::layout::read_files` over the stored files: no second loader. In memory
  `Revision.pages` stays as it is in the first PRs (the readers above keep working); a revision's drawings can later
  stay on disk like a page's (`DiskCell`), so `compare_drawn` compares graphics files by hash and loads none that equal
  the release's.
- **Non-folder forms** keep the inline form: a project server project and a `.oecp` split project write
  `Revision.pages` as today, and so does an archive written from memory; the daily backup `.oecz` of a folder carries
  `revisions/` like any other folder file. The browser writes `revisions/` through the 3.30 file system layer, like
  every other file.
- **Changes since a revision: no second differ.** Pages and their items come from `revision::compare_drawn` (it has
  `Change::pos` for the marks); devices, strips, cables, parts and settings from steps 1 to 5 of `compare::changes`,
  run against the project read from the snapshot. The revision to mark against is chosen per output (last released by
  default, drawing-output.md); `pending` becomes `pending_since(prj, revision)`.
- **A revision style** is a library kind, `revision_style`, following #1126: keyed by its name, kept out of the
  index field `revision_marking/styles` like the check schemes, and chosen by the project by its library ID
  (`revision_marking.style`), so a rename keeps the choice; levels come with #1126's shared work (not in
  `standards::HELD` yet). One rule per kind of change (added, changed, deleted, moved, changed page) and, inside it,
  marks per kind of object (symbols, wires, texts, property texts, graphics, page): colour, line type, line weight,
  layer, cloud, revision marker. `moved` is a change kind of its own: a style without a `moved` rule does not mark
  moves. The style also says how deleted objects show (hidden, outline, struck through) and where the page marker
  goes (none, title block, margin). A **built-in default style draws exactly today's triangle** and is never stored,
  so no SVG, PDF or test output changes until a project chooses another style; no choice, or an ID no style has,
  gives the default.
- **Drawn through `Draw` in `render`**, so screen, SVG, PDF, print and DXF stay equal: colours by extending the
  `symbol_inks` / `wire_inks` override to the other kinds of item, line types through `patterned`, clouds through
  `review::cloud` around the item's bounds, deleted items drawn from the snapshot's page in the style's ink. `Change`
  has only `pos`; the clouds need the bounds of an item, taken from the spatial index of the page
  (`spatial::PageIndex` keeps a box per item, kind and index) or computed for removed items from the snapshot's page.

## Pull requests

1. **(M) Snapshots of file hashes.** `revisions/` with the hash lists and the files by hash; `snapshot` on the
   revision and baseline records; release, submit and `start_next` clear the revision's snapshot and the next save or
   commit writes a new one, the store reads it back with `read_files`; an inline `data/revisions.json` and the
   baselines convert on the first save of the next folder layout. Tests:
   a second release stores only the files that changed; a snapshot read back equals the project at release; an old
   folder converts and opens with the same revisions; the merge driver and the file check know the new files.
2. **(S) Changes since any revision.** `pending_since` with the revision chosen, the project-wide changes of
   `compare::changes` against the snapshot's project, the overview and the analysis query keyed by the revision; the
   command `revision_changes` (management plugin) for the command line and MCP; the release baseline record is
   dropped and the released revision points at the whole-project snapshot. Tests: changes since an older revision
   include those since the last; a data-only change of a device is listed; graphics equal to the release's load
   nothing.
3. **(S) Revision styles.** The library kind `revision_style` (`storage/library.rs`), the project's choice by ID, the
   built-in default; a folder layout and archive version of its own (PRs 1 and 3 both raise them: the second to
   merge takes the next numbers). Tests: the default draws today's marks byte for byte in SVG; a style survives save and reload.
4. **(M) Colour, line type and marker by the rules** on screen and in the exports through `render`; a data-only
   change marks the report pages that show it (Decision 4). Tests: a style
   that colours added wires red gives red wires in SVG and DXF and only for added ones; a rule for one kind of object
   leaves the others alone.
5. **(M) Deleted outlines, clouds and page markers.** Tests: a deleted symbol is drawn as an outline where it was and
   is not hit by selection or export as data; a cloud encloses a changed item; a page marker shows on a changed page
   only.
6. **(S) Front ends.** Choosing the revision and the style in the revisions pane and per export, commands in the
   management plugin, the texts in the four languages and the catalogs. Tests through `Plugins`, as the host tests do.

PRs 1 and 2 are independent of 3 to 5; 4 and 5 need 3.

## Risks

- **The first snapshot stores every file**, a copy as big as the project; later ones are small. Today a release
  stores two whole copies, so no project grows.
- **Conversion of old folders** needs a layout bump; an older build refuses a folder of a newer layout instead of reading
  revisions without pages.
- **Readers of `Revision.pages`** (listed above) stay unchanged only while the pages stay in memory; loading them on
  demand is a later PR that touches each of them.
- `revision.rs`, `render.rs` and `compare.rs` are changed by other open work (line types, placements); each PR touches
  them in a few places.
- Item bounds for clouds and outlines of deleted items may need a helper of their own if the spatial index does not
  keep them per item.

## Decisions

The maintainer's answers to the open questions of this plan:

1. **The revision style is a library item**, `revision_style`, as drawing-output.md says.
2. **`revisions/` is committed to git:** it is the project's record of what was released. Files named by hash never
   conflict in a merge.
3. **The snapshot of a release replaces its baseline** (`compare::add_baseline`), and hand-made baselines move onto
   snapshots too.
4. **A data-only change marks the report pages that show it**, as in EPLAN
   ([E-19-021](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/19-revisions.md)).
5. **Moved objects are marked** as a change kind of their own, `moved`.
6. **`documents/` and `models/` are copied into a snapshot by hash:** the project stays self-contained.
7. **Clean-up:** the history clean-up of 3.15 removes the files that no snapshot names; the PRs of this plan remove none.
