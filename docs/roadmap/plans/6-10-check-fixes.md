# Plan 6.10: Explanations and proposed fixes for check messages

Roadmap item [6.10](../phase-6-beyond.md#6-10), issue #1259. Cited code is `master` at `e2a341af7`.

## Goal and done-when

Each check message links an explanation and a proposed fix that applies as one undoable operation (roadmap).
"Links an explanation" means: the editor, the command line, MCP and external plugins show or give, with every
message, a text that says what it means and how to fix it. "A proposed fix" means: the message carries a quick fix
(`Issue::fix`), a command of a built-in plugin with a context body, so that running it is one undo step; a message
whose repair is a choice of the engineer (which of two devices keeps a tag) says so in its explanation instead.

## Current state (`master`)

- `Issue::fix` (`crates/openecraft-base/src/issue.rs`): `Fix { text, command, args }`, set by `Issue::fixed_by`.
  The Messages pane offers it in the context menu of a message and runs it as `Step::Fix`, one undo step
  (`openecraft/src/app/check_ui.rs`); the tool `check` gives it (`output::check_run_json`); external plugins send it
  as `fix` of an issue (`external.rs`, `docs/plugins.md`); the web worker carries it (`openecraft-session/src/worker.rs`).
- Quick fixes (`quick_fix` in `crates/openecraft-analysis/src/checks.rs`, PR 4): a function drawn twice becomes a further
  placement (`link_placement`), values at disallowed levels go (`remove_disallowed_values`), lines and definition points
  that belong to nothing are deleted (`delete_items`), an unused property arrangement (`delete_property_scheme`), the
  unused one of two part numbers that differ in case (`delete_project_part`), a page name used twice (`renumber_page`),
  the direction of the first and last interruption point (`set_properties`), missing required accessories
  (`add_accessories`) and old wiring and mounting marks. A message whose repair would lose data of the user, needs a
  choice or is on a released page has none; its explanation ends with the reason (`Check::unfixed`,
  `checks/unfixed.rs`, PR 5). *Fix all of this kind* in the Messages pane (`Step::FixAll`) runs the quick fixes of a kind as
  one step; scripts and AI agents give the `fix` commands the tool `check` answers to the tool `batch`.
- Explanations: PR 1 (#1285) added the extension point, PR 2 a text for every built-in check, PR 3 one for
  each kind of message of the checks with several kinds (`Check::kinds`, `crates/openecraft-analysis/src/checks/kinds.rs`,
  by the English template of the message; `Check::explanation_of` finds the text). A check has a name and a title (`openecraft_core::ext::Check`); a message has a code
  (`Issue::code`: the check and a hash of its English template).
- 69 built-in checks: 59 in `openecraft_analysis::checks::builtin()`, the rest registered by the built-in plugins
  (`lighting`, `lifecycle`, `manufacturing`, `panel_checks`, `sheets`, `simulation`).

## Pull requests

| PR | What | Done when |
| --- | --- | --- |
| 1 (done) | **Explanation extension point.** `Check::explanation` (`Check::explained`, `Registry::explain`), `Plugins::explanation(&Issue)`; external plugins' `explanation` of a check in `describe`; shown with each message (hover) and in the check settings; given by the tools `check` (`explanation` of an issue) and `list_checks`; seven built-in checks explained; the test `every_built_in_check_explains_its_messages` lists the unexplained ones and only lets the list shrink | A message of an explained check shows and returns its explanation in the editor, the tool `check` and from an external plugin, in tests |
| 2 (done) | **Every built-in check explained** (four languages), `UNEXPLAINED` empty and removed | The test requires an explanation, with a "Fix:" sentence, of every built-in check |
| 3 (done) | **Explanations per message kind**: `Check` gains explanations keyed by message template (so by code), the check's explanation is the fallback; the checks with several kinds of messages (`devices`, `wires`, `potentials`, `readability`, …) explain each | Every message code of the built-in checks found on the examples and test projects resolves to an explanation of its own or of its check, in a test |
| 4 (done) | **Proposed fixes, first batch**: quick fixes for messages with one unambiguous repair (open wire ends, orphan definition points, unused property arrangements, interruption point directions, duplicate page names, part numbers that differ in case), each a command with a context body | A test runs every quick fix of the built-in checks through `Plugins`: the message is gone after it, one undo brings it back |
| 5 (done) | **Fix coverage**: every message kind has a fix or a reason in its explanation why it has none; the Messages pane offers "Fix all of this kind" for one code (one undo step) | The coverage test lists no message kind without fix or reason, and fixing all of a kind is one undo step |

Out of scope: fixes in the areas of the other computer (terminal strips, plugs, jumpers, revisions, compound devices);
their checks get explanations only.

## Design

- The explanation is data of the check, not of each issue: a check run stays as small as it is, the web worker
  sends nothing new, and a front end looks the text up by the check and the template of the issue (`Plugins::explanation`). External plugins
  give one text per check (their issues are plain texts, so the kinds do not apply to them).
- Texts are `tr_const!` catalog entries in all four languages, translated where shown.
- A fix stays `Issue::fix`: a command of the plugins, so the editor, the command line and MCP run it the same way and
  undo takes it back as one step.
