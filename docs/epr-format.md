# The `.epr` project files of Elektroplanung

OpenECraft imports projects of the freeware program *Elektroplanung* (file extension
`.epr`; version 6.1 writes the signature `EP11`, version 6.4 `EP16`). This document describes the file
format as far as the importer (`openecraft_core::epr`) reads it.

**Where this description comes from.** It was written only by looking at project
files: series of files that differ by one change each, with a list of what the user did
in each of them and with the printout of the program (issue #277). No source code,
no decompiled program and no other description of the format was used. Everything
below is an observation; fields that are not listed were not understood and are
ignored. Padding bytes of the records hold leftover memory content, so small fields
have to be read with their own width (a flag is one byte, not four).

## Container

The file starts with the four bytes `EP16` or `EP11`, followed by a tree of chunks:

| Bytes | Content |
| --- | --- |
| 1 | `0x99` |
| 3 | tag, three capital letters |
| 2 | length *n* of the payload (little endian) |
| 2 | bitwise complement of the length |
| *n* | payload |
| 4 | check sum: the sum of the payload bytes taken as signed bytes |
| … | child chunks |
| 4 | `0x99` `END` |

A payload longer than 65 534 bytes (pictures) is split: the length field is `0xFFFF`
and the payload is preceded by four bytes (part number from 1, number of parts, length
of the last part); the next part follows as a chunk with the same tag directly after
the check sum, the last part has its real length. The parts share one `END`.

All numbers are little endian. Texts are Windows-1252, ended by a zero byte; in
records they sit in fields of fixed length. Lengths and positions on a sheet are
integers in tenths of a millimetre, x to the right, y down, from the top left corner of
the paper. Objects are named by an 8 byte id (a floating point time stamp); the ids of
sheets are only unique inside their plant.

## Tree

```
PRJ project
├─ TIT owner, WRT customer, STR standard font
├─ LTG wire type            (several)
├─ POT potential            (several)
├─ SIT pen                  (several, the four standard pens are not stored)
├─ FUS title block ─ GRS drawing records, STR its texts
├─ BTL part                 (several)
├─ SYM symbol               (several) ─ GRD ─ GRS, STR, SEI, OPT ─ STR, ALT ─ STR, SIT, PRA
├─ ANL plant                (several)
│  ├─ FUS title block of the plant (optional)
│  ├─ KLM terminal strip ─ TIT name, KFO terminal
│  ├─ SMS busbar ─ TIT name
│  └─ BLT sheet
│     ├─ VBG wire ─ VBP point, BZD label ─ STR
│     ├─ VSY placed symbol ─ TIT tag, WRT value, FKT function text, SPA ─ STR, IDL, ALT ─ STR, OWR
│     ├─ OBJ terminal, busbar, reference, contact mirror ─ TIT, STB
│     ├─ ZCN drawing record ─ STL text, STR table cells
│     └─ PFB path description ─ STR
├─ BLD picture ─ JPG
└─ ERS placeholder group ─ TLI ─ STR
```

## Project, plant, sheet

`PRJ` (152 bytes): name (text at 0, 100 bytes), created (f64 at 120) and changed
(f64 at 136) as days since 1899-12-30. Children: `TIT` owner (lines separated by CR
LF), `WRT` customer.

`ANL` (204 bytes):

| Offset | Content |
| --- | --- |
| 0 | name, 55 bytes (`=HV1 Hauptverteilung KG`) |
| 55 | short form, 11 bytes |
| 66 | created by, 50 bytes |
| 116 | drawing number, 20 bytes |
| 136 | id |
| 152, 156 | paper width and height (portrait: 2100 × 2970) |
| 160–172 | margins top, bottom, left, right |
| 176 | number of current paths (columns) |
| 180 | height of the path numbers |
| 184, 188, 192, 200 | font sizes (pt) of tags, values, wire labels, path numbers |
| 196 | paths are counted from 0 |

`BLT` (140 bytes):

| Offset | Content |
| --- | --- |
| 0 | name, 51 bytes |
| 51 | location (`+EG`), 21 bytes |
| 72 | id (unique inside the plant) |
| 80 | id of the plant |
| 88 | kind, one byte: 0 cover sheet, 1 table of contents, 2 cross references, 3 schematic, 4 terminal diagram, 5 fuse overview, 6 parts list |
| 92 | sub index, one byte |
| 93 | sheet number, two bytes |
| 96 | height of the drawing area: 1900 landscape, 2770 portrait |
| 100 | number of current paths, −1: as the plant |

Sheets other than schematics are computed by the program; their chunks hold nothing
but the record above.

`PFB` (12 bytes) with a `STR`: description of a current path (number at 0).

## Lists of the project

`LTG` wire type (44 bytes): name (20 bytes), cross-section in 1/100 mm² (20), colour
(24, `0x00BBGGRR`), number of cores (28), number of the type (36), line style (40: 0
solid, 1 dashed, 2 dash-dot, 3 dotted).

`POT` potential (40 bytes): name (28 bytes), number (32).

`SIT` pen (40 bytes): name (20 bytes), width in 1/10 mm (20), colour (24), line style
(28), number (32). The pens 0 to 3 are built in: solid, dashed, dash-dot, dotted.

`BTL` part (232 bytes): id (0), name (44, 40 bytes), type (84, 40 bytes), article
number (124, 40 bytes), id of its group (224).

`BLD` picture (28 bytes): name (20 bytes), number (20); the child `JPG` holds a JPEG
file.

`FUS` title block (16 bytes): its height in tenths of a millimetre (0). Its child `GRS`
holds drawing records with coordinates from 0 to 10 000 across the block (lines, texts
of type 6, the place of the logo as type 12), its child `STR` their texts. The block is
as wide as the border of the sheet and lies at its bottom. In the texts `%Projekt`
stands for the name of the project, `%Erstellt` and `%Geändert` for the days it was
created and changed, `%Datum` for the day of the print, `%Name` for the name of the
sheet, `%Seite` for its number, `%Anzahl` and `%Max` for the number of sheets, `%Prev`
and `%Next` for the sheets before and after, `%Anlage` for the plant, `%Ort` for the
location, `%ZNR` for the drawing number, `%Von` for who created the plant, `%Owner` and
`%Kunde` for owner and customer, `%Status` for the state of the project. A plant may
have a `FUS` of its own.

A text of the block is written in the middle of its rectangle, as large as the
rectangle allows in height and width. A text of several lines (`%Owner` followed by
three empty lines; the number of lines is also at 36 of its record) divides the
rectangle into that many lines and starts in the first one.

## Symbols

`SYM` (116 bytes): name (40 bytes), template of the tag (40, 24 bytes; `%C` stands for
the counter), id (80). Its child `GRD` holds:

- `GRS`: the drawing, an array of drawing records of 80 bytes,
- `STR`: the texts of the drawing, each ended by a zero byte, numbered from 1,
- `SEI`: the names of the variants ("Bild", for instance `1P`, `2P`, `3P`), each ended by
  a zero byte; a symbol without it has one variant,
- `OPT` (8 bytes, the bit of the option at 4) with a `STR`: an option that can be
  switched on for a placed symbol (`AFDD`),
- `ALT` (8 bytes: number of a text, number of the set) with a `STR`: a set of
  alternative texts replaces texts of the drawing.

### Drawing records

The same record of 80 bytes is used in symbols (`GRS`), in the title block (`GRS`,
there with coordinates from 0 to 10 000 across the block) and for the drawing objects
of a sheet (`ZCN`, one record per chunk).

| Offset | Content |
| --- | --- |
| 0–28 | four points (x, y) |
| 40 | filled, one byte (types 3, 4, 5) |
| 52, 56 | symbols: offset (x, y) per variant, see below |
| 60 | type, one byte |
| 64 | pen |
| 68 | symbols: variant, two bytes |
| 70 | symbols: 0 only in this variant, 1 from this variant on, 2 up to this variant |
| 72 | symbols: states of the options the record asks for |
| 76 | symbols: complement of the options the record depends on |

| Type | Content |
| --- | --- |
| 1 | line from point 1 to point 2 |
| 2 | Bézier curve: start, two control points, end |
| 3 | quadrilateral through the four points |
| 4 | triangle through the first three points |
| 5 | ellipse inside the rectangle point 1 – point 2 |
| 6 | text of a symbol or title block inside the rectangle point 1 – point 2: alignment (16, one byte: 0 left, 1 centred, 2 right), angle in 1/10 degree (20), number of the text in `STR` (28), turning (32, one byte: 0 always horizontal, 1 upright, 2 turns with the symbol), number of lines (36) |
| 7 | connection point of a symbol at point 1; point 2 is the inner end of its line; number of the connection point (16), number of its name in `STR` (20) |
| 8 | reference point |
| 9, 10 | where the tag and the value of a placed symbol are written (point 1), alignment as for texts |
| 6 | on a sheet: a text without a font size in the child `STR`, as large as its rectangle allows, in the middle of its height; angle in 1/10 degree (20), about the upper left corner |
| 11 | text on a sheet inside the rectangle point 1 – point 2, the text in the child `STL` (lines end with CR LF): font size in pt (16), angle in degrees (20), alignment (24, one byte), frame (25), wrapped (26), bold (27), italic (28), underlined (29), colour (32) |
| 12 | picture inside the rectangle point 1 – point 2, number of the `BLD` (16) |
| 13 | table inside the rectangle, columns (16), rows (20), the cells in the child `STR` |
| 14 | text field of an installation symbol |

A record of a symbol is drawn in the variant *v* of a placed symbol when its own
variant *p* fits (*p* = *v*, *p* ≤ *v* or *p* ≥ *v*, by the byte at 70) and
`options & mask == states & mask`, with `mask` the complement of the value at 76. It is
moved by *v* times the offset at 52 / 56: that is how the poles of the three pole
variant of a contactor move to the left when the third pole appears.

Names of connection points and texts may hold `%("Option";a;b)`: `a` when the option
of that name is switched on, else `b`; and `%<Name>`: a parameter of the placed symbol.

## Placed symbols

`VSY` (160 bytes):

| Offset | Content |
| --- | --- |
| 40, 44 | where the tag is written, relative to the symbol |
| 50, 51 | alignment of the tag, tag upright (one byte each) |
| 52, 56 | where the value is written |
| 62, 63 | alignment of the value, value upright |
| 64, 68 | position |
| 72 | one byte: bits 0–2 rotation (0: 0°, 1: 90°, 2: 180°, 4: 270°, clockwise), bit 3 mirrored top to bottom, bit 4 mirrored left to right; the symbol is rotated first, then mirrored |
| 76 | scale (f32) |
| 80 | no cross references (one byte) |
| 83 | listed in the fuse overview (one byte) |
| 84 | set of alternative texts, 0: none |
| 88 | variant |
| 92 | options that are switched on (bits) |
| 96 | id |
| 104 | id of the symbol (`SYM`) |
| 128–140 | bounding box |
| 152 | counter of the tag |

Children: `TIT` tag, `WRT` value (`B16A`), `FKT` function text, `SPA` (number of a
parameter) with a `STR`, `IDL` (8 bytes): id of the part (`BTL`).

The tag is stored as it was entered (`-F1`) or as a template that the program fills in
when it draws the sheet: `%C` stands for the counter at 152, `%P` for the location of
the sheet (`-X2.%C+%P` is shown as `-X2.7+W2`), `%S` for the number of the sheet, `%A`
for the plant, and `%R` for a place in a rack: without one the character behind it goes
too (`%SK%R.%C` is `3K1` on sheet 3). The counter is one byte, 255 when there is none.

Further children: `OWR` (24 bytes): id of the main symbol the symbol belongs to, of its
sheet and of its plant; a contact has the tag of its coil. `ALT` (8 bytes, number of a
text at 0) with a `STR`: a text of its own instead of the one of the drawing, for
instance the name of a connection point. Version 6.1 has no `IDL`: the id of the part is
in the record itself (112).

## Objects of a sheet

`OBJ` (64 bytes): id (0), where its text is written (8, 12), kind (20, one byte),
position (24, 28).

| Kind | Content |
| --- | --- |
| 0 | terminal: number of the terminal strip (32, the value at 52 of its `KLM`), number of the terminal (36); the child `TIT` is the template of its text (`%O%B.%C`) |
| 1 | busbar: a horizontal line from the position to the right; id of its `SMS` (32), length (40) |
| 2 | reference to another sheet: id of the plant it points to (32), id of the sheet in that plant (40), direction of the arrow in 1/10 degree (56); the child `TIT` is its text, id of the reference that continues the wire there (48, 0: none); `%O` in the text stands for what is connected to that one (`K1-A1`, `X7.35`) |
| 5 | contact mirror below a coil: id of the coil (32); children `STB` name the contacts |

`KLM` terminal strip (80 bytes): number (52); child `TIT`: its tag (`-X1`). In version 6.1
(88 bytes) the tag is in the record (40, 24 bytes) and the number at 64. `SMS`
busbar (76 bytes): id (32), number of its potential (44); child `TIT`: its name.

## Wires

`VBG` (60 bytes) with its points as children (`VBP`, 8 bytes: x, y; at least two):

| Offset | Content |
| --- | --- |
| 0 | what the first point is connected to, one byte: 0 nothing, 1 a connection point of a placed symbol, 2 a busbar, 3 another wire, 5 a terminal, 6 a reference |
| 8 | id of that object |
| 16 | number of the connection point (symbols) |
| 20, 24, 32 | the same for the last point |
| 40 | id |
| 52 | number of the wire type |
| 56 | bit 6 arrow at the start, bit 7 arrow at the end |
| 57 | the wire is a jumper between terminals (one byte) |

`BZD` (44 bytes) with a `STR`: label of the wire (`BK`) at the position at 12 / 16;
upright (11, one byte).

Wires are connected by these names, not by their position: a wire that runs through
the end of another one or through the start of a busbar is not connected to it. The
ids of busbars and wires an end names are not always those of an object of the sheet
(files saved by the program after objects were deleted and drawn again); such an end
lies on the wire or busbar it is connected to. The first and last point of a wire on
a terminal lie on its circle (0.8 mm around its position).
