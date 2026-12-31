# Plan F02.3: Page names

Roadmap item [F02.3](../phase-4-parity/02-pages.md#f02-3) (M, needs 2.2, 2.7, 2.31, 2.35, 2.36): page names.
Reference rows E-02-012 to E-02-016, E-02-021, E-02-023, E-02-025 and E-02-135 of the EPLAN reference. Issue #1239.
Cited code is `master` at `66a30c51e`.

Written by lane B.

## Done-when

Changing the subpage setting converts the pages without touching their order; a numbering preview marks every clash
in red and cannot be accepted while one remains; a page name that several pages have fails with a typed error naming
them; in tests.

## What exists today

- **Names.** `Page::name` holds the page number with the section prefix and the subpage (`2.3.5`, `3.a`).
  `structure::page_full_name` puts the page designation in front (`=A1+CAB1&EFS/3`). There is no difference between
  identifying and describing aspects yet: every aspect of the page is in its full name.
- **Lookup.** `structure::find_page` refuses a name several pages have, with their full names, but as a plain text:
  a script or an agent cannot tell it from any other failure.
- **Checks on a new name.** `set_page` (plugin `pages`) and the tool `add_page` each refuse an empty name and a name
  `structure::name_taken` finds, each in its own words; `add_page`'s refusal carries no error kind. Nothing refuses a
  name that `find_page` cannot find again (`3/4`, `=A1`), or a subpage without its main number (`.a`).
- **Numbering.** `numbering::PageNumbering` (start, step, per structure, subpages on or off, sections, a selection of
  pages) and `plan_pages`, which returns the new names; the editor's numbering dialog
  (`openecraft-panes` `app::numbering_ui`) shows them before it applies them.
- **Subpages.** `ops::add_subpage` numbers subpages `3.1`, `3.2` in a project without sections and letters them
  (`1.2.a`) in one with sections. There is no project setting for their style.
- **Description.** `Page::description` is one text; translations of project texts exist (2.35), the description is
  not one of them.

## Decisions

1. **One check of a page name, typed.** `structure::page_name::PageNameError` names the six ways a name fails:
   `Empty`, `EmptyCounter` (`.a`: no main number), `IncorrectSubcounter` (`3.`, `3..a`: an empty part after a
   period), `IncorrectParts` (a `/`, `,` or `;`, or a structure sign at its start: the full name, the page selection
   or a designation would read it otherwise), `Taken` (another page of the same designation has it) and `Ambiguous`
   (several pages have it: lookup). These are EPLAN's `InvalidPageNameException` subtypes (E-02-135), with the two of
   OpenECraft's lookup added. `Taken` and `Ambiguous` name the pages by their full names. Each has its error kind
   (`name_conflict` for both clashes, `out_of_range` for the form), so a script sees why without reading the text.
2. **Existing names are not refused.** Only a name set by a command is checked; a project that holds such a name
   opens and works as before.
3. **The subpage setting is a project setting with four values**, no subpages, lower-case letters (default),
   upper-case letters, numbers, as EPLAN (E-02-013). Changing it converts the subpage suffixes of all pages as one
   typed operation: names only, so the page order and the cross references stay.
4. **Minimum length pads at output only**: the stored name stays as typed, reports, cross references and the title
   block show the counter padded with zeros (E-02-014).
5. **Sheet number supplement, page counter and pages per property** are computed page properties of the format
   language (2.7), not stored fields, except the supplement, which can be typed.

## PRs

1. **Typed page name errors.** `structure::page_name` with `PageNameError` and `check(prj, except, name,
   designation)`; `find_page` returns it; `set_page` and `add_page` use the check. Done when: a name several pages
   have fails with `Ambiguous` naming their full names, a taken name with `Taken` naming the page, both with the kind
   `name_conflict`, and `.a`, `3.` and `3/4` are refused with their own kind, in tests.
2. **Subpage setting (built).** The four-way setting, `add_subpage` and `plan_pages` follow it; a command and a page of the
   project settings change it and convert the pages in one undo step. Done when: switching from letters to numbers
   renames `3.a` `3.b` to `3.1` `3.2` without moving a page, and undo restores the names, in a test.
3. **Name output.** Minimum length with leading zeros, the identifying page name (the aspects marked identifying in
   the structure settings), sheet number supplement with start number, page counter and the pages per property count
   as properties. Done when: with a minimum length of 3 page `7` reads `007` in a cross reference and a report, and
   the page counter counts the pages of a report in order, in tests.
4. **Translated multi-line description.** The page description joins the translation data of 2.35 and keeps line
   breaks in the title block and the reports. Done when: a description translated into German shows in German in the
   title block with its line break, in a test.
5. **New-page and numbering dialogs.** Clear fields, apply to several pages, keep interval and keep text in
   `PageNumbering`, a preview that marks every clash in red and cannot be accepted while one remains; the same in the
   `renumber_pages` command as a dry run. Done when: a numbering that would give two pages one name shows both rows in
   red and the dialog's apply button stays disabled, in a test of the dialog state.

Each PR has its texts in the four languages and, where possible, the 16 further ones, a changelog fragment, and an
update of `docs/plugins.md` when the external protocol sees it.

## Left out

- The DIN group-wise suggestion of the next name (E-02-023): the next free name stays as `sections::next_page_name`
  gives it.
- Renaming the devices of a page when an identifying property changes: `set_page` does it already (`ops::set_page_structure`).
