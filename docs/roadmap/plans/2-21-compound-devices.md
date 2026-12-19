# Plan 2.21: Compound devices

Roadmap item [2.21](../phase-2-object-model.md#2-21) (M, needs [2.19](../phase-2-object-model.md#2-19)): terminal strips,
multi-level, distributed and accessory terminals, jumpers, plugs. Design:
[domain-model.md](../../architecture/domain-model.md#compound-devices) ("Compound devices", AG-03). Issue #1145. Cited
code is `master` at `555e23083`. EPLAN rows (`E-08-…`) are those of
[08-terminals-plugs.md](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/08-terminals-plugs.md).

Written by lane A.

## Done-when

A terminal strip with multi-level terminals, jumpers and a plug is stored and reloaded, and its checks pass.

## What exists today

- **Strips and plugs are devices by ID.** `Project::strips` and `Project::plugs` are `ByDevice` tables (2.2b PR 2): a
  row sits under the hidden ID of its device, and a rename moves only the tag. A strip with no placed terminal exists
  through its row (E-08-001).
- **Terminals and pins are functions of that device**: placed symbols (`Func::Terminal`, `Func::Plug`) with the strip
  or plug tag and a designation in `label`. This matches EPLAN, where the strip is the main function and its terminals
  are main or auxiliary (E-08-030).
- **The rows inside are keyed by text** (`StripData`, `PlugData`):
  - `order`: designations in manual order (`manual_rank`);
  - `jumpers`: terminal key → jumper number;
  - `jumper_kinds`: number → `JumperKind` (plug-in, saddle, wire, busbar);
  - `levels`: designation → level;
  - `spares`, `manual_accessories`, `pe_rail`;
  - `PlugData::order`: pin designations.

  A renumbering therefore rewrites every table (`strips::renumber`), and macros fill placeholders in them
  (`macros.rs`).
- **Multi-level blocks are derived in two ways** (`strips::terminal_elements`):
  - a level of the strip (`StripData::levels`) puts a terminal on the block of the terminal before it in strip order,
    which has another designation (`1`, `1+`, `1-`, as in E-08-043);
  - a level on the symbol (`SymbolInst::level`, key `3@2`, #1047, #1112) puts it on the block of its own designation.

  `level_problems` reports blocks with more levels than their part and upper levels without a block below.
- **Jumpers** are groups by number. The netlist joins the terminals of a group as whole nodes
  (`strips::jumper_groups`). `strip_jumpers` checks the fit against the part data: no part, too short, accessory in
  between, PE, different levels (E-08-051).
- **Plugs** mate a male and a female pin with the same tag and designation (E-08-097). A counterpart plug with another
  tag is not possible (E-08-098). `plugs::problems` reports pins placed twice and more pins than the parts have.
- **Accessories** (end brackets, end plates) are derived from the terminal part's data, or left out with
  `manual_accessories` (E-08-067). There are no distributed terminals (E-08-057), no independent areas (E-08-031) and
  no strip or plug definition object (E-08-011, E-08-095).
- **2.19** gives a symbol `function` (a further placement) and `auxiliary`. Further placements are single-line or
  overview only (`can_be_placement`), and `multi_line` is not `repeatable`.
- **Open PRs nearby:**
  - #1091 (2.43): connection point IDs are the symbol ID plus a point number, with `jumper_kinds` as a point attribute.
  - #1092 (2.22): `select_part`. The `part_refs` rows with `accessory_of` are a follow-up there.
  - #1139: `StripData::same_number`.
  - #1094: strip reports from shipped definitions.
  - #1143: discriminators of the built-in checks.

## Design decisions

1. **Terminals are functions of the strip device**, as in EPLAN (E-08-030). A terminal block, EPLAN's terminal device
   (E-08-035), is a group of level functions, not a device row of its own, and none is planned (decision A below).
   The bill of materials, the device index and the `ByDevice` readers stay as they are.
2. **Order and membership by hidden ID, on the function.** The function row of domain-model.md has `level` and
   `sort_key`; until functions have rows (3.25) they are on the symbol, as 2.19 put `function` there:
   - `SymbolInst::sort_key` gives the order among the functions of the strip or plug. It is a text key
     (`openecraft_base::sort_key`) of [manual order](../../architecture/object-model.md#manual-order). An empty key
     ranks by designation, as `manual_rank` does today.
   - `SymbolInst::level` stays as it is (#1064, #1112).
   - `SymbolInst::block` is the hidden ID of the function the block stands on (0: it starts a block or stands alone).
     One field holds both of today's derivations, so a sort, a renumbering or a renamed designation cannot change
     which terminals form a block. E-08-039's rule (adjacent, levels rising) becomes a check, not the definition.

   A move or a renumbering then changes no table: `renumber` writes designations only.
3. **Jumpers are links between connection points.** `StripData::jumpers` becomes a list of
   `Jumper { a, b, kind }`:
   - `a` and `b` are the point IDs of #1091 (symbol ID plus point number). Point 0 stands for the terminal as a whole,
     which is what a converted jumper joins today.
   - A jumper over n terminals is a chain of n-1 links (domain-model.md). Jumper numbers are derived from the chains in
     strip order, as `renumber_jumpers` numbers them today, so reports and the strip window keep showing numbers.
   - The kind moves from the number onto the link.

   E-08-053's `≠` still holds: a link names its ends by ID, so inserting a terminal between them does not move the
   ends. The kinds stay those of the code (`JumperKind`, the `rail` code). domain-model.md's `fixed` is replaced by
   them (E-08-046 names five EPLAN kinds; switching jumpers are F08.8).
4. **Plugs get a counterpart.** `PlugData::mate` is the device ID of the counterpart plug, set on both by
   `couple_plugs` and cleared on both by `uncouple_plugs` (E-08-098). Pins of a plug and its counterpart with the same
   designation mate. Mating by the same tag (E-08-097) stays the default. Pin order uses `sort_key`, as terminals do.
5. **The read surface stays.** Front ends, reports (#1094) and commands keep calling `strips::{terminals, rows,
   strip_layout, strip_jumpers, jumper_groups, level, …}` and `plugs::{pins, rows, …}`. Commands keep their
   parameters (`set_terminal` with `jumper` and `level`, `move_terminal`, `set_jumper_kind`), so tags and
   designations come in and IDs go into storage. A guard in `conventions/tests.rs`, like 2.19 PR 2's, refuses reads
   of `StripData::order` and `PlugData::order` outside their upgrade (`model.rs`, `model/ops.rs`,
   `model/terminal_order.rs`, and `macros.rs` for older clips); PR 2 and PR 4 add `levels` and `jumpers` to it.
6. **Conversion on open, written in format 11.** Format 11 is still unreleased (`NEWEST_FORMAT`, versions.md). One
   upgrade step turns the text keys into IDs:
   - `order` becomes sort keys;
   - each strip level becomes the symbol's `level` with `block` set to the block it joined;
   - number groups become chains in strip order with their kind;
   - `PlugData::order` becomes sort keys.

   A key several symbols share (one terminal drawn twice) takes the first symbol in schematic order. Every
   `StripData` field is carried over, including #1139's `same_number`. `file_format` gives 11 to a project with a
   sort key, a block or a jumper link, so an old project's next save is in format 11, as with 2.20's wire numbers. If
   0.1.7 ships first, the next number is used.
7. **Distributed terminals, accessories and areas: model only.** These rows are recorded in domain-model.md and built
   by their phase 4 items, because they collide with merged and open work:
   - **Distributed terminals** (F08.9): a piece is a placement of the terminal function with a `piece` index. That
     needs `multi_line` repeatable for terminals, pieces that join nets and show a subset of the points (E-08-057,
     E-08-058). Today a further placement is never analysed and has no points of its own (2.19, #1091).
   - **Accessories** (F08.4): an entered accessory needs 2.22's `part_refs` with `accessory_of`, which #1092 defers.
   - **Areas** (F08.5): `area_start` follows when function templates reach terminals.
8. **Checks** stay in the built-in entries `terminal_strips_and_plc` and `plugs`, and findings name their objects
   (`Issue::about`, 2.34). They cover AG-03's invariants:
   - the levels of a block run 1 to n without a gap;
   - a block member stands in the strip and next to its block;
   - a jumper end exists and lies in the strip;
   - a chain has no cycle;
   - both ends accept the jumper's kind (`jumper_kinds`, #1091);
   - a counterpart is a plug and is coupled both ways.

   domain-model.md drops "the same designation on every level": EPLAN allows it but does not require it (E-08-043,
   #1064).

## Pull requests

### PR 1: Terminal order by ID (M)

- `SymbolInst::sort_key` for terminals and pins. The upgrade step from `StripData::order` and `PlugData::order`.
  `terminals`, `pins`, `move_before`, `move_pin`, `step`, `sort` and `renumber` work on keys. `renumber` no longer
  rewrites the order.
- The upgrade also runs on revisions, parked options and baselines, and on older clips and macros when pasted.
- Paste and macros (`macros.rs`, `transfer.rs`, `ops.rs` clips) put the pasted terminals and pins after those already
  there, in their own order, keeping #361's regression test. A key is text on the symbol, so the client ID
  renumbering of a working copy, the merge of `storage/merge.rs` (the key merges as a field of the symbol) and the EPR
  import (which writes no order) need no change.
- The guard of decision 5 for `order`. `file_format` and versions.md.
- After #1139 merges.
- Tests:
  - an old file's strip and plug keep their order after opening and after save and reload;
  - a move changes one key;
  - renumbering keeps the order;
  - a macro inserted twice keeps the order of each copy.

### PR 2: Multi-level blocks by ID (M)

- `SymbolInst::block`. The upgrade step from `StripData::levels` and from symbol levels; `levels` goes.
  `terminal_elements`, `order_blocks`, `set_level` and `set_key` read and write `block`. `set_designation_level` goes,
  together with the strip-level rule of `set_level`.
- The level checks of decision 8.
- Tests:
  - `strip_layout` and the blocks are identical before and after the upgrade for the demo strip, the #1047 project
    (`1`, `1@2`, `1@3`) and a strip-level block `1`, `1+`, `1-`;
  - a sort or a renumbering keeps the blocks;
  - a gap in the levels and a member away from its block are reported.

### PR 3: Plug counterparts (S)

- `PlugData::mate`. The commands `couple_plugs` and `uncouple_plugs` in the built-in plugin `plugs`, typed, one undo
  step for both plugs. `get_plug` shows the counterpart.
- The netlist and `plugs::rows` mate the pins of a plug and its counterpart by designation. Only plugs coupled both
  ways mate.
- A copy into another project (`transfer`), clips and macros drop `mate`. Deleting a plug leaves its counterpart's
  `mate`, reported by the check until it is uncoupled.
- The checks of decision 8. Texts in four languages, docs/plugins.md, a changelog fragment.
- Tests:
  - a male `-X2` and a female `-X3` coupled join the potential pin by pin, and uncoupling separates them;
  - coupling to a terminal strip is refused;
  - a counterpart coupled one way only is reported.

### PR 4: Jumpers as links (M)

- After #1091 and #1143. `Jumper { a, b, kind }` with point IDs. The upgrade from number groups. `jumper_groups`,
  `strip_jumpers`, the netlist and the reports read chains; numbers are derived.
- `set_terminal jumper=N` joins the chain shown as N, and 0 leaves it. `renumber_jumpers` stays as a command that
  changes nothing.
- The jumper checks of decision 8. Texts in four languages, a changelog fragment.
- Tests:
  - the nets of every example are the same before and after the upgrade;
  - removing a middle link splits a chain into two numbers;
  - a cycle, a deleted end and a kind the point refuses are reported.

### PR 5: Done-when and parity (S)

- A test builds `-X1` with two three-level blocks (`1`, `1+`, `1-`), a plug-in chain and a wire jumper, and a plug
  `-X2` coupled to `-X3`. It saves the project as a file and as a project folder, reloads it equal, and runs the
  checks with no finding.
- `get_strip` lists blocks and jumper links by key, through the command line and MCP. The example of
  `sample::EXAMPLES` with strips gets a multi-level block and a coupled plug, and `sample/tests.rs` stays clean.

## Order and parallelism

- PR 1, then PR 2 (both change `strips.rs`).
- PR 3 is independent of them and can run in parallel.
- PR 4 needs #1091 and #1143, and PR 1 for the keys of the chains.
- PR 5 comes last.
- Lane C's 2.19 PR 5b (editor) touches no strip code.

## Risks

- **Many readers of `StripData`** (27 files outside tests): the read surface of decision 5 and the guard keep the
  change inside `strips.rs` and `plugs.rs`. The copy paths (paste, macros, transfer, working copy, merge) are the
  ones that break silently, and each gets a test.
- **Deleting a terminal.** With text keys, a terminal deleted and drawn again with the same number got its jumper and
  place back. With IDs it does not: deleting a terminal deletes its links (decision B).
- **Projects with jumpers to a key drawn twice** convert to the first symbol. The duplicate is already reported (E-08-004).
- **External plugins** read the project as JSON. If `order`, `levels` and the jumper map change shape there, that
  breaks them; the exchange form moves to IDs with an `API_VERSION` raise (decision C).
- **Format 11 is shared** with 2.19 and 2.20. If 0.1.7 is released first, the conversion takes the next format.

## Decisions

Decided by the maintainer on #1148:

- **A. Terminals are functions of their strip device**, just as in EPLAN (E-08-030). This is permanent: no later step
  gives a terminal block a device row of its own. domain-model.md's "Compound devices" is corrected to match.
- **B. Deleting a terminal deletes its jumper links** in the same undo step. A terminal in the middle of a chain (`a-b`,
  `b-c`) leaves `a-c` when deleted (PR 4).
- **C. The exchange form for external plugins and MCP uses IDs only.** `API_VERSION` is raised once, from 1 to 2,
  by the first PR of 2.21 that changes the exchange form (PR 1: `sort_key` on the symbols; PR 3: the plug rows); the
  later ones keep 2 while it is unreleased (`docs/plugins.md`).
- **D. Distributed terminals, entered accessories and independent areas** stay with F08.9, F08.4 and F08.5; 2.21
  fixes only their model.
