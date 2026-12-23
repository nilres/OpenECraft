# ADR 0019: Text sizes are ISO 3098 capital heights

| | |
| --- | --- |
| **Status** | Proposed 2026-12-19 (the change is merged in #1140; awaiting the maintainer's sign-off) |
| **Roadmap item** | [D-T1](../roadmap/decisions.md#d-t1), row [F15.9](../roadmap/phase-4-parity/15-checks.md#f15-9) |

## Context

A text's stored size had no fixed meaning: the screen and the exports multiplied it by a font factor (`size * 1.25`) and
the em box of the font decided how high the capitals were, so the same value printed at different heights in
different fonts. DXF and DWG carry the capital height (group 40), so every exchange had to convert. The readability
check of [#813](https://github.com/nilres/OpenECraft/issues/813) needs a limit that means something on paper: ISO 3098
names the smallest nominal heights of lettering for technical drawings.

## Decision

- The stored size of a text is the **nominal height h of ISO 3098, the height of its capitals in mm**. Screen, SVG, PDF
  and DXF/DWG draw it the same in every font (`openecraft_base::text_height`, the capital height of each font). The
  em-box basis and the font factor are gone.
- DXF and DWG texts are written with their size as the text height (group 40) and stand on the baseline the screen
  draws ([#1417](https://github.com/nilres/OpenECraft/pull/1417)). The import takes the height times the import scale as
  the size, at least 1.0 mm.
- The limits of the check `readability` are project properties, settable at the project or a level above, 0 turns one off:
  `project.min_text_height_floor` (default 1.0 mm, an error below it) and `project.min_text_height` (default 1.8 mm, the
  smallest ISO 3098 height, a warning below it). `project.text_clearance` (default 0, off) is the least gap between the
  texts of two items. Qualifiers drawn inside a symbol (`I>`, meter letters) only have to stay above the floor.
- For a project made before this change the editor asks whoever may edit it, on opening, how to carry its sizes over:
  scale by 1.25 x 0.718 so texts print as before, scale and round to 0.1 mm, or keep the values (prints about 11 %
  larger). The answer runs the command `upgrade_text_heights` (`mode`: `scale`, `scale_round` or `keep`), one undo step
  that also sets the project marker `project.iso_text_heights`; the marker does not record which mode was chosen. The
  command line and MCP do not ask: opening such a project names the command. A marked project is left as it is.
- Never reintroduce a bare font factor: every text size goes through the shared conversion.

## Consequences

- Positive: one meaning of a size in every output and in every exchange format; limits that can be checked against a
  standard; checks and agents reason on millimetres of paper.
- Negative: the same number prints about 11 % larger than before; the examples and generated projects were made
  to fit it; old projects need the one-time answer.
- Rules out: an em-box or font-relative size as a stored value; a per-font factor in the renderers.

## Alternatives considered

- **Keep the em box and add a capital-height limit.** No migration, but the same value stays different in each font and
  the limits cannot be stated in the unit of the standard.
- **Both, as a project option.** Tried and dropped: the em option only scaled the glyphs, not the layout of the text.

## Links

- Pull requests: [#906](https://github.com/nilres/OpenECraft/pull/906) (limits), [#1140](https://github.com/nilres/OpenECraft/pull/1140) (ISO heights),
  [#1417](https://github.com/nilres/OpenECraft/pull/1417) (DXF and DWG texts on their baseline)
- [Decision D-T1](../roadmap/decisions.md#d-t1); [F15.9](../roadmap/phase-4-parity/15-checks.md#f15-9)
- Not covered by the EPLAN reference: it has no row for the text height basis or a readability check class.
