# Wire harnesses

Harnesses with 3D topology, protections and fixings, KBL export, the harness interface
for machines and nailboard drawings (*Connections › Harnesses…*). The example project
`conveyor` has a door harness.

## Harnesses and their wires

Single point-to-point connections (`-S1:13 – -K1:A1`) are assigned to harnesses
(`-WH1`), independent of the other connections of the same potential section;
assignments follow renamed devices, missing connections are reported by the check. The
*harness data* report lists their wires with length (routed in the panel layout or the
harness's field length) and end treatment, the harness window shows the connectors with
their pin assignment and the bundle diameter.

## 3D harness geometry

Nodes and segments with centre curves derived from the 3D routes of the panel layout
(connectors outside it placed around a common node), or stored in the harness and
edited (positions, bend radii, formboard lengths, control points); every wire is routed
through the segments, each segment has its bundle diameter; tape, tubes, corrugated
tubes, sleeves and heat shrink on (parts of) segments, clips, cable ties, grommets and
brackets at locations; the check reports broken topologies and too small bend radii;
export of the bundle in 3D (glTF, JT, SolidCraft).

## KBL

VDA 4964, schema KBL 2.4 SR-1, checked against the schema in the tests: one container
per harness with general wires and cables (cores), connector housings with slots and
cavities, terminals, seals and cavity plugs, wire protections, fixings, accessories,
co-pack parts, assemblies and components, the connections between contact points,
schematic connections (potentials), wiring groups, project options as modules,
revisions, approvals, units, default tolerances and the 3D topology (exporters `kbl`,
`kbl_zip`).

## Harness interface

For machines and tools ([harness-interface.md](../harness-interface.md)): the complete
harness data as JSON (`harness_json`, command `harness_data`) and the wire processing
list for cutting, stripping and crimping machines (`harness_processing`, CSV in
processing order with cut lengths, stripping lengths, terminals and seals), also in the
formats of Komax (`wire_komax`, CSV), Schleuniger (`wire_schleuniger`, XML) and Rittal
Wire Terminal (`wire_rittal`, CSV); the plugin
*Harnesses* edits topology, protections, fixings, end treatment and further parts from
the command line and MCP.

The single wires of a cabinet reach these four lists too: `source` chooses `harness`,
`panel` (the wires routed in the panel layout that belong to no harness and are no cable
core) or `all`, `enclosure` one cabinet. Without them the lists hold the harnesses, and the
panel wires in a project without any. The lengths are those of the panel routing, stripping
lengths and ferrules those of the wire ends; of a twin ferrule the list names the part at
the first of its two wires. Connections the panel layout could not route have no length and
are not listed: check the open wires first.

**Texts on the wires:** a machine that prints on the wires gets a text for the start, the end and the middle of each
wire (`text_from`, `text_to`, `text_middle` of the lists for Komax, Schleuniger and Rittal). `{wire}`, `{from}`, `{to}`,
`{harness}`, `{color}` and `{section}` stand for the values of the wire: `{wire} {to}` prints its number and where it goes.
The list then has the columns `TextFrom`, `TextTo` and `TextMiddle`; an export profile keeps the texts for a machine.

**Only what is new:** the project can keep which wires the machine got. *Save new wires…* in
*Layout space › Machining* saves the wires that are new or changed since the last list and
records them (parameter `scope=new` of the four lists, then `mark_wires_exported`). A wire
counts as changed when its number, colour, cross-section, cut length, stripping lengths,
terminals or seals differ, not when a device is renamed. `wire_removals` lists the exported
wires that are of no use any more: `deleted`, `changed` (the state made before) and
`not_routed` (still connected, but without a way in the panel layout now). *Taken out*
(`forget_exported_wires`) clears the deleted and changed ones, `wire_export_status` counts
them all. The production wire list (`wire_list`) always holds every wire.

## Nailboard drawings

Formboards to scale: the bundle as branches from a common node to the connectors, each
as long as the wire lengths require and as thick as its bundle, with nails, branch
lengths and the pin table of every connector, on A3 at the smallest standard scale that
fits (harness window › *Nailboard (SVG)…*, exporter `nailboard`, command
`harness_nailboard`).
