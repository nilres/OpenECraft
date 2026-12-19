# Plan 2.8: Property arrangements

Roadmap item [2.8](../phase-2-object-model.md#2-8) (M, needs [2.6](../phase-2-object-model.md#2-6)): property
arrangements with every placement setting. Design: [properties.md](../../architecture/properties.md#property-arrangements).
Issue #1162. Cited code is `master` at `541790b94`. EPLAN rows (`E-04-…`) are those of
[04-devices.md](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/04-devices.md).

Written by lane A.

## Done-when

Each placement setting of an arrangement changes the drawn properties and is covered by a render test.

## What exists today

Most of 2.8 is built. The code calls an arrangement a *scheme* (`model::props::Scheme`).

- **Every setting group of the design table has a model field, a layout and drawing.** A placed property text is a
  `PlacedProp` (`model.rs`) with `offset`, `size`, `anchor`, `name` and the groups of `model/arrangement.rs`:
  - `PropText`: font, width factor, bold, italic, underline, colour, layer, hidden;
  - `PropFormat`: vertical alignment (with `anchor` the 12 positions), angle, line spacing, gap between docked texts,
    languages;
  - `PropBox`: size from the project or fitted, frame, fill, leader;
  - `PropFit`: fixed width and height, line breaks removed, no hyphenation, shrink to fit;
  - `PropValueFormat`: unit, decimal places, zero as blank, date format;
  - `PropPosition`: docking, centring of the first docked texts, base point, X and Y from the page path.

  `props::layout` lays them out once for the screen, SVG, PDF and DXF (`render::draw_placed_prop`).
- **Connection point designations and the contact image have entries of their own** (`ArrangedText`,
  `SymbolInst::pin_text` and `contact_text`).
- **Render tests**: `analysis/tests/it/model_crate/props_layout.rs` has one test or more per setting (about 40);
  `core/src/render/tests.rs` covers the two entries and their export to SVG and DXF.
- **Arrangements are library items** of kind `property_scheme` (`storage/library.rs`), kept in
  `Library::schemes` with built-in ones beside them (`props::builtin_schemes`). They can be captured from a symbol,
  applied, edited together (`edit_many`), made the default of a symbol variant (`Library::symbol_schemes`) or of a
  function definition (`FunctionDef::scheme`), and found and removed when unused. Commands: `list_property_schemes`,
  `save_property_scheme`, `apply_property_scheme`, `edit_property_schemes`, `set_default_property_scheme`,
  `list_unused_property_schemes`, `arrange_symbol_text`, `place_property`, `remove_placed_property`.

## What is missing

1. **References by name.** `SymbolInst::scheme`, the values of `Library::symbol_schemes` and `FunctionDef::scheme`
   hold the arrangement's name. A rename breaks them. #1126 rule 1 asks for the library ID, as revision styles
   (`RevisionMarking::style`) and check schemes (`CheckSettings::scheme_id`) already do. Arrangements already have
   library IDs (`Project::library_id("property_scheme", name)`), so only the references change.
2. **Ownership by variant.** EPLAN ties an arrangement to one symbol variant, or to one function definition for 3D
   placements; only that variant can use it, and one of them is its default (E-04-040). Here every arrangement is
   offered for every symbol, and the default is a map from variant to arrangement.
3. **User-defined placements.** In EPLAN a function whose texts are changed by hand shows the arrangement *User
   defined* (E-04-156). Here a symbol keeps naming the arrangement after a hand edit, and an edit of the arrangement
   places it again (`props::reapply`), which overwrites the hand edit.
4. **A done-when test over all settings.** Each setting has a render test, but nothing fails when a setting is
   added without one.

## Pull requests

| PR | Content | Size | Waits for |
| --- | --- | --- | --- |
| 1 | References by library ID | M | nothing |
| 2 | Done-when: every setting changes the drawing | S | nothing |
| 3 | Arrangements owned by a variant or function definition | M | Q1 |
| 4 | User-defined placements | S | Q2 |

### PR 1: references by library ID

- New fields hold the library ID: `SymbolInst::arrangement`, `FunctionDef::arrangement` and
  `Library::symbol_arrangements` (variant key to ID). The old name fields are read from older files only and turned
  into IDs on open (`normalize`), as `CheckSettings::resolve_ids` does. A name that matches no arrangement gets the ID
  derived from it, so an arrangement of that name added later still matches.
- Built-in arrangements have the derived ID of their name.
- Usage, unused arrangements, reapplying and editing together go by ID. A rename keeps every reference.
- Commands keep taking the arrangement's name (and also take its ID); the lists add the ID. `docs/plugins.md` and its
  translations say so.
- Format 11 (still unreleased): a project that references an arrangement is written in it.
- Tests: a file with names opens with IDs; a rename keeps the symbols, the variant default and the function definition
  on the arrangement; the commands accept a name and an ID.

### PR 2: done-when

One table test lists every setting of the six groups and of the two entries, changes it from its default on one
placed text and checks that the drawn output (the recorded `Draw` calls) changes. A new field of a setting group
that the table does not list fails the test (the field count is checked against `serde` output of a value with all
settings changed). The existing per-setting tests stay.

### PR 3: owned by a variant (after Q1)

As answered. If an arrangement belongs to one variant: `Scheme::owner` names the variant key or the function
definition; only arrangements of the variant are offered and applied; `Scheme::default` replaces
`symbol_arrangements`. An arrangement used by several variants today is split on open into one per variant, which
keep the same settings and are edited together (E-04-041).

### PR 4: user-defined (after Q2)

As answered. If a hand edit makes the placement user defined: moving, restyling, adding or removing a placed text of
a symbol clears its `arrangement`; reapplying skips it; *Reset property arrangement* applies the default again
(E-04-157).

## Open questions for the owner

- **Q1. Should an arrangement belong to one symbol variant, as in EPLAN?** Today any arrangement fits any symbol.
  Proposed: yes, owned by a variant (or a function definition for 3D), as EPLAN and the design do; arrangements shared
  today are split on open into one per variant, edited together while they stay identical. The other way keeps them
  shared and adds an optional list of the variants they are offered for.
- **Q2. Does a hand edit of a placed text make the placement user defined?** Proposed: yes, as in EPLAN: the symbol
  stops following its arrangement, so an edit of the arrangement no longer overwrites the hand edit, and Reset
  brings the arrangement back. The other way keeps following and loses hand edits when the arrangement changes.
- **Q3. Multilingual display names now or later?** EPLAN has a fixed identifying name and a multilingual display name.
  With references by ID a rename is harmless, so proposed: later, with the display languages (F22.3).

## Assumptions

- Placed texts keep their property *key* (`PlacedProp::key`) until 2.7 binds names to IDs, as the 2.6 plan says.
- Arrangement export to EPLAN's `.emc` files stays with F21.12.
- Arrangements stay the library kind `property_scheme` in the property database file; the `arrangements/` folder of
  storage.md is not part of 2.8.
