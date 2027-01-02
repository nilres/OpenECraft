# Symbols and libraries

The built-in symbol libraries (IEC, NFPA / JIC, GB, GOST, JIS, CH, fluid power, P&ID, single-line) and the symbol editor for own symbols.

## IEC 60617 symbol library

**IEC 60617 symbol library** (~330 symbols): relay coils (AC, latching, polarized,
timers, time switches, counters, over- / undervoltage relays), NO/NC/changeover contacts
(early / late, passing, on- / off-delay), push / pull / key / foot / selector switches
with spring return or latching and position diagrams, emergency stops with turn / pull /
key reset, cam / roller / pressure / flow / level / bimetal switches, inductive,
capacitive, magnetic and photoelectric sensors, fuses (LV HBC), fuse switches and
disconnectors, disconnectors and switch-disconnectors, circuit breakers, RCDs, motor
protection switches, overload relays, AC / DC / EC motors and fans, signal lamps,
luminaires (L, N, PE), beacons, sirens, indicating, recording and integrating meters, current transformers,
1- and 3-phase transformers (vector groups) and autotransformers, rectifiers and
converters, terminals, splices and line connectors, PLC inputs/outputs, potentials, interruption points, and
electronics: resistors, capacitors (also polarized), diodes, Zener and photodiodes, LEDs,
NPN / PNP transistors, N-channel MOSFET, thyristor, triac, NTC thermistor,
photoresistor, optocoupler and bridge rectifier.

## Installation plan symbols

**Installation plan symbols** (IEC 60617-11): 1-pole, two-way, intermediate, series and
blind switches, dimmer, push button, lighting outlet, wall light, recessed light,
spotlight, fluorescent and emergency luminaires, socket outlets with PE (single, double,
triple, with switch, splash-proof, CEE three-phase), junction box, device connection
outlet, data and antenna outlets, heating element, room thermostat, motor, fan, door
intercom, bell, smoke alarm, motion detector, window or door contact and distribution
board, each with one connection point for the cable at the top. Installation plan pages
draw a device with the plan symbol of its part (*Plan symbol* in the part's mounting
data, command `set_plan_symbol`, list `plan_symbols`), or the one of its kind.

## Device families

A **device family** keeps one device of an installation together with everything it
comes as: a *socket outlet type F*, an *installation switch*, a *miniature circuit
breaker*. It has

- **variants**, the forms of the device (single, double, triple socket outlet; 1- to
  4-pole breaker), exactly one of them chosen, each a part of its own;
- **options**, what it can be fitted with (hinged lid IP44, USB charger, auxiliary
  switch), any of them: a mark beside the plan symbol, an accessory part, values of
  properties, available for all variants or for some (*Available for*); options of one
  group exclude each other;
- **drawings**: a schematic symbol and an installation plan symbol with the common
  graphics and a layer per variant and option, and the 3D model of each variant's
  part;
- **product series** (manufacturer, order number pattern such as `{variant}` or
  `{usb?=U|N}`) chosen per project, and property values its devices take.

A family may build on a base family and takes over its variants, options and
suggested texts. The built-in families cover the generic installation parts (socket
outlets, CEE, switches, lights, connection boxes, miniature circuit breakers, fuses,
residual current devices); own ones are kept in the user's library and, when used,
in the project (property database, property library files). A device placed from a
family is a device of its first variant; its variant and options are changed in its
properties or its context menu (*Device family*), in the schematic as in the
building: the part, its accessories, the symbols and connection points follow.
Commands: `list_device_families`, `device_family`, `define_device_family`,
`remove_device_family`, `set_device_variant`, `set_product_series`; `place_installation`
takes `family`, `variant`, `options` and `text`; `device_family` also gives the
family's own fields (`own`), so that it can be rebuilt field by field.
A family is also made step by step, as in the symbol editor and with nothing hidden
(plugin `device_families`): `new_device_family`, `set_device_family`,
`add_family_parameter`, `set_family_value` (also its key, choice, place, the place of its
parameter and the variants it is available for), `set_family_variant` (name, key, place and
the variants it is drawn over), `remove_family_parameter`,
`family_drawing`, `draw_family`, `add_family_body`, `set_family_body` (with `value`: what
the value changes of a body taken over), `set_family_connection` (the connections of
the family: names and conditions; their points are placed by themselves and only moved) and
`set_family_element` (an element of a drawing under a condition, hidden or moved with a
value, or a connection point moved).

The socket outlet type F has its hinged lid (IP44), its USB charger and its surge
protection (a module of its own, one position more) as options of every variant, in
the installation plan, in the drawings of the symbol editor and in 3D; in the installation plan the marks *USB* and *SPD* stand above the symbol, between the wall and the cups. A base family such as *Socket outlet* only holds what
the families built on it share: it has no variant of its own, is not offered in the
Insert center and is listed under *Base families* in the symbol editor. There a new
family is created empty, as a *Copy of this device family* or as a *Device family
built on this one*; *Delete* removes an own family after asking, a built-in one is
reset to how it is built in. When the built-in family is newer than the user's version
of it, the symbol editor says so and offers *Take over built-in* or *Keep mine*.

Socket outlets are flush- or surface-mounted (option group *Mounting style*), with or
without a hinged lid, IP44 or IP55 (option group *Degree of protection*; IP55 housings
are grey). A **preset** is a named combination of a variant and options of a family: the
*Outdoor socket outlet* of type F and type E is surface-mounted with a hinged lid, IP55.
The Insert center lists each preset under its family, and the properties of a device
offer the presets of its family; presets are made in the *Overview* of a family in the
symbol editor, beside its name, base family, suggested texts, values, product series and
products. Devices of the earlier family *Socket outlet type F, outdoor / damp room* are
read as type F with these options. A device can take another product series than the
one the project chose for its family (*Product series* in its properties): its part and
the parts list follow it. *New › Base family* makes a family without variants for others
to build on (choose it as their *Base family* on their main page); a built-in family is
part of the program: it cannot be deleted, only reset after it was changed.
The *Socket outlet type E (FR/BE)* stands beside type F, with an earth pin
instead of earthing clips; the installation plan symbols of IEC 60617 draw both alike.
The symbol editor shows where a family comes from (built in, your library, the open
project) and, in its 3D view, what the part is mounted on with the origin of its
model: the mounting rail TS35 where the panel layout seats it, or the wall.

**Parameters.** A family has typed parameters: a number (the outlets of a socket
outlet, 1 to 4: from two on its installation plan symbol has a stroke and the number),
choices of which one value is taken (*Mounting style*: flush or surface-mounted, always
one; *Degree of protection*: none, IP44 with hinged lid, IP55 with hinged lid), options
that are yes or no (USB charger, surge protection) and, last, the product series. The
Insert center and the properties list them in a scrollable list (number field, check box,
choice), the context menu *Device family* has a submenu per parameter. In the symbol
editor the options of a parameter are a folder of layers, ordered by dragging inside it;
a folder whose options may be combined has *Exclude each other* switched off. A layer can
be repeated once per outlet and grow with the number, and texts of a symbol take the
values of the device: `{count}`, `{Degree of protection}`. The 3D model of a
family is data too: bodies (boxes, cylinders, outlines) placed from the mounting
reference, each with a condition on the parameters, repeated or growing with the number;
the socket outlets are built from them, and the 3D view of the symbol editor lists the
bodies of a family with the settings of the one chosen. The tab *3D* of its ribbon adds a
box, a cylinder or an extrusion, deletes, duplicates and reorders the chosen body and sets
how it is joined to the bodies before it (*Unite*, *Cut away*, *Keep the common part*:
exact for every shape, a cylinder cut as the prism of 24 sides it is drawn as) and how
often it is there (*Once*, *Once per number*, *Grows with the number*). The names of the
built-in bodies are shown in the language of the program, names of the user as entered. The editor opens on its
start page *Library* with every family as a tree; the path above the drawing (*Library ›
Socket outlet › Socket outlet type F*) leads back, *View of the family* switches between
*Overview*, *2D* and *3D*, and the tabs of the ribbon are named the same: *2D* only in a drawing and *3D* only in 3D.

The **Insert center** lists the families as a tree (each family, then those built on
it, under its name its parameters: *Number of outlets 1–4 · Degree of protection · …*) and
places them in the schematic; with the building view active in a room it is
the Insert center of the room too: the families and the parts that go on its walls
(outlets, switches, lights, heating, boxes), the protective device the parts go into
the schematic for, the variant and options of the part being placed and the text at its
symbol; a click on the wall places it at its mounting height (*Insert › Outlets,
switches, heating* opens it). In the schematic too, a family being placed shows the 3D
model of its part and its variant and options before the click; *Edit* opens the family
in the symbol editor.

The **symbol editor** (*Master data › Symbol editor*, or *Edit in the symbol editor* in
the property database) edits the families and symbols of the user's library and takes
the whole window while it is open; the project waits. It has a ribbon like the main
window (*Device family*, *Library*, *Edit*, *Draw*, *View*), the drawing in the middle,
at the left the pane *Structure* and at the right the pane *Parameters*. The panes are tabs like those of the main window: dragged to another
place, split, floated as a window inside the editor (pane menu *…*) and docked back;
*Structure* closes with the cross of its tab and opens again from the
ribbon. *Structure* lists what the view shows: in the 3D view the bodies of the
model, grouped by their condition (*Always* first), each with its icon, name and kind,
in a drawing its elements and connection points; below it, a docked tab of its own, the pane *Properties* shows the properties of what is chosen. A click in the list chooses the element in the view, a click on a
body in the 3D view chooses it in the list (marked magenta, as what is chosen in the drawings).

*Parameters* shows each parameter of the family as a folder. A **number** (the
outlets of a socket outlet) has a smallest, a largest and a default value and the
offset by which each further piece is moved in the drawings and in the 3D model; the
variants of the numbers are made from it, they are not stored one by one. A
**choice** is *exactly one* (always one of its values, the default when none is chosen,
such as mounted flush or surface) or *at most one* (none or one value, such as the
degree of protection); its values are the layers of the folder, dragged only inside
it, added, renamed and deleted there, and only one of them can be ticked. The kind
and the default are shown grey beside the name of the folder (*Mounting style ·
exactly one · default: flush*). A **yes/no** is one layer (a USB charger). *New
parameter* adds a number, a choice of exactly one, a choice of at most one or a yes/no.
The base layer *Common graphics* is what every device of the family shows. Every card
shows its installation plan symbol, schematic symbol and 3D model with the values
shown; a click on the 3D picture shows it at once. *Save library* keeps the changes;
closing with unsaved changes asks to save, discard or stay, and saving families the
open project uses asks whether to replace them there.

The overview of a family sets what its devices are **mounted on** (wall, ceiling,
floor, ground outdoors, mounting rail, mounting plate of an enclosure; built on a base
family it takes the base family's) and the **zero point** of its 3D model: the point
that sits at the mounting reference (for a flush-mounted device the face of the wall in
the middle of the box; x to the right, y up, z out of the wall). The 3D view shows the
mounting; the zero point is shown and set by the tool *Pick zero point*, with a click on
the model or typed in its small menu; the view has a view cube at the top right, its
axes named x (red), y (green) and z (blue). The overview also lists the families built on
the family, each a link.

As **parameters**, a family is its number (`count`), each choice and each yes/no option:
`device_family` lists them with their values and defaults, `set_device_variant` takes
them as `values` (`{"count": 2, "usb": true}`); a new device takes the defaults. The
user's library keeps one readable JSON file per family and per symbol
(`library/families/<key>.json`, `library/symbols/<key>.json`, their order in
`library/index.json`); a library of an earlier version is taken over at the first
start, and its stored variants of numbers become the number. Every drawn element of a
symbol has a name (`e1`, `e2`, …): what an option hides or changes points at it by that
name, so it stays right when elements are reordered or deleted.

**Editing a family.** The pane *Structure* at the left lists in 3D the bodies of the
model and in a drawing all its elements, grouped by when they are drawn (*Always (common
graphics)*, each value, *Number > 1*; a layer drawn once per piece is marked *per
piece*). Below it the pane *Properties*, a docked tab of its own (the line between them is dragged), shows the settings of what is chosen: of a body, of an element, else of the value edited and of the symbol. There an
element gets its *Condition*: always, from a number of pieces on or with a value; it
goes to that layer. *Parameters* at the right holds only the parameters: each folder is
closed at first and shows the 3D model, the installation plan and the schematic symbol
of its default. The default of a choice is its bottom value (*at most one*: or none):
the values build on each other from the bottom up. *Delete parameter* deletes the
parameter of the value chosen; a single value is deleted by a right click on it
(*Delete value*). The folder of the number has the offset of each further piece per
drawing with the menu *Layers per piece*, which ticks the layers drawn once per piece.
The drawing area edits, the preview shows the result. The drawing area shows the elements of the layer or value edited in their colours and, with *Show context* (the eye among the icons at the bottom right of the drawing area), the rest of the base configuration grey and yellow striped, not to be chosen (what is repeated per piece grey and turquoise striped across); the bodies and elements the value edited changes (moved out, grown, coloured, changed elements of other layers) are hatched grey and violet and can be chosen; every element of a layer is shown whatever the number, the variables filled in with the values shown (with *Fill in variables*; the field of the text keeps `{count}`), no copies. In 3D it shows the bodies alike, the further pieces of a body repeated pale (a click on one chooses the body; a click meets what is seen, also where a body of another value cuts it), and with *Show mounting* the wall or the mounting rail, always seen through; the tools *Select*, *Move* (M, the arrows of the body chosen; back with V or Esc) and *Pick zero point* are in the ribbon group *Tool*. *Preview* shows the device as it is inserted, the base configuration with the value edited: its 3D model in the upper two thirds, both drawings side by side in the lower third, also when the pane is made smaller. It floats or is docked at the left or the right by the menu of its tab, where it is closed too; its icons switch *Mark inheritance* (what is taken over grey and yellow striped, what the value changes hatched grey and violet; the same patterns in the pictures of the cards and on the drawing area), *Mark repeated* (grey and turquoise striped across), *Fill in variables*, *Show mounting* and *Turn with the view*, *Pieces* sets the number of pieces of the preview alone, the menu *Values* shows any combination of values (*All values*: every yes/no and the top value of every choice; a choice of exactly one as a choice, of at most one with *None*, a yes/no ticked; *As the drawing area* goes back to the base configuration), and the legend shows only while a colour is on. Its small view cube is clicked like the large one. The pictures of the cards in *Parameters* are fixed: the base configuration with only that value; a click on a card edits the value. *Properties* shows the element chosen, else the layer edited with its drawings, else a hint; the settings of the symbols of a family are in its overview. The stroke with the number of the built-in socket outlets is a layer of its own (*Number > 1 (mark)*), not repeated when *Number > 1* is repeated per piece. A whole parameter moves by the arrows of its head or by dragging its grip of six dots; the settings of a value, a variant or the common graphics are in the menu of a right click on its card; the kind and the default of a parameter are written under its name; the pictures of all cards start at the same place. The step `piece` of an element repeated per piece, in a drawing as in the 3D model, puts each further piece one piece wide further instead of by a step of its own; there is no switch of its own for it. The head of a folder is grey like the values, its values move up and down only inside it, and a choice is not turned into values each yes or no. The colour a value gives a body (grey with IP55) is set in the properties of the body while the value is edited (*Colour with …*) and listed there under *Changed by values*. A base family that is not placed shows no drawings in its pictures; *Parameters* says that the families built on it take over its parameters and bodies. A body or an element chosen in the 3D view or the drawing is shown in the list of *Structure*. The fields of a size, a place and a step are named x, y and z; the names of the connection points are written in the colour of text. The installation plan symbol lies on the wall at its zero point, its top towards the wall, shown on the drawing area as a hatched line *Wall*; the dashed lines of the plan end at its first connection point. An older drawing stands 4 mm from the wall until *Zero point on the wall* in the overview moves it there; *Move zero point by* moves it further (`draw_family` with `zero`). With *Show context* the drawing area also shows the layers of the number the base configuration leaves out, each with the number it is drawn from; a click on such an element edits its layer (*Number > 1*) and chooses it. A double click on a hatched element of the drawing area changes it in the value edited. The page of the family sets only how many connections there are, their names and conditions; each gets its point by itself, in the schematic symbol above its top left corner and on the 3D model at the top left of its front. The points are listed in *Structure* (*Connection points*), chosen there or by a click on their ring in 3D and moved by their arrows or by dragging in the drawing; they are not deleted, *Back where it lies by itself* in *Properties* puts one back. Only *Del* deletes, not the backspace key. A body made while a value is edited belongs to that value alone. Every setting of a body can depend on values: *Changed by values* in its properties lists the changes (colour, place, size) each under its condition, *Add a change by a value* adds one, prefilled with the value edited; a body taken over shows all its settings under *All settings of the body*. *Repeat* has *After the pieces* too (moved on by the number, the surge protection module). While a text field of the drawing or a field of an expression is edited, the variables (`{count}`, the parameters) are offered in a list below it, those containing the word typed; a click puts one in. What is taken over is marked as taken over (yellow) even when it is repeated per piece; turquoise marks only the copies in the preview. A copy whose bodies are all deleted has an empty model; the wall around a model is as big as the model.
In 3D the places of the bodies count from the zero point, whose axes are shown with the
model while *Pick zero point* is on, hidden by its bodies; the view is moved with the middle mouse button and zoomed at the pointer; a body chosen has arrows along x, y and z that move it when dragged, snapping to
the points of the other bodies, and *Pick zero point* snaps to corners and the middles
of edges and faces. Sizes are never below zero, the step of a body may be its own width,
height or depth, *Moved out by* moves it out of the wall (in front of a surface-mounted
housing), conditions and numbers are checked as they are typed (the menu *+* lists the
values with their parameter), and the flush box or the surface box is a body of the
device like any other: it may be drawn or left out, and the zero point alone sets where
the device lies in the wall (the front view leaves out what lies behind its face). Type E shows its earth pin and type F its earthing clips, in 3D and in the
library.

**Colours (one rule).** What is the layer's own is drawn as it is; what it takes over unchanged from the base form, the variant it builds on or the base family is blue (*taken over*), and the legend reads the same table as the drawing. In the base form nothing is taken over: what the values shown add or change is green. Green is what is changed against what is inherited: what the value or variant edited changes (by its layer, a condition, its group or a rule alike; in the base form what the values shown change, such as the frame growing with the number) and what a family built on another changed of its base; *Structure* marks such an element or body (*changed in this family*). A value's card counts everything the value adds, changes or hides. The line over the drawing area says *Hidden by the option: n*, *Hidden in variant X: n* or *Hidden in this family: n*. Deleting follows one rule on every way (Del, menu, *Structure*, at every level, 2D and 3D): in the base form, or what exists only in the value or variant edited, is deleted; anything else is only hidden there (in Expert by *Visible: No*), with a message offering *Undo*, *Delete entirely* and *Remember the decision*. Grey (dark faces, light lines and edges) is used twice only: for the further pieces of what is repeated per piece (from the second piece on, dashed, the lines of the switches too) and, with *Show the unseen pale*, for what does not belong to the variant shown or is hidden in it. The first piece of a connection per piece (L1) belongs to the base form like N and PE. The rule is the same on the drawing area in 2D and 3D, in the pictures of the cards, in *Further views* and in the legend, at every level; *Mark changes*, *Mark inherited* and *Mark repeated* switch the green, the blue and the grey of the further pieces.

**Result, display and further pieces.** *Result* (an icon at the bottom right of the drawing area) shows only what the device has with the values shown, as it is: the context on, no colours, nothing pale; switched off, the switches are as before. *Display follows editing* is on by default: the value or variant edited is always shown. Switched off, the drawing area keeps the values chosen under *Shown values* while something else is edited, and a note over it says so, with *Follow the editing again*. Dragging a further piece (2D or 3D) changes the step of what it repeats: piece n moves n − 1 steps, so the step changes by the drag divided by n − 1. A variant that builds on another says so on its card and in its settings (*builds on …*); it is set under *Inherits from*. Deleting a body of the base family in a family built on it hides it in this family only; the 3D drawing area says so, and *What this family does differently from its base* lists each hidden body with an arrow that shows it again. The drawings take over alike, element by element: a new variant starts on the base form alone (also when the drawing is made first), and *Inherits from* is the only way to build it on another. Deleting an element taken over while a variant or a value is edited hides it there (a message offers *Delete entirely* and *Remember the decision*); in a family built on another it is hidden in this family only, the drawing area says so, the overview lists it with its arrow (`show_family_element`, `remove_family_element` with `on` `schematic` or `plan`), and changing one element makes only that one the family's own (green); the counter *n hidden* counts these too. A drawing saved whole by an earlier version takes over element by element from then on. The switches of the display are small icons at the bottom right of the drawing area, in 2D and 3D alike, not in the ribbon: *Show context*, *Show mounting*, *Place without the rules* (where a rule moves or sizes an element with the values shown, its place without the rule is drawn dashed), *Result*, *Display follows editing* and *Further views*; the colours are switched at their line of the legend (the eye before it; a colour switched off keeps its line). An element a rule moves or sizes with the values shown is drawn and chosen where the rule puts it; its own place, which its fields and grips edit, is dashed while it is chosen. A turned text is framed along its letters. The zero point of a drawing is marked where its rules put it. Where windows can be (not in the browser), the symbol editor opens in a window of its own; closing it closes the editor. Coupled with the lock, the 3D picture of *Further views* follows the direction of the 3D view, not its zoom: each picture is fitted for itself. The line under the drawing area names the tool, what is edited and the next step; the mouse and the keys are in the help (*Shortcuts*), as the lasting explanations of the panes. Switching down from Expert shows as a picture how many rules become layer cards again and how many stay rules, read only with a lock, each rule in the colours of the overview.

**Levels, conditions and pieces.** The symbol editor has three levels, switched at the top right of its ribbon: *Basic* (the base form only, without parameters), *Advanced* (the default: a value of a parameter is a layer that shows, hides, adds and changes elements) and *Expert* (a condition of its own on every body, element and connection, `a|b`, `!a`, `count>1` and constants; what Advanced cannot express is shown there read only). A family opens at the level it needs. While a value is edited, a violet bar above the drawing area says *Layer: IP55 · New elements and changes apply only with IP55* and a violet frame surrounds the drawing area; what other layers draw is grey and pale, what the value changes green, the further pieces grey and dashed. The number of pieces from–to is a property of the family at the top of *Parameters* (`set_family_pieces`); a body or an element repeats *Once*, *Per piece*, *Grows with* or *After the pieces*, chosen in its properties, which follow the order of what depends on what (the colour only for a body that is added). The step of a body and of a connection is a number or, chosen from the list below the field of each part while it is edited, a name: `piece` (one piece of the device) and, for a body, `width`, `height` or `depth`; *How many times* offers `count` and `count-1`, a label or a text `{n}`, the number of the copy; a connection does not grow. A formula shown read only below its level (*computed*) has the link *Edit in Advanced* or *Edit in Expert*, which goes there with the element kept chosen. A connection has a potential, a direction, a voltage and a cross section, taken from the base family until set (*own value*, back with the arrow) (`set_family_connection`); on a mounting rail the inputs lie at the top and the outputs at the bottom. A zero point may hold for a value only (`set_family_zero`), bodies and elements may form groups with a condition (`set_family_group`), and `set_family_element` takes `when`, `repeat`, `offset` and `group`. The tools *Select* (V), *Move* (M), *Zero point* (O) and *Connection* (C) are at the same place in the tabs *2D* and *3D*; connections are a red ring with their name in 2D and 3D, and *Perspective* or *Orthographic* switch the 3D view, which keeps its place while the values change.

**Dialogs, messages and checks.** *New* asks in the dialog *New in the library* the name of the family and what it builds on, nothing or a family of the library, whose parameters, elements and drawings it inherits. *New parameter* asks the kind, the name, the values (*+ Value*) and the default at once (`add_family_parameter` with `values`, `keys` and `default`). After an element is put on another layer, or a value, a variant, a parameter or a family is deleted or moved, a short message at the bottom right offers *Undo*. The first time layers, the number of pieces or the conditions are met, a card with the first sentence of their help says what they do; *Understood* hides it for good, *More in the help* opens the topic. The check *Device families* (`device_families`) reports a condition that names no value of the family, two values of one choice that are required together and so never hold, a value without an element or a change, a choice of exactly one without a default and a connection placed beside the 3D model; the symbol editor lists them under the structure as *Problems* or *Hints*. A family mounted on the wall or the ceiling shows the wall only for the variant that names the wall. `set_family_connection` takes `at_with` (the values the point given by `at` holds with: the point moves with them alone) and `terminals` (how many conductors its terminal takes).

**Groups, overview and inheritance.** An element repeated per piece without a condition stays in the base form: no layer of its own, no change of mode. *New group* above the list of bodies (or *New group* as the layer of an element) makes a group seen with the value edited; a right click on its title renames it, sets when it is seen or deletes it, and a body is put into a group in its properties. Search and the filters *All*, *With the value* (with what the value hides at the end), *With a condition*, *Taken over* and *Own* narrow the list. The family page has an *Overview of the conditions* (each body with the base form and each value: ✔, –, green when changed) and, for a family built on another, *What this family does differently from its base*, each with an arrow that takes it back. While a value is edited, the tool *Zero point* sets the zero point of that value only (surface-mounted another than flush), *Reset* gives it that of the base form again. The help of the editor (*Help* in the ribbon, or the *?* beside the level, *Parameters* and *Structure*) has a topic with a picture for each of these.

**Built-in families, zero points per value and shared groups.** The drawings of the built-in device families are drawings of the symbol editor (drawn again element by element with its operations); a device of a built-in family is drawn with them, and editing a family starts from them. The installation switch keeps its seven variants. With the tool *Zero point* over the layer of a value, the value gets a zero point of its own in the drawing too (surface-mounted another than flush), marked by a ring and taken back with *Reset*; `draw_family` sets it with `layer_zero`. In *Expert* the field *Visible when* shows the values by their names (a click takes one out, *+* adds one, *Keys* writes the condition with the keys). The step of an element repeated per piece takes the name `piece` from the list below its field. The step of a connection is kept for the 3D model and for the drawings apart; its row says for which it holds and shows the other. The axes of a field of a place, size or step go on in the next line in a narrow pane. In 3D the grid lies behind the model, its lines through the zero point; the further pieces drawn pale keep their outline. The help has a search and lists every key from the tables of the commands, the tools and the further keys; its window, like every window of the editor, keeps its place and size and scrolls its content. In the structure the search and the filters stand above a line, the buttons *Open all groups*, *Fold all groups away* and *New group* below it; a row dropped in the lower half of another comes under it. A group made, renamed or given another condition in 3D or in one drawing is so in the others too (*New group*, found by its name). The built-in families are made with the commands of the plugin alone, as a person draws them: few named bodies in groups, the type E socket outlet built on the type F one, a 3D model for every family. `add_family_variant` adds a variant with its key and part, `set_family_variant` sets the part too, `set_family_preset` takes the key of the preset and `draw_family` draws an arc through three points (`{"Arc": {"a", "m", "b"}}`) as the arc tool does; a parameter made with a name takes its key from the name. The step of a connection in a drawing takes `piece` too. The help lists every variable on its pages *Conditions* and *Number of pieces and repeating*.

**Advanced and Expert, values and their marks.** In *Advanced* the values are layers at the right: what is drawn, moved or changed while a value is edited holds with that value, and *Del* hides an element or a body of the base form with the value (a message *Element hidden with IP55* offers *Undo*). In *Expert* there are no layers at the right, only *Parameters* and the *Overview of the conditions*: a condition is set in *Visible when* and with *with …* beside the colour, the place and the size (a change of that field under the value). The base form is the lowest card everywhere; the field *Applies in* and the eye are gone. A click on a grey element of another layer while a value or a variant is edited only chooses it there (also a click on it in *Structure*: the row stays); the first edit – a field of its properties, dragging it or a double click – makes it a change of that value or variant: it is then moved and edited like an own one, and its properties offer *Remove the change* and *Hide with IP55*. *Structure* marks an element of the base form a value changes with the name of the value and one it hides with *hidden: IP55*. A right click on a body in the 3D view opens the same menu as in *Structure*; the menus of the drawing area and of *Structure* name the element and start with the same buttons (duplicate, delete, rotate, mirror, *Bring to front* (Ctrl+Home) and *Send to back* (Ctrl+End) to the very top or bottom of the stack, *Move up* and *Move down* by one place). A body that cuts away is drawn strongly transparent in red with dashed edges on the drawing area. The overview of the conditions says what a value changes of a body (colour, place, size). A condition with two values of one parameter is never true: *Expert* says so and offers *Either of them* (a or b); the card of a value that draws, changes and hides nothing says it has no effect yet. The size of a piece is taken from the base form only.

**Rules, further views, problems and the window frame.** In *Expert* every setting of a body, element or connection has *when* at its right; a click opens the window of its rules. In *Advanced* the same *when* opens the same window for rules of one condition (one value of one parameter); a rule that says more is read there only. The mark of the rules of a setting is a yellow box with their number, in the properties and in *Structure*. A rule says: while its condition holds, the setting has its value. A condition is clicked together or written as text (`&&`, `||`, `!`, brackets, `==`, `!=`, `<`, `<=`, `>`, `>=`, the names of the parameters and variables such as `count`, `width`, `height`, `depth` and `piece`). The base value is at the bottom (*otherwise*); of the rules that hold the most exact one wins (the one that restricts more parameters), of two as exact ones the upper one, and the grip changes the order. A rule that never holds, or never takes effect because a more exact one always holds with it, is marked, and *Overview of the rules* (*Help › Rules*) lists all rules of the family as a table (a column per value of a parameter, a value set by a rule in its colour; a click on a line goes to its setting) with these hints. *Make rules of the layers* turns the layers of Advanced into rules; in Advanced what only Expert can say is read only. A connection point of the plan symbol (*Line stub*) can have rules like any connection, the zero point of a drawing like the zero point of the model. *Parameters* has the list *Shown values* with a search field: it chooses the values the drawing area and the preview show and changes nothing in the family; *Further views* lists only the views that are not shown yet. The tab *Problems ({})* and the hints on the drawing area name what keeps a family from being defined (rules that cannot be read, conditions naming no value, a connection outside the 3D model) and what is only a hint (a value without effect). Every window of the editor has the same frame: closing it with entries not yet taken asks *Apply*, *Discard* or *Keep editing* (Enter applies, Esc keeps editing). In the drawing, in 2D and in 3D, a *Step (mm)* and the grid set how far a click or the arrow keys move what is chosen (Shift: ten steps; connection points stay on the 4 mm grid), and *Snap to the grid* in the grid menu of a drawing switches the snapping off and on; the tool *Zero point* (O) works the same in both. Commands: `set_family_rule` (a rule on `body`, `connection`, `group`, `zero`, `line_stub` or an element of a drawing, `which` `zero` its zero point), `family_rules`, `check_family_expression`, `set_family_level` and `family_problems`, which lists what the editor and the project check show; `make_family_rules` (*Make rules of the layers*), `leave_out_family_drawing` (a drawing or the 3D model left out) and `take_builtin_family` (back to the built-in family, or `keep` the own version). The mark of the rules is a small fork sign beside each field (in Advanced and Expert, in 2D and 3D): filled with the number of its rules when the field has some; a click makes a rule for exactly that setting or shows its rules; settings without a field of their own are listed under *Depends on the parameters*. The properties of an element or a body say under *Hidden in* in which values or variants it is hidden, each with a link there and *Show there again*; such a hiding is not shown once more as a condition. The steps of a condition in the window of the rules are undone with Ctrl+Z and done again with Ctrl+Y, then the rules applied, as every other change. An element of another layer chosen in 2D is marked in *Structure*, which scrolls to it. The legend stands inside the drawing area at its lower left, in 2D and 3D alike; a switch of the display that cannot do anything there is not shown, and *Fill in variables* is a switch of the drawing area too where a text has variables, the same setting as in *Further views*. The handles of a turned text turn with it; switching the tool *Zero point* on ends every other choice. What is drawn here and hidden in another variant or value is orange on the drawing area, in 2D and 3D alike, with a line of the legend that switches it like the other colours; *Result* switches it off too. The choices of the editor are the fields of the one set: a choice of a list, several values of a list (what a device is mounted on), a condition written over several lines.

### The family editor in pictures

![The symbol editor with the family Socket outlet in 3D: Structure at the left, the model in the middle, Parameters at the right](../images/symbol-editor-family.png)

1. The **ribbon** has the groups of the family (save, import, export), the view of the family
   (overview, 2D, 3D), editing and help; the tabs *2D* and *3D* add the tools of the view.
2. **Structure** lists the bodies or elements of the view, grouped by their condition;
   **Properties** below it shows the settings of what is chosen.
3. The **drawing area** in the middle, with the path of the family above it.
4. **Parameters** shows a card for every value with its pictures; a click on a card edits
   that value.

![A value of the socket outlet edited: the layer above the model, an element hidden with the value and the button to show it again, the legend at the bottom](../images/symbol-editor-value.png)

While a value is edited, new elements and changes belong to it alone. The legend at the
bottom of the drawing area names the colours: taken over, changed by the value, repeated
per piece and hidden by the value; a click on a colour switches it off. The line above the
drawing says what the value hides and offers *Show them again*, in 2D as in 3D. A message
after deleting stands above the legend. *Ctrl+Z* in a field takes back the whole edit of
the field.

![The NEOZED fuse base D02 of the family Fuse in 3D: base, collar, screw cap and indicator a pole](../images/symbol-editor-fuse.png)

Every built-in family has a 3D model of its own device: the fuse is a NEOZED fuse base D02
with a screw cap a pole, or an NH fuse base NH00 to NH3 (base, two contacts, fuse link and
grip), the circuit breaker has its lever, the residual current device its test button. A
device of several poles builds one pole and repeats it by the number of poles its variant
brings (*Number of poles*), as a socket outlet repeats its outlets. *Help* in the ribbon, or the *?* of a pane, opens
the help of the editor with a search over its topics.

## Symbol editor and libraries

Besides the IEC symbols there are NFPA / JIC
symbols (40: coils, timer coils, contacts, timed closing and opening contacts, overload
contacts, main contacts, push buttons, emergency stop, selector, foot, limit, float,
pressure, temperature, flow and proximity switches as NO and NC, breakers, disconnects,
fuses, pilot lights, horns, solenoids, control transformers, motors, resistors with the
zigzag and capacitors with the curved plate), fluid power symbols (ISO 1219: pumps, compressor, hydraulic motor, single and
double acting cylinders, 3/2, 4/2 and 5/2 valves, non-return, relief, ball and flow
control valves, pressure regulator, service unit, filter, accumulator, cooler,
gauge, tank, silencer), single-line / overview symbols (cross references to the device, not part of
the netlist) and black boxes / PLC boxes. National sets for China (GB), Russia and
the CIS (GOST) and Japan (JIS) carry the device letters of GB/T 7159 (`KM`, `KA`,
`QF`, `SB`, `HL` …), GOST 2.710 (`KM`, `KK`, `QF`, `SB`, `HL` …) and JIS C 0401
(`MC`, `MCCB`, `PBS`, `PL`, `THR` …), so placed devices are numbered `-KM1`,
`-MCCB1`; they are drawn like the IEC symbols, which GB/T 4728 and JIS C 0617 adopt
(the ESKD proportions of the GOST drawings are not reproduced). The Swiss set (CH)
draws the terminal, the PE and N terminals and the terminal with four connection points
with a square outline instead of the circle; they keep the letter `X` and work like the
IEC terminals in strips, numbering and reports. Own symbols are drawn in the symbol editor
(lines, polylines, polygons, arcs, semicircles, rectangles, circles, texts, tag / label fields, connection points on the 4 mm
grid, function such as main function, contact, terminal, PLC point), or copied from a
built-in symbol; they are stored in the project and exchanged as library files.

A symbol can have **inputs**: parameters such as the number of outlets or USB, each with a
kind (yes / no, number, text), a default and the values it takes. In the symbol editor
connection points and graphics get a condition over them (`usb`, `outlets >= 2`): they are
there while it holds, and a preview shows any combination. The properties of a placed
symbol show its inputs as fields (command `set_symbol_inputs`). A change keeps the tag and
the wires; one that would take away a connection point with a wire is refused and names the
wire. The installation symbol *Socket outlet, 1 to 4 outlets* draws single to quadruple with
and without USB and IP44 this way. The check *Inputs of symbols* lists inputs without a value.

The project's list of standards decides how the shipped symbols are drawn (command
`set_standards`, also for symbols alone with `--kind symbol`): with `ch` in front every
terminal is drawn square, with `nfpa` the coils, contacts, push buttons, switches,
breakers, fuses, lamps, valves, resistors and capacitors take their NFPA drawings. The placed symbols stay as
they are, and their connection points do not move. A symbol the list does not draw is
drawn as IEC draws it, and the check *Items from standards further down the list* names
it; `pin_library_item --kind symbol` keeps one symbol in another standard. GB, GOST and
JIS draw like IEC; their device letters are the letter-code schemes GB/T 7159, GOST 2.710
and JIS C 0401. The Insert center no longer offers the old keys of the national sets and
of the NFPA symbols with an IEC twin (`gb_coil_km`, `ch_term`, `nfpa_no`): pages that
place them draw as before, and `adopt_standard_keys` rewrites them to the IEC keys and
puts their standard first, as long as the project uses one set only and nothing would be
drawn otherwise.

**US conventions** are off in a new project, which is metric. *File › New › New project
from template* has the option *US: inches, NFPA symbols and ladder rungs* (command
`adopt_us_conventions`): lengths, coordinates and new dimensions are given in inches
(project property *Units of measurement*), the panel layout shows inches, the NFPA symbols come before the other
standards and the pages without a frame of their own take the frame *Tabloid ladder
(NFPA)* (11 x 17 in). Its rows are rungs numbered after the page, down the left ladder
and then the right one: page 20 has the rungs 2001 to 2030 and 2031 to 2060, and cross
references and device numbers by position name the rung. In the plot frame editor,
*Ladder rungs* turns any frame into one, with the first rung (0 or 1) and whether the
numbers start with the page. The column strip and the row strip have a size each
(*Column / row strips*; `strip` and `row_strip` of `set_frame`), so the rung numbers get
room without a high column strip.

**A ladder at any place of a page** is placed with *Insert › Text › Ladder rungs* and needs
no ladder frame. It is a text that stands at each of its rungs, from the point clicked
down, and is selected, moved, copied and deleted as one. Its properties give the first
rung (any number, so a second ladder can count on from the first), the number of rungs,
the distance between them and whether the numbers start with the page; `{rung}` in the text
is the number. Cross references and device numbers by position name a symbol by the rung
to its left: of the ladders left of it, the nearest one that has a rung at its height counts,
each rung reaching half the distance to the next one. Beside, above and below all ladders
the plot frame gives the place as before. With ladders of 10 rungs, 20 mm apart, at the left
edge (from 1) and in the middle (from 11) of page 20, a coil right of the middle ladder at
its third rung is `/2013`. A ladder is no device: it has no tag and is in no device list.
Command line / MCP: `add_text` and `update_text` with `rungs` (how many; 0 makes it an
ordinary text), `rung_distance`, `first_rung` and `rungs_after_page`.

**Edit symbol** in the right-click menu of a placed symbol, or *Master data › Symbols* for
the selected one, opens the symbol editor on its definition: a change there shows on every placement of the symbol in the project.
A built-in symbol is changed on a copy: **Copy symbol into project and edit** in the right-click menu copies it into the
symbols of the project, draws the selected symbols with the copy and opens it in the symbol editor
(`copy_symbol_to_project`); they keep the function definition of the built-in symbol, so that checks, reports and
the simulation treat them as before. For all placements at once, the symbol editor lists the built-in symbols the
pages use: **Copy into project and edit all N placements** draws every one of them with one copy, one undo step
(`copy_symbol_for_all`); placements on released pages, on pages another user holds and on pages that a working section keeps stay as they are; the editor says before how many a section keeps.
**Import… › Drawing or image (DXF, DWG, SVG, PNG, JPEG)…** imports a drawing (DXF, DWG, SVG) or a picture (PNG, JPEG): a dialog
asks for its size (scale, width or height; the proportions stay) and whether it becomes a new symbol, named after
the file, or is appended to the open one. A picture becomes an image, 40 mm wide unless changed, a drawing its
lines, shapes and texts; the top left corner is the insertion point, and the connection
points are then set on it. The command `create_symbol_from_image` does the same (not for DWG) with a
size of its own and named connection points (`pins` as `VIN:0,8;GND:40,8`, in mm from
the top left corner, y downwards, on the 4 mm grid, each with a name and a point of its
own); it answers with what the symbol still lacks. The shapes of a
drawing keep their colours, line widths and line types. A picture
file may hold up to 4 MiB.
**DXF:** *Export… › The selected symbol as DXF drawing* writes the whole symbol for other CAD
programs: lines, outlines, circles, fills and texts with their colours and line widths, a dynamic
text and each row of an attribute block as a text such as `<LABEL>`, the connection points as
blocks `OEC_PIN` with fields and the bridges as lines of the layer `OEC_BRIDGE`; what no object of
a drawing holds, such as conditions, is kept in hidden fields. For a symbol with PNG or JPEG pictures a dialog
asks whether they are written as files beside the drawing or the drawing is one file with
placeholders. The dialog also offers the **grid points** around the symbol, to align connection points in the CAD
program: they are on the locked layer `OEC_GRID` and never read back. *Import…* reads such a drawing back,
also after it was changed in a CAD program, and the drawing of any other program as the
graphics of a new symbol; when the open symbol has objects, the editor asks whether to
append the drawing to it. A drawing may have up to 20 MB and 50,000 objects.
**SVG:** *Export… › The selected symbol as SVG drawing* writes the symbol for drawing programs and web
pages, its pictures in the file. *Import… › Drawing or image (DXF, DWG, SVG, PNG, JPEG)…* reads such a drawing back as the whole symbol, with
its connection points and settings, also after another program changed it. The texts beside a connection point are
its designation and its fields, and changing them changes the connection point: `DESIGNATION_SIDE` (`auto`, `left`,
`right`, `above`, `below`), `CONTACT_DIRECTION` (`all` or some of `up right down left`), `INTERNAL` (`yes`, `no`),
`FLUID_PORT` (`none`, `supply`, `pressure`, `working`, `exhaust`, `return`, `pilot`, `suction`, `leakage`, `measuring`,
`passage`) and `WHEN` (its condition). A copied group is a new connection point.
Inkscape shows the layers *Graphics*, *Bridges* and *Connection points*; a line on *Bridges* from one connection point
to another is a bridge. With *Grid points* the export adds the grid as a locked layer, which is not imported.
Of other drawings, gradients come as
outlines; transparency, filters and masks are not read.
A selected element shows **grips** like the shapes of a page: the corners and edge
middles of rectangles, the corners of images (the aspect ratio is kept), the ends and
corner points of lines and polylines, the ends and middle of an arc, four points on a circle for its radius. Its round
**turning handle** turns it in steps of 15° (1° with Alt held): graphics and images
about their middle, texts, fields and attribute blocks about their position. Width and
height of rectangles and images and the length of lines can be typed in its properties.
A rectangle, polygon or circle has an **outline** and a **fill** with a colour of their own; the outline
has a line width, can be dashed and, on a filled shape, be left out. While a drawing tool is chosen,
the properties are those of what it draws next; with several elements selected they show what all of
them have, and a change goes to all of them.
The right-click menu of the selection changes its place in the drawing order (**Order**) and lines it up
(**Align**, **Distribute**); while nothing is selected, the panel shows the properties of the symbol itself.
A **part picture** (tool *Part picture*, two corners of its area) holds the place of the
product picture of a part of the device, as a field holds that of a text: the picture of
its main part, of the part at a position of its parts list or of the part of the
function. The picture fills as much of the area as its aspect ratio allows, centred and
upright, so that one symbol shows any part on an overview, network or bus page; a part
without a picture shows the fallback image chosen for it, or nothing. It is drawn on the
page and in the PDF and SVG exports (a DXF export has its frame) and follows a new
picture of the part at once.
A placed symbol of the library (an own or an imported EPLAN symbol) can be drawn larger
or smaller: **Scale** in its properties (or `update_symbol` with `scale`, 0.1 to 10)
scales its graphics and connection points, while its texts keep their size, so that
imported symbols fit the drawing; the wires at its connection points follow.
A placed symbol can be **replaced** by another symbol of the library: **Replace symbol…**
in the right-click menu of the selected symbols, or the button beside the name in their
properties, opens a picker with a preview of every symbol that fits, those of the same
category first and, unless switched off, those with as many connection points and of the
same function category (contacts for a contact); symbols with more connection points
and retired ones are not offered; a search with `*` and `?` narrows it, a double click or Enter replaces, all selected
symbols in one undo step (`update_symbol` with `symbol`, `list_symbol_replacements`
lists the symbols that fit). Its device tag,
designation (PLC address, terminal number), function text, connection point
designations, placed properties and parts stay, and the wires at its connection points
follow those of the new symbol in their order. A symbol of the library takes the scale
of the old one, unless its key gives another (`user:x@0.5`). Connection points the new
symbol does not have leave their wires open; a function definition that does not fit
the new symbol is cleared. Potentials, interruption points, junctions and graphics are
only exchanged with symbols of their own kind, since their designation names the net;
device boxes and symbols whose own library symbol is missing are not exchanged.
A symbol that is not to be used any more is **retired**: **Retired: not offered for new placements** in its
properties in the symbol editor (command `retire_symbol_definition`, with `retired` false to offer it again). The Insert
center, its favorites and Replace symbol leave it out, also when its exact name is searched; the symbol editor still
lists it. The pages that place it stay as they are and are copied and pasted, a command that names its key places it, and
so do the parts and macros that use it. `list_symbols` names it only when asked for its exact key or name, with `retired`. A symbol retired in the
master library is retired in a project with the next sync; its own copy of it (*Duplicate*) is not retired.
**Delete** in the symbol editor removes a symbol that is not placed (command `delete_symbol_definition`). When parts of the
project name it, by a function, as their own symbol or on installation plans, the editor lists them first and asks; the
command lists them in its answer (`parts`). The parts keep the key, and the built-in symbol of the kind stands in. A new name
(`rename_symbol_definition`) changes nothing on the parts, which name the symbol by its key.
**Replace all N symbols of this type** in that picker replaces every placement of
that symbol type in the project instead (a scale factor is passed over), each
keeping its scale, in one undo step (`replace_symbol_for_all`); placements on released pages, on pages
locked by other users and on pages that a working section keeps stay as they are; the picker says before how many a section keeps.
Without selecting anything on the pages, the pane **Bulk replace symbols** (ribbon
**Master data**, group **Symbols**, or **View › Panes**) lists every symbol placed in the
project with the number of its placements (`list_symbol_types`). Choosing one lists its
placements by page with their device tags and function texts, all checked: **None**,
**All**, **Current page only** and the box of a page change that, **Show** turns to a
placement. The symbols that fit all of them are offered as in the picker, and
**Replace N symbols** draws the checked placements with the chosen one in one undo step;
placements on released and generated pages and on pages locked by other users are
counted and stay as they are.
**Place in another representation** (right-click menu of a selected symbol of a device, or
the ribbon beside **Replace symbol…**) draws its function once more: the next click on a
page places the single-line symbol of a multi-line one (or the other way round), on an
overview page the function's own symbol. The new symbol shows the data of the function
(`place_function`); a refusal (a type drawn already, a page that does not allow it) is
shown.
The value of a row of an attribute block can be computed: a **block property** of the
project has a format. **Format…** (in the row of the attribute block, in the **Property
database** or on the ribbon) edits it as text or, on the tab **Elements**, as a list of
its parts and variables: each row has its field, a property picker for a property, and
buttons to move or delete it; **Add property** adds a property as a new part, and
**Add** offers texts, functions, conditions, a **Separator text** (in a join) and
variables. Errors and the estimated steps show as it changes; one save is one undo
step.

A format can also define a **list**, such as the I/O points of a card or the connection points of a device: it begins
with `each point in connection_points`, and every further line is a part of an entry (`name: point.name`). Every entry
then has texts of its own (`user.points[2].name`). The property grid shows the list in one line that opens to its
entries, and **Place all** under **Property placement** puts all texts beside the symbol in rows. The tab **Gallery** of
the **Property database** has premade formats, such as a PLC I/O table, a PLC I/O list or the wiring of a device, with a
preview; one is part of the project only after **Add to project**.

The tab **Property definitions** counts where each user property is used and filters the list to the used, unused or
deprecated ones. **Find where used** lists the objects with a value and the formats, library items, settings and
revisions that name the property; **Show** goes to an object on its page. **Remove unused** removes exactly the
properties nothing uses, in one undo step; one in use cannot be deleted. A property marked as **Deprecated** keeps its
values and shows them, but is no longer offered for new use.

The function text holds only what was typed. **Automatic function text** shows that text and, where none was typed, what a
format gives; without a format it is the path function text of the column. **Format of the automatic function text** is
set for the project, in a function definition or for one function. With `connection_points.signal_target` it follows the
signal through terminals, plugs and interruption points, also to other pages, to the first device that breaks it: a PLC
input then shows the text of its sensor. `enter_automatic_function_texts` enters the texts where none is typed, so that
they stay when the circuit changes.

The symbol editor shows the entries of a list too: pick one for a row of an attribute block, and **Repeat** copies the
selected texts, frames and lines for the following entries, as for the I/O points below. **Position as a cross
reference** is the location of a function as short as a cross reference on the page that shows it (`/4.2`).

The symbol of a PLC card or an overview of it can show the I/O points of the device: **I/O point address [n]**, **I/O
point description [n]** and **I/O point location [n]** are the address, the function text and the cross reference of
the n-th point, sorted by address. They follow the points, where the values are changed; a number the card has no
point for shows nothing. A symbol with all channels of a card on it shows the address and the comment of its n-th
channel instead, without a location. The location is a link to the point: Ctrl + click in the editor, a click in the
PDF. **Add I/O point texts** (right-click menu of the symbol editor) places the three texts of the next point. With
them selected, **Repeat** under **I/O points** copies the selection, frames and lines too, for the number of points
and at the distance given.

## Contributing a symbol

The shipped symbols are library files in the source code, one JSON file per symbol in the folder of its standard:
`crates/openecraft-model/library/<standard>/symbol/` (`iec`, `nfpa`, `ch` or `general`). At run time they are read only; a
project changes a copy of them. A new shipped symbol is one such file, its item number and the translations of its
name; it needs no Rust change:

1. Draw the symbol in the symbol editor of a project and check it there (connection points on the grid, function,
   identifying letter).
2. **Export as shipped symbol…** under its properties: choose the standard, the key (default: the key without
   `user:`), the category of the Insert center and, for a device, the function template (default: that of the
   built-in symbol it copies), then **Export…**. The file is the one a project folder writes for the symbol under that
   key, without its library and sort key.
3. Put the file into the folder of its standard. The order file `symbol.order.json` beside it may stay as it is: a
   symbol it does not list comes after the listed ones.
4. `cargo run -p openecraft-model --example number_items` gives the symbol its frozen item number, a line appended to
   `crates/openecraft-model/src/item_schemes/symbols.tsv`.
5. Add the name of the symbol with its German, French and Spanish translation to a catalog file
   (`crates/openecraft-i18n/src/catalog/common/required.tsv`) and run `cargo run -p openecraft-i18n --example tidy`.
6. Open a pull request with these changes; `cargo test` checks the file (canonical, named by its key, in the folder
   of its standard), its number and its name.

The command line does the same:

```
openecraft-cli -p plant export_symbol_file --key user:acme_lamp --folder crates/openecraft-model/library --standard iec --category loads --function_kind Signal
```

A key a shipped symbol has in other standards gives another drawing of it in the chosen standard, as the square Swiss
terminals of `ch` are: it keeps the connection points of the key (the same designations in the same places), its
function template and its class, so that a project that changes its standard keeps its wires, and it keeps the item
number of the key. Refused are a key the chosen standard draws already, in `general` a key another standard draws
(General holds the symbols no other standard draws), an old key of a national set or of NFPA, a symbol with problems
the editor shows, the category *User symbols* and a device symbol without a function template.

The files are the only source of the shipped symbols: a shipped symbol is changed in its file, and its name is
checked against the catalog and the fonts from there. The old keys of the national sets and of NFPA (`gb_coil_km`,
`ch_term`, `nfpa_no`) are listed in `symbol.aliases.json` beside the folder of the standard whose drawing they name.
