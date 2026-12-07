# Plan 3.13: Content hashes and revisions per library item

Roadmap item [3.13](../phase-3-project-file.md#3-13) (content hashes with revision history and changed date per
library item). Design: [storage.md](../../architecture/storage.md#storage) ("One readable JSON file per item", "Hash
and date together"), the history of [plan 3.26](3-26-operation-journal.md#history) and
[D-S6](../decisions.md#d-s6). Cited code is `master` at `c64dec714` and the branch `feat/stamps` of PR #611 (plan 3.27
PR 1, not merged), read and not run. **Assumption** marks what was not verified in code.

The item file stays as it is: the hash is computed from the item, and the revisions are lines of the folder's
`history/`, so two branches that edit an item in parallel never conflict on them (storage.md, decided 2026-12-03).

## Goal and done-when

Every library item of a project folder has a content hash, a list of revisions and a changed date, and no
synchronisation takes an older copy of an item over a newer one.

1. **Older copy kept out.** Synchronising a project's library from another project folder or library folder that
   holds an older revision of an item leaves the project's item in place and reports it; a newer one is offered,
   in tests on the command line and in the editor (3.13).
2. **Hash and revisions shown.** Every item shows its hash, its changed date and its revisions (date, author,
   hash, previous hash, front end) in the editor's library items pane and through the command line and MCP, in tests
   (3.13).
3. **Nothing changes in the item files.** The files of every example are byte for byte those of today after a save,
   and a folder written by this version opens in the build before it.

"A library sync with an older copy" means, concretely: taking items from another folder of the same layout (another
project folder, or a folder holding `library/<standard>/<kind>/` files, such as a company library on a share or in
git) into the project, through the new command `sync_library` or the editor's Synchronise library dialog. The
by-name imports that exist today (company forms, property libraries) follow the same rule in PR 6. A file copied
into `library/` by hand, or set back by git, is not a sync: it is reported, not undone (question 5).

Not in the done-when: master libraries that follow, pin or send back items (3.8), macro updates (3.9), split
projects (`.oecp`) and the project server, which have no `history/` (section 6).

## Current state (`master`)

- **Item files** `crates/openecraft-core/src/storage/library.rs` (3.4 slices 1 and 2, #544 and #604): the 16 kinds of
  `KINDS` (`part`, `symbol`, `title_block`, `plot_frame`, `macro`, `report_scheme`, `property_scheme`,
  `function_definition`, `property`, `table`, `page_template`, `layer`, `report_form`, `rule_set`,
  `plot_style_table`, `dictionary`) are written as `library/general/<kind>/<stem>.json` (the folder names of the
  code are these singular kind names, not the plural ones of storage.md's tree), the order as
  `library/general/<kind>.order.json`. The file is an `Envelope { format, id, kind, standard, key, name, item }`
  written by `storage::canonical`. `extract` takes the items out of the split files of `storage::split_in`,
  `restore` puts them back before `storage::join`. No hash, revision or date anywhere in it.
- **IDs** `crates/openecraft-model/src/identity.rs` (model types moved there by #592): `Project::library_ids` holds the
  UUIDv7 by kind and key, `library_keys` lists the keys of the 16 kinds, `library_id` falls back to
  `derived_library_id` (SHA-256 of `general/<kind>/<key>`), `sync_library_ids` / `follow_library_ids` keep an ID
  through a rename. A copied file does not take over the ID of its original (`library::restore`).
- **Folder store** `crates/openecraft-core/src/store/layout.rs`: `ProjectFolder::read` reads every
  `library::is_file` file into `items` and hashes it with SHA-256 into `Seen`; `save` and `commit` write the
  library files first (`write_order`, `write_file`), and `write_file` already reads the old content of a file
  before it replaces it (to tell a foreign change). Files no longer written are removed in the loop over `pages`,
  `data`, `documents` and `library`. `FOLDER_LAYOUT` is 10. The store reaches files only through
  `openecraft_base::fsys::FileSystem` (a conventions test), which has `write_atomic` but no append.
- **History on disk: not written yet.** `history/` is only named: the archive and backup take it
  (`archive_with`, `backup_archive`), `unpack` writes it back (`in_folder`), `ATTRIBUTES` has `history/** -text`
  and `*.jsonl -text`, and `IGNORE` leaves it in git. Nothing writes a line into it: the operation journal (3.26)
  and the full history (3.15) are not built, and no `journal/` writer exists. The segment form is decided: one file
  per client, editing session and day, `history/<client>/<date>-<session>.jsonl` ([plan 3.26](3-26-operation-journal.md#history)),
  every line with a version, the sequence number and the session, the command line appending to one segment per
  client, day and branch ([D-S6](../decisions.md#d-s6)); "the op that changes an item records its new and previous
  hash" (plan 3.26).
- **Folder hashes** `crates/openecraft-core/src/store/integrity.rs`: `journal/folded.json` holds the SHA-256 of
  each file as this app last wrote it (`Folded { hashes }`); `changed` names files that differ. On `feat/stamps`
  (#611) `Folded` gains `blake3` beside `hashes`, and `storage::stamps::hash` is the one BLAKE3 hash of a file (hex).
  `blake3` is already a dependency of `openecraft-core` (`storage/part_file.rs` uses it for long part names).
- **What synchronises library items today**, all by name and without any notion of newer:
  - `forms::merge` (`crates/openecraft-core/src/forms.rs`) replaces title blocks and report schemes of the same name
    with those of a `FormLibrary`; called by the command line's `parts_company_forms` (`cli/src/tools/parts.rs`,
    the company's form library of the parts server) and the editor (`openecraft/src/app/files.rs`).
  - `properties::merge_library` (`crates/openecraft-model/src/properties.rs`) merges property definitions, function
    definitions and schemes; `import_property_library` (`cli/src/tools/properties.rs`), the editor's property
    database (`openecraft/src/app/properties_ui.rs`) and subprojects (`openecraft-core/src/subproject.rs`).
  - Parts from the parts server: `portal::check_updates` / `apply_updates` (`crates/openecraft-parts/src/portal.rs`)
    compare the server's revision number (`Part::revision`) and skip local parts changed after it; the server keeps
    its own history per part (`portal::HistoryEntry`).
  - Copying item files between project folders by hand, or git merges, which the folder reads as they are.
- **Front ends:** no pane lists the library items of all kinds; the Insert center (`Pane::Library`,
  `crates/openecraft-panes/src/insert_center.rs`) shows symbols, macros and devices. Built-in commands are tables of
  `crates/openecraft-api/src/builtin/<area>.rs`, read-only ones named `list_…` (`builtin::effect`); tools that need
  files are `Tool`s of `cli/src/tools/<area>.rs`.

## Target

```text
Plant A/
  library/general/symbol/K_NO.json      unchanged: envelope and item, no hash, no date
  history/12/2026-12-07-a1b2.jsonl      revision lines of client 12, editing session a1b2, that day (UTC)
  history/12/2026-12-07-cli-main.jsonl  the command line's runs of client 12 on branch main that day
  journal/folded.json                   gains "seq", the last sequence number written (not in git)
```

### 1. The item hash

- **What is hashed:** the `item` of the envelope only, not `id`, `kind`, `standard`, `key`, `name` or `format`, so
  the same item copied into another project, given another ID or listed under another name has the same hash.
- **Normal form:** the item's JSON with object keys sorted and no blanks, hashed with BLAKE3, written as 64 hex
  digits (`storage::library::item_hash`). It does not depend on the line layout of `storage::canonical`, so a
  change of the layout (3.25) does not change any hash. A change of the model's serde form does; the save after it
  writes the item file anew and records that as a revision, so the chain stays linked (section 2).
- **One hash for file and memory:** `library::items(prj)` gives kind, key, ID and hash of every item, computed from
  the same store form the folder writes (the library kinds through `storage::split_in` and `extract`), so the hash
  shown for an item equals the hash of the `item` of its file. **Assumption:** splitting only the library kinds is
  cheap; PR 1 measures it on the 5,000-page bench project and caches per item in the session if it is not.
- The hex form is that of `storage::stamps::hash` (#611); PR 1 calls `blake3` directly and moves to the shared
  function once #611 has merged. Nothing else of 3.13 needs #611.

### 2. Revision lines in `history/`

3.13 writes the first lines of the folder's history, in the form of [plan 3.26](3-26-operation-journal.md#history),
before the journal exists. One line per save or commit that changed library items:

```json
{"v": 1, "seq": 812, "client": "12", "session": "a1b2", "time": "2026-12-07T14:05:09.120Z", "front_end": "editor", "author": "ann", "command": "save", "library": [{"kind": "symbol", "id": "0193a4c2-…", "key": "K_NO", "hash": "9f2c…", "prev": ["41aa…"]}]}
```

- **Entries:** one per item added (`prev` empty), changed (`prev` the hash of the item the save replaced), renamed
  (the same ID under a new key; the old file's removal and the new file's write are one entry) and removed (`hash`
  null). `prev` is a list: a sync that takes the other side of diverged copies names both (section 4).
- **Where they come from:** `save` and `commit` already read the old file before replacing it (`write_file`) and
  before removing it; for library item files they now return the old and new envelope, and
  `store::history::revisions(old, new)` makes the entries, matched by ID. Order files and record items without a
  file of their own (an empty or repeated key) make no entry. A file another program changed is kept by the save
  (`saved.foreign`) and makes no entry: its own history comes with it (git) or it has none.
- **Segments:** `history/<client>/<date>-<session>.jsonl`, the date in UTC, `client` the working copy's client
  number (`Project::client`, 3.28). The editor's session is a random name per open; the command line and MCP use
  `cli-<branch>` (the branch read from the `.git/HEAD` above the folder, `cli` outside git), so their runs of one day
  and branch share one segment ([D-S6](../decisions.md#d-s6)).
- **Sequence number:** `journal/folded.json` gains `seq`, the last number written; a line takes the next. Plan
  3.26 starts its writer's number from `folded.json`, so it continues this one.
- **Writing:** `FileSystem` has no append yet (3.26 PR 1 adds it): the segment is read, the line added and the
  file written with `write_atomic`, after the item files. A line that cannot be written does not fail the save; it
  is kept in memory for the next save and the session shows a warning. Segments stay small before 3.26 (library
  changes of one session and day).
- **Writer identity:** front end, author and session are set once per process (`store::history::set_writer`), by
  the editor and the command line at start, as `working_copy` is put in place today; tests, the website and the
  servers leave the default (`front_end` "unknown", a random session). Author: the OS login name, overridable in the
  settings ([question 3](#open-questions-for-the-maintainer)).
- **When 3.26 lands:** its PR 4 writes the library entries into its transaction lines and this writer is removed;
  lines written before stay valid history lines (version 1, with `seq` and `session`). The hash chain between
  segments is 3.26 PR 4's: a segment of 3.13 has no head naming the segments it follows, and PR 4 treats such
  segments as the first of their client ([question 1](#open-questions-for-the-maintainer)).
- **Other writers of the folder:** Save as into a new folder (`ProjectFolder::create_at`) copies `history/`
  ([question 4](#open-questions-for-the-maintainer)); `.oecz` archives carry it already; `.oec` has no history.

### 3. Reading the history of an item

- `store::history::library(fs, dir) -> LibraryHistory` reads every segment below `history/` and keeps the library
  entries by ID, in the order of `time`, then `seq`. Read on demand (the pane, the commands, a sync), never at open,
  so opening is not slower; the index joins the open cache's indexes in [plan 3.27](3-27-open-cache.md) PR 5 when
  the history grows with 3.26.
- **Per item:** the current hash (section 1), the revisions, the **changed date** (the time of the latest entry
  whose hash is the current one) and its **chain**: every `hash` and `prev` value of its entries, copied ones
  included.
- **Gaps:** an item whose current hash is not the hash of its latest entry was changed outside the history (a build
  before this one, a merge by git or the merge driver, a hand edit). It is shown as "changed outside the history"
  with the current hash and no date; the next save of it records `prev` = that hash, which links the chain again.
- A line that does not parse, or of a newer `v`, is skipped and counted; `check` reports it (as plan 3.26 does for
  the journal).

### 4. The rule of a sync

For each item of the source (another folder: its items by `restore`, its history by section 3) matched with the
project's by ID, else by kind and key, the cases of storage.md ("Hash and date together"):

| Case | Result |
| --- | --- |
| Same hash | Nothing to do |
| The project's hash is in the source item's chain | The source is newer: offered, taken by default |
| The source's hash is in the project item's chain | The project is newer: kept, reported as "older in the source" |
| Each hash in the other's chain (a revert on one side) | Treated as both changed |
| Neither hash in the other's chain | Both changed: both dates shown, the newer proposed, the user decides |
| An item with no entries on either side | Its date from the last git commit of the file, else the file's time, proposed with a warning; the user decides |
| Only in the source | Offered as new |

- **Never replaced silently:** without a decision (the command line without `take`) only the "source newer" and
  "new" items are taken; the others are listed with their case and both dates.
- **Taking an item:** its source envelope replaces the project's item through the library files (`restore` of the
  kinds touched), so it reaches the model as an open would read it, as one edit (`Session::edit`): one undo step,
  journalled under 3.26. The project keeps its ID for an item matched by key.
- **History of a taken item:** the source's entries of it that the project lacks are copied into the project's
  segment (each wrapped as `{"v": 1, …, "copied": <the source line, with only that item's entry>}`, keeping its
  time and author), then an entry for the take with `prev` = the project's hash (and the source's chain head when
  the user took the source over a diverged copy). So a later sync with the same source finds the right case.
- **The rule is pure:** `store::library_sync::plan(ours, theirs) -> SyncPlan` and `apply`, without files; the
  command line and the editor read the folders and call it.

### 5. Showing it

- **Command line and MCP:** the built-in command `list_library_items` (a new area
  `crates/openecraft-api/src/builtin/library.rs`, plugin `library`, a `CtxSpec` listed in `TYPED`; read-only by its
  name) gives kind, key, ID and hash of every item, from the project alone, so the editor's Plugins tab, the
  website's studio and external hosts have it too. The tools `library_history` (one item's revisions, or every
  item's changed date and number of revisions) and `sync_library` (source folder, `dry_run`, `take`: keys to take
  despite their case) are `Tool`s of `cli/src/tools/library.rs`, since they read folders.
- **Editor:** a pane **Library items** (`ToolPane::LibraryItems`, a command in `openecraft-shell/src/commands.rs`
  with a place in the ribbon next to the other project data panes): a list by kind with key, ID, short hash (the
  full one on hover and copy), changed date and number of revisions; the selected item's revisions below. A project
  not in a folder (`.oec`, the browser before OPFS) shows hashes and "no history". **Synchronise library…** picks a
  folder (`openecraft_ui::io::pick_folder`), shows the plan of section 4 with a choice per item for the cases that
  need one, and applies it. The pane's rows and the dialog's choices are kept in a module without UI code, unit
  tested.
- **Texts:** every new message, column and help text in English, German, French and Spanish
  (`catalog/<area>/required.tsv`), and the further languages where possible; `docs/command-line.md` and its three
  translations list the new tools; `docs/plugins.md` the new command.

### 6. What does not change

- **No layout raised:** the item files, `project.json` and the order files are unchanged; `FOLDER_LAYOUT` stays 10
  and `ARCHIVE_VERSION` 5. A build before this one opens the folder, ignores `history/` and carries it in its
  archives and backups (it already does); its saves make no revision lines, which shows as a gap (section 3).
- `folded.json` gains `seq` (`#[serde(default)]` in `Folded`), outside git; older builds ignore the field and drop
  it when they write the file, after which the number continues from the highest `seq` in the folder's own
  segments.
- **Split projects and the project server** (`.oecp`, `storage::folder`) have no `history/`: their items show
  hashes and no revisions, until question 3 of [plan 3.1](3-1-project-folder-store.md#open-questions-for-the-maintainer)
  is decided.

## Steps (each a pull request: buildable, tested, editor, CLI/MCP and website work as before)

**PR 1 (S). Item hashes.** `library::item_hash` and `library::items` (section 1); the `library` area with
`list_library_items`; `docs/plugins.md`. No file changes. Tests: for every example the hash of each item equals the
hash of the `item` of its written file; the hash does not change with the ID, the key of a map entry, the display
name, key order or blanks, and changes with any field of the content; a repeated save keeps every hash; the command
runs through a `Plugins` in the test (as `host/tests.rs` does).

**PR 2 (M). Revision lines.** `store::history`: the line form, segments, the writer identity, `seq` in
`folded.json`; `save` and `commit` make the entries of added, changed, renamed and removed items (section 2); Save as
into a folder copies `history/`; the editor and the command line set the writer at start. Tests on `MemoryFs`: an
edit of a symbol writes one line with the old and new hash, a rename one entry with the same ID, a delete one with
`hash` null, an unchanged save no line; two sessions write two segments; command line runs of one day and branch
append to one segment; a foreign change makes no line; a line that cannot be written does not fail the save and is
written by the next; the item files of every example are byte for byte unchanged; a folder of this version opens and
saves in the code of the build before (the old `Folded` read with `seq` present).

**PR 3 (M). Revisions shown.** `store::history::library` (section 3) with gaps and skipped lines; the tool
`library_history`; the Library items pane, its command and ribbon place, the rows module; texts in four languages;
`docs/command-line.md` and translations. Done-when 2. Tests: an item edited three times shows three revisions with
their dates and authors, the latest date as changed date; an item changed by an older build shows "changed outside
the history" and the next save links it; a damaged line is skipped and counted; the rows module lists every item of
the demo with its hash; the shell tests find the command's place and the pane's command.

**PR 4 (M). The sync rule and the command.** `store::library_sync` (section 4), the tool `sync_library` with
`dry_run` and `take`, the copied history entries. Done-when 1 on the command line. Tests: one per case of the table;
the main test copies a project folder, edits an item in the copy twice, then syncs the copy from the original (the
older copy): the item stays and is reported, and syncing the original from the copy takes it; a sync then a second
sync with the same source finds nothing to do; an item matched by key keeps the project's ID; diverged copies are
not taken without `take`, and with it the entry names both previous hashes; a taken item is one undo step.

**PR 5 (M). Synchronise in the editor.** The command and dialog of section 5 on top of PR 4, desktop only (the
browser's folders follow 3.30's OPFS). Done-when 1 in the editor. Tests: the dialog's model (no UI code) shows the
cases of a prepared pair of folders, proposes the newer date for diverged items and applies only the chosen ones;
the shell tests.

**PR 6 (S). The existing imports follow the rule.** `forms::merge` and `properties::merge_library` (through the
company forms, the property library import and the editor's calls) skip an incoming item whose hash is in the
project item's chain and report it as older; the rest as today (they have no history of their own). A part update
from the parts server stays on the server's revision numbers ([question 6](#open-questions-for-the-maintainer)).
Tests: importing a form library that holds an older revision of a title block keeps the project's, a newer one is
taken as today, the report names the kept items; the editor and the command line give the same counts.

**Conversion.** No project file and no layout change. `history/` gains segments, `folded.json` gains `seq`. Nothing
is converted on open.

## Order and parallelism

- PR 1 → PR 2 → PR 3; PR 4 after PR 2 (it needs the chains, not the pane); PR 5 after PR 3 and PR 4; PR 6 after PR 4.
  PR 3 and PR 4 can run in parallel.
- **#611 (3.27 PR 1):** not required. PR 1 moves to `storage::stamps::hash` once it has merged; PR 2's `seq` in
  `Folded` and #611's `blake3` touch the same struct and should be merged one after the other.
- **With other items:** 3.26 PR 4 takes over the writer of PR 2 (section 2); 3.15 adds the hash chain of segments,
  the history queries that absorb `library_history`, and its clean-up command keeps library entries
  ([question 2](#open-questions-for-the-maintainer)); 3.27 PR 5 keeps the library history index in the open cache;
  3.8 (master data) builds on PR 4's rule for following, pinning and sending back items; 3.9 updates macros with it;
  3.29 shows the history of an item with git's.

## Risks

- **History lines before the journal:** a second form of writing `history/` until 3.26 PR 4 replaces it. Kept small:
  the line form is 3.26's, and PR 2's writer is one function the journal replaces.
- **Two processes on one segment:** two command line runs of one client, day and branch at the same moment could
  write the segment over each other, since it is rewritten whole. The writer reads the segment back after writing and
  appends its line again if it is missing (three tries); 3.26's append and `.lock` remove the case.
- **A serde change makes revisions:** a model change that writes items differently records a revision of every item
  it touches at the next save. The chain stays right; the noise is one line per save. Such lines carry the command
  that caused them (`convert` for an upgrade of the format).
- **Membership, not order:** the rule checks whether a hash is in the other's chain, as storage.md defines it, not
  the order of the chain; a revert on one side makes both look newer, which the table treats as both changed and
  leaves to the user.
- **History grows in git:** every library edit adds a line; small, and what 3.15 does for every operation anyway.
- **Authors in git:** the history names who changed an item; 3.15's exports without history and clean-up command
  remove names where a project is handed on.

## Tests per step

PR 1: hash equal to the file's item for every example, independent of ID, name, key order and blanks, stable under
a repeated save, the command through `Plugins`. PR 2: one line per edit, rename, delete, none when unchanged,
segments per session and per command line day and branch, foreign changes, failed writes retried, item files
unchanged, older build compatibility. PR 3: revisions and changed date, gaps, damaged lines, the rows of the demo,
shell places. PR 4: every case of the table, the older copy kept (done-when 1), repeated sync, IDs, diverged copies,
one undo step. PR 5: the dialog model, shell places. PR 6: older form library kept, newer taken, same counts in
editor and command line. Every PR: `cargo test --workspace`, both clippy lines, glyph and catalog tests (new texts in
all four languages).

## Open questions for the maintainer

1. **Write `history/` before 3.26:** 3.13 writes library revision lines in 3.26's form now (section 2), or waits for
   3.26 PR 4 and records nothing until then. Default: write now; 3.26 PR 4 takes the writer over and reads these
   lines as segments without a chain head.
2. **Clean-up of the history (3.15):** whether removing old history also removes library entries, which a sync
   needs to tell older from newer. Default: the clean-up keeps library entries (hash, previous hash, time) and may
   blank their authors.
3. **Author of a revision:** default the OS login name, a setting of the editor and an option of the command line
   override it; alternatives: git's `user.name`, or the name of the client (`Clients`).
4. **Save as into a new folder:** default it copies `history/`, as an archive carries it, so the new project keeps
   the chains of its items; alternative: a new project starts without history, as it starts with a new ID.
5. **An older item put in place by hand or by git** (a file copied over a newer one, `git checkout <old> --
   file`): default reported after the open, with the data check of changed files (`Loaded::changed`), as "an older
   revision of the item" with both dates, never undone automatically; the folder watcher of storage.md comes later.
6. **Parts from the parts server:** default they keep the server's revision numbers (`portal::check_updates`), with
   PR 6's rule only as an extra guard (an update whose hash is in the project's chain is not offered); the parts
   server records content hashes in a later item.
7. **Revisions per save or per session:** the folder is saved on every change, so an item edited in twenty steps
   gets twenty revisions. Default: one entry per save, the pane groups them by session and day; alternative: one
   entry per item and session, rewritten in the segment until the session ends.
