# Plan 4.3: Macro projects and automatic macro generation

Roadmap item [4.3](../phase-4-parity/README.md#4-3) (M, needs [4.2](4-2-macro-representations.md), built). Issue
[#1786](https://github.com/nilres/OpenECraft/issues/1786). EPLAN detail in [F12](../phase-4-parity/12-macros.md);
EPLAN's action `generatemacros` needs the project type "Macro project" and writes one macro per macro box and
per page with the page property "Macro: Name" (11008).

Written by Computer C. Cited code is `master` at `15824a2d6`.

**Status.** PR 1 (this one) builds the done-when.

## Done-when

A macro project generates its macros automatically and the generated files equal a reference set in a test.

## Where it stands

- **Macro boxes** (`openecraft-design::macro_boxes`, `MacroBox` in the model) record the items, variant and
  representation type of a window macro placed from the library; `update` and `save_to_library` keep box and library
  in step one box at a time. A box is made only by placing a macro.
- **Macros** (`macros::capture`, `make_macro`) are made of items of a page or a whole page, with the project data they
  use; variants (`upsert_variant`) and further representation types (`set_representation`, 4.2) are added one at a time.
- **Missing:** a project kind that holds macros, a box drawn around items without placing a macro, a page named as
  page macro, and one command that turns all of them into macro files.

## Design

1. **No new model field.** The project is a macro project by the built-in project property `project.macro_project`
   (Bool), a page is a page macro by the page property `page.macro_name` (Text, EPLAN's 11008). Both are rows of the
   property table, so the properties dialog, `set_properties` and the file format take them as they are: no format
   change, no converter.
2. **`define_macro_box`** (drawing plugin, edit): items of a drawing page become a `MacroBox` with name, variant and
   representation type (`multi_line` or `single_line`, default the page's: single-line on an overview page).
3. **`macro_boxes::generate`** (read only): refuses a project that is no macro project; collects every box of a
   drawing page and every page with a macro name, sorts them by macro name, representation type (own type first) and
   variant, and builds the library: the first source of a name is the macro, further ones of its type its variants,
   ones of another type its further representation types (for every variant, as 4.2 has it). A variant or type
   defined twice is refused with the page named. Same project, same library.
4. **Files:** `macro_boxes::macro_files` gives one pretty JSON file per macro (`<name>.json`, characters a file
   name cannot hold as `_`), the single-macro form `MacroLibrary::from_json` reads.
5. **Front ends:** the plugin command `generate_macros` returns the library and its file names (MCP, scripts); the
   command line tool `generate_macro_files` writes the files into a folder; the editor's **Generate macros**
   (Insert › Macros) merges them into the macro library.

## Pull requests

### PR 1: Generate macros (M) — this PR

- The two property rows, `define_macro_box`, `generate`, `macro_files`, `generate_macros`, `generate_macro_files`,
  the editor command; texts in the catalogs; `docs/features/macros.md` and `docs/plugins.md` in four languages.
- Done when: a test builds a macro project (two variants and a single-line type of a window macro from boxes, a
  page macro), runs `generate_macros` through the plugins and compares the files with the reference set of
  `crates/openecraft-api/src/builtin/drawing/generated_macros/` (`OPENECRAFT_WRITE_REFERENCE=1` writes it anew).

## Not in this item

| Work | Where |
| --- | --- |
| Drawing, assigning and releasing macro boxes in the editor, box data (description, version, source) | [F12.4](../phase-4-parity/12-macros.md#f12-4) |
| Panel layout and pre-planning types from a macro project (boxes on mounting layouts, segments) | later PR of 4.3 if asked |
| Variants of page macros, categories and descriptions of generated window macros | F12.4 |
