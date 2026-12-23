# BIM: the electrical discipline of the building model

How OpenECraft works with BIM ([ADR 0019](../adr/0019-electrical-discipline-of-bim.md), proposed; roadmap
[6.21](../roadmap/phase-6-beyond.md#6-21)).

**When:** long term. Until 6.21 starts, BIM is the IFC export of today (written as IFC4) and there is no IFCX work (maintainer, #1135).

**In short:** BIM owns the building, OpenECraft owns the electrical logic and the inside of the cabinets. They are
linked object by object by stable IFC ids and read each other's files instead of exporting and importing copies.
Each program works alone when the other is not needed; linked, they are as integrated as the job needs. OpenECraft's
model is not reshaped for IFC: a mapping beside it does the translation. EPLAN exchange is unaffected.

## Alone or together

| Who | Uses | What happens |
| --- | --- | --- |
| Panel shop, machine builder | OpenECraft only | No BIM model, no mapping, nothing changes: the project, its rooms and cabinets are OpenECraft's |
| Building designer | BIM only | Cabinets are placed as generic BIM objects or space reservations (size, clearance, tag); no OpenECraft project is needed |
| Building project with electrical design | Both, linked | The reservations are filled by OpenECraft cabinets, cables get routed lengths, locations are mapped |

A project links to BIM later without rework: the mapping is added beside the existing model. A BIM model takes an
OpenECraft cabinet later the same way: the reservation is matched to it.

## Who owns what

**OpenECraft only:** what BIM tools do poorly.

- Panel internals: mounting plates, rails, ducts, device placement, drilling and NC data, copper, wire routes inside
  the cabinet, terminal strips, door layouts.
- Harnesses and nailboards.
- Schematics, wiring diagrams, PLC, numbering, reports, electrical checks and sizing (protection, voltage drop, short
  circuit, thermal).

**BIM only:** the building. OpenECraft's own building model (rooms, buildings, levels, site, walls of
[6.20](../roadmap/phase-6-beyond.md#6-20)) is the fallback for projects without a BIM model; with a referenced model
it reads them from there. New architectural features (stairs, roofs and the like) are not added to OpenECraft.

- Walls, slabs, stairs, roofs, levels, plot and georeference.
- Clash detection with structure and HVAC; the design of the tray and conduit network.

**Both, each owning a part of one thing:**

| Thing | BIM owns | OpenECraft owns |
| --- | --- | --- |
| Cabinets and panels | Position, room, rotation, the space reserved | Contents, real envelope, heat load, weight, cable entries |
| Cables | Route through trays and conduits, routed length | Type, cores, sizing, terminations, schedule |
| Field devices (motors, transformers, outlets, luminaires, sensors) | 3D position, mounting height | Tag, function, part, wiring, circuit |
| Installation and floor plans | The building background (IFCCAD) | The electrical symbols and circuits drawn over it |
| Lighting | Luminaire positions, room surfaces | Circuits, switching, the lighting calculation (6.5) reading rooms from BIM |
| Cable trays | The network and its free space | Fill from real cable diameters, segregation (power and control apart) |

## A cabinet placed as BIM specifies

| Step | Where | What happens |
| --- | --- | --- |
| 1 | BIM | A space reservation for relay panel `+CH1-RP3` in room CH1: 800 × 600 × 2200, door swing and working clearance, rotation (`IfcBuildingElementProxy` with the predefined type `PROVISIONFORSPACE`, or a placeholder `IfcElectricDistributionBoard`) |
| 2 | OpenECraft | Reading the building, it matches the reservation to the cabinet by GlobalId (by tag only the first time) and takes position, room and rotation, shown as values from BIM |
| 3 | OpenECraft | The inside is designed: plate, rails, ducts, relays, terminals, wiring |
| 4 | Electrical layer | The real cabinet at that position: enclosure, doors, clearance envelope, cable entries; heat load and weight as property sets |
| 5 | Both | The cabinet grows to 1000 wide: both sides show a clash with the reservation. BIM moves the room: the cabinet follows and the cable lengths update |

**Detail levels.** By default BIM gets the shell, doors, clearance zone and cable entries, which is what coordination
needs and keeps its model light; the full inside goes out on request (3D review, handover).

**What BIM coordination adds:** real cable lengths for voltage drop and the schedule; working clearances checked in
the real room (NEC 110.26, IEC 60364-7-729); heat load to HVAC, weight to structure, cable entries to the floor and
trench design; asset data for the owner (COBie); one model for reviews.

**Standalone 3D stays.** Panel design (rails, ducts, drilling, copper, wire routes, doors) is EPLAN Pro Panel's work
and OpenECraft's, not a BIM tool's, and many jobs have no BIM model at all (panel builders, machine builders, a relay
panel replaced in an existing control house).

## The link

- **Ids.** Each device, cable, connection, connection point and cabinet has a stable IFC `GlobalId` derived from the
  project identity (#1060) and its object id. Retags and renames (#1132) never change it.
- **Locations.** Location designations (`+CH1`) are made in OpenECraft as in EPLAN and then mapped to the spatial
  elements of the building (`IfcSite`, `IfcBuilding`, `IfcBuildingStorey`, `IfcSpace`, `IfcZone`) by GlobalId; see
  the example below.
- **Properties.** Properties of the schema (2.6) map onto IFC property sets, classified through bSDD.

## Reading each other's files

- **The electrical layer.** On every save OpenECraft rewrites an IFCX file of its electrical layer beside the
  project, like a cache: devices, ports, circuits, cables, cabinets, their properties, and its drawings as IFCCAD.
- **The building reference.** A project references building files (IFCX, or IFC 4.3) read-only, reads them where
  they lie and watches them; nothing is imported.
- **One owner per value.** A value BIM owns (a routed length, a position) is shown with its source ("BIM route, rev
  C") and is overridden in OpenECraft only on purpose, which shows as an override; a value OpenECraft owns is
  read-only on the BIM side.
- **IFC 4.3 tools** cannot compose layers: for them the electrical layer is written as an IFC 4.3 file and their
  results are read back by id.

## Example: a cable's length

| Step | Where | What happens |
| --- | --- | --- |
| 1 | OpenECraft | Cable -W12 from -Q1 (MCC, +B2.04) to -M3 (pump, +B1.10), 3×2.5 mm², no length |
| 2 | Electrical layer | -W12 is an `IfcCableSegment` with its GlobalId, joined to the ports of -Q1 and -M3 |
| 3 | BIM | The cable is routed through the tray network: 47.3 m |
| 4 | Building reference | OpenECraft reads 47.3 m onto -W12, source "BIM route, rev C" |
| 5 | OpenECraft | Voltage drop, cable schedule and BOM recompute; 3×2.5 mm² fails voltage drop and the check reports it |
| 6 | BIM moves the tray | The next read updates the length; the change shows as a comparison (2.25) |

## The mapping on the OpenECraft side

OpenECraft's model keeps the shape that makes it fast for circuits and wiring: EPLAN's structure identifiers,
functions, definition points and connections. It is not reshaped to fit IFC. The link is a **mapping** beside the
model: optional fields and tables that are empty in a project without BIM, cost nothing in editing, and are never
needed to draw a circuit. Where IFC and the electrical model differ, the mapping translates; the model does not
change. The mapping is built with [6.21](../roadmap/phase-6-beyond.md#6-21): earlier items reserve no fields for it. The
table names what each of them has that the mapping starts from:

| Item | What the mapping adds later | IFC counterpart |
| --- | --- | --- |
| #1060 project identity | One project UUID, renewed on Save As | The base of every GlobalId |
| [2.2](../roadmap/phase-2-object-model.md#2-2) structure identifiers | Location designations stay OpenECraft's own, made as in EPLAN; each may be mapped to a BIM spatial element by its GlobalId, many to one or one to many | `IfcSite`, `IfcBuilding`, `IfcBuildingStorey`, `IfcSpace`, `IfcZone` |
| [2.6](../roadmap/phase-2-object-model.md#2-6) property schema | A property definition may name its property set, IFC name and bSDD id | Property sets, `IfcPropertySingleValue`, bSDD |
| [2.14](../roadmap/phase-2-object-model.md#2-14) overrides | A value's source can be external (a referenced file), read-only unless overridden on purpose | Values read from the building layer |
| 2.17 function definitions | A definition may name its IFC entity and predefined type, beside its IEC 81346-2 class | `IfcProtectiveDevice` `CIRCUITBREAKER`, `IfcSwitchingDevice` `CONTACTOR`, `IfcElectricMotor`, … |
| [2.43](../roadmap/phase-2-object-model.md#2-43) connection points | Direction, signal type and potential type translate to port attributes | `IfcDistributionPort` (`FlowDirection`, `SystemType`) |
| F06.12 potentials and signals | A potential or signal may be published as a system or circuit | `IfcDistributionSystem`, `IfcDistributionCircuit` |
| [2.27](../roadmap/phase-2-object-model.md#2-27) routing networks | A network may be read from a referenced file, read-only, instead of drawn | `IfcCableCarrierSegment`, `IfcCableCarrierFitting` |
| [2.29](../roadmap/phase-2-object-model.md#2-29) lines | Cables, conduits and busbars publish as segments between ports | `IfcCableSegment`, `IfcRelConnectsPorts` |
| 2.34 check findings | A finding converts to and from an issue | BCF topics and viewpoints |
| Parts and 3D layout | A part's model may have an envelope and clearance zones (door swing, working space) beside its detailed model | Representations by level of detail |

**Example: locations.** The electrical designer makes `+CH1` (control house) and `+CH1.RR` (relay room) as in EPLAN,
named for the electrical job. The building model has storey "Level 1" and spaces "101 Relay Room" and
"102 Battery Room". The mapping says `+CH1.RR` is space 101 and `+CH1` is spaces 101 and 102 together. Renaming
space 101 in BIM changes nothing in OpenECraft; deleting it shows the mapping of `+CH1.RR` as broken until it is
mapped again.

## Asks for the BIM side

What OpenECraft would propose to the OpenAEC Foundation and the IFCX community, so that the two work together natively.
None of it is raised with them before [6.21](../roadmap/phase-6-beyond.md#6-21) is near (maintainer, #1135):

1. **An electrical extension of IFCX, maintained with OpenECraft:** what IFC 4.3 lacks for electrical detail:
   reference designations after IEC 81346, terminals and terminal strips, single wires (not only cables), potentials,
   PLC channels.
2. **Space reservations** for cabinets and equipment with door swing and working clearance, as one agreed
   convention, so a reservation is matched to the cabinet that fills it.
3. **Routing by GlobalId:** the tray and conduit tool routes the cables of the electrical layer and writes each
   routed length and route back on the cable's id.
4. **Ownership per attribute in layers:** a way for a layer to say which attributes it owns, so a value is edited
   only where it belongs.
5. **A live link:** change notices between running programs, and an MCP server on the BIM side like OpenECraft's,
   so agents can work across both.

**The same technology helps.** OpenAEC builds in Rust with WebAssembly for the browser, as OpenECraft does, so the
IFCX reader can be one shared crate instead of two, and either program can show a view of the other in the same
window (WASM plugins, [ADR 0018](../adr/0018-extensions-and-code-mode.md)).

## Formats

- **IFC 4.3** (ISO 16739-1:2024) for today's tools: `IfcDistributionElement` kinds for devices,
  `IfcDistributionPort`, `IfcDistributionCircuit`, `IfcCableSegment`, `IfcRelConnectsPorts`,
  `IfcElectricDistributionBoard` for cabinets.
- **IFCX** (IFC5, alpha) for the layered model, **IFCCAD** for 2D drawings; one module of `openecraft-formats`,
  pinned to a profile version, ideally on a crate shared with the BIM side.
- **BCF** for issues, mapped onto check findings (2.34).
- **COBie** for handover to the owner.

## EPLAN

The project keeps EPLAN's concepts, so `.epj` and EDZ exchange is unchanged; the BIM link adds ids and read values
EPLAN does not see. EPLAN couples to one BIM tool through its pre-planning interface; OpenECraft uses open formats.
