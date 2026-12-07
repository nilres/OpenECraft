# Plan 3.27 and 3.3: Open cache and pages on demand

Roadmap items [3.27](../phase-3-project-file.md#3-27) (open cache) and [3.3](../phase-3-project-file.md#3-3) (pages
loaded on demand), with the cache layer of [2.11](../phase-2-object-model.md#2-11) (results cache). Design:
[ADR 0015](../../adr/0015-json-project-store.md) ("Fast open"), [ADR 0004](../../adr/0004-incremental-analysis.md),
[storage.md](../../architecture/storage.md#speed-of-the-storage-layer) (open cache, results cache, indexes at open,
pages on demand), [speed.md](../../architecture/speed.md). Cited code is `master` at `0a5d56284`, read and not run.
**Assumption** marks what was not verified in code.

The two items are one plan: the cache makes the engineering of every page cheap to open, and pages on demand keep
the drawn content out of the open and out of memory. The cache never holds graphics.

## Goal and done-when

A project opens in under a second at any size, its memory holds the engineering of every page and the drawing of
the pages in use, and a file changed by git, an agent or another editor is never missed.

1. **Fast open.** A 5,000-page project opens from the cache in under 1 s (model and open-time indexes in memory, the
   first page drawn and editable), in the benchmark (3.27).
2. **Never stale.** A file changed by git invalidates its part of the cache; an edit of the same size right after the
   cache was written is found (racily clean); a cache of another program version, or a damaged one, is rebuilt, in
   tests (3.27).
3. **Graphics on demand.** Opening a 5,000-page project and showing one page loads the graphics of that page only,
   shown by the counter of loaded pages in a test (3.3).
4. **Analysis without graphics.** Analysis, checks and reports of every example run with a graphics source that fails
   the test on any load (3.3).
5. **Memory measured.** The benchmark reports the memory of an open project, from files and from the cache, at 1,000
   and 5,000 pages (3.27).

## Current state (`master`)

- **Folder read** `crates/openecraft-core/src/store/layout.rs`: `ProjectFolder::load` → `read` → `read_rows` reads
  `project.json` and every file below `pages/` and `data/` (`walk` lists with `fsys::FileSystem::list`), then every
  library file, and hashes each with SHA-256 (`storage::sha256`) into `Seen`, kept per folder in the process
  (`remember`, `SEEN`) so a save can tell its own changes from another program's. `integrity::read_hashes` reads the
  hashes this app last wrote (`journal/folded.json`, `integrity::HASHES`), and `integrity::changed` names the files
  that differ; only those are checked for merge markers. The `documents/` files named by the JSON are read too.
- **Join** `crates/openecraft-core/src/storage.rs`: `storage::join` parses the index and every file, builds one JSON
  text of the whole project (`serde_json::to_string(&project)`) and parses it again through `archive::convert`
  (migrations of older formats), so every byte is parsed twice. `join_pages` joins a page file with its graphics file
  (`storage/graphics.rs`, `graphics::join_into`) before the page is parsed.
- **Graphics apart since #563** (3.25 PR 2, split layout 4, folder layout 7): `pages/<id>.json` and
  `pages/<id>.graphics.json`; `Graphics` (`storage/graphics.rs`) holds `document`, `shapes`, `dimensions`, `images`,
  `ref_drawings`; `engineering_eq` names every `Page` field, so a new field does not compile until it has a side. The
  test `the_analysis_equals_the_analysis_without_the_graphics_files` (`crates/openecraft-analysis/tests/it/graphics_files.rs`)
  proved netlist, index, issues, wiring and reports equal without the graphics files; the revision marks were left out.
- **Model** `crates/openecraft-model/src/model.rs` (since the crate split, #592): `Project::pages: Vec<Page>`; the five
  graphics fields are plain `pub` fields of `Page`, serialized with `graphics_left_out`, `graphics_without` and
  `document_left_out` (left out of the engineering file through the thread-local `graphics_apart`). About 200 reads
  and writes of them in about 40 files outside tests, the most in `openecraft-design/src/ops.rs`,
  `openecraft-core/src/grips.rs`, `openecraft-canvas/src/editor.rs`, `openecraft-model/src/graphics.rs`,
  `model/ops.rs`, `openecraft-epr/src/epr/convert.rs`, `openecraft-pdf/src/pdf.rs`, `render.rs`, `compare.rs`,
  `revision.rs`, `spatial.rs` and the engine (`engine/object.rs`: `Shape(Shape) => shapes`).
- **IDs:** `Project::normalize` calls `fix_next_id`, which takes the highest ID of `object_ids`; that includes
  `options::item_ids(pg)`, the IDs of shapes, dimensions, images and reference drawings. A page whose graphics are not
  loaded would hide its IDs from the counter.
- **Revision marks:** `revision::pending` (a query of the analysis, `analysis/queries.rs`) compares whole pages with
  the pages of the last released revision (`Snapshot(Arc<Vec<Page>>)`), drawing included.
- **Query inputs** already hold pages as `Arc<Page>` (`analysis/queries.rs`); `Project` does not (2.4 PR E5).
- **Opening in the front ends:** the editor reads a folder on the UI thread (`openecraft-panes/src/io.rs`
  `open_project`, `App::reopen_folder` in `openecraft/src/app.rs`), then `Session::new` / `Session::replace`
  normalise the project and build the analysis on a thread (`Session::open_in_background`), showing a loading screen
  (`Session::opening`) until it is done. The command line reads folders in `cli/src/session.rs`.
- **File system layer** `crates/openecraft-base/src/fsys.rs` (3.30): `FileSystem` with `list` giving size and change
  time per entry (`Entry`, `Stat`), `write_atomic`, `flush`, `hold`; `Native` and `MemoryFs` (a counter as its clock,
  one microsecond per write). No OPFS yet.
- **Ignored already:** `.cache/` is in the folder's `.gitignore` (`IGNORE`) and in `NON_PROJECT_DIRS`, so archives
  and backups leave it out. No code writes it; no results cache (2.11) exists.
- **Dependencies:** `blake3` (core), `serde_json`, `miniz_oxide`, `zstd` (in the lock file through another crate,
  **assumption**: not usable on the web), `memmap2`. No binary serde format.
- **Measured:** the speed benchmark's open (`crates/openecraft-analysis/benches/speed.rs`: `Project::from_json` of
  one JSON text plus `Analysis::build`) takes about 6 s at 1,000 pages on Windows; the storage benchmark opens 5,000
  pages in blocks of 16 (9,062 files, read and parsed on all threads, no analysis) in 4.7 s on Windows, about 0.5 ms
  per file ([storage.md](../../architecture/storage.md#the-line-format-and-kind-blocks-plan-325-pr-6)). Neither
  measures memory.

## Target

```text
Plant A/
  pages/0.17.json              engineering: read at open, or taken from the cache
  pages/0.17.graphics.json     graphics: read when the page is shown, edited or exported
  .cache/                      ignored by git; can always be deleted
    open.bin                   the open cache (3.27)
    results/                   the results cache (2.11), the same file table and header
```

### 1. The file table (3.27, shared with 2.11)

One module, `openecraft_core::store::cache`, knows whether a file is still what the cache was built from:

- **Entry per file:** path in the folder, size, change time (nanoseconds as the listing gives them), BLAKE3 hash, and
  for a graphics file the highest ID of each client in it and whether it is empty.
- **Check on open:** list the folder (`pages/`, `data/`, `library/`, `project.json`, the manifest; `documents/` by
  name), which on Windows and Linux gives size and time without opening a file. A file whose size and time equal its
  entry is unchanged; any other is read and hashed. Equal hash (a checkout that touched it): only its entry changes.
  New hash: the file changed.
- **Racily clean, as in git:** the table records the change time of `open.bin` itself as the file system gave it
  after the write, not the clock. A file whose change time is not older than that time minus the file system's
  resolution is hashed on every open until a later cache is written. The resolution is taken as 2 s when every
  listed time of the folder has a whole second (FAT, some shares), otherwise as the finest step seen, at least 1 ms.
- **BLAKE3 for the tracking too:** `Seen` and `journal/folded.json` switch from SHA-256 to BLAKE3 (storage.md: every
  hash of the project is BLAKE3), so the save's foreign-change check and the integrity check take their hashes from
  the file table and an open from the cache reads no file. A `folded.json` of SHA-256 hashes (named by a new field
  `"hash"`, absent today) counts as no record: every file is checked once, as for a folder without one.

### 2. The cache file (3.27)

`.cache/open.bin`, written through the file system layer with `write_atomic`:

| Part | Content |
| --- | --- |
| Header | Magic `OECOPEN`, cache format version, program version and build ID, `storage::LAYOUT`, `FOLDER_LAYOUT`, codec, the BLAKE3 hash of the body, the length of each part |
| File table | Section 1 |
| Sections | One per source file: the index fields, each page's engineering (`Page` without graphics), each record group or record file, each `data/<area>.json`, each library item; the converted model, not the JSON |
| Indexes | One section per named open-time index, each with its own version (section 4) |

- **Any header mismatch** (format, program version, build ID, layouts, codec, body hash) is a miss: the folder is
  read from its files as today and the cache is written anew. A damaged or truncated cache is a miss, never an error.
- **Sections by file** give the two things the open needs: a changed file replaces only its section (a page, a
  group's records, one area), and the sections are decoded on all threads (`parallel::par_map`).
- **Codec: MessagePack (`rmp-serde`) through the model's serde derives.** The model needs a self-describing format:
  `#[serde(flatten)] extra` on `Project`, `Page`, symbols and others, two `#[serde(untagged)]` enums, and about 900
  `skip_serializing_if` rule out positional formats (`bincode`, `postcard`), which cannot skip fields or call
  `deserialize_any`. Derive-based formats (`rkyv`, `bitcode`) would need a second derive on every model type. The
  cache is written with every value (not `split_form`), so nothing depends on defaults. PR 2 measures JSON in one file
  (no new crate) against MessagePack on the 5,000-page project and takes MessagePack only if it opens at least twice
  as fast ([question 1](#open-questions-for-the-maintainer)); the header's codec field keeps both readable.
- **No graphics in the cache:** a page section holds the engineering; its graphics file has only its file table entry.
- **Not compressed** at first; PR 6 measures a share (`OEC_STORAGE_DIR`), [question 4](#open-questions-for-the-maintainer).

### 3. Open with the cache (3.27)

1. Read the manifest (as today), then `open.bin`; check the header.
2. List the folder and compare it with the file table (section 1).
3. Unchanged files: their sections. Changed, added or removed files: read and parsed alone into their section (a
   page into a `Page`, a group file into its records, an area into its field, the index into page order and the
   small fields) and checked for merge markers (`integrity::check_markers`), as today only for changed files.
   `Loaded::changed` names them as today.
4. A changed file that cannot be applied alone (a file of an older layout, one that needs `archive::convert`, an
   index whose layout changed) makes the open read every file, as today.
5. The model is assembled, the indexes of unchanged inputs are taken and the others rebuilt (first version: all of
   them when any file changed), and `Seen` is filled from the file table, so `save` and `commit` work as after a read.
6. With 3.26: the journal is replayed after this, and `journal/folded.json` is checked through the same file table.

### 4. Open-time indexes (3.27, with 3.14 and 3.15)

The indexes the engine builds on every open are named and kept in the cache: what `Project::normalize` derives
(device IDs, `fix_next_id`, the pins of symbols, part assignments), the symbol table, and later the indexes of
storage.md ("Indexes at open": links back to their source, generated objects, finding states, library keys, the last
change of each object and page from `history/`). PR 5 first measures the open in phases (list, read, parse, convert,
normalise, session indexes, analysis) and caches what is a pure function of the files, largest first.
**Assumption:** `normalize` and the session's indexes are a large share of an open from one JSON text.

### 5. Writing the cache (3.27)

- **Off the UI thread:** serialised from a clone of the project (pages shared once 2.4 PR E5 holds them as `Arc`) on
  a job of `openecraft-jobs`, section by section into the temporary file of `write_atomic`; a newer write cancels an
  older one (`Slots`). A cancelled or failed write leaves the old cache, which the next open checks as usual.
- **When:** after an open that read files (a miss or a partial update), after a save or fold at most once a minute,
  and on close. The table entries of the files a save wrote come from the save itself.
- **Who:** the program that writes the folder (the host of [plan 3.26](3-26-operation-journal.md), decision 5); a
  client that joined it, or a program that opened the folder read-only, reads the cache and never writes it.
- **Never in the project:** not in git (`.gitignore`), archives, backups or `Reorganise`'s output; `Reorganise`
  deletes it.

### 6. Graphics on demand (3.3)

- **In memory:** the five graphics fields move into `PageGraphics` (`document`, `shapes`, `dimensions`, `images`,
  `ref_drawings`), held by `Page` as a private `Drawn`: loaded (`Arc<PageGraphics>`, copied on write) or on disk (the
  page's graphics file, its table entry and a shared `GraphicsSource`). Readers call `pg.graphics()`, which loads on
  first use; writers `pg.graphics_mut()`; `pg.graphics_if_loaded()` and `pg.has_graphics()` answer without loading.
  A reader cannot forget to load: the fields are not reachable otherwise. (Rejected: keeping the fields and leaving
  them empty until loaded; a reader or a save that forgot would see or write an empty drawing.)
- **Same file forms:** `Page`'s serde form is unchanged (`.oec`, the exchange form of plugins and the split files are
  byte for byte the same; a test over every example), so serialising a page loads its graphics.
- **Cheap copies and comparisons:** a clone shares `Drawn`; two pages whose graphics are on disk from the same file
  entry are equal without loading. So undo snapshots, the history's base, the query inputs and `engine::diff` never
  load a page they did not change.
- **Opening:** the folder store reads the engineering files only; a page with a graphics file gets `Drawn::OnDisk`.
  `.oec`, `.oecz` and a folder picked in the browser are read whole, as today (`Drawn::Loaded`).
- **Loading:** `GraphicsSource::load(page)` reads and parses the graphics file and the `documents/` files it names
  (embedded documents and pictures, the heaviest part of a drawing, are no longer read at open). A file whose hash
  differs from its entry at open was changed by another program: it is loaded and the page is reported as changed,
  as `Loaded::changed` does. A file that is missing or does not parse leaves the page's drawing marked failed: shown
  with a message on the page, and its graphics file is never written until it loads.
- **Counter:** `GraphicsSource::loaded()` counts loads; the done-when test reads it.
- **Unloading:** graphics that equal their file (loaded and not changed since) of pages not shown are dropped after
  the most recent N pages (an LRU; [question 5](#open-questions-for-the-maintainer)). Undo steps that hold an older
  `Arc` keep theirs.
- **Saving:** a page whose graphics were never loaded or are unchanged writes no graphics file (`Changeset` compares
  `engineering_eq` and the graphics' `Arc` or file entry, never by loading).
- **IDs:** `fix_next_id` takes the highest ID of each graphics file from its table entry; on an open from files
  without a cache it takes the counter kept on the computer ([3.28](../phase-3-project-file.md#3-28)), and without
  either the graphics files are scanned for their highest ID before the project can be edited (the slow path of a
  first open of a clone).
- **Analysis:** never calls `graphics()`; the done-when test runs it with a source that panics on load. Search reads
  no graphics field (free texts are engineering, PR 2 of 3.25). **Assumption:** no check or report reads a graphics
  field; PR 7's reader list confirms it.
- **Revision marks:** `revision::pending` compares the engineering with `engineering_eq` and the graphics by hash:
  the file hash of graphics not loaded or unchanged, the hash of the canonical graphics file of changed ones, against
  the hash of the released page's graphics (computed once per revision and kept). No page is loaded for the marks.
- **Exports and whole-project readers:** PDF, SVG, DXF, print, page pictures (3.19), archives, Save as `.oec` and
  the project comparison (`compare.rs`) run as jobs that load each page's graphics in turn through
  `Page::with_graphics`, which does not keep graphics that were not loaded before, so memory stays bounded. The data
  check after a merge (`changed_note`) loads only the graphics files that changed.
- **Engine:** an operation on a graphics object (`engine/object.rs`) goes through `graphics_mut`, so a command line
  or MCP edit, or a journal replay (3.26), of an unloaded page loads it first.

## Steps (each a pull request: buildable, tested, editor, CLI/MCP and website work as before)

**PR 1 (S). File table and BLAKE3 tracking.** `store::cache::FileTable` (entries, the check against a listing, the
racily clean rule, the resolution from the listing); `Seen` and `journal/folded.json` in BLAKE3 with the `"hash"`
field; `MemoryFs` gets a setting for a coarse clock (2 s steps). Tests: an unchanged folder hashes nothing (reads
counted on `MemoryFs`), a touched file with the same content changes only its entry, a same-size edit within the
resolution of the cache's time is found, a SHA-256 `folded.json` checks every file once, a renamed or removed file is
found.

**PR 2 (M). The cache file.** `.cache/open.bin`: header, file table, sections per file, the codec measured and chosen
(section 2), the build ID; a full hit assembles the model from the sections on all threads, a miss reads the files
and writes the cache; the command line and the editor open through it. Tests: the project from the cache equals the
project from the files for the demo and every example (`assert_eq!` of the model and of `split`), a cache of another
program version, build ID or layout is rebuilt, a truncated cache and one with a flipped bit are rebuilt without an
error, `.cache/` is not in an archive, a backup or `git status`.

**PR 3 (M). Changed files patch the cache.** Section 3 steps 3 and 4: a changed page, record group, area or index
replaces its section; a file that cannot be applied alone falls back to a full read; `Loaded::changed` and the marker
check as today. Tests: a checkout that changes three pages reads three files, a page added and one removed, the page
order changed through the index, a group file changed by a merge, a file of an older layout reads every file, a file
with merge markers is refused as today.

**PR 4 (M). Written in the background.** Section 5: the job, the times, only the writing program, cancellation. The
editor's open of a folder moves to a job too, so the UI thread never reads the folder. Tests: the UI thread never
waits on a slow file system (inline runner against a `MemoryFs` that sleeps), a write cancelled halfway leaves the old
cache valid, a read-only client never writes the cache, a save followed by an open reads no file.

**PR 5 (M). Open-time indexes.** The open measured in phases; `normalize`'s results and the symbol table first, as
named and versioned index sections; the indexes of 3.14 and 3.15 join as they are built. Tests: the indexes from the
cache equal those built from the files for every example; a changed file rebuilds the indexes it feeds.

**PR 6 (S). Benchmark and memory.** `speed.rs` writes the bench project as a folder and times an open from files and
from the cache at 1,000 and 5,000 pages (limits as the other budgets: measured plus half, lowered as work lands); a
counting allocator in the bench reports the bytes of an open project; storage.md gets the results, also on a share.
Done-when 1 and 5 (5,000 pages under 1 s from the cache).

**PR 7 (L, in parts). `PageGraphics` behind accessors.** The reader list (every read and write of the five fields
by crate, which side it is: drawing, editing, export, comparison, IDs) in storage.md; `graphics()`,
`graphics_mut()`, `with_graphics` added while the fields stay; the readers moved crate by crate (one S pull request
each: model and engine, core, design, canvas and editor, formats, CLI and API), with a ratchet file
`graphics_fields.txt` in the conventions tests counting direct field uses per file (as `legacy_writes.txt`); the last
part makes the fields private in `PageGraphics`. Everything stays loaded. Tests: the `.oec` and split files of every
example are byte for byte unchanged, an edit of a shape copies one `Arc`, the ratchet fails a new direct use.

**PR 8 (M). Graphics loaded on demand.** `Drawn::OnDisk`, `GraphicsSource` with its counter, the folder open without
graphics files, load errors, foreign changes at load, the LRU, saves that never write unloaded graphics, the IDs of
section 6. Tests: done-when 3 (5,000 pages, one page shown, `loaded() == 1`), done-when 4 (analysis, checks and
reports of every example with a source that panics), an edit of the engineering of an unloaded page writes no
graphics file, a graphics file changed after the open is reported, a damaged graphics file is never written over, a
new shape never takes the ID of an unloaded one.

**PR 9 (M). Whole-project readers.** Exports, archives, Save as, the project comparison and the data check through
`with_graphics` on jobs; the revision marks by hash. Tests: exporting 5,000 pages keeps at most N graphics loaded,
the revision marks equal the whole-page comparison on the examples with drawing changes and without, an archive of a
folder with unloaded pages equals the archive of the loaded project.

**PR 10 (S). Cache and graphics together.** The file table's graphics entries (highest IDs, empty) feed section 6 on
an open from the cache; the benchmark opens 5,000 pages from the cache, shows one page and reports loaded pages and
memory. Done-when 1 and 3 together.

**PR 11 (S). Browser.** After the OPFS implementation of 3.30: the cache and the graphics source on OPFS in the web
build, through the same file system layer. Tests in the web build: a reopen from OPFS uses the cache, one page loads
one graphics file.

**Conversion.** Neither item changes a project file. `journal/folded.json` gains the `"hash"` field (PR 1); an older
build reads it as before and finds every file changed once. The cache is ignored by every older build.

## Order and parallelism

- **3.27:** PR 1 → PR 2 → PR 3 → PR 4; PR 5 after PR 2; PR 6 after PR 4, again after PR 5 and PR 10.
- **3.3:** PR 7 can start at once, in parallel with PR 1 to 3 (its parts in parallel after the accessors exist);
  PR 8 after PR 7 and PR 1 (it needs the file table, not the cache); PR 9 after PR 8; PR 10 after PR 4 and PR 8;
  PR 11 after 3.30's OPFS.
- **With other items:** 3.26 (operation journal) replays on top of section 3 and checks `folded.json` through the
  file table; 2.11 (results cache, 2.4 PR E6) writes `.cache/results/` with the same header, file table and writer;
  2.4 PR E5 (pages as `Arc`) makes the cache write's clone cheap and is not required; 3.14 and 3.15 put their
  indexes into PR 5's sections; 3.28's computer counter makes the ID scan of section 6 rare.

## Risks

- **A stale cache gives a wrong project, silently.** Header versions and build ID, the body hash, the racily clean
  rule and a full read on anything unexpected; tests and debug builds can compare the cache with the files on every
  open (an environment variable, used by CI's tests); the cache can always be deleted. Left open, as in git: a file
  changed to the same size with its old change time restored (a copy tool that keeps times) is missed until its
  next change.
- **Change times on shares, OneDrive placeholders and antivirus:** a listing that gives no time or a time that moves
  makes files hash on every open: slower, never wrong. PR 6 measures a share.
- **Model change between development builds** with the same program version: the build ID covers it; a build without
  one writes no cache ([question 2](#open-questions-for-the-maintainer)).
- **Memory of the cache write:** a clone of the project and its serialised sections at once; written section by
  section into the file, so only one section is held as bytes.
- **The migration of 3.3 is large** (about 200 sites): the ratchet lets it land in small parts, and the fields go
  private only at the end.
- **A hidden reader of all pages on the UI thread** (a navigator, a thumbnail list, a search) would load every
  graphics file: the counter test, and a debug warning for loads on the UI thread of pages that are not shown.
- **IDs in unloaded graphics:** handled in section 6; a test with a clone without cache and counter.
- **Revision snapshots hold whole pages,** drawing included, in memory (`data/` of the revisions): not on demand in
  this plan ([question 6](#open-questions-for-the-maintainer)).

## Tests per step

PR 1: nothing hashed when unchanged, touched files, racily clean edits, SHA-256 records, renames. PR 2: cache equals
files for every example, version, build ID and layout mismatches, damaged caches, `.cache/` stays out. PR 3: three
pages changed read three files, added and removed pages, page order, merged group files, older layouts, merge
markers. PR 4: slow file system, cancelled write, read-only client, save then open. PR 5: indexes equal, indexes
rebuilt by a change. PR 6: the benchmark with memory. PR 7: byte-identical files, one `Arc` copied per edit, the
ratchet. PR 8: one page loaded of 5,000, analysis with a panicking source, no graphics file written for unloaded
pages, foreign changes, damaged files, IDs. PR 9: bounded exports, revision marks by hash, archives. PR 10: the
benchmark with loaded pages and memory. PR 11: web build. Every PR: `cargo test --workspace`, both clippy lines,
glyph and catalog tests (new messages in all four languages).

## Open questions for the maintainer

1. **Codec of the cache:** a new dependency, `rmp-serde` (MessagePack), if it opens at least twice as fast as one
   JSON file in PR 2's measurement; otherwise JSON in one file, no new crate. Default: as measured.
2. **Build ID:** the program version alone misses model changes between development builds. Default: the version
   plus the git commit and a dirty flag from a build script; a build without them writes no cache.
3. **What "opens in under 1 s" includes:** default: the model, the open-time indexes and the first page drawn and
   editable; the analysis comes from the results cache of 2.11 and is not in the budget of 3.27. Until 2.11 the
   editor shows the page while the analysis is built, instead of the loading screen of `Session::opening`.
4. **Compression of the cache:** default none; revisited if PR 6 finds a share slower than reading the files.
5. **How many pages keep their graphics:** default the 32 most recently shown on desktops and 4 on phones and
   tablets, a setting; or a memory budget instead of a count.
6. **Revision snapshots on demand:** the released pages are a copy of every page with its drawing. Default: left to a
   follow-up item; measured by PR 6's memory numbers.
7. **Memory budget for phones and tablets:** which number at 5,000 pages fails the benchmark. Default: none until PR
   6 has measured, then the measurement plus half, as the other limits.
