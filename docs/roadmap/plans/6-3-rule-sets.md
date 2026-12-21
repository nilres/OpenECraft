# Plan 6.3: Rule sets as data, with grid-operator rules for enclosures

Roadmap item [6.3](../phase-6-beyond.md#6-3) (#265, claimed in #1257). Cited code is `master` at `e2a341af7`.

## Goal and done-when

A rule set loaded from a file flags a sample enclosure that breaks a grid-operator rule (6.3).

## Current state (`master`)

- **Rule sets as data** (`openecraft_design::rules`, data in `openecraft_model::model::rules`): built-in libraries
  of standards and customer rule sets that tighten limits and add checks "every item of a scope that meets `when`
  must meet `require`" (scopes project, pages, devices, parts, cables, connections, potentials). Customer rule
  sets are JSON (`rules::import` / `export`), stored as library items (`library/general/rule_set/`), edited in the
  editor (*Rule sets and verification*) and through the command `rule_sets`; the results are part of the project
  check and the report *Rule set verification*.
- **Grid operator rules** (`openecraft_core::grid`, #265 closed by the meter cabinet wizard): national profiles and
  the additions of grid operators as JSON (`data/grid/*.json`, `import_grid_profiles`, the parts server library
  `grid_operators`) with the fixed fields of `Requirements`; the check *Grid operator rules* (`grid::problems`)
  compares the meter cabinets with them.

Missing: a rule-set check cannot look at an enclosure, and a grid operator profile cannot carry a rule beyond the
fixed fields of `Requirements`. Both are closed below; nothing of the above is rebuilt.

## Pull requests

| PR | What | Done when |
| --- | --- | --- |
| 1 | Scope `Enclosure` of rule-set checks: size, part and its technical data (`tech:<name>`), the field grid of the panels (`panels`, `meter_places`, `mountings`, `reserve_places`, `control_places`, `module_spaces`, `apz`, `rfz`, `networks`) and the project's `grid_country` and `grid_operator`; rooms are left out. Sample file `examples/rule-sets/grid-operator-meter-cabinets.json`; docs (four languages) and changelog | The sample file, read from disk and imported, flags the meter cabinet of the wizard with 3-point meters as an error of the project check and passes the one with plug-in meters (`project_wizard::a_grid_operator_rule_set_file_flags_the_meter_cabinet`); the item fields in a unit test of `rules` |
| 2 | Grid operator profiles carry rule-set checks (`Profile.checks`, the operator's after the national ones), run by the check *Grid operator rules* for the profiles in effect, kept by `import_grid_profiles` / `export_grid_profiles` and the parts server library | A profile file with a check of scope `Enclosure` imported through `import_grid_profiles` flags the sample cabinet only while its operator is the project's, in a test through `Plugins` |
| 3 | The editor's condition editor offers the fields of the scope with a hint for `tech:`; the rule-set file format (scopes, fields, operators) documented with the sample in `docs/features/calculations.md` and its translations | The field list of every scope is shown by the editor (test of `Scope::fields` against the item fields of a sample project), the documents pass the translation tests |

## Risks

- A rule set with scope `Enclosure` cannot be read by earlier versions (unknown enum variant); the item file of
  the rule set is refused there like other newer items.
- The field grid is summed over the panels of an enclosure; a rule per panel (one meter place per panel) is not
  expressible until a scope `Panel` is needed.
