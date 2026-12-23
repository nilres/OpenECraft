# Plan 2.49: Macros are component classes

Roadmap item [2.49](../phase-2-object-model.md#2-49) (L, needs [2.3](../phase-2-object-model.md#2-3),
[2.7](../phase-2-object-model.md#2-7), [2.48](../phase-2-object-model.md#2-48) and
[3.4](../phase-3-project-file.md#3-4)). Issue [#1556](https://github.com/nilres/OpenECraft/issues/1556). Decided in
[ADR 0017](../../adr/0017-macros-as-component-classes.md), accepted 2026-12-22; the records are those of
[configuration.md](../../architecture/configuration.md#model), as far as a macro needs them.
[2.24](../phase-2-object-model.md#2-24) extends them with rules, slots, child macros and generation, and is not planned
here.

Written by lane A. Cited code is `master` at `6b56b7b61`.

## Done-when

1. A socket outlet macro placed as single becomes triple with USB in Properties, with its tag and wires kept (PR 3 by
   command, PR 5 in Properties).
2. An existing macro inserts unchanged (PR 1).
3. An imported EPLAN macro with variants A to D becomes one parameter with four values (PR 4).

## What exists today

- **The macro.** `Macro` (`crates/openecraft-design/src/macros.rs`) has a name, a category, a `kind` (window or page), its
  items as a `Clip`, further `variants` with a clip each, `value_sets` and the property definitions it needs. The
  library is a JSON file of the application (`MacroLibrary`), not a part of the project.
- **Placeholders.** `{MOTOR}` in tags, texts, function texts, designations, part numbers and wire data is replaced as text
  when the macro is inserted (`Macro::resolve`). A name may have capitals, spaces and dots. A value nobody gave leaves
  the braces.
- **Value sets.** `ValueSet` is a name with values. Picking one fills the fields, and every value can still be changed. It
  is a preset, not a rule.
- **Variants.** Each is a drawing of its own, chosen by name before inserting (`Macro::with_variant`).
- **The placed macro.** A window macro leaves a `MacroBox` on its page (`crates/openecraft-model/src/model/macro_box.rs`):
  name, variant, values, the IDs of its items and a fingerprint of the content. A page macro leaves none.
- **Updating.** `macro_boxes::update` deletes the items of a box and pastes the new ones. It finds the tags again by symbol
  and place. Texts edited by hand are lost, as [plan 3.9](3-9-macro-update.md#risks) says.
- **Symbols with inputs** (2.48). The values of a placed symbol are in its key (`inst_socket_outlet?outlets=3&usb=true`).
  `symbol_inputs::set_symbol_inputs` changes them, keeps points and wires, and refuses to take away a wired point.
- **EPLAN import.** `import_ema` reads every variant of a file and returns one macro for each
  (`macros::eplan_window`), and none for a variant that is a single symbol. Placeholder objects are read as records
  (`symlib/ema/placeholder.rs`) and not used.
- **The name `macro` is taken** in the project library: it is the kind of the panel layout macros
  (`crates/openecraft-core/src/storage/library.rs`).

**The gaps.** A placeholder reaches texts only, not a symbol input or a number property. Nothing says which values go
together, so a part and a drawing can disagree. A placed macro cannot be changed, and the project does not hold the macro
it was made from.

## Design decisions

1. **The present records are extended; there is no second macro.** `Macro` is the class, `MacroBox` the instance. Every new
   field is left out of the file when empty. A macro with any of them is called a class in the code; every other one
   takes the path it takes today.
2. **Parameters** are a list on the macro. The kinds are `bool`, `number` (also with a unit), `text` and `part`; `values`
   makes a choice list. The rules for names, numbers and choices are those of symbol inputs
   (`symlib::inputs`, `SymbolInput::check`). A reference to a macro comes with child macros (2.24).
3. **A variant is a value.** The parameter `variant` chooses the drawing. A macro with variants has it without writing it down,
   as a choice of its variant names. A binding can compute it from other parameters.
4. **Placeholders stay, and read parameters too.** `{outlets}` in a text shows the value of `outlets`. A placeholder without a
   parameter is a free text as today. Nothing is converted: names such as `{MOTOR 1}` are no words of the format
   language and could not be parameters.
5. **Bindings** write one property of one child from an expression in the format language over the parameters:

   | Child | Property | Writes |
   | --- | --- | --- |
   | A symbol | `input.usb` | An input of the symbol |
   | A symbol | `part` | The main part of its device |
   | A symbol | `function.function_text`, `device.description`, any key of the property list | That property, checked as when it is typed |
   | A text | `text` | The text |
   | None | `variant` | The drawing |

   A binding wins over a placeholder in the same text. An input without a binding takes the parameter of the same name
   (ADR point 5), then the value the symbol was saved with, then its default.
   Wires have no property keys: their colour, cross-section and core take placeholders.
6. **Combinations** are rows of values with a part. When there are rows, only their values can be placed. A row need not name
   every parameter; one it leaves out is free. The part of the row is read as `part` in bindings. Without a binding of
   `part` it goes to the device of the macro if there is only one.
7. **Values are completed in a fixed order,** and nothing is guessed:
   1. the values somebody gave;
   2. if one row is left that has them, the other values of that row;
   3. else the defaults, if one row is left with them.

   If no row is left, the values are refused. If several are left, the message names the parameters that must be given.
   A parameter the row leaves free, and every parameter without rows, takes its default; without a default it is refused.
8. **Presets are the value sets of today.** `value_sets` is the field for both: a name with values. No new field, and every
   value set there is shows up as a preset.
9. **An instance stores the values somebody gave,** not those that follow. A default or a row that changes in the class then
   reaches the instance when it is updated. This is `config_value` with the source `user`; `default` and `rule` are
   derived.
10. **Children have keys.** A key is a word such as `k1` or `k1_2`, stored on the macro beside its drawing with the kind and
    the ID of the item in the clip. Clip IDs alone will not do: pages read from EPLAN count symbols, texts and graphics
    each from 1, and saving a macro again gives new IDs. The same key in two variants is the same child. When a macro is
    saved again, keys follow by symbol and place, then by symbol where only one is left.
11. **The fingerprint** covers the parameters, bindings, rows and keys only if there are any, so the boxes there are stay
    current.
12. **The project keeps the macros it uses** (PR 2), as the library kind `component_class`. Changing a value must work without
    the library of the computer it was placed on. Only macros with parameters are kept, so other projects do not grow.
13. **A change of value edits in place** (PR 3). It is not delete and paste. The new result is compared with the old one by
    child key, everything that would be refused is collected first, and then the change is written as one step.

## Data model

The socket outlet, as its file has it (`clip` left out):

```json
{
  "name": "Socket outlet",
  "parameters": [
    {"name": "outlets", "kind": "number", "default": "1", "values": ["1", "2", "3", "4"]},
    {"name": "usb", "kind": "bool", "default": "false"}
  ],
  "children": {"x1": {"kind": "symbol", "item": 1}},
  "bindings": [
    {"child": "x1", "property": "function.function_text", "value": "if(usb, \"Socket with USB\", \"Socket\")"}
  ],
  "combinations": [
    {"values": {"outlets": "1", "usb": "false"}, "part": "SO-1"},
    {"values": {"outlets": "3", "usb": "true"}, "part": "SO-3U"}
  ],
  "value_sets": [{"name": "Triple with USB", "values": {"outlets": "3"}}]
}
```

`outlets` and `usb` reach the symbol because its inputs have the same names. The preset gives `outlets` only: one row has
it, so `usb` and the part follow.

| Record of configuration.md | Here |
| --- | --- |
| `class`, `parameters` | `Macro`, `Macro::parameters` |
| `children` with parameter bindings | `Macro::children`, `Macro::bindings` |
| `config_instance` | `MacroBox` (its macro, variant, fingerprint and items; from PR 3 its children by key) |
| `config_value` | `MacroBox::values` |
| `extends`, `interfaces`, `enable`, `slots`, `outputs`, `config_pin`, `config_generation` | Not here: 2.24 |

The class and the instance keep their present place in the files. 2.24 can add its fields to both; an instance that makes
pages needs a place outside a page, which 2.24 has to decide.

## Older files

- **Macro libraries** load and save as they are, byte for byte, and existing macros insert the same items.
- **A library with parameters in 0.1.7:** the macro file has no version. 0.1.7 reads it, ignores the parameters and drops
  them when it saves its library. The changelog says so. A version in the file would not help, since 0.1.7 does not
  look for one.
- **Projects.** PR 1 changes nothing in the project file. PR 2 and PR 3 add fields. Every project is written in format
  2026.12.22 already (`NEWEST_FORMAT`), which is not released and which 0.1.7 refuses, so no new format is needed
  if both are merged before that release. After it, a project with a class or an instance needs the next format.
- **Boxes placed before** have no children by key. The first change of a value finds them by symbol and place (decision 10).

## Speed

A macro without parameters takes no new step besides the test that it has none. A macro is resolved when it is inserted
or changed, never when a page is drawn. Not measured yet; PR 3 holds a change of value of a macro with 50 children in a
project of 1,000 pages to 200 ms with a test (`openecraft_base::timing::limit`).

## Pull requests

### PR 1: Parameters, bindings and combinations of a macro (M)

- The records in `openecraft-model`, their evaluation in `openecraft-design` (`macro_class`), used by every way a macro is
  inserted: the command, the editor, the Insert center, the configurator, the pre-planning and the update of boxes.
- The command `define_macro` gives a macro parameters, bindings, rows, presets and names of children, checks them and lists
  its parameters. `insert_macro` takes parameters in `values`, and a `preset`.
- The fields for placeholders in the macros pane list the parameters too. A macro saved over one with parameters keeps them.
- Done when: a socket outlet macro inserts as single and as triple with USB, each with its drawing and part; values without
  a row are refused; every macro without parameters gives the same clip, file and fingerprint as before.

### PR 2: The project keeps its macros (M)

- `Project::component_classes` with the library kind `component_class`: files, IDs, hashes, merge and `sync_library`. `Macro`
  moves to `openecraft-model`. Inserting a macro with parameters stores it; a newer one in the library is offered with
  its differences.
- Done when: a project with such a macro opens on a computer without the library and still has it, from a folder and from a
  file; a project without one is written as before.

### PR 3: The placed macro stays live (L)

- `MacroBox::children`, by key; a copied page maps them to its own items. A page macro with parameters gets a box too.
- The command `set_macro_values`: inputs, parts, properties and variant change in place, in one step. Children with the same
  key keep tag, wires, connection points and texts edited by hand. A change that takes a wired point is refused, and the
  message names the wire.
- The check `macro_values`: values the class does not take, rows that are gone, children that are missing.
- Done when: the single outlet becomes triple with USB by command, with tag and wires kept; the way back is refused while a
  wire ends at a point that would go; undo gives the first state.

### PR 4: EPLAN variants and value sets (M)

- The variants of one representation type in a file become one macro with the parameter `variant`. Value sets of placeholder
  objects become rows, their variables parameters, their assignments bindings.
- Done when: a file with variants A to D gives one macro with a parameter of four values, and a value set gives its row.

### PR 5: Properties and Insert center (M)

- Properties shows the parameters of a placed macro as fields and offers only values that have a row. The Insert center shows
  presets below their macro. "Window macro" and "page macro" become "macro" in the texts.
- Done when: the first point of the item's done-when, as a harness test in Properties.

### PR 6: Parameters in the macros pane (M)

- Parameters, bindings, rows and presets are edited in the pane, with a preview of any combination. Documentation in four
  languages.
- Done when: the socket outlet macro of this plan is made in the pane without editing JSON.

PR 2 and PR 4 need PR 1 and can be reviewed in either order. PR 3 needs PR 2, PR 5 needs PR 3, PR 6 needs PR 1.

## Not in this item

| Work | Where |
| --- | --- |
| Child macros, rules with several outputs, slots, inheritance, generated pages | [2.24](../phase-2-object-model.md#2-24) |
| Filter of the value set dialog, several placeholders at once, layers of placeholders | [F12.3](../phase-4-parity/12-macros.md#f12-3) |
| Macros of several pages, handle on save, macros from DXF and DWG, export to EPLAN files | [F12.1](../phase-4-parity/12-macros.md#f12-1), [3.22](../phase-3-project-file.md#3-22) |
| A command that disconnects the wires of a removed point and goes on | ADR 0017, point 9: later |

## Assumptions

Open for the maintainer. The pull requests take the recommended answer.

1. **Are today's value sets presets or rows?** Example: the set "Pump 1.5 kW" fills `{KW}` and `{PART}`, and a user then types
   another part. Recommended: presets, so this still works. As rows, that part would be refused in macros that exist.
   Value sets from EPLAN files become rows, as the roadmap says.
2. **What happens with values that have no row?** Example: rows exist for one outlet without USB and three with USB; somebody asks
   for two. Recommended: refused, with the values that are possible. The other way places the drawing without a part
   and lets a check report it.
3. **May a value follow from the others?** Example: `outlets` is set to 3, and only one row has 3, with USB. Recommended: yes, USB
   follows, although its default is no. The other way refuses until `usb` is given too.
4. **Is the value stored that followed?** Example: as above; later a row for three outlets without USB is added to the class.
   Recommended: no; updating the instance then takes the default, no USB. Storing it keeps USB, but then nobody can tell
   a choice from a consequence.
5. **What if a bound property was changed by hand?** Example: the function text is bound to `usb`, and somebody typed "Kitchen".
   Recommended (PR 3): "Kitchen" stays until a change of value gives the binding another result, and the answer of the
   command lists it. The other way never overwrites it, and then the text can say "without USB" at an outlet with USB.
6. **May an input fed by a parameter be set at the symbol?** Example: `set_symbol_inputs` with `outlets=2` on the outlet of a
   macro. Recommended (PR 3): refused, naming the macro, since the next change of the macro would undo it. The other way
   changes the parameter of the macro instead.
7. **Which macros does the project keep?** Example: a project with 40 placed macros, two of them with parameters. Recommended
   (PR 2): those two. Keeping all would let every box be updated without the library, but every project would grow.
8. **Does saving a box over a macro with parameters keep them?** Example: a user moves a text in the placed outlet and saves the
   box to the library. Recommended: yes; the drawing is replaced and the parameters stay. A binding whose child is gone
   stays in the macro and is reported when the macro is used.
