# BIM: the electrical discipline of the building model

How OpenECraft works with BIM ([ADR 0019](../adr/0019-electrical-discipline-of-bim.md), proposed; roadmap
[6.21](../roadmap/phase-6-beyond.md#6-21)).

**In short:** BIM owns the building, OpenECraft owns the electrical logic. They are linked object by object by
stable IFC ids and read each other's files instead of exporting and importing copies. EPLAN exchange is unaffected.

## Who owns what

| BIM (building side) | OpenECraft (electrical side) |
| --- | --- |
| Spaces, storeys, building structure | Functions, devices, connections, potentials, definition points |
| Positions and elevations of equipment in 3D | Terminals, plugs, cables and cores, wiring, PLC |
| Cable tray and conduit networks, routes, fill, clashes | Panel internals, mounting layout, harnesses |
| Architectural and MEP drawings | Schematics, installation plans, panel drawings, reports |

## The link

- **Ids.** Each device, cable, connection and connection point has a stable IFC `GlobalId` derived from the project
  identity (#1060) and its object id. Renames and retags (#1132) never change it.
- **Locations.** Location designations (`+B2.04`) map onto `IfcBuildingStorey` and `IfcSpace`; a referenced building
  can supply the location structure.
- **Properties.** Properties of the schema (2.6) map onto IFC property sets, classified through bSDD.

## Reading each other's files

- **The electrical layer.** On every save OpenECraft rewrites an IFCX file of its electrical layer beside the
  project, like a cache: devices, ports, circuits, cables, their properties, and its drawings as IFCCAD. A BIM tool
  composes it over the building.
- **The building reference.** A project references building files (IFCX, or IFC 4.3) read-only. OpenECraft reads
  them where they lie and watches them; nothing is imported. Each value read from them carries its source, such as
  "BIM route, rev C", the same "where a value comes from" as connection values.
- **One owner per value.** A value BIM owns (a routed length, a position) cannot be edited in OpenECraft, only
  overridden on purpose, which shows as an override; a value OpenECraft owns is read-only on the BIM side.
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

## Formats

- **IFC 4.3** (ISO 16739-1:2024) for today's tools: `IfcDistributionElement` kinds for devices,
  `IfcDistributionPort`, `IfcDistributionCircuit`, `IfcCableSegment`, `IfcRelConnectsPorts`.
- **IFCX** (IFC5, alpha) for the layered model, **IFCCAD** for 2D drawings; one module of `openecraft-formats`,
  pinned to a profile version.
- **BCF** for issues, mapped onto check findings (2.34).

## EPLAN

The project keeps EPLAN's concepts, so `.epj` and EDZ exchange is unchanged; the BIM link adds ids and read values
EPLAN does not see. EPLAN couples to one BIM tool through its pre-planning interface; OpenECraft uses open formats.
