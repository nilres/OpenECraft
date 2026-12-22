# Plan 6.8: MCP dry run that previews operations as a diff

Roadmap item [6.8](../phase-6-beyond.md#6-8) (S, needs [2.3](../phase-2-object-model.md#2-3), done). Unblocks
[6.11](../phase-6-beyond.md#6-11), the assistant in the editor that previews a diff before approval. Issue #1238.
Cited code is `master` at `66a30c51e`.

## Done-when

A dry run returns the diff of a batch and changes nothing in the project, shown by a test.

## What exists today

- **`batch`** (`openecraft_api::output::BATCH`, `Plugins::run_batch`): the commands of the plugins as one undo step,
  offered by the command line, the MCP server and the editor's assistant (`ProjectHost`). It has no dry run.
- **`run_script --dry_run`** (`cli/src/tools/management.rs`): the steps run on each project in a session that writes
  nothing; the answer has the answers of the steps but no account of what changed.
- **`compare::changes::changes`** (2.25): the changes of every object between two projects (added, removed, changed,
  moved; property, old and new value), as JSON in `compare_projects` (`builtin::management::changes_json`).
- **Approvals** of the assistant (`approval_names`, `project_effect`): a batch asks for the commands in it that change
  the project.

## Design decisions

- **The preview runs the real batch on a copy**, with a history of its own (`output::preview_batch`): the same
  commands, fixups and ids as the run that follows, no second code path that could drift. The project and the
  session's history are only read.
- **The diff is the one of `compare_projects`** (`output::changes_json`), so agents read one format for both.
- **A batch with `dry_run` reads**: the assistant asks no approval for it (`approval_names` empty), so 6.11 shows the
  preview first and asks only for the real batch.

## Pull requests

1. **`dry_run` on `batch`, changes in `run_script --dry_run`.** `BATCH` gains `dry_run`; the command line, the MCP
   server and the assistant answer with `changes` and leave the project, its history and its folder as they were; the
   assistant needs no approval for it; each project of `run_script --dry_run` lists its `changes`. Docs (command line,
   plugins, de/fr/es), help texts in four languages, changelog. *Done when:* a test runs a dry batch on a project
   folder and finds the project, the history and the folder files unchanged and every changed object in `changes`,
   equal to the changes of the same batch run for real.
2. **The typed operations of the preview.** The answer adds the ops of the copy's step (`History` of the copy) as
   JSON, and a cap that answers with counts only beyond a number of changes. *Done when:* a test shows the ops of a
   dry batch equal to those the real batch records, and a batch of 10,000 changes answers within the cap.

## Risks

- A preview clones the project twice (the copy and its history's committed state): on the 5,000-page project this
  costs memory once per call; PR 2's cap limits the answer, not the clone.
- Report pages that follow the project (`Session::follow_report_blocks`) are added after a batch on the command line
  but not in the preview; the preview lists the changes of the commands only.
