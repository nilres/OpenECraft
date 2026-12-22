# Plan 3.32: The shipped symbol sets as library items

Roadmap item [3.32](../phase-3-project-file.md#3-32): the shipped symbol sets (IEC, NFPA, the national sets GB,
GOST, JIS and CH, fluid power and P&ID) as JSON library items of their standards. Issue #1066. Design:
[ADR 0006](../../adr/0006-standards-as-library-items.md), [standards.md](../../architecture/standards.md#standards),
[storage.md](../../architecture/storage.md#storage). Needs 3.4 (merged) and, for the national sets, 3.6 extended to
symbols (PR 3 below). Cited code is `master` at `66a30c51e`.

Written by lane A.

## Done-when

1. Every shipped symbol is one JSON file in the folder of its standard, in the shape of the symbol file a project
   folder writes, and the program reads the shipped symbols from these files only.
2. A test showed, while the Rust tables still existed, that every symbol read from its file draws exactly as the
   table built it (every primitive, connection point and field bit for bit).
3. A national set or NFPA is a standard holding other drawings of the same keys: switching a project from IEC to the
   Swiss set changes how its terminals are drawn without changing a single placed symbol.
4. Projects saved before open and draw as before.
5. A new shipped symbol is a reviewed file: drawn in the symbol editor, its project file copied into the shipped
   folder, no Rust change.

## What exists today

- **The tables.** `crates/openecraft-model/src/symbols.rs` (2,502 lines; `build_library`, about 210 symbols: coils,
  contacts, switches, protection, loads, terminals, plugs, PLC, potentials, passive, semiconductors, sensors,
  measuring, power, black boxes, installation, single-line, NFPA, fluid power, P&ID), `symbols/iec.rs` (1,467 lines;
  the IEC 60617 variants, with the side tables `KINDS`, the function kind of each symbol, and `LATCHING`) and
  `symbols/national.rs` (172 lines). `library()` builds them once (`OnceLock`); `builtin(key)` finds one by key;
  `SymbolDef` holds `&'static str` fields.
- **National sets.** GB, GOST and JIS (26 entries each) are new keys (`gb_coil_km`, `gost_no`, `jis_term`) whose
  drawing is a copy of an IEC symbol; only the device letter and the name differ. Two GB keys map to one IEC symbol
  (`gb_coil_km`, `gb_coil_ka` → `coil`). The Swiss set (#951, 4 entries) draws the IEC terminals with a square
  (`national::squared`). `iec_equivalent(key)` maps every national key to its IEC key, and seven callers use it
  (simulation, letter codes, strips, parts, functions, diagrams, `number_items`).
- **NFPA.** 30 symbols with keys of their own (`nfpa_coil`, `nfpa_no`, …) in category `Nfpa`; the frozen item numbers
  (`item_schemes/symbols.tsv`, 3.7) give each the number of its IEC twin.
- **User symbols as files (3.4, built).** A project folder writes each user symbol as
  `library/general/symbol/<stem>.json`: the envelope (`format`, `id`, `kind`, `standard`, `key`, `name`, `item`) of
  `crates/openecraft-core/src/storage/library.rs` with the `UserSymbol` (`model/symlib.rs`) as its `item`, written by
  `storage::canonical`. `symlib::to_def` turns a `UserSymbol` into a `SymbolDef` (interned strings, bounds from
  `bounds_of`); its category is only User, Fluid, Process or SingleLine.
- **Standards (3.6, built for some kinds).** `Project::standards` resolves plot frames, 3D macros, page templates
  and the plot style table (`standards::HELD`); symbols stay General's alone. A pin holds for every use of its key,
  not yet per placed object.
- **Item numbers (3.7 slice 1).** Numbers are derived, never stored; a placed symbol stores its string key.
- **Catalog and glyph tests.** `openecraft_i18n::scan` reads the names of the built-in symbols from the source of
  `symbols.rs` and `symbols/` (`def("key", "Name"`); names in table rows stay in the catalog by hand. The glyph test
  scans the string literals of every crate.
- **Bundled catalogs as files (#1232, open).** `crates/openecraft-parts/build.rs` writes an `include_str!` table of
  the catalog folders into `OUT_DIR`; `bundled::read_part` reads the envelope without `openecraft-core`. This plan
  copies the pattern and does not stack on #1232.

## Decisions

Lane A's, open to change.

1. **One symbol file shape.** A shipped symbol is the library file a project folder writes for a symbol: the
   envelope of `kind` `symbol` with the `UserSymbol` as its `item`, written by `storage::canonical`. The item moves
   between the shipped folders and a project unchanged. The envelope's `standard` names the folder of the file, and the
   reader refuses a file whose `standard` is another. A project folder writes and reads only `library/general/` today
   (`storage::library::is_file`), so a shipped symbol copied into a project goes to `library/general/symbol/` with
   `standard` `general` until project folders write their other standards; the export of PR 2 writes the standard it
   is exported to.
2. **What the item lacks today is added to `UserSymbol`,** each left out when at its default, so no project file
   changes:
   - `category`: the `Category` of the Insert center (`coils`, `contacts`, `nfpa`, …); absent, `to_def` derives it
     from `domain` and `single_line` as today;
   - `function_kind`: the `FnKind` that `parts::kind_of_symbol` gives today (its match over keys, then `iec::KINDS`;
     parts and function templates);
   - `latching`: the entries of `iec::LATCHING`.

   The existing field `class` takes the letter-code class of `letter_codes::SYMBOLS`. `kind_of_symbol`,
   `class_of_symbol` and `latching` read the symbol first; their key tables stay as the test reference until PR 4, so
   a new symbol needs no Rust change. `Category` gets its serde derive (snake_case).
3. **Layout.** The shipped symbols live in `crates/openecraft-model/library/<standard>/symbol/<stem>.json` with
   `library/<standard>/symbol.order.json` for the order, the relative layout of a project's `library/`; the stem is
   the one a project gives the file of the key (`coil~<hash>`), so a file copied into a project keeps its name.
   `library()` lists the standards one after the other, each in its own order. The standard of a symbol is the one
   that defines its drawing:
   - `iec`: the IEC 60617 symbols, single-line included;
   - `nfpa`: the NFPA drawings;
   - `ch`: the square terminals of the Swiss set (PR 3);
   - `general`: what one drawing serves everywhere: black boxes, device box and device connection point, fluid power
     (ISO 1219) and P&ID (ISO 10628, ISA 5.1).

   GB, GOST and JIS hold no symbol files (decision 7).
4. **The key stays today's string key** (`coil`, `term`), the key of every placement. The structured item number of
   ADR 0006 stays derived (3.7 slice 1); making it the key is 3.7 slice 2, not this plan. The hidden ID stands in the
   file's envelope and is read from there. `Project::derived_library_id` hashes `general/<kind>/<key>` whatever the
   standard, so the IDs are written once by the generating test: for `iec` and `general` the derived ID (the one a
   project file of the key gets), for the other standards a hash over `<standard>/symbol/<key>`, so that the drawings
   of one key in `iec`, `nfpa` and `ch` never share an ID (what goes by ID: property arrangements, revision pins,
   library sync). An ID once written never changes, also not when PR 3 moves an NFPA drawing to the IEC key; a test
   fails for two shipped symbols with one ID.
5. **Embedded through `build.rs`.** A `build.rs` of `openecraft-model` lists `library/*/symbol*` and writes the
   `include_str!` table into `OUT_DIR`, as #1232 does for catalogs. `library()` parses the files once (`OnceLock`) and
   reads the envelope itself, as `bundled::read_part` does, since the model cannot depend on core. The web build
   embeds the same text. A new symbol needs no code change.
6. **Generated once, then the files are the source.** A test in `openecraft-core` writes the files from the tables
   with `UPDATE_GOLDEN=1` (the 3.7 convention), through `storage::canonical`, and fails, naming the file, when a file
   is not canonical. While the tables exist (PR 1 to PR 3) they are the source and are kept under `#[cfg(test)]` as
   the reference: the test of decision 8 fails for a table symbol without a file or with another drawing, and the
   message names the key to convert. That is how new table symbols (#980, #951) are listed for conversion until
   PR 4. The tests check only the symbols of the tables: a file without a table row (a symbol contributed as a file,
   PR 2) is accepted and keeps its place in the order file. PR 4 deletes the tables; from then on a symbol is changed
   in its file only.
7. **National sets as standards.** A national set becomes a standard holding other drawings of the same keys:
   - CH: `library/ch/symbol/term.json`, `term_pe`, `term_n`, `term_4`, the square terminals under the IEC keys.
   - NFPA: each NFPA symbol with an IEC twin (the twin of `symbols.tsv`) becomes the `nfpa` drawing of the twin's
     key; one without a twin keeps its key in `nfpa`.
   - GB, GOST and JIS draw like IEC. Their difference is the device letter (GB/T 7159, GOST 2.710, JIS C 0401), so
     they become letter-code schemes of `letter_codes::BUILTIN`, each a new column of `CLASSES` (a scheme gives a code
     per object class, not per symbol), and their standards hold no symbols. The names of
     their entries (`Contactor coil KM (GB)`) go with the keys.
8. **Draws identically.** The test compares every `SymbolDef` read from the files with the one the tables build, by
   key: every primitive bit for bit (`f32::to_bits`, as `symlib::hash_prim`), connection points, directions, bridges,
   fields, letters, flags, bounds, category, function kind and latching, and the order of the symbols of each
   standard.
   `storage::canonical` writes an `f32` in its shortest form (`-0.911`), which reads back to the same bits.
9. **Symbols resolved through the project's standards (PR 3).** The kind `symbol` joins `standards::HELD`: every path
   that reads a symbol (`Project::symbol`, `symbol_table`, the Insert center, the exports) resolves its key through
   the project's list for symbols, the pinned standard first. A project without a list resolves as today: every
   shipped symbol by its key, the shipped standards in the order `iec`, `nfpa`, `ch`, `general`. The check
   `standards` lists symbols from further down the list.
10. **Old national and NFPA keys stay aliases.** A placement keeps the key it was saved with. `gb_coil_km`,
    `ch_term` and `nfpa_no` stay readable forever as aliases: an alias names its standard and key (the table of
    `iec_equivalent`, extended by the NFPA twins) and draws as if pinned to that standard. Projects are not rewritten
    on open: per-object pins do not exist yet (3.6), and a project that places both `term` and `ch_term` would see its
    plain terminals turn square. A command `adopt_standard_keys` (command line, MCP, editor) rewrites the aliases of a
    project to plain keys and puts the standard first in the list when the project uses one set only, and refuses,
    naming the placements, when a rewrite would change a drawing. The Insert center offers no aliases.
11. **Names and glyphs stay checked.** When the tables go (PR 4), the scan of `def("key", "Name"` is replaced by a
    test over the loaded files: every symbol name and text has a catalog line, and every character is in the
    bundled fonts. Until then the source scans keep covering them.
12. **Line ends.** `.gitattributes` keeps `\n` in `crates/openecraft-model/library/**/*.json` (`text eol=lf`), as #1232
    does for the part files, so the canonical check holds on Windows checkouts.

## PRs

| PR | Content | Tests |
| --- | --- | --- |
| 1 | **IEC, NFPA, general as files.** Decisions 1 to 6, 8, 12: the `UserSymbol` fields, the files of every symbol of `build_library` and `iec::add` in `iec/`, `nfpa/` and `general/` (NFPA still under its own keys), the order files, `build.rs`, `library()`, `iec::kind`, `latching`, `parts::kind_of_symbol` and `letter_codes::class_of_symbol` read from the files, the tables under `#[cfg(test)]`, `national::add` still deriving the national sets from the loaded IEC symbols. Nothing changes for the user. | Every symbol draws identically and in the same order; every file is canonical and named by its key; no two shipped symbols share an ID; a table symbol without a file is named; a project symbol file reads as a shipped one; the first `library()` call is timed |
| 2 | **Contribution path.** A symbol of a project can be saved as a shipped symbol file (the symbol editor and a command `export_symbol_file`, command line and MCP), `docs/plugins.md` / `CONTRIBUTING.md` describe "draw, save, one file per PR". | The exported file equals the project folder's file of the symbol and loads as a shipped symbol |
| 3 | **Symbols resolved through standards; national sets as standards.** Decisions 7, 9, 10: the kind `symbol` in `HELD`, the `ch` drawings, the NFPA drawings under the IEC keys, the GB, GOST and JIS letter-code schemes, the aliases, the command `adopt_standard_keys`, the check `standards` for symbols. `docs/architecture/standards.md` and the feature documentation in four languages. | Switching IEC to CH turns every terminal square and keeps every wire connected; a project saved before with `gb_coil_km` and `ch_term` draws as before; adopting keys rewrites a single-set project and refuses a mixed one; the check lists an IEC symbol in an NFPA project |
| 4 | **Tables deleted.** Decision 6 and 11: the reference tables and `national.rs` go, the draws-identically test goes with them, the name and glyph scans read the loaded files. | Every shipped name is in the catalog; every character of the shipped names and texts is in the fonts |

Each PR has its texts in the four languages and, where possible, the 16 further ones, a changelog fragment and the
documentation it changes.

## Assumptions

Open questions of the issue, each with the choice taken; the owner can overturn any of them.

- **Where fluid power and P&ID live:** in `general`, since no shipped standard draws them differently; C.3 adds the
  rest there. Alternative: standards `iso_1219` and `iso_10628`, which every project would have to list.
- **The device letters of GB, GOST and JIS** become letter-code schemes, not symbol files; a symbol of these
  standards no longer brings its own default letter. A scheme gives one code per object class: `coil` is class
  `relay`, so under the GB scheme a new coil gets `KA`, and the `KM` of `gb_coil_km` comes only from a device class or
  a part of class `contactor`. Projects saved before keep their tags, and their aliases keep the letter.
- **The default list of new projects** stays empty (everything resolves as today); a project template for NFPA lists
  `nfpa`, `iec`, `general`, so that IEC fills what NFPA lacks and the check shows it.
- **Old keys are aliases, never rewritten on open** (decision 10), until per-object pins exist.
- **The tables stay the source until PR 4** (decision 6), so symbols added to them before then are converted by
  `UPDATE_GOLDEN=1`.

## Left out

- The item number as the key (3.7 slice 2).
- GOST symbols in ESKD proportions and older JIS symbols ([C.2](../content.md#c-2)): new drawings in the `gost` and
  `jis` folders once PR 3 has landed.
- Company symbol libraries as master libraries (3.8).

## Known costs

- The embedded JSON is larger than the code that built the symbols; PR 1 measures the native and web binaries and the
  time of the first `library()` call and names them.
