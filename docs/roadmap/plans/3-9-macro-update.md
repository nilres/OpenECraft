# Plan 3.9: Macro update in every project that uses the macro

Roadmap item [3.9](../phase-3-project-file.md#3-9). Beside [plan 3.8](3-8-master-data-sync.md) (branch
`feat/master-data-sync`), which takes changed library items into a project; [ADR 0017](../../adr/0017-macros-as-component-classes.md)
(roadmap 2.48 / 2.49) later turns placements into live macro instances and is not done here. Cited code is `master` at
`8ff3236a0`.

## Done when

Updating a macro changes every placement in the project and lists the pages touched, covered by a test.

## What `master` already has

- **Placements are recorded.** A window macro placed on a page leaves a `MacroBox` (`model::macro_box`: macro name,
  variant, placeholder values, item ids, fingerprint of the macro's content when placed). Page macros leave none.
- **Update of every changed macro.** `macro_boxes::update(prj, lib)` replaces the items of every box whose macro
  changed in the library (fingerprint differs), in place: the new content at the top left corner of the old area,
  placeholders filled from the box's values. Boxes on released pages are skipped (`locked`). Reached by the tool
  `update_macro_boxes` (command line, MCP, the editor's MCP endpoint) and *Macros › Macro boxes › Update changed
  macros*, one undo step each.
- **Missing:** updating **one** macro (the others stay as they are) and **which pages** were touched; no command of a
  built-in plugin (the tool needs a library file on the machine).

The schematic macro library is the application's (a JSON file), not a library kind of the project, so no
`sync_library` take reaches it. The library kind `macro` of `library_sync` is the **panel layout macro**
(`panel::macros`); its placements are item groups with `source` = macro name, and nothing updates them yet.

## What a placement keeps

| Kept | How |
| --- | --- |
| Place on the page | Top left corner of the old items (insertion points, as `paste` measures) |
| Placeholder values, variant | From the box (`MacroBox::values`, `variant`) |
| Device tags | Each new symbol with a tag takes the tag of the old one of the same symbol at the same place in the box |
| Other placements of the replaced functions (outside the box) | `placements::renumbered` moves them to the new function |
| Auxiliary functions | Stay auxiliary when their main function is outside the box |
| Wires outside the box | Connect by position: they still end on the connection points of the new symbols where those did not move (**assumption**, not covered by a test) |
| Wires inside the box | Taken from the macro (or drawn again, `autoconnect`) |
| Not kept | Texts, function texts and properties edited by hand on items of the box: the macro's content wins. Matching children by stable keys is ADR 0017 point 8 (roadmap 2.49) |

## Decisions

1. **Reuse `macro_boxes::update`.** `update_macro(prj, lib, Some(name))` is the same rule filtered by macro name;
   `update` calls it with `None`. `Updated::pages` lists the names of the pages touched, in page order.
2. **A command of the built-in plugin `drawing`.** `update_macro` takes the macro as JSON (a macro or a library with
   `name`), like `insert_macro`, so the command line, MCP, the editor's Plugins tab and third-party hosts have it. Its
   change is a `Ctx::edit` step (typed ops, one undo step). `update_macro_boxes` (file) gets `name` and `pages` too.
3. **Editor:** a button beside each changed box in *Macros › Macro boxes* updates every placement of that macro; the
   message of both buttons lists the pages. No new ribbon command: the pane already holds the macro box functions.
4. **Only changed boxes.** A box whose fingerprint equals the macro's is current and not touched, so a second update
   lists no pages.

## Pull requests

| PR | Content | Tests |
| --- | --- | --- |
| 1 | `macro_boxes::update_macro` and `Updated::pages`; command `update_macro` (plugin `drawing`, typed); `name` and `pages` of `update_macro_boxes`; editor button per changed box, pages in the message; docs (macros feature page, 4 languages), catalog, changelog | Done-when: one macro on two pages and another macro changed in the same library on a third; `update_macro` changes both placements, lists both pages, keeps the tags, leaves the third box; typed ops, undo and redo exact; a second run lists no pages; unknown name refused. Editor step message lists the pages |
| 2 | Panel layout macros: the item groups of a panel macro (`ItemGroup::source`) take the macro's new items when `save_panel_macro` or a `sync_library` take changes the project's `macro` item (offered, one undo step), tags of placed devices kept, pages and enclosures listed | Sync takes a changed panel macro, both groups updated, a group moved by hand keeps its place |

## Risks

- **Hand edits inside a box are lost** on update (as on `master` today); undo is the way back. ADR 0017's stable keys
  fix it.
- **Tag match by symbol and place:** a symbol the new macro moves gets a fresh tag; the function's other placements are
  still renumbered to it. New content above or left of the old area shifts the anchor (the top left corner) and with
  it every symbol, so all tags of that box are new (seen while writing the PR 1 test). Matching by stable keys
  (ADR 0017 point 8) removes this.
- **Released pages** are skipped and counted (`locked`), not listed in `pages`.
