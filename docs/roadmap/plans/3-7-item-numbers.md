# Plan 3.7: Structured item numbers

Roadmap item [3.7](../phase-3-project-file.md#3-7) (structured item numbers: numbering schemes per kind, the
default symbol scheme, default schemes for the other kinds, the Insert center tree by segments). Design:
[ids-and-names.md](../../architecture/ids-and-names.md) ("Structured item numbers").

## Done-when

Each shipped item gets its number from its scheme, and the Insert center tree is built from the number segments,
tested.

## Slice 1 (this pull request): numbers derived, nothing stored

1. **`openecraft-base::item_number`:** `ItemNumber` (segments joined by dots; `parse` refuses empty segments,
   `parse_with_rest` keeps the rest as one segment for part numbers with dots); compared segment by segment,
   numerically where both segments are digits, digits before text, text in natural order like the macro library;
   `prefix`, `parent`, `starts_with`, `next_child`.
2. **`openecraft-model::item_schemes`:** `NumberingScheme` (segments with names and steps, whether the last segment
   holds the rest, whether numbers may be longer, the levels of the tree, titles of the nodes by prefix), the shipped
   schemes of every kind, and `tree`: nodes down to the scheme's depth, levels with titles leave out the nodes without
   one, a node of a single node merges with it, items in number order, large or closed nodes start closed.
3. **Function definitions** get an explicit number column (trade, area, category, group, points, definition,
   `fn.no` = `1.10.20.10.2.0`); areas group the categories of `FnCategory` (`1.10` coils and contacts, `1.40`
   motors and drives).
4. **Symbols** get frozen numbers in `item_schemes/symbols.tsv` (the number of the definition they are filed under:
   their default one, or the one of the example's table `FILED` where the default does not fit; then the
   symbol and the variant `A`); the example `number_items` appends numbers for new keys and never rewrites a line.
   The frozen number owns the symbol's place: the tests check that it extends a definition's number and lies in the
   symbol's trade, not that it follows today's default definition. National copies and NFPA twins take the IEC
   symbol's number; numbers are unique per symbol set; the single-line symbols are a set of their own.
5. **`openecraft-core::item_numbers`:** `shipped(kind)` for symbols, function
   definitions, parts (EPLAN product groups, then the part number), plot frames (`A3.landscape.1`), report forms
   (`<report kind>.1`), macros (category path with ` / ` between the levels, then the name as one segment; no macro of
   the library is shipped, the panel's 3D macros are the kind `panel_macro`, numbered by their name), properties (dotted name), and `<kind>.<n>` for title blocks, page templates, property
   arrangements, letter schemes and numbering schemes. The counts of plot frames and `<kind>.<n>` are frozen in
   `item_numbers/frozen.tsv` (`UPDATE_GOLDEN=1` only appends new items; a new count takes the step of the scheme's last
   segment). The other derived numbers follow from the key (a property's name, `<report kind>.1`, a panel macro's
   name) or from a column of a table (function definitions), so the tests check that rule instead of a golden file
   that every new property would have to regenerate.
6. **Insert center** (`openecraft-panes::insert_center`, drawn by the editor): user libraries first (their symbols
   without a number), then one node per symbol set whenever more than one set has symbols to show (the standard
   symbols open, the single-line symbols, NFPA and the national sets closed; a search that finds one set shows its
   trades at the top), each by trade › area › category; the item number dim at the right of each row, the path of
   nodes as its tooltip; macros by their category path, a macro without a name at the top, and the macro library pane by
   the same tree and search. A search by text (also the titles of the nodes an entry lies in) or by the start of a
   number of two segments or more keeps only the nodes with matches, and the editor opens them. The trees are cached until the
   library, the search or the language changes. Favorites and recent entries keep their keys (`symbol:<key>`).
7. **Plugin `numbering`:** `list_numbering_schemes` and `library_items {kind, prefix?}`, both read only and without a
   project (`Command::needs_project`, `.without_project()`, `needs_project` of the external protocol); the prefix is
   parsed by the scheme (a part number's rest keeps its dots) and compared as text at a dot; symbols name their set,
   in the order of the sets. `list_macros` gives the number of each macro of a library file. No project feature: the project holds no
   numbers yet; slice 2 adds one with the stored field.

### Decisions

- Numbers are derived, not stored: no project field, no library kind, no format change, so project files are
  unchanged and old ones load as before.
- Symbol numbers have 8 segments: the points segment of ids-and-names.md is kept.
- OpenECraft's own numbers in steps of 10; refining the tree from EPLAN's structure is content item
  [C.8](../content.md#c-8).
- National and NFPA symbols share the IEC number and are told apart by their set until the standards of 3.6
  resolve a number.
- The tree is three levels deep (trade › area › category); deeper segments only sort the entries.
- No `Registry` extension point for numbering schemes yet (they are library data; plugins get them in slice 2); the
  only API addition is `Command::needs_project` / `Registry::without_project` with `needs_project` in the external
  protocol, default true, allowed only for commands with the effect `read` (`Plugins::add` refuses others), consumed
  by the editor (File › Start), the command line and the MCP server.
- `fn.installation_device` (`1.180.10.100`) is the filing place of the installation symbols no specific definition
  stands for (junction and connection boxes, thermostat, bell, smoke detector, …), so that they lie in the installation
  category instead of *General*. `functions::default_for_symbol` still gives these symbols, and the other symbols of
  the example's `FILED`, the definition they had before: listing them in `ROWS` would change the function of symbols
  already placed in projects, which belongs with the stored numbers of slice 2. Until then the first six segments of
  such a symbol's number name the definition it is filed under, not the one it is placed with.
- Known limit: a macro name with dots can print like a deeper category path; the name is the key, so the record stays
  unique, and lists give the name beside the number.

## Later slices

- **Slice 2, part 1 (3.7 PR 2):** optional `number` on the project's symbols and function definitions (left out
  when empty); a project that holds one is written in format 2026.12.21, since 0.1.7 would drop it on a save,
  every other project keeps its format;
  `set_item_number` and `list_item_numbers` (plugin `numbering`); the check `item_numbers` (fit, duplicates per
  kind, a function definition with a shipped definition's number, connection points); `define_function` and
  `list_function_definitions` show the number; the Insert center shows and finds the numbers of project symbols.
- **Slice 2, part 2 (3.7 PR 3, #1725):** the library kind `numbering_scheme` (`Project::numbering_schemes`, a row of
  `held_kinds!`, folder layout 28) and `set_numbering_scheme`. Only the kinds whose items keep a number can have one
  (`symbol`, `function_definition`): the numbers of the others are derived. A new scheme changes no number; the command
  names the items that no longer fit and the check reports them, since refusing it would leave no way to change over.
  Without a scheme of the project or its standards the shipped one applies.
- **Slice 2, part 3 (built):** `Registry::numbering_schemes` (`numbering_schemes` of `describe`): schemes of plugins,
  data only, listed by `list_numbering_schemes` under `offered` and copied into the project by `set_numbering_scheme`
  with `scheme`, so that no project depends on a plugin for its numbers.
- **Slice 2, part 4 (built):** the item number in the properties of the Symbol editor and of a project function
  definition, set with `set_item_number`.
- **Slice 2, part 5 (3.7, built):** a macro can keep a number of its own (`Macro::number`), set in the Macros pane or with
  `set_macro_number` and unique in its library; its place in the tree stays that of its category, which the user reads there.
  No scheme applies to it: a library belongs to no project.
- **Slice 2, part 6:** the project feature `item_numbers` (built: an entry of `PROJECT_FEATURES`); left: editing a scheme in the generic editor of the scheme kinds
  (#1126).
- **Slice 3, part 1 (built):** the plot frames in the Forms pane and in the page properties are listed by paper size and
  orientation (`item_numbers::plot_frames`), the number beside a shipped one. Title blocks and reports keep their order:
  their numbers (`title_block.1`, `<report kind>.1`) say no more than their names.
- **Slice 3, part 2 (built):** the list of monitored parts (F04.13) and the parts used that are not on it, by top group and
  product group in the order of their item numbers (`openecraft_analysis::monitored::part_groups`), or as they were entered.
- **Slice 4** ([#2822](https://github.com/nilres/OpenECraft/issues/2822)), designed in [Order of the tree](#order-of-the-tree):
  part 1 (built) the order of the symbol tree; part 2 (built) the same for the macro tree; part 3 (built) the item number as the
  key 3.6 resolves by, designed in [The number as key](#the-number-as-key).
- **Slice 5, part 1 (built):** a category page of the website groups its symbols by trade, area and
  category of their numbers, and the page of a symbol names its number. A group has an address
  (`symbols/contacts/#1.10.20`). The addresses of the pages stay.
- **Slice 5, part 2 (decided, nothing to build):** the pages keep their addresses. The folder of a symbol is its English
  name because people search for it, and search engines know these addresses (review of
  [#2754](https://github.com/nilres/OpenECraft/pull/2754)).

## Order of the tree

**What was there.** Manual order (2.15) keeps a sort key on the project's own symbols (`UserSymbol::sort_key`,
`move_symbol`), by which the Insert center lists the symbols of a project library, and an order of the favorites. The
shipped symbols, the nodes of the tree (trade, area, category) and the macros always stand in number order: a shipped item and a node
have no record in the project that could hold a key.

**Storage.** The keys are data of the numbering scheme of the kind, since the scheme already describes its tree:

```json
{"kind": "symbol", "order": {"1.10": "V", "1.10.20.10.2.0.1.A": "k"}}
```

- `ItemScheme::order` maps the number of an item, or the number a node stands for, to a sort key of
  `openecraft_base::sort_key`. It is left out when empty.
- A scheme without `segments` has those of the shipped scheme. So an order alone does not freeze the segments a later
  version ships, and `set_numbering_scheme` changes the segments and keeps the order.
- The order belongs to a library item, so a standard can hold it, a master library can hand it on, and it is
  compared, merged and undone as the scheme is. A scheme that a standard in front shadows is not edited.
- The file format is the one of the unreleased work; an older build refuses it and cannot drop the order.

**Rules.**

- Only the entries of one node are ordered among each other. Those with a key come first, by key; the others follow by
  number. No move changes a number or leaves its node.
- The first move in a node gives its entries keys in the order shown. After that a move changes the key of the entry moved
  alone, and an entry put between two others gets a key between theirs (`sort_key::place`).
- An entry a later version ships has no key yet: it comes after the ordered ones until it is moved.
- The symbol sets (IEC, NFPA, …) share the numbers, so they share the order. A copy of a shipped symbol stays behind it.
- *Sort by number* takes the keys of the node back.

**Macros (part 2).** A macro library belongs to the user, not to a project, so its order is data of the library file
(`MacroLibrary::order`), by the place a macro or category has in the tree: the category path, then the name. A number of its own
(`Macro::number`) does not move a macro, so it is not the key. A renamed macro comes after the ordered ones again. A move is no undo
step, as every change of the macro library. During a search nothing can be moved, since the tree leaves entries out.

**Not in part 1.** Function definitions are chosen from lists by category, not from this tree, so their scheme has no
order to show.

## The number as key

The item number of a symbol is the same in every library ([ids and names](../../architecture/ids-and-names.md)), its key is not: a
company calls its normally open contact as it likes. So a standard's symbol is found by its number too.

- **What is stored stays.** A placed symbol keeps its string key (`no`), pins and lists too. No file changes.
- **Lookup.** A standard of the list draws the shipped key `no` with its symbol of that key, else with its symbol that has the item
  number of `no`, else with the shipped drawing of its name. The next standard of the list follows. The symbol is drawn under the key placed, so
  everything that asks for the key works on.
- **Kinds.** Of the kinds a standard can hold only symbols keep a number of their own (`item_numbers::STORED`). Function definitions live in
  General alone. The other kinds are found by their names.
- **Single-line symbols** share the numbers of the multi-line ones and are a set of their own: they never stand for each other.
- **General's own symbols** are placed by their keys and take the place of no shipped symbol, as before.
- **Safety.** The checks that tell and refuse other connection points, another function or other connections compare these symbols as
  those found by their key.
- **Left out:** a symbol of one standard in place of a project symbol (`user:…`) of the same number. Two companies may give one number to different
  symbols of their own, and only the shipped numbers are known to mean the same.
