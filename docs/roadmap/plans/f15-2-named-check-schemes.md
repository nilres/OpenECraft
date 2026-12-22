# Plan F15.2: Named check schemes, types of check per message kind, trade filter

Roadmap item [F15.2](../phase-4-parity/15-checks.md#f15-2) (L, needs 2.3, 2.34, 2.36 and 3.4, all done; unblocks
[F27.7](../phase-4-parity/27-harness-cable-prod.md#f27-7)). Issue #1234. Builds on the check schemes of
[plan 2.34](2-34-check-findings.md) and their stable IDs (#1126, #1163). Cited code is `master` at `66a30c51e`.

## Done-when

Two named schemes in one project give different findings for the same run; a message kind set to prevent errors
refuses an edit that violates it and names the page and tag; a trade filter removes the findings of other trades.
Covered by tests.

## What exists today

- **Named schemes as library items** (`openecraft-model/src/model/checks.rs`): `CheckSettings::schemes`, library kind
  `check_scheme` (`storage/library.rs`), each with a stable `id`, `name`, `origin` (`company` or a standard),
  `description`, per check `enabled`, `severity`, `category`, per message code a `Level`. The project uses one by
  `scheme_id`; `list_check_schemes`, `define_check_scheme` (also as a copy), `use_check_scheme`,
  `delete_check_scheme`; a library sync matches a scheme by its ID.
- **A scheme for one run** (`openecraft-api/src/output.rs`, tool `check`): `scheme` takes a scheme file or its JSON and
  applies it to a copy of the project. It does not take a scheme of the project.
- **Commit guard** (2.36, `model/protection.rs`): `protection::refused` is asked at the commit points
  (`Plugins::run_txn`, `Session::commit`, undo and redo in `history.rs`) and refuses a step with a reason.
- **Trades** exist only as the first segment of the item numbers of symbols and function definitions
  (`openecraft-model/src/item_schemes.rs`); a check has no trade.
- **Registered checks**: `Registry` holds `Check { name, title, run, scope, reads, pages }`; `list_checks` lists them
  without their plugin. A message kind is `Issue::code` (`check.<template hash>`), known only once found.

## Design decisions

- **A run names its scheme; the project's choice stays the default.** No second "active" field: a run with another
  scheme runs on a copy with `scheme_id` changed, as the file form does today. The editor's chooser (PR 5) sets the
  scheme of the run, not of the project.
- **Type of check per message kind in the scheme**, beside the level: `CheckScheme::types` (code or check name →
  `none`, `offline`, `online`, `prevent`, `module`). Missing: `offline` (today's behaviour). `none` is the level `Off`
  and folds into it on load, so one field says "not shown". Files of older builds ignore the field and run the kind
  offline, which is the safe side.
- **Prevent errors is a commit guard like protection.** At the commit points, the checks with a kind set to `prevent`
  run on the project after the step (the checks that declare what they read only on what changed, 2.4); a finding of
  a prevent kind the project before did not have refuses the step with a notice naming page, tag and position
  (`refused` form of 2.36, error kind `conflict`). Findings already there do not block other edits.
- **Online** runs the kinds set to it after every edit in the background (the editor's check job), offline only on a
  check run. Module-specific means only the run of that module (panel layout, harness, fluid) asks it.
- **A check names its trade** (`Check::trade`, a key such as `electrical`, `fluid`, `installation`, `process`; empty:
  every trade), registered with the check and sent by external plugins (`external.rs`, backwards compatible). A scheme's
  `trades` lists the trades it keeps; a finding of a check of another trade goes. Empty: all.
- **Purpose of a scheme** (`project`, `verification`, `parts`) is a field of the scheme; the run of a purpose offers
  the schemes of it first. Parts library schemes reuse the same kind in the parts library's master data.

## Pull requests

1. **(S) A run with a named scheme of the project.** The tool `check` (command line, MCP) takes the name or ID of a
   scheme of the project as `scheme`, before a file; the run uses it on a copy, the project keeps its scheme. Docs in
   four languages, changelog. Done when: two named schemes of one project give different findings for the same
   project, and the project still uses its own scheme afterwards (test in `output/tests.rs`).
2. **(M) Type of check per message kind and prevent errors.** `CheckScheme::types`, command `set_message_type`,
   `none` folded into `Off`; the prevent guard at `Plugins::run_txn` and `Session::commit` beside `protection::refused`,
   with the notice (page, tag, position) in all four languages. Done when: a kind set to prevent errors refuses an
   edit that makes such a finding and names the page and tag, while an edit that makes none passes; undo is unchanged
   (the step is never written).
3. **(S) Trades of checks and the trade filter.** `Check::trade` in the registry and the external protocol
   (`docs/plugins.md`), the built-in checks given theirs, `CheckScheme::trades`, `set_check_scheme_trades`. Done when:
   a scheme keeping only `electrical` drops the findings of a fluid check in the same run.
4. **(S) Registered message types, purposes and shipped schemes.** `list_message_types`: every check with its
   plugin, trade and the message kinds found so far; `CheckScheme::purpose`; ready-made schemes (all, electrical only,
   verification of an incoming project, parts) in the company library. Done when: a new project lists the shipped
   schemes and `list_message_types` names the plugin of each check.
5. **(M) Settings pane.** The check settings pane over schemes, types, trades and purposes; the scheme of a run chosen
   in the Messages pane; parts library schemes in the parts manager. Done when: every command of PRs 1–4 has its
   place in the pane (shell tests) and a run from the Messages pane with another scheme leaves the project's scheme.

## Risks

- Prevent errors runs checks inside a commit: on large projects it has to stay within the speed budget of an edit
  (`benches/speed.rs`); only kinds set to `prevent` run, through the queries of 2.4.
- The commit points are shared with 2.36 and the journal (3.26); PR 2 adds one guard call beside the protection one.
