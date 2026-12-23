# ADR 0019: OpenECraft is the electrical discipline of BIM, linked by ids, reading each other's files

| | |
| --- | --- |
| **Status** | Proposed |
| **Roadmap item** | [D-C4](../roadmap/decisions.md#d-c4); item [6.21](../roadmap/phase-6-beyond.md#6-21); issue #1135 |

## Context

Building projects are planned in BIM: one model of the building that every discipline adds to. Today OpenECraft
only exports to it (the panel layout in 3D as IFC, rooms and luminaires for DIALux as IFC 2x3) and reads nothing
back, so values that BIM decides, such as the length of a cable routed through the tray network, are typed in by
hand and go stale. The OpenAEC Foundation builds the open BIM side in Rust on IFCX (IFC5) and IFCCAD, its 2D drawing
profile.

EPLAN couples to one BIM tool through its pre-planning interface by exchanging planning objects. Exchange with EPLAN
(`.epj`, EDZ) must keep working.

## Decision

1. **Split of ownership.** BIM owns the building: spaces, storeys, positions of equipment in 3D, cable tray and
   conduit networks, clashes. OpenECraft owns the electrical logic: functions, devices, connections, potentials,
   terminals, wiring, PLC, panel internals and the drawings of them. OpenECraft is the electrical part of the BIM
   model, not a second model of the building.
2. **Linked by ids, object by object.** Every device, cable, connection and connection point carries a stable IFC
   `GlobalId` derived from the project identity and its object id ([#1060](https://github.com/nilres/OpenECraft/issues/1060)
   gives one project identity). The link never depends on tags or names.
3. **Read each other's files instead of exporting and importing copies (federation).**
   - OpenECraft keeps its own JSON project as the working model: fast to edit, within the speed budgets, and the base
     of the EPLAN round trip.
   - Beside it, OpenECraft **publishes its electrical layer** as an IFCX file, rewritten on every save like a cache:
     always current, never a manual export.
   - OpenECraft **references** the building's files read-only and reads them where they lie, watching them for
     changes. A value read from BIM is shown with its source (for example "BIM route, rev C") and is never copied
     into the project as if typed.
   - Each side writes only its own layer, so nothing has to be merged.
4. **Formats.** IFC 4.3 (ISO 16739-1:2024) for today's tools: devices as `IfcElectricDistributionBoard`,
   `IfcSwitchingDevice`, `IfcProtectiveDevice` and the other `IfcDistributionElement` kinds, connection points as
   `IfcDistributionPort`, circuits as `IfcDistributionCircuit`, cables as `IfcCableSegment` joined by
   `IfcRelConnectsPorts`, properties as property sets classified through bSDD. IFC 4.3 files are not composable, so
   for them the link is an export and a re-read by id. IFCX for the layered model; IFCCAD for the 2D drawings, so a
   BIM viewer shows schematics, installation plans and panel layouts in place. Issues travel as BCF and map onto
   check findings (2.34).
5. **One module for the alpha formats.** The IFCX and IFCCAD reader and writer live in one module of
   `openecraft-formats`, pinned to a profile version, so a change of the alpha formats touches one place.
6. **EPLAN is unaffected.** The model keeps EPLAN's concepts; the BIM link is an extra layer of ids and read values.
7. **Each works alone; no compromise.** A panel shop uses OpenECraft without BIM, a building designer places
   cabinets in BIM without an OpenECraft project; linked, they integrate as far as the job needs. OpenECraft's model
   is not reshaped for IFC: the link is a mapping beside it, empty without BIM and never needed to draw a circuit.
   Extra mapping is accepted; slower circuit and wiring design is not.

## Consequences

- Cable lengths, positions and locations come from BIM where a BIM model exists; buildings drawn in OpenECraft
  ([6.20](../roadmap/phase-6-beyond.md#6-20)) stay for projects without one.
- Location designations (`+`) stay OpenECraft's own, made as in EPLAN, and are mapped to the spatial elements of the
  building (`IfcBuildingStorey`, `IfcSpace`, `IfcZone`) by GlobalId, many to one or one to many.
- Graphic objects follow EPLAN's behaviour and the DXF / DWG and IFCCAD fields together
  ([drawing-output.md](../architecture/drawing-output.md#graphic-objects-specified-after-ifccad)), so drawings publish
  to IFCCAD without a second drawing model.
- The alpha status of IFCX and IFCCAD is a risk; IFC 4.3 comes first and stays.
- Nothing is built before [6.21](../roadmap/phase-6-beyond.md#6-21) starts: until then BIM stays the IFC export of today (IFC4), and earlier
  items reserve no fields for the link (maintainer, #1135).

## Alternatives considered

- **Export and import copies.** What exists today; values go stale and every change is a round of exports.
- **IFCX as OpenECraft's storage.** One file for both, but a second format beside the engineering data, slower than
  the flat files the speed budgets are measured on, and tied to an alpha.
- **A BIM tool's own electrical module.** Loses the schematic, wiring and EPLAN depth that OpenECraft exists for.
