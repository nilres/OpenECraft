# Plan F03.1: Project structure schemes

Roadmap item [F03.1](../phase-4-parity/03-structure.md#f03-1) (L). Reference rows E-03-001, E-03-004, E-03-005, E-03-011
and E-03-026 of the EPLAN reference.

## Done-when

The project says for pages and for each kind of device which structure aspects identify, which only describe and which are
not available; narrowing it is refused while two pages would get one full name, naming at most 10 of them; describing aspects
keep their value; the change is one undo step.

## Decisions

1. **`Structures::describing`** holds the keys of the aspects and page aspects that only describe a page. Empty (every
   project so far) is today's behaviour, and nothing is written then. The aspects of the project (`Structures::aspects`)
   stay the list of the available ones.
2. **The name of a page in its project** is `Project::page_designation` / `Project::page_full_name`. The functions of the
   same name in `structure` take a page alone and write every aspect; they stay for places without a project (rights,
   conflicts between two states).
3. **Devices inherit all aspects of their page**, describing ones too, until they have schemes of their own (PR 2): a tag
   never changes because of the page scheme.
4. **No reordering** of the aspects in this item; it belongs to 2.15.

## PRs

1. **Pages.** The setting, the full name in lookup, cross references, page numbers, reports and exports; the command
   `set_structure_aspects` with `describing`; a row in the structure management.
2. **Devices.** A scheme each for general devices, terminal strips, cables and device boxes
   (`Structures::device_schemes`). A stored tag holds only the aspects that identify its device, so everything that joins
   by the tag stays as it is; a describing aspect is read from the place of the main function. Changing a scheme
   renames the devices of the kind in the same step (`device_schemes::set`).
3. **Copies.** Copied pages keep a describing aspect and lose one that is not available (with F03.6).
