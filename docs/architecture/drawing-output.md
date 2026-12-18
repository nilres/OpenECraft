# Drawing output

How revisions are marked on drawings, how layers and plot styles colour the output, and where the graphic objects take
their specification from.

## Revision marking

Every change since a revision is known exactly, per object and per property, by comparing the project with the
snapshot of that revision, which clean-up of the history always keeps. Revised content therefore never has to be
marked by hand; a **revision style** says what happens to it.

**A revision style** is a library item of a standard, so a company or a client sets it once. It has one rule per kind
of change, and the rules can differ per kind of object:

| Kind of change | What a rule can do |
| --- | --- |
| Added objects | Colour, line type, line weight, layer, plot style; a cloud around them; a revision marker (a triangle with the revision index) beside them |
| Changed objects | The same, for the whole object or only for the changed property texts |
| Deleted objects | Show them as outlines where they were, struck through, or not at all |
| Moved objects | Treat as changed, or ignore when only the position changed |
| Changed pages | A marker in the title block or the page margin, an entry in the revision overview |

- **Per kind of object:** a rule can apply to all objects or only to some kinds, such as connections, device tags or
  property texts, so a style can, for example, colour changed wires red, cloud changed devices and only mark pages
  whose plot frame changed.
- **Against which revision** is chosen per output: the last released revision by default, or any other.
- It applies to the screen, PDF, print and DXF alike, because it is drawn through the `Draw` trait, and a plot style
  can keep the revision colours when everything else is printed black.
- Releasing a revision starts the marking anew; the revision overview and the title block list the revisions as
  today.

## Layers and plot styles

A layer manager as in AutoCAD decides how objects look, and plot styles decide how they come out on paper:

- **Layers** have a colour, line type, line weight, text style, transparency and plot style, and can be visible,
  printed or locked. Every object takes its look from its layer unless it sets its own.
- **A default layer per kind** ([E-02-099](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/02-pages.md)): symbol graphics, connections, each kind of property text, cross
  references, plot frames and so on each have one, so all projects of a company look the same. Layers are library
  items of a standard.
- **Plot style tables** are library items of two kinds: colour-dependent tables (like AutoCAD's CTB), which map
  each colour to the colour, grey level and line weight on output, and named tables (like STB), whose styles are
  assigned to layers or objects.
- **Colour, grey or black and white per output:** a table chooses what keeps its colour and what does not, for
  example everything black except the revision marking and the safety circuits, or everything grey except the new
  work.
- AutoCAD `.ctb` and `.stb` files can be imported. The screen can preview the plot style, and PDF, print and DXF
  use it.

## Graphic objects specified after IFCCAD

The free graphics of a page (shapes, texts, dimensions, pictures, and what [F02.17](../roadmap/phase-4-parity/02-pages.md#f02-17)
adds to them) are specified from three sources, in this order:

1. **EPLAN's behaviour** decides which kinds of object and pen property exist and how they act on a page, so EPLAN
   users find what they expect and EPLAN projects import without loss.
2. **The DXF / DWG entities and the [IFCCAD](https://open-aec.com/ifccad/) profile** of the OpenAEC Foundation together
   give the fields, defaults and edge cases. DXF / DWG is what every CAD tool meets at and what `openecraft-dxf` and
   `openecraft-dwg` read and write; IFCCAD is the open drawing model on IFCX, in Rust, whose DWG / DXF mapping goes
   through `acadrust` like `openecraft-dwg`, and the way drawings reach BIM ([bim.md](bim.md)). Where the two differ,
   the choice is a decision written down here with its reason.
3. **IFCCAD is an alpha** (release 2026.50.0, profile 0.14.0, MPL-2.0) without file compatibility between releases,
   so every comparison names the profile version it was made against. Its code is not copied into our crates
   (MPL-2.0 is per-file copyleft; the workspace is MIT or Apache-2.0).

- **The project keeps its own format.** Graphics stay in `pages/<n>.graphics.json` as our JSON: one object per line,
  defaults left out, unknown fields kept, our IDs, edited by typed operations. No IFCCAD file is stored in a project;
  drawings are published to IFCCAD beside it for BIM ([6.21](../roadmap/phase-6-beyond.md#6-21)). A second stored
  format would add a reader, a writer and a conversion on every open, and IFCX's namespaced node graph is larger and
  slower to read than the flat files the speed budgets ([speed.md](speed.md)) are measured on.
- **No paper layouts.** A scaled view of a cabinet or a building on a sheet is a model view placed on a page, as in
  EPLAN ([F16.9](../roadmap/phase-4-parity/16-panel-layout.md#f16-9)), not a paper layout with viewports.
- **Symbol graphics state how they inherit.** Each graphic inside a symbol says, per property (layer, colour, line
  type, line weight), how it gets its value:

  | Mode | Meaning | Example | DWG |
  | --- | --- | --- | --- |
  | Fixed | Stays as drawn | The arrow of a motor symbol is always continuous, 0.25 mm | Explicit values |
  | From the symbol | Takes the layer and pen of the placed symbol | A coil's outline turns red when the placed coil is on layer "Safety" | `ByBlock` |
  | From the object layer | Takes the default layer of its object kind ([layers](#layers-and-plot-styles)), as in EPLAN | Connection point dots always draw on "Connection points" | That layer |

  This is finer than AutoCAD's single `ByBlock` switch and keeps EPLAN's layer behaviour, so DWG and EPLAN round
  trips both keep it.
