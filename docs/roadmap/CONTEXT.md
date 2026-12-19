# Routing for agents: the roadmap

[README.md](README.md) explains the phases, the item numbers and the order. This file says what to read for one item.

## Working on an item

1. Find the item in its phase file (`phase-<n>-….md#<item>`, `phase-4-parity/<area>.md#f<area>-<n>`). Its **Needs**
   decide whether it can start: every item it needs must be done.
2. Open its plan in [plans/](plans/) if one exists (`<phase>-<n>-<topic>.md`). A plan is a series of pull requests;
   read its **State** line first and `git log --oneline -- <plan>` for the PRs already merged. Build only the PRs that
   are still open, and update the State line in the same pull request.
3. Read the [architecture/](../architecture/README.md) topic and the [ADR](../adr/README.md) the item links, then check
   the code: the target design is mostly not built yet.
4. A new decision goes to [decisions.md](decisions.md) (and an ADR when it shapes the platform), not into a plan alone.

Skip the other phases, the other plans and [../archive/](../archive/CONTEXT.md).

## Files that are records, not work

| File | Read it as |
| --- | --- |
| [baseline.md](baseline.md) | What `master` could do on 27 November 2026, when the roadmap started. Frozen: never a description of today's code. |
| [plans/2-3-operations.md](plans/2-3-operations.md) | Done (State 2026-12-12); the rules it set are in `AGENTS.md`, "Undo", and the conventions tests. |
| [plans/3-1-project-folder-store.md](plans/3-1-project-folder-store.md) | Written for a SQLite store that [ADR 0015](../adr/0015-json-project-store.md) replaced by the JSON files; its SQLite parts are history. |
| [../roadmap.md](../roadmap.md) | A pointer that keeps the old path working; read this folder instead. |

Plans stay in [plans/](plans/) when they are done, so that links into them keep working; their State line says so.
