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
4. **PR 3 as built** (`store::library_send`). A new item is sent only when named: a project holds items that are of no
   use to others, and no undo takes them out of the master. The tool lists unless `dry_run` is `false`. An item changed
   on both sides is never written, also when named; taking the master's and changing the item again makes
   it the newer one. The sender holds `journal/library.lock` in the master's folder and plans again under it. The master's save
   journal is not used, since it belongs to the program that has the master open.
5. **What a sync calls newer is not enough for the master**, which is everybody's and has no undo. Unasked an item goes only when
   the steps of the histories, never their times, show that the project's state was made from the one the master has now:
   the master's last revision has that state and none left it; every way back from the project's state leads there and
   past none of the states it was made from (an undone sync, also with an edit after it); every line of the master the project does not know is a
   step forward in the project's history too. A step back in the master is a decision there: `both_changed`. In any other
   case the item goes only when named, with a warning (`uncertain`). The price: an edit undone and made again across
   saves is asked for too. Nothing goes while the history or a folder of the master cannot be read whole. A sync follows
   the same rule for the project's state (`library_sync::standing`), with two differences, since it is an undo step: an
   edit of its own that the project took back is no decision against the source, and an item without revisions is taken as
   before, since the items a project started with have none; a project whose history cannot be read whole is asked for every
   item. An undone sync is not proposed by its date either. Known limits: a third project that synced from this one and
   then sends its own state brings this one's undo line to the master, which then counts as sent, so the next sync replaces the
   state unasked (an undo step). A project that followed the source back to an earlier state and went on is asked although it
   undid nothing. A sync and the removal of its item, both undone before one save, leave no step back: the date may propose the source. After a git merge of the history or a change by hand the last revision may be another
   state: the item is asked for until its next change.
6. **No file of the master is lost on the way.** Every file is written beside its place first; an item goes into the file of
   another only after that one has moved; for a swap the contents before stay in the folder (`*.kept.tmp`) until all are in
   place, are put back on an error and named by the next send after a crash. That send also adds the history lines a
   stopped one left out.
7. **A master of another file format is refused.** Items have no format of their own, so programs that still read an older master would
   take them for what they were in its format. Saving the master with this version raises it, by the choice of its owner.

## Pull requests

| PR | Content | Tests |
| --- | --- | --- |
| 1 | Pins at the project's revision: `Standards::revision_pins`, `Case::Pinned` and `Case::takeable` in `library_sync` (plan, apply, `take` refused), command `pin_library_revision` of the plugin `library` (`unpin`), `list_library_items` gives the pins, the dialog shows the case and greys its tick; docs (plugins, command line, 4 languages) | Rule rows pinned (newer and removed in the source), apply ignores a chosen pinned row; folders: a master change reaches the project, pinned stays, `take` refused, a newer project copy kept (regression); command line: pin, sync keeps, undo of the pin, sync takes, unpin |
| 2 | Follow mode per library: *offer* (today) or *apply automatically* on open and on request, by 3.5 PR 2's master folder of a standard; pinned and `older_in_source` items never applied | Automatic follow takes `source_newer` only; pinned and newer project copies kept; one undo step |
| 3 | Send back: tool `publish_library` (command line, MCP, editor's host) and a *Send back* action in the dialog; writes items and history lines into the master folder under the mirror rule | Newer project item written with its revisions; master newer kept and reported; a second project then gets it as `source_newer` |
| 4 | The strict rule of a send for a sync too: `library_sync::standing` decides both directions, `Row::uncertain` with a warning; a state the project went back to is replaced only by a choice | All small histories of an item in both directions against a model of what was made from what; an undone sync is kept when the source goes on; an edit of its own taken back does not count; the dialog proposes the project |

## Risks

- **Older builds ignore pins.** A project opened in 0.1.6 or before syncs a pinned item like any other. Accepted:
  the pin is a choice of the current build, and history shows the take.
- **A pin on a removed item** stays in `revision_pins` until unpinned; it pins nothing (the ID no longer matches).
- **Send back writes outside the project** (PR 3): two projects sending back at once are kept apart by the lock file. A
  program that has the master open and saves the same item in the moment between the comparison and the write is not.
