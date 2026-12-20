# Plan 4.6: Structure aspects, prefixes, separators and reserved characters

Roadmap item [4.6](../phase-4-parity/README.md#4-6) (M, needs [2.2](../phase-2-object-model.md#2-2)): the document
type aspect (IEC 61355) and user-defined structure aspects; customisable prefixes and sub-identifier separators checked
against the parsing rules; reserved characters only in tags; white space rules and visible marks for line breaks and
tabs. Design: [standards.md](../../architecture/standards.md#structure-identifiers) ("Structure identifiers").
Issue #1227. Cited code is `master` at `66a30c51e`.

Written by lane B.

## Done-when

A custom prefix or separator that breaks the parsing rules is refused, and reserved characters occur only in tags,
both covered by tests.

## What exists today

- **Prefixes are fixed.** `Aspect::prefix` (`openecraft-model/src/structure.rs`) returns `==`, `=`, `++`, `+`, `#`
  and `-`. `Dt::parse` matches those characters by hand, and about 30 other places use the literals
  (`clean_aspect`, `is_designation`, `parse_designation`, `ops::check_tag`).
- **The separator signs are a constant.** `structure::SIGNS` (`= + & # / :`) is refused inside an identifier by
  `check_identifier` and inside a page aspect code by `check_code`. Neither refuses `\` or `?`.
- **The document kind is the one page aspect.** `PAGE_ASPECTS` holds `&` (`document`, #349), stored per page in
  `Page.designation` and defined in `Structures.page_aspects`.
- **Levels** are joined by `.` and kept per segment as `StructureSegment.join` where they differ (plan 2.2, decision 1).
  The page separator is a setting (`sections::set_page_separator`).
- **Aspects by ID.** IDs 1 to 6 are reserved for the built-in aspects (plan 2.2, decision 2). No user aspect exists.
- **`?` is a mark of the program.** `names::missing_row_text` writes `?12` for a row a file lacks, and the numbering
  preview shows `-X?`. So a `?` typed by a user would be confused with these marks.
- **Device tags** are checked by `ops::check_tag`: a leading sign, and no blanks or `; | , :`.

## Decisions

1. **Reserved characters.** `\` and `?` are reserved (E-03-010), and so are the characters of the active prefixes and
   separators. They are refused where an identifier, a page aspect code or a device tag is typed. A check lists stored
   values that hold them, such as imported ones. `?` marks of the program (`?12`) are not listed:
   `openecraft verify` already reports them.
2. **The notation is a project setting.** `Structures.notation` holds a prefix and a level separator per aspect, set
   only where it differs from the default. An empty notation keeps today's files unchanged.
3. **Tags stay stored in the default notation.** Reading and writing a tag translate at the edge (input, display,
   exports). So the rest of the program and the files do not change when the notation changes, as
   standards.md asks ("stored as parts, not as text").
4. **User aspects** are rows with an object ID, a key, a title and a prefix, after the six built-in IDs. The document
   kind becomes the first of them, with its own ID, and it keeps the key `document`.

## Pull requests

1. **Reserved characters.** Refuse `\` and `?` in `check_identifier`, `check_code` and `ops::check_tag`. The check
   `structure` lists stored identifiers, page aspect codes and device tags with them.
   *Done when:* a test refuses each reserved character where an identifier and a tag are typed, and the check lists a
   stored one but not a `?12` mark.
2. **Notation as a setting.** `Notation` with a prefix and separator per aspect, `notation::check` with the rules of
   standards.md (length, no letters, digits or blanks, one prefix per aspect, longest match, a separator never another
   aspect's prefix). The commands `structure_notation` and `set_structure_notation` refuse a broken notation, with
   the conflict and an example tag that reads two ways. The setting is one undo step.
   *Done when:* a test refuses each broken rule and accepts EPLAN's defaults and IEC 81346 levels (`=A1=B2`).
3. **Notation applied.** `Dt::parse` and `Dt::tag` take the notation of the project where tags are typed and shown:
   property editors, the navigator, reports, PDF and the command line. Files and IDs keep the default notation. The
   reserved characters of PR 1 grow by the active prefixes and separators.
   *Done when:* changing a prefix rewrites every tag shown on every page at once, and the saved files do not change.
4. **User-defined aspects.** Rows with a prefix under the same rules, kept by ID like the built-in ones. The document
   kind becomes one of them. Functional assignment and higher-level function number get their place (E-03-006,
   E-03-008).
   *Done when:* a user aspect added, renamed and given a new prefix keeps every page and device that uses it.
5. **White space and visible marks.** No blank at the start or end of an identifier and never two in a row. The
   property editors show `¶` for a line break and `→` for a tab.
   *Done when:* a test refuses each white space case, and an editor test shows the marks.

## Risks

- PR 3 touches every place a tag is shown. The 2.2b device keys reduce it, but the call sites of `Dt::parse` need a
  count first.
- The program uses `?` as a mark. PR 1 must not make the program's own marks invalid.

## Not in this plan

Terminal strips, plugs, jumpers, revisions and compound devices (issue #1227).
