# Plan 3.8: Master data synchronisation between libraries and projects

Roadmap item [3.8](../phase-3-project-file.md#3-8). Design: [storage.md](../../architecture/storage.md#storage)
("Master libraries", "Updating from them is the project's choice"). Builds on the rule of a sync of
[plan 3.13](3-13-library-hashes.md#5-the-rule-of-a-sync) and beside [plan 3.5](3-5-library-watcher.md) (branch
`feat/library-watcher`). Cited code is `master` at `8ff3236a0`.

## Done when

A changed library item reaches a project on request, and a project copy newer than the library is never
overwritten.

## What `master` already has

3.13 PR 4 and PR 5 cover the done-when for every library kind, from any folder of the same layout (a master library
is one): `store::library_sync::plan` classifies each item by hash and history chain, `sync_library` (command line,
MCP, the editor's MCP endpoint) and *Master data › Synchronize library…* take the items newer in the source as one
undo step, and keep an item the project changed later (`older_in_source`), changed on both sides or removed. A
project copy is replaced only when the user names it (`take`, or a tick in the dialog). 3.8 does not rebuild this.

What storage.md still asks of master libraries is the project's choice **per item and per library**: follow the
master (offered, or applied automatically), stay **pinned at its revision**, or be changed in the project and
**sent back** to the master. That is the rest of 3.8.

## Split with 3.5 and 3.9

| Item | Owns |
| --- | --- |
| 3.5 PR 1, PR 3 | The project's own `library/` folder watched; files changed by other programs applied as undo steps |
| 3.5 PR 2 | The master folder of a standard in the project settings, looked at on open and on request; the field-by-field diff of an item in the *Synchronize library* dialog (`library_sync::diff`); nothing taken without Apply |
| 3.8 | The direction rules on top of `library_sync::plan`: pins at the project's revision (never taken or removed, also by `take`), the follow mode per library (offer or apply automatically, read from 3.5 PR 2's setting), and the send-back of project items to the master under the mirror rule (a master copy newer than the project's is never overwritten) |
| 3.9 | Macro updates: a macro taken by a sync updates every placement and lists the pages touched |

3.8 adds no diff and no master-folder setting of its own; PR 2 waits for 3.5 PR 2's setting.

## Decisions

1. **Pins by ID, in `Standards`.** `Standards::revision_pins` (kind → item IDs) sits beside 3.6's `pins` (which pin
   a key to a standard, not to a revision). By ID so a pin follows a rename. Kept in `project.json`; no file format
   raise: the builds before keep the field as an unknown one and do not honour it.
2. **A pin wins over every case.** A row of a pinned item that is not `same` is `pinned`: never taken by default,
   refused by `take`, skipped by `apply` (so no front end can take it). Unpinning is the way back; undo of the pin
   too.
3. **Send back is the mirror rule.** `plan(master, project)`: only `source_newer` and `new` rows are written to the
   master folder, with the project's revisions copied into its `history/` as a sync copies them; `older_in_source`
   (the master is newer) is never overwritten. It writes another folder, so it is no undo step of the project.

## Pull requests

| PR | Content | Tests |
| --- | --- | --- |
| 1 | Pins at the project's revision: `Standards::revision_pins`, `Case::Pinned` and `Case::takeable` in `library_sync` (plan, apply, `take` refused), command `pin_library_revision` of the plugin `library` (`unpin`), `list_library_items` gives the pins, the dialog shows the case and greys its tick; docs (plugins, command line, 4 languages) | Rule rows pinned (newer and removed in the source), apply ignores a chosen pinned row; folders: a master change reaches the project, pinned stays, `take` refused, a newer project copy kept (regression); command line: pin, sync keeps, undo of the pin, sync takes, unpin |
| 2 | Follow mode per library: *offer* (today) or *apply automatically* on open and on request, by 3.5 PR 2's master folder of a standard; pinned and `older_in_source` items never applied | Automatic follow takes `source_newer` only; pinned and newer project copies kept; one undo step |
| 3 | Send back: tool `publish_library` (command line, MCP, editor's host) and a *Send back* action in the dialog; writes items and history lines into the master folder under the mirror rule | Newer project item written with its revisions; master newer kept and reported; a second project then gets it as `source_newer` |

## Risks

- **Older builds ignore pins.** A project opened in 0.1.6 or before syncs a pinned item like any other. Accepted:
  the pin is a choice of the current build, and history shows the take.
- **A pin on a removed item** stays in `revision_pins` until unpinned; it pins nothing (the ID no longer matches).
- **Send back writes outside the project** (PR 3): two projects sending back at once to a share race on the item
  file; the history lines still tell which is newer at the next sync, and 3.26's folder lock closes it later.
