# ADR 0009: Connections with data on definition points

| | |
| --- | --- |
| **Status** | Accepted 2026-11-30; amendment proposed 2026-12-19, awaiting sign-off (drawn wires embed their point, classes by id: [Amendment](#amendment-2026-12-19-drawn-wires-embed-their-point)) |
| **Roadmap item** | [D-AG02](../roadmap/decisions.md#d-ag02) (gap [AG-02](../architecture/coverage.md#ag-02-stable-identity-and-stored-data-of-derived-connections-nets-and-potentials-adr)) |

## Context

A connection in OpenECraft is derived from lines and connection points (`crates/openecraft-core/src/netlist.rs`), so it has no
stable identity, yet users enter data on it: a number, a colour, a cross-section, a cable core. Today
`crates/openecraft-core/src/conndef.rs` already has connection definition points that are placed on a wire and give
the number, colour and cross-section of the whole connection, and wires are identified by the designations of their
connection points (`harness.rs`). The architecture needs an identity and a storage place for that data that survives a
redraw, a split by a device and a standard switch.

## Decision

As in EPLAN, connections are generated from the drawing; data entered on a connection is stored on **connection definition
points** placed on the line ([E-06-001](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/06-connections.md), [E-06-021](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/06-connections.md)).

- There is no `connections` record kind. The connection query yields connections from lines and connection points.
- `definition_point` is an object kind with an ID ([ADR 0001](0001-object-ids.md)): line, position `t` (0 to 1), a target
  (`this` connection or `bundle`) and property values with the usual override levels. A pre-planned connection with no line
  names its two connection points.
- A generated connection's key is the pair of connection point IDs it joins, ordered by the source and target rule
  ([E-06-005](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/06-connections.md)); reports, routing, numbering and cable cores refer to this key.
- A connection's value comes from the strongest source: its definition point, the cable definition line it crosses, its
  potential, the project setting ([E-06-021](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/06-connections.md)).
- A split keeps the point on the end whose line carries it; a join applies both, the nearer to the source wins and a check
  reports it; a point left without a line is reported, not deleted.
- Edits in a navigator or report write to the connection's definition points, placing one if there is none.

## Consequences

- Positive: no stale connection rows; behaviour users know from EPLAN; macros store points, not connections; the data
  survives redraws and standard switches because point IDs are kept.
- Negative: the key changes when an endpoint point is replaced; users must understand that numbers live on points; the
  existing `conndef.rs` and the wire fields that hold numbers must be moved to points.
- Rules out: a stored connection record with an own ID and a number written directly on a derived net.

## Alternatives considered

- **Stored connection records.** A stable ID, but every redraw must reconcile them with the drawing and stale records
  appear.
- **Data on the wire segment.** Simple, but a line split by a device or a bend loses or duplicates the data.
- **Store on the two connection points.** Stable, but a net of more than two points and a pre-planned connection fit badly.

## Amendment 2026-12-19: drawn wires embed their point

Proposed in the design comments of [#643](https://github.com/nilres/OpenECraft/issues/643) (2026-12-18) and recorded
here as [D-W1](../roadmap/decisions.md#d-w1). None of it is built: names marked *new* do not exist yet. The decision
above stays for lines that the page type connects automatically; it changes for **drawn wires**, and it adds a
connection class.

- **Two kinds of line.** Autoconnect lines (pages whose type has `autoconnect`) take their data from a placed
  definition point, as in EPLAN. A **drawn wire is itself the definition point**: it carries the same data (number,
  colour, cross-section, class and its overrides) as an embedded `ConnDef` value, read by `connection::effective` and
  written by `conndef::set_values` (*new*) like any point. Nothing extra is placed or drawn. EPLAN has no drawn wires, so
  this is an addition.
- **One source per line.** A drawn wire never also gets a placed point. For a connection drawn as several segments the
  segment nearer the source wins, as with several points on one connection, and the conflict check reports differing
  values. A wire into a T-junction follows the untraced-net decision (2.20 open question 1).
- **Connection class.** A class (for example Control 24 V, Safety) holds colour, cross-section, an optional wire part,
  the line look and its numbering group. A point **references its class by ID**, never by name (the name is only shown),
  and holds per-field overrides: editing the class updates every point that uses it, clearing an override brings back the
  class value. The class is a field of the point, not a step of its own: project < potential < signal < net < the
  point's class < the point's own value. The cable definition line is not placed in this order yet: today the core
  colour and the cable's cross-section win over the class (`potentials::net_values`). The class follows AutoCAD
  Electrical's wire types for the central update. EPLAN's order is, in short, project, layer, potential, signal, net,
  definition point ([E-06-031](https://github.com/Wildness7471/OpenECraft/blob/docs/eplan-reference/docs/eplan-reference/06-connections.md) has all of it); the sources missing here are
  [F06.4](../roadmap/phase-4-parity/06-connections.md#f06-4).
- **Today** ([#917](https://github.com/nilres/OpenECraft/pull/917)). A `ConnectionClass` has a name, colour,
  cross-section, wire type and description, and no ID; `Wire.class` and `ConnDef.class` hold its name. `conndef::apply`
  still copies the colour, cross-section and class of a placed point onto the wires, where `potentials::net_values` reads
  them ([#1231](https://github.com/nilres/OpenECraft/pull/1231)); the number is read from the point. Autoconnected and
  drawn lines are both stored as `Wire` without a mark, and nothing but the page type commands reads the `autoconnect`
  flag of a page type.
- **Open: how to tell the two kinds of line apart.** The built-in Schematic page type has `autoconnect` on, so by the
  flag alone no wire on a schematic page would be a drawn wire. This needs a decision before anything is built.
- **Open: split, join and delete.** This ADR rejects data on the wire segment because a split line loses or duplicates
  it, and an embedded point meets the same question. Proposed, following decision 5 of plan
  [2.20](../roadmap/plans/2-20-connections.md): after a split the piece that keeps the wire ID keeps the values and the
  other piece starts empty; after a join the values nearer the source end win and the check reports a difference;
  deleting a wire deletes its values, where a placed point would be left and reported.
- **Migration.** Classes get IDs, and `Wire.class` goes away. Projects since file format 2026.12.20 (release 0.1.7, format
  11 in its development builds) hold hidden points for the numbers of their lines
  ([#1014](https://github.com/nilres/OpenECraft/pull/1014)): on load each one on a drawn wire is copied into its wire and
  removed; the sheet does not change. **Open:** what becomes of those on autoconnect lines, which are not told apart
  today.
- **Why.** A separate point that must follow its wire (the hidden points of 2.20 PR 4, `ConnDef::hidden`,
  `fixes_number`) is extra code and can be left behind; an embedded point cannot.
- **Cost.** Two storage shapes (placed and embedded) behind one read and one write function; every reader goes through
  `connection::effective`. The connection key and the checks `orphan_definition_point` and
  `conflicting_definition_points` must handle both. A format bump and a migration come with it.
- **Rules out:** a hidden point for a drawn wire; a class referenced by name; a `Wire.class` field.

## Links

- [domain-model.md#connections-and-definition-points](../architecture/domain-model.md#connections-and-definition-points)
- [Decision D-AG02](../roadmap/decisions.md#d-ag02)
- Related: [ADR 0001](0001-object-ids.md)
