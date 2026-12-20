# Plan 4.13: Translation while typing and machine translation of project texts

Roadmap item [4.13](../phase-4-parity/README.md#4-13) (issue #1233). Needs [2.35](../phase-2-object-model.md#2-35)
(translation data, done in #927). Unblocks [F22.6](../phase-4-parity/22-translation.md#f22-6) (the translate dialog
while entering). Cited code is `master` at `66a30c51e`.

## Goal and done-when

1. **Machine-made translations.** A translator fills the lines the missing-word query lists for a target language as
   one undo step. The filled translations are marked as machine-made until a person sets them again, so they can be
   reviewed (PR 1).
2. **Pluggable translator.** A translator is an extension of the `Registry`: a built-in or external plugin provides
   it, and an MCP agent can fill the same lines through the command of PR 1. No network service is hard-wired
   (PR 2).
3. **Suggestions while typing.** A text field of a translatable text offers the entries of the project and system
   dictionaries that match what is typed. Choosing one stores the text and its translations as one undo step (PR 3).

Done when typing a text offers dictionary translations, and machine translation fills the missing words as one
undoable operation, covered by tests.

## Current state (`master`)

- `openecraft-model/src/model/translation.rs`: `Languages { source, targets, dictionary }`, stored whole in
  `data/languages.json`; the dictionary is also a library item (`storage/library.rs`, kind `dictionary`).
- `openecraft-model/src/translation.rs`: `missing_words` (the 2.35 query, with the system dictionary's `system`
  suggestion), `set`, `collect`, `remove_unused`, `take_system`, CSV in and out. The system dictionary (3.11) is
  `install_system` / `with_system`.
- `openecraft-api/src/builtin/languages.rs`: commands `list_project_languages`, `list_dictionary`, `missing_words`,
  `take_system_translations`, `set_project_languages`, `set_translation`, `collect_texts`. Each edit runs in
  `Ctx::edit`, so it is one undo step of typed ops.
- `openecraft-panes/src/app/languages_ui.rs`: the Languages pane, a grid of the dictionary with one editable cell per
  target language.
- Nothing marks a translation as machine-made, no extension point translates, and no text field offers suggestions.

## Design decisions

- **Mark beside the dictionary.** `Languages::machine`: source line to the languages whose translation a machine made.
  The dictionary keeps its type (`String` to `String`), so the library item, the CSV and the merge rules stay as they
  are. The mark is saved in `data/languages.json` and left out when empty, so old files and their hashes do not
  change. Every human write (`translation::set`: the command, the CSV import, the system dictionary) clears the
  mark. Editing the cell in the Languages pane clears it too.
- **Fill only what is missing.** A fill never overwrites a translation a person made. A line that already has a
  translation is skipped and counted.
- **One command for every translator.** `fill_translations` (language, object of source line to translation) is the
  write path. An MCP agent reads `missing_words` and calls it. The registry translator of PR 2 calls the same
  function.
- **Project texts leave the computer only when asked.** A translator that sends the lines to a service runs only on an
  explicit command or click (`machine_translate`, the *Machine translation* button), never in the background or while
  typing (PR 3 suggests from the dictionaries alone). Its endpoint and key belong to the settings of its plugin, never
  to the project file, the undo history, the command's answer or a log. The editor runs it as a job off the window's
  thread, also in the browser (no blocking request, no `SystemTime::now`).

## Pull requests

| PR | Content | Done when | Tests |
| --- | --- | --- | --- |
| 1 | `Languages::machine`; `translation::fill`; `set` and `remove_unused` clear marks; command `fill_translations`; `list_dictionary` gives `machine` per line and takes `machine` to list only lines with a machine-made translation into that language; the Languages pane shows machine-made cells in the warning colour with a tooltip and clears the mark on edit; docs/plugins.md (de, fr, es), changelog | An agent fills the missing words of a language with `fill_translations` as one undo step, the lines are listed as machine-made, and a human `set_translation` clears the mark | Command test: fill, skip of a human translation, marks listed and filtered, mark cleared by `set_translation`, undo takes the fill back as one step (`step_testing`); model test: the mark is left out of the JSON when empty and read back |
| 2 | Translator extension point: `Registry::add_translator` (name, help, `fn(lines, source, target) -> Vec<Option<String>>`), `Plugins::translators`, external protocol `translators` in the manifest and request `translate`, command `machine_translate` (language, optional translator) that runs PR 1's fill; the editor's Languages pane gets a *Machine translation* button per target language when a translator is registered; docs/plugins.md (de, fr, es) | A translator of a plugin fills the missing words of a target language as one undo step, from the editor, the command line and MCP | Registry test with a test translator; external plugin test; command step test with undo |
| 3 | Suggestions while typing: `translation::suggestions(prj, typed, limit)` over the project and system dictionaries (prefix first, then contains); command `suggest_translations`; a popup under the translatable text fields of the editor (function text, descriptions, free text) lists them with their translations, and choosing one sets the text and copies the translations into the project dictionary in one step | Typing a text offers dictionary translations, and choosing one stores them | Unit test of the order and limit; command test; pane state test of choosing a suggestion as one undo step |

## Risks

- **Marks of renamed lines.** A mark is keyed by the source line like the dictionary. `remove_unused` drops the marks
  of removed lines; the maintenance clean-up drops them with their entries.
- **Library item without marks.** The dictionary library item carries no marks, so a dictionary taken from another
  project's library arrives unmarked, as if reviewed. Accepted for PR 1; F22.2 (dictionary upkeep) may carry them.
- **Translator speed (PR 2).** A remote translator can be slow. PR 2 runs it as a job (`openecraft-jobs`) in the
  editor, and the fill stays one step at the end.
