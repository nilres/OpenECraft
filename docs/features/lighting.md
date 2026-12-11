# Lighting calculation

Calculate the light of the luminaires in the rooms of a floor plan: the illuminance on the working plane as a map, the field of luminaires a room needs, and a report of what every room asks for and reaches.

## What is calculated

The calculation takes the rooms as the [layout](panel-layout.md) has them: their floor
plans, heights and inner walls, and the luminaires that are placed in them. Nothing is
drawn a second time.

- **Luminaires**: the items of a room whose part is a light of the building
  installation. One on the ceiling can hang below it and turn; the light it sends is
  the light distribution of its part ([light distributions](#light-distributions)).
- **Working plane**: the illuminance is calculated at the points of a grid on the
  working plane of the room, less a strip along the walls. The distance of the points
  follows the size of the room (0.2 m in a room of 1 m, 1 m in one of 10 m).
- **Direct light**: the light of every luminaire reaches every point by the inverse
  square law, with the intensity its light distribution has in that direction; walls
  shade it.
- **Reflected light**: ceiling, walls and floor are divided into patches that send on
  the light they get, by their reflectance, until nothing is left to send. An inner
  wall keeps the light on its side.
- **Furniture**: desks, shelves, partitions and machines are boxes that shade the
  light and reflect it; the cabinets that stand in a room are such boxes without being
  drawn again. A point of the working plane inside a box that stands through it is no
  part of the plane ([furniture and task areas](#furniture-and-task-areas)).
- **Task areas**: rectangles at a height where the light is calculated at points of
  their own and has to reach what is done there.
- **Result**: the maintained illuminance on average, at the darkest and at the
  brightest point, the uniformity (darkest over average), the illuminance of the walls
  and the ceiling, the luminous flux, the power and the power per area.

The result is a planning aid, not a verification according to a standard: the
maintained illuminance of the room with its furniture, without daylight.

## Light distributions

A part takes the light distribution its manufacturer publishes, as an EULUMDAT (`.ldt`)
or IES (`.ies`) file, in the tab *Graphics* of the [part editor](parts.md), which shows
it as a polar diagram with its luminous flux. It is stored with the part, in the
project and on the parts server. The generic luminaires of the catalog have one.

| The part has | The calculation uses |
| --- | --- |
| A light distribution | The intensities of the file, turned with the luminaire |
| Only a luminous flux (`Luminous flux: 3600 lm` in its technical data) | A matt surface shining downwards with this flux; the results name it as estimated |
| Neither | Nothing: the luminaire stays dark, and the check names it |

## The inputs of a room

| Input | Meaning | Default |
| --- | --- | --- |
| *Use* | What the room is for: office, meeting room, corridor, workshop, living room and others, each with the illuminance and the uniformity it asks for (`list_lighting_uses`) | None |
| *Required illuminance*, *Required uniformity* | Typed values go before those of the use | Those of the use |
| *Working plane* | Height above the floor | 750 mm |
| *Wall zone* | Strip along the walls that is no part of the working plane | 500 mm |
| Reflectances | Of the ceiling, the walls and the floor | 0.7, 0.5, 0.2 |
| *Maintenance factor* | The share of the light that is left with aged lamps and dirty surfaces | 0.8 |

The values of the uses are those commonly published from EN 12464-1 for workplaces
(an office 500 lx with a uniformity of 0.6, a corridor 100 lx with 0.4) and usual guide
values for dwellings.

## Furniture and task areas

*Lighting › Furniture* puts a piece of furniture into the room picked; *Lighting data*
offers the same under *Furniture and task areas*.

| Kind | Width × depth × height | Reflectance |
| --- | --- | --- |
| *Desk* (`desk`) | 1600 × 800 × 750 mm | 0.5 |
| *Shelf* (`shelf`) | 1000 × 400 × 2000 mm | 0.5 |
| *Partition* (`partition`) | 1600 × 60 × 1600 mm | 0.5 |
| *Machine* (`machine`) | 2000 × 1000 × 1800 mm | 0.3 |

A piece of furniture is a box. Its name, place, turn, size, height above the floor (a
shelf on a wall) and reflectance are set in *Lighting data*, and it is dragged to its
place in the lighting view. It shades the light of the luminaires and the light the
surfaces reflect, and its sides reflect light themselves.

*Lighting › Task area* adds a task area: a rectangle where the light is calculated at
points of its own. With a piece of furniture picked it lies on its top and moves,
turns and rises with it. A task area has to reach the illuminance and the uniformity
of its use, or typed values, or those of its room. The band of 500 mm around it has to
reach the next lower step, with a uniformity of 0.4.

| Task area | Band around it |
| --- | --- |
| 750 lx and more | 500 lx |
| 500 lx | 300 lx |
| 300 lx | 200 lx |
| 200 lx | 150 lx |
| Less | The same |

A click on what is picked picks what lies below it: the desk under its task area.
*Delete* takes the furniture or the task area picked out of its room.

## The Lighting workspace

*Tools › Lighting* opens the workspace *Lighting* with its tab
([user interface](../user-interface.md)).

- The *Lighting view* shows the rooms of a level with their luminaires and the
  illuminance as bands of colour, isolines and values; *3D* shows the rooms with the
  illuminance of their ceilings, walls and floors. A luminaire on the ceiling is
  dragged to its new place and the map follows.
- *Lighting data* holds the inputs of the room picked, or the place, the suspension
  and the turn of the luminaire picked.
- *Lighting results* lists the rooms with what is required and reached.
- Furniture and task areas are drawn on the plan and in 3D and are picked and dragged
  like the luminaires; a task area shows its average illuminance, and *Lighting
  results* lists the task areas below their rooms.

The rooms are calculated in the background whenever they change.

## A field of luminaires

With a room picked, *Lighting data* offers the luminaires for the ceiling under *Field
of luminaires*. *Arrange* puts the smallest regular field of the chosen luminaire that
reaches the required illuminance on the ceiling, in one undo step. The number is found
by calculating fields of rows and columns, not from a table. The luminaires that hang
there make way for the field, or stay and count with *Keep the luminaires on the
ceiling*.

## Report and export

| Output | Where | Content |
| --- | --- | --- |
| Report *Lighting of the rooms (illuminance)* (`lighting`) | Pane *Reports*, a report page, `report` | A row per room: use, required values, average and smallest illuminance, uniformity, luminaires, luminous flux, power, power per area and whether the room reaches what it asks for |
| Export *Lighting report* as PDF (`lighting_report_pdf`) | *File › Export*, `export` | A page per room: the floor plan with the map, its values and its legend, the results, the basis of the calculation, the luminaires with their parts, and the note that it is a planning aid |
| Export *Lighting report* as SVG (`lighting_report`) | *File › Export*, `export` | The same sheets below each other in one drawing |
| Export *Rooms and luminaires for DIALux and Relux* as STF (`lighting_stf`) | *File › Export*, `export` | The rooms with their outline, height, working plane, doors and windows and the luminaires at their places, turned as here; a section per kind of luminaire with manufacturer, order number, size, power and luminous flux |
| Export *Rooms and luminaires for DIALux and Relux* as IFC (`lighting_ifc`) | *File › Export*, `export` | IFC 2x3: the buildings with a storey per level, a space per room with the illuminance it asks for, and the luminaires in their rooms with their type (manufacturer, order number, power, luminous flux) |

Both exports of the report take the rooms that have luminaires or ask for light; the
option `room` gives the sheet of one room.

The two files for DIALux and Relux carry all rooms and their luminaires to another
lighting program, so that neither is drawn a second time there; `lighting_stf` takes
the option `room` too. They name no light distribution: the other program finds the
luminaire by manufacturer and order number, or its LDT or IES file is assigned there.
STF has no public description; the file holds what open exporters of it write. The
IFC file was read back with the IFC reader of FreeCAD. Neither file has been opened
in DIALux evo or ReluxDesktop yet.

The report lists the task areas of a room below it. The sheet of a room has them with
what they ask for, what they get, the average of the band around them and whether they
reach it.

## Check

The check *Lighting: rooms and luminaires* of the project check names, once a room is
set up for the calculation: a use that is not in the table, a working plane that is not
below the ceiling, luminaires outside the floor plan of their room, luminaires that are
calculated from their luminous flux only and luminaires that stay dark.

The check also names furniture and task areas whose middle lies outside the floor plan
of their room.

## Command line

Everything the workspace does is a command of the [command line](../command-line.md)
and the MCP server:

```bash
openecraft-cli new_project --example office_lighting --path office.oec
openecraft-cli list_lighting_uses -p office.oec
openecraft-cli set_room_lighting -p office.oec --room +MR1 --use meeting --plane 750
openecraft-cli import_photometry -p office.oec --path panel.ldt --part PRJ.PANEL-LED-600
openecraft-cli estimate_luminaires -p office.oec --room +MR1 --part PRJ.PANEL-LED-600
openecraft-cli arrange_luminaires -p office.oec --room +MR1 --part PRJ.PANEL-LED-600
openecraft-cli add_furniture -p office.oec --room +MR1 --kind shelf --x 4700 --z 2000 --angle 90
openecraft-cli add_task_area -p office.oec --room +MR1 --x 1000 --z 1000 --use office
openecraft-cli calculate_lighting -p office.oec --room +MR1
openecraft-cli report -p office.oec --kind lighting --format csv
openecraft-cli export -p office.oec --format lighting_report_pdf --path lighting.pdf
openecraft-cli export -p office.oec --format lighting_report --options room=+MR1 --path meeting.svg
openecraft-cli export -p office.oec --format lighting_stf --path office.stf
openecraft-cli export -p office.oec --format lighting_ifc --path office.ifc
```

`list_lighting` lists the rooms with their inputs and luminaires, `set_luminaire`
moves, hangs or turns a luminaire, and `calculate_lighting` with `--points` also gives
the value at every point of the grid.

`add_furniture`, `set_furniture` and `delete_furniture` put furniture into a room,
change it and take it out, `add_task_area`, `set_task_area` and `delete_task_area` do
the same for task areas, and `calculate_lighting` gives the values of every task area.

## The example

The example project *19 · Office lighting* (`office_lighting`) has an open-plan
office, a corridor and a meeting room on one level: LED panels with a light
distribution of their own in the offices, downlights in the corridor, each room with
the field *Arrange* gives it, the installation plan of the level and the report of the
rooms as pages.

The office is furnished with two blocks of desks and a shelf, the meeting room with its
table; every desk and the table is a task area that reaches what its room asks for.
