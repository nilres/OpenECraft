//! Harness interface for machines and tools: the complete harness data as one JSON
//! document (format [`FORMAT`], version [`FORMAT_VERSION`]; connectors with cavities
//! and end treatment, wires with lengths, cut lengths and ends, the 3D topology with
//! protections, fixings and further parts), the wire processing list for cutting,
//! stripping and crimping machines (CSV, in processing order) and the bundle in 3D
//! (glTF, JT). The field names are stable; new fields may be added within a version.

use crate::analysis::Analysis;
use crate::export3d::{EnclosureScene, Solid};
use crate::harness::topology::{self, Topology};
use crate::harness::{self, Harness, HarnessWire, Wired};
use crate::model::line::{Shield, ShieldExtent};
use crate::model::{natural_cmp, Cable, Project};
use crate::wire_way::{Ways, COLUMNS, THEN};
use openecraft_parts::vec3::{add, box_triangles, cross, dist, norm, sub, Tri, V3};
use serde_json::{json, Value};
use std::collections::HashSet;

pub const FORMAT: &str = "openecraft.harness";
pub const FORMAT_VERSION: u32 = 1;

fn r1(v: f32) -> f64 {
    (f64::from(v) * 10.0).round() / 10.0
}

fn r3(v: f32) -> f64 {
    (f64::from(v) * 1000.0).round() / 1000.0
}

/// The cross-section of a wire as the processing list writes it, mm².
pub(crate) fn section(cross_section: &str) -> String {
    format!("{}", r3(crate::production::cross_section_mm2(cross_section).unwrap_or(0.0)))
}

fn point(q: V3) -> Value {
    json!([r1(q[0]), r1(q[1]), r1(q[2])])
}

/// The harnesses named (all if `tag` is empty or missing).
pub fn selected<'a>(prj: &'a Project, tag: Option<&str>) -> Result<Vec<&'a Harness>, String> {
    match tag.map(str::trim).filter(|t| !t.is_empty()) {
        Some(tag) => prj.harnesses.iter().find(|h| h.tag == tag).map(|h| vec![h]).ok_or_else(|| openecraft_i18n::tr_fmt!("No harness {}", tag)),
        None => Ok(prj.harnesses.iter().collect()),
    }
}

/// Where the length of a wire comes from.
fn length_source(w: &HarnessWire, t: &Topology, i: usize) -> &'static str {
    if w.length <= 0.0 {
        "unknown"
    } else if w.bundled {
        "topology"
    } else if w.routed {
        "panel"
    } else if t.source == topology::Source::Stored && t.wire_length(i).is_some_and(|l| (l - w.length).abs() < 0.01) {
        "topology"
    } else {
        "field"
    }
}

/// Cut length: the length rounded up to the cut step of wires.
pub fn cut_length(prj: &Project, length: f32) -> f32 {
    let step = prj.layout.routing.cut_wire;
    if step > 0.0 && length > 0.0 { (length / step).ceil() * step } else { length }
}

/// The designations of the cores a shield of the cable covers; none for one that is not part of it.
pub(crate) fn shielded_cores(c: &Cable, s: &Shield) -> Vec<String> {
    match s.extent {
        ShieldExtent::All => c.core_list(),
        ShieldExtent::Group => c.core_rows.iter().filter(|r| s.cores.contains(&r.id)).map(|r| r.name.clone()).collect(),
        ShieldExtent::External | ShieldExtent::None => Vec::new(),
    }
}

/// The data of one harness.
pub fn harness_data(prj: &Project, an: &Analysis, h: &Harness) -> Value {
    let (ws, t) = (an.harness_wires(prj, h), an.harness_topology(prj, h));
    let cons = harness::connectors(&ws);
    let plugs = crate::plugs::plug_tags(prj);
    let end = |dev: &str, pin: &str, cs: &str| {
        let (terminal, seal, strip) = harness::end_parts(prj, h, dev, pin, cs);
        json!({ "device": dev, "pin": pin, "terminal": terminal, "seal": seal, "strip_mm": r1(strip) })
    };
    let connectors: Vec<Value> = cons
        .iter()
        .map(|c| {
            let device_end = harness::end_of(h, &c.device, "").filter(|e| e.pin.is_empty());
            let pins: Vec<Value> = c
                .pins
                .iter()
                .map(|(pin, number, other)| {
                    let cs = ws.iter().find(|w| w.number == *number).map(|w| w.cross_section.as_str()).unwrap_or("");
                    let (terminal, seal, strip) = harness::end_parts(prj, h, &c.device, pin, cs);
                    json!({ "pin": pin, "wire": number, "to": other, "terminal": terminal, "seal": seal, "strip_mm": r1(strip) })
                })
                .collect();
            json!({
                "device": c.device,
                "part": prj.devices.get(&c.device).and_then(|d| d.first_part()).map(|r| r.number.clone()).unwrap_or_default(),
                "description": prj.devices.get(&c.device).map(|d| d.description.clone()).unwrap_or_default(),
                "plug": plugs.contains(&c.device),
                "usage": device_end.map(|e| e.usage.clone()).unwrap_or_default(),
                "cavity_plug": device_end.map(|e| e.cavity_plug.clone()).unwrap_or_default(),
                "node": t.node_of(&c.device).map(|n| t.nodes[n].name.clone()),
                "pins": pins,
            })
        })
        .collect();
    let wires: Vec<Value> = ws
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let segments: Vec<&str> = t.routes[i].iter().flatten().map(|&s| t.segments[s].name.as_str()).collect();
            json!({
                "number": w.number,
                "net": w.net,
                "color": w.color,
                "cross_section": w.cross_section,
                "cross_section_mm2": crate::production::cross_section_mm2(&w.cross_section).map(r3),
                "outer_diameter_mm": r3(harness::outer_diameter(&w.cross_section)),
                "cable": w.cable,
                "core": w.core,
                "length_mm": r1(w.length),
                "length_source": length_source(w, &t, i),
                "dmu_length_mm": t.wire_length(i).map(r1),
                "cut_length_mm": r1(cut_length(prj, w.length)),
                "from": end(&w.from.0, &w.from.1, &w.cross_section),
                "to": end(&w.to.0, &w.to.1, &w.cross_section),
                "segments": segments,
            })
        })
        .collect();
    let mut tags: Vec<&str> = ws.iter().map(|w| w.cable.as_str()).filter(|c| !c.is_empty()).collect();
    tags.sort_by(|a, b| natural_cmp(a, b));
    tags.dedup();
    let cables: Vec<Value> = tags
        .iter()
        .filter_map(|tag| prj.cable(tag))
        .map(|c| {
            let first = ws.iter().position(|w| w.cable == c.tag);
            let segments: Vec<&str> = first.iter().flat_map(|i| t.routes[*i].iter().flatten()).map(|&s| t.segments[s].name.as_str()).collect();
            json!({
                "tag": c.tag,
                "type": c.cable_type,
                "part": c.part,
                "outer_diameter_mm": r1(first.map_or(0.0, |i| ws[i].cable_diameter)),
                "length_mm": r1(ws.iter().filter(|w| w.cable == c.tag).map(|w| w.length).fold(0.0, f32::max)),
                "cores": c.core_list(),
                "shields": c.shields.iter().map(|s| json!({ "name": s.name, "extent": s.extent.key(), "cores": shielded_cores(c, s), "ends": s.ends.key() })).collect::<Vec<_>>(),
                "segments": segments,
            })
        })
        .collect();
    let nodes: Vec<Value> = t.nodes.iter().map(|n| json!({ "id": n.name, "position": point(n.pos), "connectors": n.connectors, "bend_radius_mm": r1(n.bend_radius) })).collect();
    let segments: Vec<Value> = t
        .segments
        .iter()
        .map(|s| {
            json!({
                "id": s.name, "start": t.nodes[s.start].name, "end": t.nodes[s.end].name, "length_mm": r1(s.length), "physical_length_mm": r1(s.physical),
                "diameter_mm": r1(s.diameter), "points": s.points.iter().map(|q| point(*q)).collect::<Vec<_>>(),
                "wires": s.wires.iter().map(|&w| ws[w].number.clone()).collect::<Vec<_>>(),
            })
        })
        .collect();
    let protections: Vec<Value> = h.protections.iter().map(|p| json!({ "id": p.name, "kind": p.kind.key(), "part": p.part, "segment": t.segment_name(&p.segment), "start": r3(p.start), "end": r3(p.end) })).collect();
    let fixings: Vec<Value> = h.fixings.iter().map(|f| json!({ "id": f.name, "kind": f.kind.key(), "part": f.part, "segment": t.segment_name(&f.segment), "location": r3(f.location) })).collect();
    let parts: Vec<Value> = h.parts.iter().map(|p| json!({ "kind": p.kind.key(), "part": p.part, "count": p.count, "description": p.description, "node": t.node_name(&p.node) })).collect();
    let total: f32 = ws.iter().map(|w| w.length).sum();
    json!({
        "tag": h.tag,
        "description": h.description,
        "part": h.part,
        "field_length_m": r3(h.length),
        "wire_count": ws.len(),
        "wire_length_mm": r1(total),
        "bundle_diameter_mm": r1(if ws.is_empty() { 0.0 } else { harness::bundle_diameter(&ws) }),
        "connectors": connectors,
        "wires": wires,
        "cables": cables,
        "topology": { "source": t.source.key(), "length_mm": r1(t.length()), "nodes": nodes, "segments": segments },
        "protections": protections,
        "fixings": fixings,
        "parts": parts,
    })
}

/// The harness interface document of the harnesses named (all if `tag` is empty).
pub fn document(prj: &Project, an: &Analysis, tag: Option<&str>) -> Result<Value, String> {
    let list: Vec<Value> = selected(prj, tag)?.into_iter().map(|h| harness_data(prj, an, h)).collect();
    Ok(json!({
        "format": FORMAT,
        "version": FORMAT_VERSION,
        "units": { "length": "mm", "coordinates": "mm, panel layout: x right, y down, z from the rear wall" },
        "project": { "name": prj.info.name, "revision": prj.info.revision, "company": prj.info.company, "date": prj.info.date },
        "harnesses": list,
    }))
}

/// Columns of the wire processing list (machine readable, not translated).
pub const PROCESSING_COLUMNS: [&str; 22] = [
    "sequence", "harness", "wire", "cable", "core", "color", "cross_section_mm2", "length_mm", "cut_length_mm", "from", "strip_from_mm", "terminal_from", "seal_from", "to", "strip_to_mm", "terminal_to", "seal_to", "marking", "bundle", "direction_from", "direction_to", "track",
];

/// Where the stable ID of a wire ([`wire_id`]) stands in a row of [`rows_of`]: behind `marking`. It is no column of the list.
const ID: usize = 17;

/// A row of the processing list with its sort keys: cross-section, colour, terminals
/// and seals of both ends, cut length.
type ProcessingRow = (f32, String, (String, String, String, String), f32, Vec<String>);

/// The wire processing list: one row per wire for cutting, stripping and crimping
/// machines, in processing order (cross-section, colour, terminals, longest first).
pub fn processing_list(prj: &Project, an: &Analysis, tag: Option<&str>) -> Result<String, String> {
    processing_list_of(prj, an, Source::Harness(tag))
}

/// [`processing_list`] of the wires of `source`.
pub fn processing_list_of(prj: &Project, an: &Analysis, source: Source) -> Result<String, String> {
    Ok(processing_text(&rows_of(prj, an, source)?))
}

/// The rows of [`rows_of`] as the processing list.
pub fn processing_text(rows: &[Vec<String>]) -> String {
    processing_text_by(rows, ';')
}

/// [`processing_text`] with another separator; a field that holds it is quoted.
pub fn processing_text_by(rows: &[Vec<String>], separator: char) -> String {
    let mut out = PROCESSING_COLUMNS.join(&separator.to_string()) + "\n";
    for (i, row) in rows.iter().enumerate() {
        out.push_str(&(i + 1).to_string());
        for (_, f) in row.iter().enumerate().filter(|(k, _)| *k != ID) {
            out.push(separator);
            if f.contains([separator, '"', '\n', '\r']) {
                out.push_str(&format!("\"{}\"", f.replace('"', "\"\"")));
            } else {
                out.push_str(f);
            }
        }
        out.push('\n');
    }
    out
}

/// The fields of [`PROCESSING_COLUMNS`] after `sequence`, one row per wire in processing
/// order.
pub fn processing_rows(prj: &Project, an: &Analysis, tag: Option<&str>) -> Result<Vec<Vec<String>>, String> {
    let mut rows = processing_rows_with_ids(prj, an, tag)?;
    rows.iter_mut().for_each(|r| {
        r.remove(ID);
    });
    Ok(rows)
}

/// The stable ID of a wire in exchange files: the GUID ([`Project::guid`]) of an id derived from
/// its connection, that is its two connection points and its cable core (the cable by its ObjectId),
/// so that renumbering the wire or renaming its devices and cables keeps it. A connection has no
/// ObjectId of its own: its key is read from the drawing. Empty in a project without an ID, whose
/// GUIDs would be alike in every project.
pub fn wire_id(prj: &Project, w: &HarnessWire) -> String {
    if prj.info.id.is_empty() {
        return String::new();
    }
    let cable = match prj.cable(&w.cable) {
        Some(c) if !w.cable.is_empty() && c.id != 0 => format!("#{}", c.id),
        _ => w.cable.clone(),
    };
    let text = format!("{}/{}/{}", w.key, cable, w.core);
    prj.guid(text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)))
}

/// Whose wires a processing list holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source<'a> {
    /// The wires of the harness named, of all harnesses without one.
    Harness(Option<&'a str>),
    /// The single wires routed in the panel layout that belong to no harness: those that start in
    /// an enclosure (its row), or all.
    Panel(Option<usize>),
    /// Those of all harnesses and of the whole panel layout.
    All,
}

/// [`processing_rows`] with the stable ID of each wire ([`wire_id`]) behind `marking`.
pub fn processing_rows_with_ids(prj: &Project, an: &Analysis, tag: Option<&str>) -> Result<Vec<Vec<String>>, String> {
    rows_of(prj, an, Source::Harness(tag))
}

/// The rows of the wires of `source` in processing order, with the stable ID of each behind
/// `marking`; the wire machine formats ([`crate::wire_machines`]) are built on them. An error if the
/// panel layout is asked for and no wire is there.
pub fn rows_of(prj: &Project, an: &Analysis, source: Source) -> Result<Vec<Vec<String>>, String> {
    let rows = rows_if_any(prj, an, source)?;
    if rows.is_empty() && !matches!(source, Source::Harness(_)) {
        return Err(openecraft_i18n::tr("No single wire is routed in the panel layout: place the devices and check the open wires").into());
    }
    Ok(rows)
}

/// [`rows_of`], none where no wire is there.
pub(crate) fn rows_if_any(prj: &Project, an: &Analysis, source: Source) -> Result<Vec<Vec<String>>, String> {
    let mut ways = Ways::new(prj, an);
    let mut rows = match source {
        Source::Harness(tag) => harness_rows(prj, an, tag, &mut ways)?,
        Source::Panel(enclosure) => panel_rows(prj, an, enclosure, &ways),
        Source::All => {
            let mut rows = harness_rows(prj, an, None, &mut ways)?;
            rows.extend(panel_rows(prj, an, None, &ways));
            rows
        }
    };
    rows.sort_by(|x, y| x.0.total_cmp(&y.0).then_with(|| natural_cmp(&x.1, &y.1)).then_with(|| x.2.cmp(&y.2)).then(y.3.total_cmp(&x.3)).then_with(|| natural_cmp(&x.4[1], &y.4[1])));
    Ok(rows.into_iter().map(|r| r.4).collect())
}

/// The single wires of the panel layout. Not in the list: cable cores, the wires of a harness
/// (they are in its list) and the connections the layout could not route, which have no length.
/// A wire into another enclosure is at the one it starts in, so that it is cut once. A twin
/// ferrule is at the first of its two wires, if that one is in the list; the other is only stripped.
fn panel_rows(prj: &Project, an: &Analysis, enclosure: Option<usize>, ways: &Ways) -> Vec<ProcessingRow> {
    let wires: Vec<_> = harness::panel_wires(prj, an).into_iter().filter(|(w, _)| w.length > 0.0 && enclosure.is_none_or(|e| w.enclosure == e)).collect();
    let listed: HashSet<[String; 2]> = wires.iter().map(|(w, _)| harness::key(&w.from, &w.to)).collect();
    // The ends whose twin ferrule is named at one of two wires between the same points and still goes onto the other.
    let mut open: HashSet<[String; 2]> = HashSet::new();
    // Part and stripping length of the end `at` of the wire to `to`.
    let mut end = |at: &str, to: &str, cross_section: &str| {
        let Some(e) = an.ends.end(prj, at, to, cross_section) else { return (String::new(), 0.0) };
        let named = an.ends.twin(prj, at, to).is_some_and(|t| {
            if t.with != to {
                return e.shared && listed.contains(&harness::key(at, &t.with));
            }
            let this = [at.to_string(), to.to_string()];
            let second = open.remove(&this);
            if !second {
                open.insert(this);
            }
            second
        });
        (if named { String::new() } else { e.part() }, e.strip)
    };
    let none = String::new;
    wires
        .iter()
        .map(|(w, key)| {
            let (a, b) = (end(&w.from, &w.to, &w.cross_section), end(&w.to, &w.from, &w.cross_section));
            let cs = crate::production::cross_section_mm2(&w.cross_section).unwrap_or(0.0);
            let cut = cut_length(prj, w.length);
            let mut fields = vec![
                none(),
                w.number.clone(),
                none(),
                none(),
                w.color.clone(),
                section(&w.cross_section),
                format!("{}", r1(w.length)),
                format!("{}", r1(cut)),
                w.from.clone(),
                format!("{}", r1(a.1)),
                a.0.clone(),
                none(),
                w.to.clone(),
                format!("{}", r1(b.1)),
                b.0.clone(),
                none(),
                w.number.clone(),
                wire_id(prj, &HarnessWire { key: *key, ..Default::default() }),
            ];
            fields.extend(ways.of_panel(w));
            (cs, w.color.clone(), (a.0, none(), b.0, none()), cut, fields)
        })
        .collect()
}

fn harness_rows(prj: &Project, an: &Analysis, tag: Option<&str>, ways: &mut Ways) -> Result<Vec<ProcessingRow>, String> {
    let mut rows: Vec<ProcessingRow> = Vec::new();
    for h in selected(prj, tag)? {
        let t = an.harness_topology(prj, h);
        for (i, w) in an.harness_wires(prj, h).iter().enumerate() {
            let a = harness::end_parts(prj, h, &w.from.0, &w.from.1, &w.cross_section);
            let b = harness::end_parts(prj, h, &w.to.0, &w.to.1, &w.cross_section);
            let cs = crate::production::cross_section_mm2(&w.cross_section).unwrap_or(0.0);
            let cut = cut_length(prj, w.length);
            let mut fields = vec![
                h.tag.clone(),
                w.number.clone(),
                w.cable.clone(),
                w.core.clone(),
                w.color.clone(),
                section(&w.cross_section),
                format!("{}", r1(w.length)),
                format!("{}", r1(cut)),
                harness::joined(&w.from),
                format!("{}", r1(a.2)),
                a.0.clone(),
                a.1.clone(),
                harness::joined(&w.to),
                format!("{}", r1(b.2)),
                b.0.clone(),
                b.1.clone(),
                w.number.clone(),
                wire_id(prj, w),
            ];
            let mut way: [String; COLUMNS] = ways.of_harness(w);
            // Along the segments of the harness where they are set; derived ones have no name that stays.
            if let Some(Some(route)) = t.routes.get(i).filter(|_| t.source == topology::Source::Stored) {
                way[COLUMNS - 1] = route.iter().map(|&s| t.segments[s].name.as_str()).collect::<Vec<_>>().join(THEN);
            }
            fields.extend(way);
            rows.push((cs, w.color.clone(), (a.0, a.1, b.0, b.1), cut, fields));
        }
    }
    Ok(rows)
}

// ---------------------------------------------------------------------- 3D

/// Layout coordinates (y down) to the view of the 3D exports (y up).
fn view(q: V3) -> V3 {
    [q[0], -q[1], q[2]]
}

/// A tube of radius `r` along a polyline (octagonal prisms).
fn tube(points: &[V3], r: f32) -> Vec<Tri> {
    let mut out = Vec::new();
    for w in points.windows(2) {
        let (a, b) = (view(w[0]), view(w[1]));
        if dist(a, b) < 1e-3 {
            continue;
        }
        let d = norm(sub(b, a));
        let helper = if d[1].abs() > 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
        let u = norm(cross(d, helper));
        let v = cross(d, u);
        let ring = |c: V3| -> Vec<V3> {
            (0..8)
                .map(|k| {
                    let a = std::f32::consts::TAU * k as f32 / 8.0;
                    add(c, add(u.map(|x| x * r * a.cos()), v.map(|x| x * r * a.sin())))
                })
                .collect()
        };
        let (ra, rb) = (ring(a), ring(b));
        for k in 0..8 {
            let n = (k + 1) % 8;
            out.push([ra[k], ra[n], rb[n]]);
            out.push([ra[k], rb[n], rb[k]]);
        }
    }
    out
}

/// The part of a polyline between the fractions `a` and `b` of its length.
fn sub_polyline(points: &[V3], a: f32, b: f32) -> Vec<V3> {
    let total = topology::polyline_length(points);
    let (a, b) = (a.clamp(0.0, 1.0) * total, b.clamp(0.0, 1.0) * total);
    let mut out = vec![topology::point_at(points, a / total.max(1e-6))];
    let mut run = 0.0;
    for w in points.windows(2) {
        run += dist(w[0], w[1]);
        if run > a && run < b {
            out.push(w[1]);
        }
    }
    out.push(topology::point_at(points, b / total.max(1e-6)));
    out
}

fn cube(at: V3, size: f32) -> Vec<Tri> {
    let c = view(at);
    let h = size / 2.0;
    box_triangles([c[0] - h, c[1] - h, c[2] - h], [c[0] + h, c[1] + h, c[2] + h])
}

/// The solids of a harness: the segments as tubes of their bundle diameter, the
/// protections over them, fixings, connectors and branch points.
pub fn solids(prj: &Project, an: &Analysis, h: &Harness) -> Vec<Solid> {
    let t = an.harness_topology(prj, h);
    let solid = |name: String, color: [u8; 3], triangles: Vec<Tri>| Solid { name, color, transparent: false, triangles, colors: Vec::new() };
    let mut out = Vec::new();
    for s in &t.segments {
        out.push(solid(s.name.clone(), [60, 60, 60], tube(&s.points, (s.diameter / 2.0).max(1.0))));
    }
    for p in &h.protections {
        let segs = t.covered(&p.segment);
        let color = match p.kind {
            harness::ProtectionKind::Tape => [20, 20, 20],
            harness::ProtectionKind::Tube | harness::ProtectionKind::HeatShrink => [30, 30, 30],
            harness::ProtectionKind::CorrugatedTube => [90, 90, 95],
            harness::ProtectionKind::Sleeve => [40, 40, 120],
        };
        let tris: Vec<Tri> = segs.iter().flat_map(|&si| tube(&sub_polyline(&t.segments[si].points, p.start.min(p.end), p.end.max(p.start)), t.segments[si].diameter / 2.0 + 1.5)).collect();
        out.push(solid(p.name.clone(), color, tris));
    }
    for f in &h.fixings {
        if let Some(si) = t.segment_index(&f.segment) {
            let s = &t.segments[si];
            out.push(solid(f.name.clone(), [235, 235, 225], cube(topology::point_at(&s.points, f.location), s.diameter + 6.0)));
        }
    }
    for (i, n) in t.nodes.iter().enumerate() {
        if n.connectors.is_empty() {
            let d = t.segments.iter().filter(|s| s.start == i || s.end == i).map(|s| s.diameter).fold(0.0, f32::max);
            out.push(solid(n.name.clone(), [60, 60, 60], cube(n.pos, d.max(2.0))));
        } else {
            out.push(solid(n.connectors.join(" "), [200, 170, 60], cube(n.pos, 20.0)));
        }
    }
    out
}

/// The harnesses (all, or the one `tag`) as scenes for the 3D exports of `openecraft-formats`.
pub fn scenes(prj: &Project, an: &Analysis, tag: Option<&str>) -> Result<Vec<EnclosureScene>, String> {
    Ok(selected(prj, tag)?.into_iter().map(|h| EnclosureScene { name: h.tag.clone(), offset: [0.0; 3], solids: solids(prj, an, h) }).collect())
}

#[cfg(test)]
mod tests;
