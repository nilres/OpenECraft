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
- DXF and DWG texts are written and read 1:1 at their height; the baseline follows ISO.
- Readability limits are project properties, settable at the project or a level above, 0 turns one off:
  `min_text_height_floor` (default 1.0 mm, an error below it) and `min_text_height` (default 1.8 mm, the smallest ISO 3098
  height, a warning below it). `text_clearance` (off by default) is the least gap between the texts of two items.
  Qualifiers drawn inside a symbol (`I>`, meter letters) only have to stay above the floor.
- A project made before this change asks once, on opening, how to carry its sizes over: scale by 1.25 x 0.718 so
  texts print as before, scale and round to 0.1 mm, or keep the values (prints about 11 % larger). The answer is one
  undo step and is stored in a project marker (`iso_text_heights`); the command `upgrade_text_heights` does the same
  for the command line and MCP, with a report.
- Never reintroduce a bare font factor: every text size goes through the shared conversion.

## Consequences

- Positive: one meaning of a size in every output and in every exchange format; limits that can be checked against a
  standard; checks and agents reason on millimetres of paper.
- Negative: stored values keep their number but print about 11 % larger; the examples and generated projects were made
  to fit it; old projects need the one-time answer.
- Rules out: an em-box or font-relative size as a stored value; a per-font factor in the renderers.

## Alternatives considered

- **Keep the em box and add a capital-height limit.** No migration, but the same value stays different in each font and
  the limits cannot be stated in the unit of the standard.
- **Both, as a project option.** Tried and dropped: the em option only scaled the glyphs, not the layout of the text.

## Links

- Pull requests: [#906](https://github.com/nilres/OpenECraft/pull/906) (limits), [#1140](https://github.com/nilres/OpenECraft/pull/1140) (ISO heights)
- [Decision D-T1](../roadmap/decisions.md#d-t1); [F15.9](../roadmap/phase-4-parity/15-checks.md#f15-9)
- Not covered by the EPLAN reference: it has no row for the text height basis or a readability check class.
