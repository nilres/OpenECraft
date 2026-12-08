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
   (`<report kind>.1`), macros (category path with ` / ` between the levels, then the name as one segment; panel
   macros `panel.<name>`), properties (dotted name), and `<kind>.<n>` for title blocks, page templates, property
   arrangements, letter schemes and numbering schemes. The counts of plot frames and `<kind>.<n>` are frozen in
   `item_numbers/frozen.tsv` (`UPDATE_GOLDEN=1` only appends new items); `item_numbers/golden.tsv` shows every change
   of the other derived numbers in review (`UPDATE_GOLDEN=1` rewrites it).
6. **Insert center** (`openecraft-panes::insert_center`, drawn by the editor): user libraries first (their symbols
   without a number), then one node per symbol set whenever more than one set has symbols to show (the standard
   symbols open, the single-line symbols, NFPA and the national sets closed; a search that finds one set shows its
   trades at the top), each by trade › area › category; the item number dim at the right of each row, the path of
   nodes as its tooltip; macros by their category path, a macro without a name at the top. A search by text or by the
   start of a number keeps only the nodes with matches, and the editor opens them. The trees are cached until the
   library, the search or the language changes. Favorites and recent entries keep their keys (`symbol:<key>`).
7. **Plugin `numbering`:** `list_numbering_schemes` and `library_items {kind, prefix?}`, both read only (the
   prefix compared as text at a dot, so part numbers with dots are found). No project feature: the project holds no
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
- No new `Registry` extension point yet: schemes are library data, plugins get them in slice 2.

## Later slices

- **Slice 2:** a `numbering_scheme` library kind; optional `number` on user symbols, function definitions and
  macros; `set_item_number`, `set_numbering_scheme` and a check `item_numbers` (duplicates, fit, points); a
  `Registry` field for schemes of plugins; a format change with conversion tests; the project feature
  `item_numbers` with the stored field.
- **Slice 3:** the device list by product group; the Forms pane by frame and form numbers.
- **Slice 4:** sort keys for drag-to-reorder in the tree; the item number as the key 3.6 resolves by.
- **Slice 5:** the website's symbol pages by segment, with redirects from the old addresses.
