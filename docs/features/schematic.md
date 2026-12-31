# Schematic editor

Pages, devices and their structure, live cross references, editing tools, navigators and project storage. The [user interface](../user-interface.md) lists the commands and keys.

![The schematic editor with a star-delta power circuit, the selected L1 potential highlighted and its automatic wire colour and cross-section](../images/schematic.png)

## Projects with pages

Multi-line schematic pages (A3, 10 columns / 6 rows, title block),
cover sheet and generated report pages. Page navigator with reordering.
A plot frame drawn freely can declare its own path areas (columns and rows of any
width); its texts, the cross references and the path numbers follow them.
In the plot frame tab, **Path areas** › **Set one by one** turns the even columns
and rows into areas whose edges and sizes can be changed and are shown over the
preview; **Even** goes back to the grid.
The check *Path areas of the plot frames* (`plot_frame_areas`) warns about areas that
overlap, lie outside the border or have no width or height.

The built-in cover sheet (title, description and a box with company, creator, date, revision
and number of pages) is edited like any page: *Edit cover sheet layout* in the *Page templates*
tab of the *Forms and frames* pane, shown while a cover sheet is open (command `edit_cover_layout`),
puts its texts and its box on the page as items to move, change or delete and switches the
built-in layout off for that page (page property *Cover sheet layout*); the texts keep
special texts such as `{company}` as their values, so they still follow the project. The copy
button of a row of the *Page templates* tab makes a template of the project from any page
template, a built-in one too (command `copy_page_template`); a copy of the cover sheet gets
the same items, so a company's own cover sheet is laid out once and inserted from there.

## Device-oriented engineering

Device tags (`-K1`, `-S3`, …) are assigned automatically.
Main function (coil) + auxiliary functions (contacts) form one device. Select a coil and
place contacts: they are assigned to it and numbered (13/14, 21/22, …).

## Device boxes and device connection points

Power supplies, measuring instruments and control modules without a library symbol:
*Insert › Device box* draws a dashed box of any size as a new device (`-A1`, with its
function text and parts like any other device; selected, it is resized at the grips of
its corners and edges, the points on a moved edge go with it), *Insert › Device connection point*
places its connections one click after the other. A point placed on the outline of a
box belongs to the box's device, leads away from the edge it is on and is numbered on
(1, 2, 3 …; `13` is followed by `14`); its designation (`L`, `N`, `PE`, `+24V`, …) is
edited in its properties. Each point is a connection of its own, distinct from
terminals: two points of a box are never connected by the box, they appear as
`-A1:L`, `-A1:N` in the connection and device connection reports, and the check reports
a designation used twice on one device. The properties of a point name its device box
(another box assigns it to that device); a point away from its box shows its device
tag, on its box the box shows it. Its designation can be dragged to any place and
aligned left, centred or right. The properties of a box set its width and height:
points on an edge that moves go with it, their wires follow. Moving, turning, copying,
cutting, deleting and saving as a macro take a box with its points; copies become a
new device with their own points. Commands: `add_device_box`, `update_device_box`,
`add_device_connections` (several at a distance, designations given or numbered on),
`update_device_connection`, `list_device_boxes`.

A box need not be a rectangle: *Insert › Device box with corners* draws its outline corner by
corner (double click, Enter or right click ends it), on the grid. Points on any of its edges
belong to it and lead away from the edge, what lies in a notch of the outline is outside the
box, and connections may be routed through the notch. A selected box has a grip at every
corner: the points on the two edges that move go to the nearest free place of the grid on
them, their wires follow. A point whose edge has no such place, or an outline with other
corners, leaves the point where it was: it keeps its device and shows its tag. An outline
that crosses itself or holds no area is refused. Turning a box turns its outline, mirroring
leaves it as it is, as with a rectangular box. Command line and MCP take the corners as
`outline` of `add_device_box` and `update_device_box`.

A connection point can be entered with its device: `-A1:L` in its *Belongs to device* field, or as a
designation of `add_device_connections` and `update_device_connection`, gives it to the
device `-A1` with the designation `L`. The first colon ends the tag, unless a device whose
tag holds a colon exists. Text without a device tag before the colon (`+24V:1`) stays a
designation.

*…* beside *Belongs to device* opens *Assign to existing device* with the devices the function
can belong to: a contact, for example, only to one with a main function. The search field narrows
the list, and so does a filter: one of your filter schemes for devices or a filtered device view of the
project, with a box for each of its quick inputs. *Choose view › Filter…* of the devices navigator
makes them ([reports and checks](reports-and-checks.md)). A click on a device moves the function to it in one undo step.

*Texts in the page scale* in the properties of a box (`scale_texts`) draws its tag, function
text and other texts in the scale of the page on schematic pages: at 1 : 2 half as large. On
other pages, and for the boxes of older projects, they keep their size. The readability check
measures the texts as they are drawn and reports those that get too small.

A box inside another one is a device of its own. *Nested in -A1* in its properties (`nested`)
puts the tag of the smallest box around it before its own, `-X1` becomes `-A1-X1`, and takes
it away again; the device is renamed everywhere, with the devices nested in it. Renaming or
moving the outer box later leaves the inner tag as it is.

A box can also continue a device placed elsewhere: give it the device's tag and choose
its *Role* in the properties (`role` of `add_device_box` and `update_device_box`). An
*Extension* adds connection points to the device, for a device too large for one box or
a library symbol that lacks some connections. Its points are new connections, and a
designation the device already has is reported as used twice. A *Pin view* shows some
connection points the device already has, for example only the supply of a PLC card on
the power page; tick them in the properties (`show_device_pins`) or place points with
their designations. A point on a view is the connection point it shows: wires drawn
there belong to that point's potential on every page, reports list the connection once,
from the device's own point, and the check reports a view of a point the device does
not have. Neither role is a second main function. The box shows a cross reference to
the device, and the device's main function to its boxes; copied without the device,
these boxes stay on it. A box with a role but no device placed is reported.

## Structure identifiers (IEC 81346)

Pages carry a function (`=A1`) and a location
(`+CAB1`). Devices placed on a page get its structure (`=A1+CAB1-K1`); on the page, tags
and cross references show only what differs from the page structure (EPLAN style),
tags are numbered per structure, copy / paste moves devices into the target structure,
changing a page structure can move its devices along. The device navigator groups by
structure; the title block shows the full page name (`=A1+CAB1/3`).

**Structure boxes** (*Insert › Structure box*) give an area of a page its own function,
location (or installation site, product): draw a rectangle (resized at the grips of
its corners and edges when selected) and set the aspects it overrides in the
properties; empty aspects are inherited from the page or an enclosing
box, nested boxes resolve to the innermost. A device belongs to the box its main
function's insertion point lies in: it gets the box's structure (`=SYS+FIELD-S1` on a
page `=SYS+CAB1`), its tag on the page omits what the box shows, and its full tag is
what the navigator, numbering, cross references and reports use. An aspect of a tag
equal to the structure around the symbol is inherited, any other is the device's own:
moving the main function into or out of a box, or moving, resizing, changing or
deleting the box, renames the device (all its functions) in its inherited aspects in
the same undo step and keeps its own; a tag that exists already is refused and reported
instead of merging two devices. The symbol properties show where each aspect comes
from. Boxes are copied, pasted and saved in macros with their devices; the check
*Structure identifiers* reports boxes that overlap without one lying inside the other, and
devices inside a box whose tag has another value for an aspect the box sets.
Commands `add_structure_box`, `update_structure_box`, `list_structure_boxes`.

**Regions** do the same with an outline of any shape: a polygon of at least three
corners that does not cross itself. A device whose main function lies inside takes the
aspects the region gives, as in a structure box; regions and boxes nest by their
geometry, the innermost wins (of two of the same size the region; of two regions the one
added first, of two boxes the one added later), and moving a device into or out of a
region renames it in the same undo step. A region also gives property values: a user
property of devices, functions, terminals or PLC points that allows a value per object
and is defined with `inherit_from_region` takes, for an object without a value of its own, the
value of the innermost region around it that has one (the properties show *From a region
that contains it*); these values are not stored on the objects but follow from where
they lie. Regions are copied, pasted and saved in macros and page templates with their
devices. A region has a type, the `kind` given to `add_region` (`structure_box` by
default); for now the type only groups regions for the overlap check, and every type
gives structure identifiers like a structure box. The check *Structure identifiers*
reports outlines that are no region (fewer than three or more than 1000 corners, a
corner that is no number or lies more than 1000000 mm from the origin, no area, edges
that cross, touch or run over each other); regions that overlap without one lying inside
the other while they are of one type, give one aspect or give a value of one property;
regions that overlap a structure box so while both set one aspect; devices on the common
edge of two regions that give them different values; and devices inside a region whose
tag has another value for an aspect the region gives. *Insert › Region* draws one: click its corners, end the outline with a double click,
Enter or a right click, then set its name, type, identifiers and values in the
*Properties*; a region is picked at its outline and its corners are dragged by their
grips. Regions are drawn on screen with a dash-dot outline and their name and
identifiers, and are left out of prints and exports. A project with regions is written in file
format 10. Commands `add_region`, `update_region`, `delete_region`, `list_regions`,
`get_regions_at`.

**Aspects and levels.** Besides function and location, pages and structure boxes can
carry a functional assignment (`==`), an installation site (`++`), another aspect
(`#`) and a higher-level product (`-`), in the order of a tag
`==PRD=A1++HALL1+CAB1#S1-U1-K1`; *Structure management* chooses which of them the
pages use. An identifier can have levels separated by a full stop (`=A1.P2`): the
structure management lists the identifiers as a tree, and the device navigator groups the
devices by the levels. Renaming a level renames the levels below it too. *Move up* and
*Move down* change the place of an identifier among those of its level (command
`move_structure`, which also orders the codes of a page aspect): the order is saved with
the project and followed at once by the device navigator, by the pages at *Sort pages by designation* (and with them the page tree),
nothing is renumbered, and an identifier added later to a reordered level goes to its end. Projects that
use these aspects or letter codes are written in the file format 3. Templates start the structure of a machine, a process plant,
a manufacturing line, a power supply system or a building with example identifiers.

**Structure for another project.** *Structure management › Save as template…* writes the
structure as a file: aspects, prefixes and separators, the schemes of the device tags,
letter codes, identifiers, codes of the document kinds and work areas. *Load template…*
takes it into another project in one undo step: the pages and devices that follow from it
are renamed, identifiers the project has already keep their descriptions, and what the file
does not set stays. The file is refused, naming them, when two pages or two devices would
get one name. Command line: `export_structure_template`, `apply_structure_template`.

**Letter codes.** *Structure management › Letter codes* chooses how the letters of
the device tags are written: IEC 81346-2:2009 with one letter (`-K1` relay, `-Q1`
contactor) or two letters (`-KF1`, `-QA1`), IEC 81346-2:2019 (`-SJ1` push button) or
the older DIN 40719-2 (`-H1` signal lamp). New devices get the code of their class
(relay, contactor, fuse, motor …): the one chosen in the device's property *Letter-code
class*, else the one of the symbol of its main function (a relay with main contacts is
a contactor; a user symbol has the class chosen in the symbol editor), else the one of
the product group of its part. The check *Letter codes of the device tags* reports
tags that do not fit and classes the project does not know, and *Rename devices*
renames them with all their functions (a tag that is taken gets the next number).
Without a choice the devices get the letters of their symbols and nothing is checked.
Plugins add schemes of their own, also with classes of their own.

*Codes of the classes* below the choice lists every class with the letters of its
symbols and its code, and the codes can be changed there: the scheme then becomes the
project's own (*Letter codes of the project*), starting with the codes of the scheme
chosen before; a class without a code gives its devices the letters of their symbols.
A project template passes the codes on to every project created from it, so a company
keeps its letters (`-QA1` contactor, `-KF1` relay, `-TB1` power supply unit) in its
template. Devices already placed, and devices copied with pages or macros from other
projects, keep their tags until they are renamed. Command line: `letter_schemes`,
`list_letter_classes`, `list_letter_codes`, `set_letter_code`, `renumber_devices
--letter_codes`.

**Types.** The type aspect of IEC 81346-1:2022 (`%`) is the type set in the property
*Type designation (%)* of a device, else the type number of its part: the device
navigator groups the devices by it, and the device list shows it once a device has a
type of its own. Command `list_type_designations`.

**Further designations.** An object can have several reference designations, one in
each structure it belongs to. A device keeps its tag and gets the further ones in its
property *Further reference designations*, one per line (`=B2-K5`, or `=B2` where it
keeps its name): the device navigator shows it in those structures too and finds it by
them, the device list shows them, renaming an identifier renames them, and the check
*Structure identifiers* reports undefined identifiers in them, designations that are
malformed and designations that are the tag of another device.

**Document kind (`&`, IEC 61355).** Pages can also carry a document kind, the fourth
part of the page designation (`=F1+MC&EFS/3`): switch it on with *Document kind &* in
the structure management and define its codes there, typed in or from a template
(*Document kinds IEC 61355-1 (DCC, examples)*); their order is the order of the pages.
Any classification works, DCC of IEC 61355-1, ICC of IEC/ISO 81355-1 or a customer
list: the codes are project data. The page properties set the document kind of a page.
Devices do not inherit it: it names the page in cross references, PDF bookmarks, page
selections (`&EFS` selects all its pages) and title blocks (`{page.document}`,
`{page.document.description}`, `{page.designation}`). The *Page tree* of the structure
management chooses the levels of the pages grouped by structure (e.g. `=` → `+` → `&`)
for the navigator, the web page of the project server, the PDF bookmarks and the table
of contents (a column per level); page numbers can count per designation, so that
`&EFS/1` and `&EMA/1` both exist, and *Sort pages by designation* orders the pages by
it. Commands: `define_structure` (aspect `document`),
`set_page --document`, `set_page_tree`, `sort_pages`.

**Aspects that only describe a page.** *Only describe the page* in the structure management marks aspects that
stay on the page and that its devices inherit, but that its full name leaves out: with the location
marked, page 3 of `=F1+MC` is `=F1/3` in cross references, reports and page numbers. While two pages would
then have one full name, the change is refused and names them, ten at most. Command:
`set_structure_aspects --describing`.

**Which aspects name a device.** *Device tags* in the structure management says for general devices, terminal strips,
cables and device boxes what each aspect does: *Identifying* aspects are part of the tag, a *Describing* one is not
and is that of the place of the device, one that is *Not available* the devices do not have. With the location
describing the terminal strips, `=F1+MC-X1` becomes `=F1-X1` and new strips are named like that; its property
Location still says `MC`. The devices are renamed in one step. While two of them would then have one tag, or a
released page would change, it is refused. The check *Aspects of device tags* finds tags that came in another way.
Command: `set_device_scheme`.

**Several identifiers at once.** *Edit several identifiers* in the structure management replaces a text in the
identifiers and their descriptions, turns identifiers into upper case or defines the rows copied from a
spreadsheet (identifier, description). It shows what changes before; a character that is not allowed is
refused, and identifiers that get the same text become one only when *Join identifiers that get the same text*
is on. A rename asks whether the levels below follow (`A1.1` with `A1`). A rename that would give two pages one
full name is refused and names them. Commands: `replace_in_structure`, `upper_case_structure`,
`paste_structure`, `rename_structure --levels_below`.
The table shows beside a renamed identifier what it was called when the table
first showed it. A description can have several lines (Enter).

**Another identifier for the pages of a node.** In the Pages pane, listed by structure, a double-click on a node
or *Rename…* in its menu gives the pages below it another identifier, with the functions on them; the rest of
the project keeps the old one. A device that also has functions on other pages is separated: they keep their tag.
With *Functions on other pages too* it goes along as a whole. The dialog shows what changes before, and joins
devices whose new tag exists already only on request. Command: `rename_page_structure`.

**Descriptions in several languages.** The descriptions of the identifiers and of the codes of the document kind
are texts of the project: the dictionary (*Project data › Project languages…*) lists and translates them, and an
export in another language writes them in it, in title blocks and reports.

## Live cross references

Contacts show where their coil is (`/3.4`), coils show a
contact image with all contacts and their locations, interruption points reference their
counterparts on other pages. *Connections › Cross references…* sets the format (prefix,
separator, row, row separator: `/3.4`, `3-4`, `/3.4.B`, `/3.4B`), when the structure of the target page is
shown (when it differs, always, never), how the target page is named (its full name,
or only its number within the section when it is in the section of the page the
reference is on: `/19.4` instead of `/1.4.19.4` on page `1.4.14`), what interruption points refer to (all other points, star from the first
point, pairs in schematic order, or a chain from page to page; the check reports a point
without partner) and whether coils draw a contact image. Command:
`set_cross_references`. Lists of locations (reports, the PLC overview, terminal strips)
always name the full page, and so does a reference whose short name is also the full
name of another page (a top-level page `19` beside `1.4.19`). *Default for new
projects* below the page setting is a user setting: the page naming of the projects
created with *New project* (a project template carries its own).

PLC inputs and outputs refer to the main function of their card, the PLC box or black
box with the same tag (`/2.1`), and that main function lists them, as a main function
lists its contacts; points without such a box refer to nothing. A point on an overview page
and the point of the schematic with the same card tag, function definition and connection
point designation refer to each other; the address does not count. The table of the
representation types switches these references off (multi-line and overview).

A main function lists its auxiliary contacts, and its contact image shows them, in the
order of the device definition: first the contacts the function templates of its parts
define, in their order, then the others by connection point designation, numeric ones
first (`13` before `43`), then the others (fewer characters first: `A1` before `11a`),
then those without; equal ones in schematic order. *Show only the first cross reference
to each representation type* makes a contact name only the first of several main
functions of its device, and a main function only its first device box, instead of the
list. A function placed outside the plot frame is named by its page alone (`/3`); the
references at it still show page and column of the functions inside. *Cross
references* in *Property placement* of a function and in the *Device* tab of a device
switches the references: *Automatic* as drawn so far, *Never* none, *Always* also
those that a function of the same device right beside it shows already; a function
without a value of its own takes its device's (the properties
`function.xref_display` and `device.xref_display`, which also take a value of the
function definition or the project). *Never* also leaves out the contact image of a main
function and the cross reference of an interruption point. Commands:
`set_cross_references --first_only`, `set_properties`.

*Main functions refer to their devices in the panel layout* adds the page and column of the device on the mounting
layout pages to the cross references of a main function; off in a new project. The prefix for pages of the panel layout
(*Prefix by the kind of the target page*) marks these references, for example `%8.3`. Ctrl + click leads to the
mounting layout page. Command: `set_cross_references --panel_layout true`.

*The panel layout refers to the main functions* is the other direction: the legend of the mounting layout pages lists
every device with a tag, those without a number after the numbered ones, each with page and column of its main
functions. The columns of the legend are wider then, so the views can get a smaller scale. Command:
`set_cross_references --panel_legend true`.

*Main functions refer to their devices in the device list* adds the page and column of the row of the device on the report
pages with the device list to the cross references of a main function, with *Auxiliary functions too* also to those of an
auxiliary one; off in a new project. A device is named once in each list, at its first row. The prefix for report pages
marks these references, for example `>7.1`. The list shows the way back in its column *Location*. Command:
`set_cross_references --device_list true --device_list_auxiliaries true`.

*Manual cross reference* (`function.manual_cross_reference`) in the *Properties* tab of a function is a text of one or
several lines written before the automatic cross references, for example the place in a document outside the project.
It also shows where these are switched off with *Never*; an interruption point has its own text instead. Command:
`set_properties`.

*Which representation types refer to each other* is a table of the ways a function is drawn: a cleared box
switches the cross references of functions drawn as its row (single-line, say) to those drawn as its column
(multi-line) off, in that direction only. Command: `set_cross_references --no_references single_line>multi_line`.

Further switches write references *In parentheses* (`(/3.4)`), with the *Row before the column* (`/3.B.4`),
*Without the page on the same page* (`.4`) or with *Only the differing aspects of another page*: on a page of
`=A1+CAB1` a target in `=A1+CAB2` is then `+CAB2/3.4`. *Prefix by the kind of the target page* gives references to
overviews, reports or the panel layout a mark of their own. All change every reference of the project at once.

**Subprojects.** In a subproject the functions and interruption points keep naming their counterparts on the pages that
stayed in the main project, as they did there: a contact its coil, a coil its contacts in its contact image, an
interruption point the points it belongs to. These references are texts, because the pages they lead to are not in the
file; the prefix *Main project of a subproject* marks them, and the check does not report such a counterpart as missing.
They show the state at the time the pages were taken out and are gone once the subproject is inserted. Those to
the device list are left out. `list_cross_references` names them as `external`; prefix:
`set_cross_references --prefixes '{"external":"^"}'`.

Coils and thermal overload relays draw their contact image below the symbol, right of
its connection points, so that it stays clear of the conductors of all poles. *Contact
image of coils and overload relays* switches it off; *Also for other devices with
auxiliary contacts* gives motor protection switches, circuit breakers and the other main
functions one too, listing their contacts. *Below the symbol* or *At the bottom of the
page* sets where it goes; a symbol can have its own place in *Property placement*, and
dragging the contact image of a selected symbol places it by hand (*Reset* puts it back).
*Contacts with connection points* draws a row per contact with its connection points and
its cross reference, and a row with its own symbol for an auxiliary function that is no
contact (a shunt trip, a motor operator), which the cross leaves to the tag block; *Cross with cross references* draws the classic cross instead: a
normally open and a normally closed contact above a line (the main contacts left of them,
if there are any) and the cross references of the contacts below it in their columns, a
changeover contact in both. Commands:
`set_cross_references --contact_image_place --contact_image_form`, `place_contact_image`.

*Table with cross references* is a ruled table with a column per kind of contact; its
headings are the contacts themselves or texts of your own, and a contact of the part that
is not placed yet stands there by its connection points. Further options put the cross
references on the left, arrange the contacts vertically side by side, underline the cross
references of the contacts that open, make the texts smaller, hide the first or second
designation and leave out the contacts that are not placed. *Own cross reference* writes the
place of the symbol itself above the image; the numbers and types of the first two parts of the
device can stand above or below it, and the image makes room for them. The image can be turned by 90, 180 or 270 degrees; its texts
stay readable from below or from the right. A cross or table can have a least width and height;
0 fits it to its entries. *Contact image with settings of
its own* in *Property placement* gives one device its own form and options, which win over
those of the project; *No contact image* as its place lists its contacts as cross references
beside its tag instead, and any other place draws one although the project draws none. A
placement scheme saved from the symbol carries these settings. Command: `set_contact_image`
(with `id` for one device).

Besides the interruption point with its open arrow the library has a compact one (*Interruption point, compact*, `intr_compact`): a short stem with a small filled arrow and its name beside the tip, for dense distribution drawings. It behaves as the other in every way: direction, chains and cross references come from its function, not from its drawing, and replacing one by the other keeps them.

In a chain an outgoing interruption point (its arrow points right or down) refers only
to the incoming points of the next page with the same name, an incoming point (arrow
left or up) only to the outgoing points of the previous such page, so that a `+24V`
running over many pages shows the next and the previous page instead of a long list.
When the conductor comes in at several points of the next page, the outgoing point
lists them all, and each of them refers back to it. The first page refers on, the last
back; points all on one page refer to each other.

*Points with this name* in the *Display* tab of an interruption point lists the points of its name in their order, shows one with a
click and moves them up and down: the order decides the pairs, the source of the star and the way of the chain. Without an
order by hand it is the schematic order (*Schematic order* returns to it); a point placed later comes after the sorted
ones. *Names* beside the name offers the names in use, those without a counterpart first. Commands:
`list_interruption_points`, `sort_interruption_points`.

The pane *Interruption points* (*Connections › Navigators*) lists all names with their points in order: what each refers to, the points without
a counterpart (also those names alone), and the same moves up and down. The button beside a name places one more point of it with the next
click on the page.
With interruption points selected on the page, the arrow button beside a name gives them this name, and the copy button beside a point gives them its
name, function text and properties, but not how it is drawn or sorted. Command: `name_interruption_points`.

*Source of the star* in the same place (property `function.interruption_star`, command `set_properties`) makes one name a
star in every mode: its source refers to all other points of the name and they refer to it, and the other names go on as
the project sets. With several sources each of the other points refers to all of them.

The text of the cross reference is a pattern with placeholders, *Cross reference text*
in the same dialog: `{ref}` the reference as above (the default), `{page}` and
`{column}` of the counterpart, `{label}` its name, `{device}` the tag of the device the
conductor reaches first from the counterpart (a terminal, plug pin or connection point
of a device on its page), `{device.short}` that tag without the structure equal to the
point's, `{pin}` its connection point (`A1`, the terminal `3@2`, with its connection
point `1:a`). `{device.short}:{pin} {ref}` shows `-XD1:1:a /3.2`. A placeholder without
a value takes the text up to the next one along, so that a point whose conductor reaches
no device shows only `/3.2`. An interruption point can have a text of its own in its
property *Cross reference text*. Command: `set_cross_references --interruption_text`.

An interruption point is *incoming* or *outgoing*. The properties show both types as
pictures, for the point being placed (Tab: the other type) and for placed ones, one or
several at once. The shipped symbol draws them with a filled arrow in the direction of
flow: an incoming point has its connection point at the tip of the arrow, an outgoing one
behind it, so that an incoming point at the left end of a conductor and an outgoing one at
its right end both point to the right and connect. Changing the type keeps name, wires and
connection point. *From the arrow* takes the type away again. Command:
`set_interruption_direction`.
Below the type the properties show what interruption points refer to and change it, for the
whole project (command: `set_cross_references --interruptions`). The type decides the cross
references only in a chain; with another choice the properties say so.
With several points selected, the properties give all of them one name or each its own
(Enter: the next one). Command: `rename_interruption_points`.

The name and the cross reference of an interruption point follow the arrow: for
horizontal points the name above and the cross reference below the conductor, ending at
the connection point, so that they stay inside the page at its edge; for vertical points
beside the arrow (cross reference below the name). *Display* in the properties puts
them above, below, left or right of the arrow instead, for all selected points at once
(right of a right arrow: in one line after its tip, for conductors 4 mm apart); with one point
selected, each text can be dragged on its own without moving the symbol, and the
reset button returns to the automatic placement. The places are saved with the project
and used by the PDF, SVG and DXF exports; the cross reference stays a link to its page.
Command: `place_interruption_texts`.

The texts can stand upright, as on drawings where the points at the ends of vertical
conductors are lettered along the conductor. *Turn along a vertical conductor* in the
properties does that for a vertical point (the box is off for horizontal points, whose
texts already run along the conductor): the name and the cross reference in one line right
of the conductor, reading from bottom to top and running back from the connection point.
Turning puts the side on automatic and drops the texts placed by hand; choosing another
side afterwards takes the turn back. A text placed by hand has an angle of its own in
degrees, counter-clockwise on the page (90: from bottom to top), which does not change
when the symbol is turned or mirrored, and which a drag keeps. The command takes `along`
(true or false; it needs the side `auto`, so another side given with it is refused, as
is a horizontal point) and `label_angle` and `xref_angle`: given without offsets, 90 or
270 on a vertical point lays that text along the conductor as `along` does (reading from
bottom to top or from top to bottom), any other angle turns the text about its current
anchor, so give its offsets (`label_x`, `label_y`, `xref_x`, `xref_y`) too. The answer
shows the angle of every text and whether the points are turned. Older projects load
unchanged: a text without an angle is horizontal.

In the editor a cross reference is followed with Ctrl + click (the key that opens links,
*File › Settings › Keys and gestures*): the page it names is opened, and for an
interruption point its counterpart is selected and centred. While the key is held, the
pointer is a hand over a cross reference.

## Connectivity / potentials

Wires, T-junctions (with connection dots), terminals,
potential connection points (L1, N, PE, +24V, …) and interruption points are evaluated
into nets across pages. Selecting a wire highlights its whole potential.

## Editing

Select / window select / move with wires that follow and stay square, rotate, mirror,
copy / cut / paste (via clipboard, devices get new tags; on another page at the
coordinates they were copied from, on their own page at the pointer), undo / redo, texts, grid
snapping, pan and zoom. A wire attached to something that moves keeps its direction:
a corner or a junction at its far end slides along the wire there (a junction on a
rail stays on the rail), otherwise the wire gets a jog or a route around what is in
the way, and a wire that cannot be squared without touching another connection stays
diagonal. Connection definition points and cable definition lines stay on their
wires unless they are moved themselves; a line that cannot stay across exactly its
wires stays where it is. With *Route the connections of moved items anew*
(*Connections › Wire crossings…*, off by default) such a wire is routed again
together with the corners after it, up to the next connection point, junction or
branch, on the way of the least weight: its length in grid steps, 1.2 per bend and
1.5 per wire crossed; a connection without such a way is squared as before. *List a
warning per line instead of reconnecting moved devices* in the same dialog shows the
level its value comes from; *Reset to level above* removes the project's value and *Use
as my default* writes it to the settings file of the user, which every project without a
value of its own takes.

A moved wire stays connected too: its end at a connection point of a symbol that
stays gets a new leg from that point (a jog instead where the leg would touch another
connection point or wire), its end on a wire running through slides along that wire,
and other wires at the point stay there; a straight wire keeps its direction and lands
where it was dragged to, a wire held at both ends does not move along itself. Drops
from a moved rail follow it only across the rail, so they keep their place when the
rail is moved along itself. *Edit › Keep connections* (on by default) turns this off together with
the stretching of attached wires, so that the selection moves alone and leaves its
connections; holding Alt when a drag starts reverses the setting for that drag. To
disconnect one end, select the wire and drag the square handle at that end: only that
end moves, it connects to what it is dropped on and the wire stays square. Commands:
`move_items` (`keep_connections`), `move_wire_end`.

Editing aids: *Edit › Object snap* has six toggles (endpoint, midpoint, intersection, centre, perpendicular, tangent) and shows a marker at the snapped point; perpendicular and tangent start from the last point; grid sizes 1, 2, 4, 8 and 16 mm (View), which a schematic, overview or graphics page keeps as its own with *Keep on this page* or the *Grid* row of the page properties (`set_page --grid`); on such a page the *Grid size* menu changes the page's size, an edit that *Undo* takes back and that a released page refuses;
connection points and wire ends off that grid (imported drawings, device boxes of any
size) add invisible grid lines through them, so the pointer snaps to them where they
are nearer than the grid, wires can start at such points and things can be connected
to such wires; a symbol being placed or moved snaps from its own connection points
(and a moved wire from its ends), so they land on such lines and auto-connect joins
them; a
coordinate field in the status bar (`x y` from the base point or `@dx dy` relative to the last
point, `@length<angle` in degrees, Enter acts like a click of the current tool, Enter on the empty field ends the shape); *Home › Align* (edges or
centres), *Distribute* (evenly, horizontally or vertically), *Move selection by…*
and *Multiple copy…* (n copies at a fixed distance, new tags and terminal numbers; the distance typed in mm or, with *Place with the
mouse*, given by the click that places the first copy, with a preview of all copies until then);
attached wire ends follow. Commands: `align_items`, `distribute_items`, `copy_items`.
*Home › Bring to front* and *Send to back* draw the selected symbols, texts, pictures and
shapes over or under the others of their kind (commands `bring_to_front`, `send_to_back`); *Bring
forward* and *Send backward* pass only the next one that overlaps them (`bring_forward`,
`send_backward`). The context menu of the page has all four under *Order*.
*Properties…* (F2) in the same menu opens the properties of whatever is selected, and *Layer* lists the layers with a check
mark at the current one and puts all selected texts, shapes, dimensions and images onto the one clicked, in one undo step.

**Groups** (*Home › Group objects*, *Ungroup*): the grouped objects of a page are selected by a click on one of them
and moved, copied and deleted together; groups nest, and *Ungroup* breaks up the outer one only. Properties and
functions of one object stay those of the object clicked; for a text or graphic they are those of the function of the
group, multi-line before single-line. Alt held at the click picks one object alone; it stays in its group when it is moved. With
*Grouping* off every object is on its own, and copies are in no group. Commands: `group_items`, `ungroup_items`.

**Coordinates** (*Edit › Coordinates*): *Enter coordinates…* (F8) opens a small
window while a placing or drawing tool, or *Set base point*, waits for a point on the page
worked in: `x y` and `length<angle` start from the base point, `@dx dy` and
`@length<angle` from the last point and `!x y` from the page origin (always mm, also while
the status bar counts in grid units; degrees counter-clockwise). A space, a comma or a
semicolon separates x and y, so decimals take a point: `12.5 7.5`. Every point typed acts
like a click, and the window stays open while the tool waits for the next one. Enter on
its empty field ends a wire, polyline or polygon; Esc first cancels picking the base point
or the wire or shape drawn, as on the page, and closes the window only when nothing is
left to cancel. The window closes when the tool ends, after a base point typed with the
Select tool and when another document is worked in. *Set base point* (on while it waits;
choosing a tool or another document ends it) takes the next click or typed point as the
base point of the page pane, marked on the page by a circled cross (a typed `x y` starts
from the base point shown before, as the status bar counted; `!x y` is a page point). A
page pane has one base point: setting it on another page moves it there, and a second
page pane has its own. The status bar then shows the position of the cursor on that page
relative to it, marked Δ, until *Reset base point*. *Coordinates in grid units* counts
the coordinates of the status bar in steps of the grid, marked with × and the grid size.
*Increment* is the step of the arrow keys that move the selection or the keyboard cursor: the grid size unless
another step is chosen. Base point, increment and grid units belong to the editor, like
zoom, and are not saved in the project; opening or creating a project forgets the base
point. F8 and the window work for a page in the main window and are off while the page
worked in is in a window of its own; there, use the coordinate field of the status bar.

**Dynamic input** (*Edit › Coordinates › Dynamic input*, on unless switched off): while a
wire or a shape is drawn, its length and angle, its size, its radius or the angle of an arc
stand beside the cursor. A number typed over the page opens a field there, and the preview
follows what is typed. It is measured from the point the wire or shape goes on from: `50`
is 50 mm towards the cursor (a wire runs along the axis), `50<30` 50 mm at 30 degrees, `<30`
at 30 degrees as far as the cursor, `40 20` 40 mm to the right and 20 mm down. For a
rectangle, an ellipse or a box `40 20` is its width and height towards the cursor, for the
end of an arc `90` is the angle it runs over. `@dx dy` and `!x y` are those of the
coordinate window, as is every entry before the first point. Tab goes on to the second
value, Enter places the point, Esc or a click on the page closes the field and keeps the
shape. A character that is the key of a command stays with the command.

**Keyboard cursor** (*Edit › Coordinates › Keyboard cursor*, F9): a point on the page
that the keys move, drawn as a square with four arms, apart from the crosshair of the
pointer. The arrow keys move it by the increment. While something is selected and the
cursor is hidden they move the selection as before; otherwise the first arrow key shows
the cursor at the pointer (else at the last point or in the middle of the page), on the
steps of the increment from the base point. Shift with an arrow key jumps to the next
insertion or element point that way: insertion and connection points of symbols,
junctions, wire ends, texts and the points of shapes, the nearest one within 45 degrees
of the direction first (Alt with an arrow key stays *View back* and *View forward*).
Enter clicks at the cursor with the tool in use: it selects, places a symbol or a text or
adds a point to a wire or shape; Enter again on the point placed last ends the wire,
polyline or polygon. The status bar shows the position of the cursor, relative to the
base point, and the view follows the cursor when it leaves the page pane. Moving or
pressing the mouse over the page gives the page back to the pointer; F9 shows or hides
the cursor. The keys stay with a text field that has the keyboard; they can be changed in
*File › Settings › Keys and gestures*.

With several symbols selected, the *Properties* pane lists the properties their devices and
their functions have in common. A value they share is shown, *(several)* stands where they
differ, and an entry goes to all of them as one undo step, or to none when one refuses it.
*Home › Find › Select same type* extends the selection to the same symbols, wires, texts or
shapes of the page. Command: `set_properties` with `objects`.

*Table of objects* (*Project data › Tables*) collects objects of several pages in one table: *Add
the selection* adds the selected functions with their devices and the cables of the selected
wires, page after page. *Add column* picks the properties; a dash stands where an object has no
such property. The arrow of a column writes its first value to all rows that have the property,
as one undo step. Commands: `list_property_table`, `set_properties` with `objects`.

*Add tag column* splits the device tag: the function, the location and the other identifiers, the
device above, digits, letters, counter and subcounter each in a column of its own. A cell renames
the device or the cable; at a function it moves that function alone to the device of its new tag, as
*Parts of the tag…* does. The arrow gives all rows the part, or none when one of them cannot have
it: a device never joins another one this way. A double click on a heading names the column, and the arrows beside it move it to the left or right. Command: `set_tag_part`; `list_property_table` takes `tag.letters` and the like.

*Save scheme* keeps the columns of the table and their names in the project under the name typed; *Scheme*
brings them back, *Delete scheme* removes them. The rows are not part of it. A scheme is an export profile
like those of *Edit in table*, with `objects` as its table, and gets into other projects as one: with the
company library or a project template. Its export writes all devices, cables and placed functions that have one
of the columns; the file is not read back. Commands: `set_export_profile`, `remove_export_profile`.

*Paste* makes the copied devices new ones with the next free tags. *Paste and keep tags*
(`Shift+V`) leaves their tags as they are: the functions join the device of the same tag, a
further main function of it as an auxiliary one; cables get tags of their own either way.
Command: `copy_items` with `tags` and `to_page`.

*Paste to number later* gives the pasted devices tags with a question mark (`-K1?`) and uses up
no number. *Device numbering…* with *Only tags with a question mark* numbers them in one run and
leaves all other tags. Until then the check `open_tags` names them, and cables with such a tag.
Commands: `copy_items` with `tags` `later`, `renumber_devices` with `only_open`.

*Device tags…* sets for the project what *Paste*, *Multiple copy…* and macros do with devices it already has: new tags
(the default), keep the tags, or tags to be numbered later. *Paste with new tags* and the two commands above go before
it. Commands: `device_tags` with `paste`; `copy_items` and `insert_macro` without `tags` follow it.

With *Ask at each paste, with this choice first* there, *Paste* and `Ctrl+V` ask which tags the devices get before
anything is pasted. *Always paste this way in this project* takes the answer as the project's choice and ends the
question. *Multiple copy…* and macros, those of the insert center too, ask in the same way, unless tags are chosen
beside the macro. Command: `device_tags` with `paste_ask`; commands never ask.

Terminals numbered with digits follow the same choice: with new tags they take the next free numbers of their strip, or
those of the numbering scheme chosen under *Pasted terminals and pins*, which numbers the pins of a new plug too; with
the tags kept they keep their designations; to be numbered later they get a `?` in place of the number, which *Number by
rule…* with *Only designations with ?* numbers. Command: `device_tags` with `member_scheme`.

The same dialog switches the automatic numbering off for groups of devices: general devices, fluid devices, device
boxes, terminal strips, plugs and PLC cards. A device of such a group keeps its tag when it is pasted and gets one to
be numbered later (`-K1?`) when it is placed. *Paste with new tags* and the tags chosen beside a macro or in a command
go before it. Command: `device_tags` with `not_numbered` (`general`, `fluid`, `boxes`, `terminals`, `plugs`, `plc`).

Where tags carry a number in front of the letters (`-3M1`, `-1CR`), the same dialog can let copies with new tags count
that number: `-3M1` becomes `-4M1` and `-3M2` beside it `-4M2`, instead of the next `-M` tag without it. Tags without
such a number are numbered as before. Command: `device_tags` with `paste_prefix`.

## Texts

Free texts with rotation (0 … 359°, e.g. reading upwards along a terminal
strip), left / centred / right alignment, a vertical anchor, word wrap at a set
width, a width factor of the letters (0.8: narrow lettering; drawn so on screen and in
the SVG, PDF and DXF / DWG exports), bold / italic / underline, a border and an opaque
background, and a hyperlink
(Ctrl + click opens it; clickable in the PDF and SVG export). A file named by a path is no
link that opens; *Project data › Project maintenance › Find linked files* takes such files
into the project, and the link then opens a copy of the file (a type that may run something
is only saved). A double-click on a free text
edits it on the page: Enter or a click beside it keeps the text (one undo step),
Shift + Enter breaks the line, Esc leaves it as it was. **Special texts** show
project and page properties anywhere on a page: placeholders such as `{page}`,
`{project}` or `{prop:Name}` (the same as in title blocks, Insert › Special text) are
filled in when the page is drawn. A **path function text** (Insert › Path function
text) is the function text of all functions in its column that have none of their
own; the device list, terminal, plug and PLC diagrams use it. Texts turn with a
rotated selection; DXF / DWG import keeps text rotation, alignment and width factor. The texts of a symbol
have a width factor too, set in the properties of the symbol editor. Command line /
MCP: `add_text`, `update_text`.

*Function texts of the device…* (*Devices*, or the menu of a selected symbol) lists all functions of a device, placed
or not, with their function texts. *Use for all* carries one text over to the others, translations included; *Apply*
enters what was edited as one step. A function on a released page keeps its text. Command line / MCP:
`list_function_texts`, `set_function_texts`.

*Rename device…* onto a tag that is taken offers to merge the two devices and lists what does not go together: values
that differ, with a choice of the one that stays, two main parts or main functions and connection points both have.
Command line / MCP: `list_merge_conflicts`, `rename_device` with `merge` and `take`.

## Schematic graphics

Lines, rectangles, circles, ellipses, arcs, sectors (*Insert › Graphics › Sector*:
centre, start point and end point, closed by the two radii), polylines,
polygons, splines (*Insert › Graphics › Spline*: a smooth curve through the clicked
points, a centripetal Catmull-Rom curve, open or closed by *Closed curve* in its
properties; Bézier curves in the PDF and SVG export, a polyline along the curve in the DXF
and DWG export) (width, colour, dashed, filled), dimensions (aligned / horizontal / vertical,
scale, unit), PNG / JPEG images (also in the PDF and SVG export). **Layers**
(navigator › Layers): visible, locked, printed, colour, line type, line weight, text height,
bold / italic, transparency and plot style name; new items land on the default layer of their kind;
DXF / DWG export per layer. *Move up* and *Move down* change the order of the list (command
`move_layer`; renaming and deleting are `rename_layer` and `remove_layer`); the order is for
display only and does not change what draws on top. The texts of symbols and wires (device tag,
placed properties, connection point designations, contact image, wire labels) can be put on a layer in the
text mode and take its colour, text style, transparency and visibility.
*Export…* and *Import…* of the Layers pane carry the layers with their settings to
other projects as a settings scheme (the whole scheme carries them too).

**Arrow ends:** lines, arcs, polylines and open splines take an arrow head at their start
and at their end (*Arrow at the start* and *Arrow at the end* in their properties: no arrow,
open, closed or filled arrow; command line / MCP: `set_shape_arrows`). The head grows with
the line width (2.5 mm long, ten times the width of wider lines), follows a curve and is
drawn alike on screen and in the PDF, SVG and DXF / DWG export; the line stops at the base
of a closed or filled head.

**Line types:** besides the built-in solid, dashed, dash-dot, dotted and dash-dot-dot lines a
project has a **line-type table** (Layers pane, *Line types*; command line / MCP:
`list_line_types`, `set_line_type`, `rename_line_type`, `remove_line_type`). An entry has a
name, typed in the table (e.g. *Supplied by customer*): shapes, layers, page templates, macros
of the project and revision styles that use the line type keep it when it is renamed; the name
must not be empty, that of another line type (upper and lower case count as the same) or a
built-in one. It also has a pattern in mm (above 0 a stroke, below 0 a gap, 0 a dot, e.g.
`6 -1.2 0.4 -1.2`), a pattern length that stretches it, a colour index (AutoCAD colour 1 to
255) for the lines without a colour of their own, and a projection: anew at every corner or
continuous along the whole outline (curves always run on). A shape takes a line type and its
own pattern length in its properties (*Line type*, *Pattern length*; `set_shape_line_type`), a
layer in the Layers pane (`set_layer_line_type`). The patterns are drawn as strokes, alike on
screen and in the PDF, SVG and DXF / DWG export. Projects without the table are written as
before; older versions draw such a line dashed.

**Segment table:** the properties of a line, polyline, polygon, spline, rectangle, circle,
ellipse, arc or sector list its points with their coordinates (from the base point of the
page when one is set) and the straight segments between them with their length and angle,
all typed: a typed length or angle moves the end point of its segment, the middle moves the
whole shape, a corner of a rectangle keeps the opposite corner. Points of polylines,
polygons and splines are inserted in the middle of a segment and removed there. Arcs and
sectors take a typed *Start angle* and *End angle*; angles count counter-clockwise from 0
pointing right. Command line / MCP: `get_shape_segments`, `set_shape_point`,
`set_shape_segment`, `set_arc_angles`, `insert_shape_point` and `remove_shape_point`.

**Trim tools** (*Edit › Graphics*) change the lines and outlines on a page. *Cut off section* removes the
section clicked, up to the next crossing with another shape, corner or end on both sides: a circle becomes an arc, a
rectangle a polyline, and a shape nothing crosses is gone. *Change length* moves an end of a line, arc or open
polyline along it, to a click, to a crossing under the pointer or by a typed length (below 0: shorter). *Round
corners* and *Chamfer corners* work on the corners of rectangles, polylines and polygons and on two lines whose ends
meet, which get an arc or a line between them; the radius or width, clicked or typed, stays for the next corners until
the tool ends. A shape of a group is trimmed alone, and what is added joins its group. Splines are left out. Segments of
polylines and polygons can be arcs (*Arc* in the segment table, degrees counter-clockwise); older versions draw them
straight. Commands: `cut_off_shape`, `change_shape_length`, `fillet_corner`, `chamfer_corner`, and `sweep` of
`set_shape_segment`.

A selected item shows **grips** that change its size or shape while dragged, on the
grid: the corners and edge middles of rectangles, ellipses, structure boxes and device
boxes, the corners of images (the aspect ratio is kept), the ends and corner points of
lines, polylines, polygons and dimensions, the points a spline runs through, four points on a circle for its radius and
both ends of an arc or a sector. A round **turning handle** above a selected shape, image or text
turns it about its middle, in steps of 15° (1° with Alt held) with the angle shown
beside the pointer; rectangles, ellipses and images keep the angle (*Rotation* in their
properties) and their grips follow it, the other shapes turn their points. The
properties of a shape show its size: width and height of
rectangles and ellipses, the length of lines and the radius of circles, arcs and sectors can be typed,
the size and outline length of the others is shown. The **scale** of a page (page
properties, `set_page scale`, 1 : 50 is 50) is the real length per millimetre on the
page: sizes of shapes are shown in it and new dimensions measure in it, for simple
equipment layouts and floor plans drawn to scale.

Command line / MCP: `add_shape` draws a line, rectangle, circle, ellipse, arc, sector,
polyline or polygon with its points, line type (solid or dashed), line width, colour,
fill and layer and returns its id; `update_shape` changes its points and pen. `spline`
makes a polyline or polygon the smooth curve through its points. A shape
draws dash-dot on a layer of that line type.

## Wire crossings and T-connections

Wires that cross without a connection are drawn as a plain crossing, or the vertical
(or horizontal) wire jumps over the other with an **arc**, a square **bridge** or a
**gap**; close jumps on a wire become one. T-connections show a **dot**, a **large
dot** or **no dot** (a plain T); a connection of four or more wires always keeps its
dot, so that it never looks like a crossing. *Connections › Wire crossings…* sets
both with a preview; the setting is saved with the project and in settings schemes
and applies to the canvas and the PDF, SVG and DXF export alike. Command line / MCP:
`wire_settings` (`jump`: none, arc, bridge, gap; `jump_wire`: vertical, horizontal;
`tee`: dot, large_dot, none; `point_mark`: diamond, stroke, dot, none; `reroute`; `source_by`: placement, tag_order). The same
dialog sets which end of a connection is its source ([Source and
target](connections.md#source-and-target)).

The same dialog sets the **mark of the connection definition points**: a diamond, a short stroke, a dot or no mark, only the
values beside the wire. A point that shows no value always has a mark, and a selected point too, so that it can be found.

A wire that ends on the connection point of a device belongs to that point: a wire
running across the point is not connected there (no T-connection, no dot) unless a
connection symbol joins them. A wire drawn from a terminal whose connection point lies
on a passing wire thus stays apart from that wire.

## Routing

Auto-connect draws wires between facing free connection points when
symbols are placed or moved; while a symbol is placed or moved with the mouse, faint
dotted lines show the wires it would draw; the wire tool can route around symbols and other wires
(A); collinear wire pieces can be joined. Also as `route` / `autoconnect` commands.

A drag with a symbol on the cursor places a row: copies follow the pointer across or
down the page, at the width of the symbol in steps of 8 mm (terminals 8 mm apart, like
the poles of a device), and on release all are placed and joined in one undo step.
Terminals number on in their strip, contacts in their device, devices take the next tag.
The row ends at the edge of the page; Esc gives it up and keeps the tool. A symbol is not
placed on the insertion point of another symbol, nor where a connection point would lie
on one that leads the same way: a message names the symbol there, and of a row nothing is
placed. Connection points that face each other may touch and connect their symbols. A
pump, a valve or another symbol with two ports put on a pipe turns to its flow, from a
pump or supply towards a suction port; where the page does not tell the flow it only turns
into the line. Command: `place_symbol` (`count`, `pitch`, `down`).

## Property placement

Drag the tag block of a selected symbol; place further device
properties (description, part / type number, manufacturer, designation, connection
points, structure) beside it.

Connection point designations are placed beside the lead of their connection point,
moved along it, to its other side or out beside the wire where the symbol's graphics,
wires, nearby symbols or the symbol's other texts are in the way. Drag one of a
selected symbol to place it by hand, or choose left, right, above or below for each
in *Property placement*; *Reset* returns it to automatic placement. On a chosen side a
designation is moved along the lead, out of the symbol, as far as it takes to clear the
symbol's graphics; one you dragged stays exactly where you put it. The placement turns and mirrors with the symbol and never moves the connection point. Command:
`place_pin_label`. The designation of a symbol with a single connection point (such as a
device connection point) is dragged freely and keeps its alignment.

*File › Settings › Further project settings › Connection point designations* moves the
automatically placed designations of the whole project: *Side* tries them to the left of
the leads (above horizontal ones) or to the right (below horizontal ones) first, and the
two shifts move them in mm to the right and downwards (negative: to the left and
upwards). A page takes values of its own among its properties (`page.pin_label_side`,
`page.pin_label_offset_x`, `page.pin_label_offset_y`). A designation placed by hand, or
one whose symbol has a shift of its own for them, stays where it is.

A symbol of your own can name the side each designation is tried on first: select a
connection point in the symbol editor and choose *Designation side*. Give the upper
connection points of a four-pole breaker the same side, and 1, 3, 5 and 7 stay in one
row where something would push one of them aside otherwise. The side turns and mirrors
with every placed symbol; texts or wires in the way still move a designation, and a side
chosen on a placed symbol comes first. Command: `set_pin_designation_side`.

Every connection point of a placed function has a stable id that it keeps when the symbol
is replaced by another one, when its library symbol gains or loses connection points and
when the project is saved and opened again (a library symbol keeps each point on the pin of
its designation); a point the new symbol lacks is dropped, a replacement of the symbol
reports it, and its id is never given again. A point also carries logic attributes: its
designation, a description, its type (electrical, fluid or internal, from the symbol), the
signal and potential type, the direction (in, out, both, none), the termination, how many
connections it takes, the jumper kinds it accepts, potential transfer and the fluid port
type. Formats read them as properties of `connection_points` (for example `id` or
`direction`). Commands: `list_points`, `set_point_property`, `reset_point_property`.

Placed automatically, the tag block sits left of a vertical symbol and above a
horizontal one. Where it would run into a neighbouring symbol there, it goes on the
other side, above or below, whichever is first clear of symbols and wires with all its
lines, the cross references included. The tag of
a function right beside one of the same device in the same row (such as surge
arresters drawn pole by pole) is shown once, at the first of them, like the strip tag
of a row of terminals and the plug tag of a row of plug pins and sockets; so are the
cross references the first one shows too (a main contact beside an auxiliary contact
keeps its own). A tag block placed by hand stays where it is.

PLC inputs and outputs write their card tag and their address in fields of their own;
their tag block holds their function text and is placed, dragged and set in *Property
placement* (*Display* in the properties) like that of the other symbols.

The strip tag and number of a terminal and the card tag and address of a PLC point are dragged
like the tag of a coil: select the symbol, then drag the text. *Edit › Reset text position*
(also in the context menu) takes the tag, the label or name and the cross reference of the
selected symbols back to their automatic place, a text of the symbol to its field; commands:
`move_text`, `reset_text`. In the page file `tag_offset` and `label_place` place these texts too.
Where the tag block of a PLC point shows a function text, `tag_offset` places that block and the
card tag stays in its field; it is then moved by dragging it or with `move_text`.

## Text mode

*Edit › Text mode* (Shift + T) shows every text of the selected symbols and wires in a
dashed frame: the tag block, the placed
properties, the connection point designations, the texts of interruption points, the
contact image, the texts the symbol itself writes from its device (number and strip tag of a terminal, label; only what is changed is kept as user defined at this symbol, the rest follows the symbol), the placed wire labels (number, colour, cross-section, core, cable) and the
cable core texts. A field without a value is framed too and shows its name in grey above it; a
click into it types its value in place, a double-click does so for any field that holds
a value of its own. A click gives a field a handle: drag it and the baseline of its first line lands on the grid of the page (Alt: freely; for a text at an angle the grid is turned with it, so that texts at the same angle line up),
turn it by its turning handle (as the handle of a symbol: steps of 15°, 1° with Alt held), make its box
narrower or wider by its side grips, and the text wraps at the box. The bar below it
sets the text height, bold and italic, the alignment, the angle, the layer and the box
width, as far as the text keeps them, and *Reset* takes it back to its automatic place.
A click on another symbol or wire shows its texts instead, a click beside every object none;
Ctrl + click on another symbol or wire shows its texts too. Ctrl + click or a frame gives several fields a handle, which then move and are formatted
together; the arrow keys move them so that the baseline of the first line lands on the next
grid line, Alt + arrow by 0.1 mm; Ctrl + A gives every text shown that has a value a handle, and wherever the group is taken hold of, the first text of the object selected first is the one that lands on the grid; *Apply to selection* in the bar gives every selected object with the same symbol the places and settings of all texts of the object selected first; Tab and Shift + Tab move the handle to the next and the previous text in
reading order. While texts are dragged a thin line leads from each to its symbol or
wire: a placed wire label goes to the middle of the straight wire of its connection
nearest to where it is dropped, also to another wire of the same connection. Text mode is
switched on and off: it also begins with nothing selected and stays on until Esc or
*Edit › Text mode* ends it (another tool ends it too). The places are saved with the project, so every
print and export shows them.

Several fields with a handle have a frame around them. They move together, the text taken hold
of landing on the grid; the turning handle on that frame turns them as a group about its middle,
while the angle in the bar turns each about its own place; they get
the same box width and take the same setting of the bar together; a click on one of them
keeps the others and puts the handles on it. The tag block keeps a text height (its other
lines in proportion), bold and italic, an alignment, an angle and a box width of its own,
and every export draws it so. *Discard* takes the texts with a handle back to how they
were when text mode began (or when their symbol or wire joined it); *Reset* takes them to
their automatic place and settings.

Text mode works in the front view of the panel layout too (*Edit › Text mode*, Shift + T,
or *Text mode* in the context menu of the selection): it frames the labels of the selected
items, then of the item clicked (the tag of a device, the cross-section and cut length of a rail, duct or busbar, the
part number of an accessory), which are dragged on the grid of the layout, turned, sized,
given a box width, formatted, discarded and reset in the same way; the pages of the layout
draw them so.

The other drawn views have the same text mode, from a *Text mode* button of their own or
Shift + T over the drawing: the symbol editor (the texts, fields and attribute blocks of
the symbol: place, height, alignment and angle), the title block editor (the texts of the
title block, fixed and with placeholders: place, height, bold, italic, alignment and angle)
and the plant layout of field wiring (the names of the outlines and segments and the tags
of the places: place, height, bold, italic and angle, the height in metres of the plant).
Frames, handles, turning steps, the bar, Ctrl + click, frames around several, Tab, the
arrow keys and *Discard* work as above; the texts of a symbol and of a title block have no
automatic place, so their bar has no *Reset*. The rows of an attribute block keep following
each other across its text when it is turned.

In the floor plan of a room *Edit › Text mode* (Shift + T) frames the numbers and lengths of
the walls and inner walls, the names of the cabinets standing in it and the tags of the
parts on its floor: place, height, bold, italic and angle, with *Discard* and *Reset*. A text
given a height keeps it in mm of the room; the others stay as high on the screen at every
zoom.

## Find

**Find** (*Home › Find…*, `Ctrl+F`): searches the whole project (page names and
descriptions, device tags, function texts, free texts, wire numbers, terminals and
pins, cables, part numbers, descriptions) with case and whole-word options, jumps
to the hits and replaces text in free texts, function texts and descriptions
(released pages stay). Commands: `find`, `replace_text`.

The text is read as it is written, with wildcards (`*` any characters but blanks, `?` one of
them: `M1*` finds `-M1` and `-M12`, not `-KM1`) or as a regular expression, whose first group
is `$1` in the replacement. *Only the current page* and *In the structure* (`=A1+L1`: devices,
terminals and cables by their tag, the rest by its page) limit the search and the replacement.
Potentials and placed macros are found by name.

Hits ticked in the list are replaced alone with *Replace chosen*; *Next hit* and *Previous
hit* (`Ctrl+G`, `Ctrl+Shift+G`) go through the results on their pages.

*Saved searches* keeps a search under a name with everything set for it and runs it again with
one click, in every project; the searches are kept in the settings of the user.

*Go to* (*Home › Find*, also with a right click on a device) lists every place of the selected
device: its functions on the pages and its items in the panel layout, there in the 2D and the 3D
view. A click goes there. Command: `list_placements`.

## Navigators

Pages (optionally grouped by structure with the descriptions of the
structure management), devices (select on page, place further functions, rename, select a part),
connections (filter, show, select, add a connection definition), cables (cores in
their order with their wires, *Move up* / *Move down*, cable definitions, draw a cable definition), layers and the check.
The *Unplaced* tab lists what the project data has but the schematic does not: the
channels of PLC cards with a device description that have no input / output symbol
(with their address), and the functions of the assigned parts that no symbol uses
(coils, contacts with their designations), the defined pins of plugs that have no symbol, and the potentials defined in the project
that no potential connection point carries yet; drag one into the page (or click it, then
into the page) to place it with tag, address and designations. Command:
`list_unplaced`.

The *Devices* tab lists the devices without a symbol too, marked *(no symbol)*: those planned
ahead and those whose symbols were deleted while their data stayed. *New device…* (the button
of the tab and *Devices › Devices* of the ribbon) creates them with tag, part and description, one or a
row whose last number is counted on (`-K08`, `-K09`, `-K10`). Their context menu places
the device with the symbol of its part, selects a part or deletes the device with its data.
Commands: `create_devices`, `list_unplaced_devices`, `delete_device`.

*Take off the page* (context menu of a symbol) keeps a function of a device in the *Unplaced* tab,
under *Kept with their data*: tag, function text, connection points, properties and ID stay, and a
click or a drag places the same function again. Terminals, plug pins and PLC points stay with their
strip, plug or card. With several symbols selected all their functions leave the page in one step; what cannot be kept
stays there, still selected; pointing at the message shows why. The properties of a kept function are edited once it is placed. Deleting a symbol still deletes its function. Commands: `unplace_function`,
`place_unplaced_function`, `create_unplaced_function`, `delete_unplaced_function`.

*Generate functions…* (context menu of a device in the *Devices* tab) makes functions of a device from
a numbering pattern and lists them before. The pattern gives the connection points of the first function,
`13, 14`, and a range at the end goes on with them: `13, 14, 23-44` gives four contacts, `1-6` three.
A connection point the device has already, on a page or kept unplaced, is refused, as are designations
that do not divide evenly. The functions are in the *Unplaced* tab until they are placed. Command:
`generate_functions`.

*Place all open functions in sequence* (context menu of a device) and *Place all in sequence*
(at a device of the *Unplaced* tab, also for the free channels of a PLC card) place one
function with every click, each with its tag and designations; Esc ends it and the rest stays
unplaced. With *Place all functions of a device* in the menu of the Insert center a device
placed from there goes on with its other functions.

Where a device appears, the command `list_placements` lists: its symbols on the pages and
its items in the panel layout, each with its representation type (`multi_line`,
`single_line`, `overview`, `pid`, `fluid`, `graphics`, `panel_2d`, `layout_3d`), its position and
whether its connection points are evaluated (`analysed`); a device placed nowhere has an
empty list.

## Languages

English, German, French, Spanish, Portuguese (Brazil), Italian, Dutch,
Polish, Czech, Russian, Ukrainian, Turkish, Swedish, Danish, Finnish, Hungarian, Romanian,
Chinese (Simplified), Japanese and Korean (*View › Language*; the editor and the parts
manager remember the choice and start in the system / browser language if supported).
Chinese, Japanese and Korean come with bundled fonts (subsets of Noto Sans SC / JP / KR);
project texts in these scripts also use the system's CJK fonts on the desktop, on screen
and in PDF exports (embedded as a subset).

## Project texts in several languages

Function texts, page descriptions, free
texts and descriptions are written in a source language; the project's translation
dictionary (*Project data › Project languages…*) translates them line by line into any
number of target languages, with CSV export / import for translators and a check
for untranslated texts. *Project data › Export as PDF in language* (command line: `export`
with `language`) puts out the documentation per language – project texts from the
dictionary, reports and title blocks in that language (English, German, French,
Spanish; other languages get English report headings).

**Display languages** show a project in several languages at once: choose them in *Project data ›
Project languages…*, in the order of the pages (command line: `set_project_languages` with `display`).
Function texts, free texts, page and project descriptions, the fields of the title block and the headings of the
reports then stand in the first language with the others below it, or on one line with a separator. A text without a
translation is shown in the source language, equal texts once; device tags and other designations stay as they are.
A field of the title block keeps to its place: its languages are written smaller around the line there was. A free text
or a placed property can show one language only (*Languages* in its properties): one of the project, the
language of the user interface, or display language 1 to 5, which follows the order chosen. An export in one language
leaves the others out, except in texts limited to another language and on frozen report pages, which keep what they
show. The words a report writes into its rows (types, states) stay in the language of the user interface, in an export
in its language. Without display languages the pages show the source language as before.

One entry covers all texts that differ only in their numbers: in the source line and its
translation, `%0` to `%99` each stand for one run of digits. `Motor %0` translates
"Motor 1" and "Motor 40", and "1.3kw" is `%0.%1kw`, a decimal number being two, so that the
German text can be `%0,%1 kW`. The translation may name them in another order or more than
once. The entry of the text itself wins, then the one with the fewest placeholders. A
translation that names a placeholder its line does not have is refused. The project's texts
that differ only in their numbers are listed as one line to translate, `Motor %0`, by
*Collect texts from the project*, the missing words and the check; a text whose form no other
shares stays as it is.

Product names, type numbers and the like that stay as they are go on the list *Texts that
are not translated* of the same window (or right-click a line of the dictionary and choose
*Do not translate*); `OEC-%0` stands for every number of a series. A listed text is left
unchanged in every language, even if the dictionary has a translation for it, is not
reported as missing and is not sent to a machine translation.

A part of the project is translated by its pages (or a working section) in the same window:
*Preview translation* looks the open texts up in the system dictionary, asks the translator of
a plugin for the rest and shows the result; *Apply* takes it as one undo step. A text used on
other pages too is translated there as well, and the preview says so. For a translator outside,
the missing words of these pages go out as CSV or Excel with a column per language, and *Import
list…* shows what the filled list would change. The bin beside a target language removes it with
all its translations.

## Project templates

**Project templates** (in the spirit of EPLAN's basic projects): *File › New › New project
from template* starts from a built-in template (empty IEC 60204-1 project; machine
with cover sheet, table of contents, structured schematic pages and report pages;
distribution board with single-line overview, climate and short-circuit reports) or
from any project file; *Save as project template…* writes the current project
without revisions, checkpoints, review, wiring marks and accepted check messages.
Command line: `new_project --template Machine` (or a file); `new_project --example
<name>` starts from an [example project](../../README.md#example-projects).

**Parametric templates** ask for values when a project is started from them and work
out further ones with formulas: the bundled *Motor starter direct on line*, *Motor
starter star-delta* and *Motor starter reversing* ask for the driven machine, the rated
power, the mains voltage, cos phi, the efficiency and whether to add the report pages,
and size the starter from them – rated current (7.5 kW at 400 V: 14.6 A), the setting
range of the motor protection switch (10 - 16 A), the contactors (AC-3), the
cross-section of the motor circuit and the parts of the built-in catalog. The values
fill the placeholders `{NAME}` in the texts of the project (tags, function texts, texts,
device data, part numbers, page descriptions); a page with a condition (`REPORTS=yes`,
written as in the configurator) is left out when it does not hold. A formula knows
numbers, `"texts"`, the names of the parameters and of the formulas before it,
`+ - * / ^`, comparisons, `&` (joins texts) and `sqrt`, `abs`, `round`, `ceil`, `floor`,
`min`, `max`, `if` and `step(x, limit, value, …, otherwise)`, the value of the first
limit `x` does not exceed.

The pane *Master data › Template parameters* shows the open project as a template:
name, description, parameters (label, unit, default, choices), formulas with their
values and the condition of every page. *Save as project template…* saves the project
in the **templates folder** (`OpenECraft/data/templates` in the data folder of the
user, or the folder of `OPENECRAFT_TEMPLATES`; in the browser the storage of the
editor), where the command line finds it too, and *Export as file…* writes a template
file to pass on. The templates of the folder come beside the bundled ones in *New
project from template*; one with the name of a bundled template takes its place, so a
bundled template is extended by changing it (*Edit template* in the menu of its tile
opens the template itself) and saving it under its name. Command line:
`list_project_templates`, `template_values`, `new_project --template "Motor starter
direct on line" --values '{"POWER_KW": 7.5}'`, `new_project --edit`,
`save_project_template`, `delete_project_template` and the commands `get_template`,
`set_template`, `set_template_parameter`, `set_template_formula`,
`remove_template_parameter` and `set_page --condition`.

**Creating, opening and copying projects:** a project started from a template asks for
its name, creator and date, filled with the template's creator (otherwise the user's
name) and today; left blank, the name is *New project* (or the one a template with
parameters computes), the creator the template's own and the date today; the templates
used lately come first. A project file or folder dropped onto a window replaces the
project of that window. In the browser only files can be dropped (a folder opens with
*File › Open*), and *Save* downloads a dropped project again instead of writing the file
back. On Linux dropping needs X11 or XWayland until the window library supports it under
Wayland: start the program with `WAYLAND_DISPLAY` unset (`env -u WAYLAND_DISPLAY
openecraft`), the Flatpak with `flatpak run --nosocket=wayland --socket=x11 io.github.nilres.OpenECraft`; *File › Open* works everywhere. The recent
projects of *File › Open* (grouped by that day) and the welcome page show the day each was last opened and how
it is stored (project folder, project file, split project, archive); the star pins one
to the top of the list. *File › Copy project…* saves a copy under another name with what
it is to hold: the entire project, the entire project without reports, the header data
only (properties, settings, forms, symbols and parts, one empty page) or the header data
and interactive pages (no report pages, drilling patterns or model views). A copy that
leaves pages out of a subproject is no subproject any more. The copy of a project folder
keeps its models (and, of the entire project, its history). The project database copies
the selected projects into a folder the same way; command line: `copy_project`. A
project name may hold any character; a file named after it gets `_` in place of the
characters file systems refuse and of `;` (`\ / : * ? " < > | ;`), and the command line
refuses a name given to a copy's file that holds one, with a list of them. Nothing is
written over.
*File › Rescue copy…* saves a copy of a project that cannot be saved or opened
because it holds numbers no file can hold (NaN, infinity, too large for the field): the
open project, otherwise a file you choose; a project that does not open for this reason
offers it by itself. What is drawn gets the default of its field, a value that can be
"not set" is not set, and any other value is asked for. The copy lists what was replaced
in its project property `Replaced values`; command line: `rescue_project`.

## Storage

JSON project files (`.oec`); the current project and the parts
database are also auto-saved (compressed) in the app's data folder on the desktop and
in IndexedDB in the browser, whose local storage holds only about 5 MB (until the
first write to IndexedDB succeeds they are kept in local storage as well).
