//! What is joined: the ends of the wires, interruptions of one name, the connections with their wires, and what the
//! drawing and the table of connections say differently.

use openecraft_import::sort::natural;
use crate::pages::{function, page_name, Pages, LAYOUT, LISTS, NEAR};
use crate::tables::{number, text, Tables};
use openecraft_import::jet::Row;
use openecraft_import::model::{Connection, Definition, Function, LossKind, Node, Placement, Point, Wire};
use openecraft_import::union::Union;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

#[cfg(test)]
mod tests;

/// Kinds of connection points: of a terminal, a cable, the symbol of a cable of an installation plan, a cable duct
/// and a PLC card. And of the page that shows the devices in space.
pub const TERMINAL: i64 = 16_000;
pub const CABLE: i64 = 19_500;
pub const CABLE_SYMBOL: i64 = 19_505;
const DUCT: i64 = 19_102;
const CARD: i64 = 11_510;
pub const SPACE: i64 = 5011;
/// An end of a wire this close before a connection point, in the direction of the wire, is meant to be at it.
const REACH: f64 = 1.0;
/// `Internal` of the connection between a device and the symbol of an installation cable.
const CABLE_AT_DEVICE: i64 = 100;
/// `WireNumber` of a wire without one.
const NO_NUMBER: &str = "@";

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Part<'a> {
    Wire(usize),
    Pin(&'a Node),
}

fn near(a: Point, b: Point) -> bool {
    (a.0 - b.0).abs() <= NEAR && (a.1 - b.1).abs() <= NEAR
}

/// Whether `q` is on the piece from `a` to `b`.
fn on(q: Point, a: Point, b: Point) -> bool {
    if q.0 < a.0.min(b.0) - NEAR || q.0 > a.0.max(b.0) + NEAR || q.1 < a.1.min(b.1) - NEAR || q.1 > a.1.max(b.1) + NEAR {
        return false;
    }
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let n = dx.hypot(dy);
    if n < 1e-9 { (q.0 - a.0).hypot(q.1 - a.1) <= NEAR } else { ((q.0 - a.0) * dy - (q.1 - a.1) * dx).abs() / n <= NEAR }
}

/// What the wires of a page join: pieces at their ends, also in the middle of another, and connection points on
/// them. `touching`: connection points at one place too.
fn drawn_nets<'a>(wires: &[Wire], pins: &'a [(Node, Point)], touching: bool) -> Union<Part<'a>> {
    let mut nets = Union::default();
    let ends = |w: &Wire| (w.points[0], w.points[1]);
    for (i, w) in wires.iter().enumerate() {
        nets.root(Part::Wire(i));
        let (a, b) = ends(w);
        for (j, other) in wires.iter().enumerate().skip(i + 1) {
            let (c, d) = ends(other);
            if on(a, c, d) || on(b, c, d) || on(c, a, b) || on(d, a, b) {
                nets.join(Part::Wire(i), Part::Wire(j));
            }
        }
    }
    let mut at: HashMap<(i64, i64), &Node> = HashMap::new();
    for (node, q) in pins {
        nets.root(Part::Pin(node));
        if let Some(other) = at.insert(((q.0 / NEAR).round() as i64, (q.1 / NEAR).round() as i64), node).filter(|_| touching) {
            nets.join(Part::Pin(node), Part::Pin(other));
        }
        for (i, w) in wires.iter().enumerate() {
            if on(*q, w.points[0], w.points[1]) {
                nets.join(Part::Pin(node), Part::Wire(i));
            }
        }
    }
    nets
}

pub fn wire(t: &Tables, p: &mut Pages) {
    let mut nets = Union::default();
    for r in &t.targets {
        nets.join(number(r, "ConnectionCounter"), number(r, "TargetCounter"));
    }
    snap(p, &mut nets);
    crate::cables::cables(t, p);
    same_names(t, p);
    let of_interruptions = p.out.same_net.len();
    same_points(t, p);
    cross_references(p);
    connections(t, p, of_interruptions);
    undrawn(t, p);
}

/// Extends the ends of wires that stop shortly before a connection point, as far as `ConnectionTarget` says that the
/// wire leads there: it joins the point to one the wire reaches already. An end without this evidence stays open and
/// is reported.
fn snap(p: &mut Pages, nets: &mut Union<i64>) {
    let counter: HashMap<Node, i64> = p.nodes.iter().map(|(c, n)| (n.clone(), *c)).collect();
    for i in 0..p.drawn.len() {
        let mut open = loop {
            let (found, open) = open_ends(&p.out.pages[i].wires, &p.drawn[i].pins, &counter, nets);
            if found.is_empty() {
                break open;
            }
            for ((wire, end), q) in found {
                p.out.pages[i].wires[wire].points[end] = q;
            }
        };
        open.sort_by_key(|o| o.0);
        for ((wire, end), why, hits) in open {
            let e = p.out.pages[i].wires[wire].points[end];
            let names: Vec<String> = hits.iter().map(|&k| pin_name(p, i, &p.drawn[i].pins[k].0)).collect();
            let place = format!("{}, x {:.1} y {:.1}: {}", p.out.pages[i].full_name(), e.0, e.1, names.join(", "));
            p.find(LossKind::Different, why, place);
        }
        let stubs = stubs(p, i);
        let mut index = 0..;
        p.out.pages[i].wires.retain(|_| !index.next().is_some_and(|k| stubs.contains(&k)));
    }
}

fn pin_name(p: &Pages, page: usize, node: &Node) -> String {
    let of = p.out.pages[page].placements.iter().find(|q| q.id == node.0);
    let Some(q) = of else { return p.cores.get(node).map_or_else(|| node.0.clone(), |(tag, core)| format!("{tag}:{core}")) };
    let tag = [&q.tag, &q.label].into_iter().find(|t| !t.is_empty()).map_or("?", String::as_str);
    match q.pin_names.get(node.1).filter(|n| !n.is_empty()) {
        Some(name) => format!("{tag}:{name}"),
        None => format!("{tag}:{}", node.1 + 1),
    }
}

/// An end of a wire: the wire and which of its two.
type End = (usize, usize);

/// The open ends with the place each is to go to, and those that stay open: why, and the points before them.
#[allow(clippy::type_complexity)]
fn open_ends(wires: &[Wire], pins: &[(Node, Point)], counter: &HashMap<Node, i64>, nets: &mut Union<i64>) -> (Vec<(End, Point)>, Vec<(End, &'static str, Vec<usize>)>) {
    let mut open: Vec<(End, Vec<(f64, usize)>)> = Vec::new();
    for (i, w) in wires.iter().enumerate() {
        for j in 0..2 {
            let (e, f) = (w.points[j], w.points[1 - j]);
            let n = (e.0 - f.0).hypot(e.1 - f.1);
            if n < 1e-9 || pins.iter().any(|(_, q)| near(e, *q)) || wires.iter().enumerate().any(|(k, o)| k != i && on(e, o.points[0], o.points[1])) {
                continue;
            }
            let (dx, dy) = ((e.0 - f.0) / n, (e.1 - f.1) / n);
            let mut hits: Vec<(f64, usize)> = Vec::new();
            for (k, (_, q)) in pins.iter().enumerate() {
                let (x, y) = (q.0 - e.0, q.1 - e.1);
                let along = x * dx + y * dy;
                if along > 0.0 && along <= REACH && (x * dy - y * dx).abs() <= NEAR {
                    hits.push((along, k));
                }
            }
            if !hits.is_empty() {
                hits.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| pins[a.1].0.cmp(&pins[b.1].0)));
                open.push(((i, j), hits));
            }
        }
    }
    if open.is_empty() {
        return Default::default();
    }
    let mut drawn = drawn_nets(wires, pins, false);
    let mut net = |k: usize| counter.get(&pins[k].0).filter(|c| nets.knows(c)).map(|&c| nets.root(c));
    // The nets of the source at each wire.
    let mut reached: HashMap<usize, HashSet<usize>> = HashMap::new();
    for (k, (node, _)) in pins.iter().enumerate() {
        if let Some(n) = net(k) {
            reached.entry(drawn.root(Part::Pin(node))).or_default().insert(n);
        }
    }
    // A wire that reaches no point, but with two ends each shortly before one, which the source connects.
    let mut of_wire: HashMap<usize, Vec<usize>> = HashMap::new();
    for (n, ((i, _), _)) in open.iter().enumerate() {
        of_wire.entry(drawn.root(Part::Wire(*i))).or_default().push(n);
    }
    for (root, ends) in of_wire {
        if let (false, [a, b]) = (reached.contains_key(&root), &ends[..]) {
            let mut nearest = |n: usize| -> HashSet<usize> {
                let hits = &open[n].1;
                hits.iter().filter(|h| h.0 - hits[0].0 <= NEAR).filter_map(|h| net(h.1)).collect()
            };
            let both: HashSet<usize> = &nearest(*a) & &nearest(*b);
            if !both.is_empty() {
                reached.insert(root, both);
            }
        }
    }
    #[derive(PartialEq)]
    enum Says {
        Yes,
        No,
        Nothing,
    }
    let (mut found, mut left) = (Vec::new(), Vec::new());
    for (end, hits) in open {
        let own = reached.get(&drawn.root(Part::Wire(end.0)));
        // Points at one place belong together.
        let mut places: Vec<(f64, Vec<usize>)> = Vec::new();
        for &(along, k) in &hits {
            match places.last_mut().filter(|g| along - g.0 <= NEAR) {
                Some(g) => g.1.push(k),
                None => places.push((along, vec![k])),
            }
        }
        let mut says = |of: &[usize]| {
            let there: HashSet<usize> = of.iter().filter_map(|&k| net(k)).collect();
            match own {
                Some(own) if !there.is_empty() => if there.is_disjoint(own) { Says::No } else { Says::Yes },
                _ => Says::Nothing,
            }
        };
        let says: Vec<Says> = places.iter().map(|g| says(&g.1)).collect();
        match places.iter().zip(&says).take_while(|(_, s)| **s == Says::Yes).last() {
            Some((g, _)) => found.push((end, pins[g.1[0]].1)),
            None => {
                let why = match says[..] {
                    [Says::Nothing] => "end of a wire shortly before a connection point the table of connections says nothing of: left open",
                    [_] => "end of a wire shortly before a connection point the table of connections has in another net: left open",
                    _ => "end of a wire shortly before several connection points, the nearest without a connection in the table: left open",
                };
                left.push((end, why, hits.iter().map(|h| h.1).collect()));
            }
        }
    }
    (found, left)
}

/// Pieces of wire from a connection point into its own symbol that end there: they join nothing.
fn stubs(p: &Pages, page: usize) -> HashSet<usize> {
    let (sheet, drawn) = (&p.out.pages[page], &p.drawn[page]);
    let is_stub = |i: usize, e: Point, f: Point| {
        let Some((node, _)) = drawn.pins.iter().find(|(_, q)| near(*q, e)) else { return false };
        let open = !drawn.pins.iter().any(|(_, q)| near(*q, f)) && !sheet.wires.iter().enumerate().any(|(k, w)| k != i && on(f, w.points[0], w.points[1])) && !sheet.junctions.iter().any(|q| near(*q, f));
        open && drawn.boxes.get(&node.0).is_some_and(|b| b[0] - NEAR <= f.0 && f.0 <= b[2] + NEAR && b[1] - NEAR <= f.1 && f.1 <= b[3] + NEAR)
    };
    (0..sheet.wires.len()).filter(|&i| { let w = &sheet.wires[i].points; is_stub(i, w[0], w[1]) || is_stub(i, w[1], w[0]) }).collect()
}

/// An interruption with a name.
struct Name {
    page: usize,
    index: usize,
    label: String,
    /// Function and location of its device, else of its page.
    of: String,
    node: Node,
}

/// Interruptions of one name are one net within one function and location. Those of two only where the source says
/// so: by the page its cross reference names, or by a connection between them.
fn same_names(t: &Tables, p: &mut Pages) {
    let mut names = Vec::new();
    for (page, s) in p.out.pages.iter().enumerate() {
        for (index, q) in s.placements.iter().enumerate() {
            let d = &p.out.definitions[&q.definition];
            if d.function != Function::Interruption || q.label.is_empty() || d.pins.is_empty() {
                continue;
            }
            let device = q.source.get("see.component").and_then(serde_json::Value::as_i64).and_then(|c| t.components.get(&c));
            let mut of = device.map(|c| t.location(number(c, "DeviceLocationCounter"))).unwrap_or_default();
            if of.is_empty() {
                of = [('=', &s.function), ('+', &s.location)].into_iter().filter(|(_, v)| !v.is_empty()).map(|(sign, v)| format!("{sign}{v}")).collect();
            }
            names.push(Name { page, index, label: q.label.clone(), of, node: (q.id.clone(), 0) });
        }
    }
    let by_node: HashMap<&Node, &Name> = names.iter().map(|n| (&n.node, n)).collect();
    let mut nets: Union<(&str, &str)> = Union::default();
    for r in &p.references {
        let Some(name) = by_node.get(&(r.id.clone(), 0)) else { continue };
        let Some(page) = referred(p, r.page, &r.text) else { continue };
        for other in names.iter().filter(|n| n.page == page && n.label == name.label) {
            nets.join((name.label.as_str(), name.of.as_str()), (other.label.as_str(), other.of.as_str()));
        }
    }
    for r in &t.targets {
        let end = |column: &str| p.nodes.get(&number(r, column)).and_then(|n| by_node.get(n));
        if let (Some(a), Some(b)) = (end("ConnectionCounter"), end("TargetCounter")) {
            if a.label == b.label {
                nets.join((a.label.as_str(), a.of.as_str()), (b.label.as_str(), b.of.as_str()));
            }
        }
    }
    let mut groups: BTreeMap<(&str, usize), Vec<&Name>> = BTreeMap::new();
    for n in &names {
        groups.entry((&n.label, nets.root((n.label.as_str(), n.of.as_str())))).or_default().push(n);
    }
    let mut parts: BTreeMap<&str, Vec<&Vec<&Name>>> = BTreeMap::new();
    for ((label, _), group) in &groups {
        parts.entry(label).or_default().push(group);
        if group.len() > 1 {
            let mut nodes: Vec<Node> = group.iter().map(|n| n.node.clone()).collect();
            nodes.sort();
            p.out.same_net.push(nodes);
        }
    }
    let (mut renamed, mut apart) = (Vec::new(), Vec::new());
    for (label, groups) in parts.into_iter().filter(|(_, g)| g.len() > 1) {
        let mut told = Vec::new();
        for group in groups {
            let of: BTreeSet<&str> = group.iter().map(|n| n.of.as_str()).collect();
            told.push(of.iter().map(|o| {
                let mut pages: Vec<&str> = group.iter().filter(|n| n.of == *o).map(|n| p.out.pages[n.page].name.as_str()).collect::<BTreeSet<_>>().into_iter().collect();
                pages.sort_by_key(|n| natural(n));
                format!("{} ({})", if o.is_empty() { "?" } else { o }, pages.join(", "))
            }).collect::<Vec<_>>().join(" + "));
            // The program joins interruptions of one label, so that of each part gets its function and location.
            let of: Vec<&str> = of.into_iter().filter(|o| !o.is_empty()).collect();
            if !of.is_empty() {
                renamed.extend(group.iter().map(|n| (n.page, n.index, format!("{} {label}", of.join("/")))));
            }
        }
        told.sort();
        apart.push(format!("{label}: {}", told.join(" | ")));
    }
    for place in apart {
        p.find(LossKind::Note, "interruptions of one name in several functions or locations the source does not join: a net for each", place);
    }
    for (page, index, label) in renamed {
        p.find(LossKind::Different, "interruption named with its function and location, so that it does not join another of its name", label.clone());
        let q = &mut p.out.pages[page].placements[index];
        q.source.insert("import.see.interruption".into(), std::mem::replace(&mut q.label, label).into());
    }
}

/// The page a cross reference (`=A1+S1/2.5`) names: one of the same kind, without function and location one of the
/// same first, else the only one.
fn referred(p: &Pages, from: usize, reference: &str) -> Option<usize> {
    const SIGNS: [char; 4] = ['/', '=', '+', '&'];
    let page = reference.rsplit_once('.')?.0;
    let start = page.rfind(SIGNS).map_or(0, |i| i + 1);
    let (before, name) = (&page[..start], page[start..].trim());
    let pages = &p.out.pages;
    let mut found: Vec<usize> = (0..pages.len()).filter(|&i| pages[i].name == name && p.drawn[i].kind == p.drawn[from].kind).collect();
    let before = before.strip_suffix('/').unwrap_or(before);
    if !before.is_empty() {
        let parts: Vec<&str> = before.char_indices().filter(|(_, c)| matches!(c, '=' | '+')).filter_map(|(i, _)| {
            let len = before[i + 1..].find(SIGNS).unwrap_or(before.len() - i - 1);
            (len > 0).then(|| &before[i..=i + len])
        }).collect();
        found.retain(|&i| !parts.is_empty() && parts.iter().all(|part| pages[i].full_name().contains(part)));
    } else {
        let same: Vec<usize> = found.iter().copied().filter(|&i| (&pages[i].function, &pages[i].location) == (&pages[from].function, &pages[from].location)).collect();
        if !same.is_empty() {
            found = same;
        }
    }
    if let [page] = found[..] { Some(page) } else { None }
}

/// A connection point of a device drawn at several places, as contact 11 with its break and its make contact, is one.
fn same_points(t: &Tables, p: &mut Pages) {
    let layouts = kinds_of_pages(t);
    let mut found: BTreeMap<(i64, String), BTreeSet<Node>> = BTreeMap::new();
    for (counter, r) in &t.connections {
        let (name, component) = (text(r, "ConnectionText").trim().to_owned(), number(r, "CompCounter"));
        let device = matches!(function(number(r, "ObjectType") as u32), Some(Function::Main | Function::Coil | Function::Auxiliary | Function::Contact(_) | Function::Plc | Function::BlackBox));
        if let (true, Some(node)) = (device && !name.is_empty() && t.components.contains_key(&component) && layouts.get(&number(r, "PageCounter")) != Some(&LAYOUT), p.nodes.get(counter)) {
            found.entry((component, name)).or_default().insert(node.clone());
        }
    }
    p.out.same_net.extend(found.into_values().filter(|n| n.len() > 1).map(|n| n.into_iter().collect()));
}

/// The kind of each page of the source, by its number.
pub fn kinds_of_pages(t: &Tables) -> HashMap<i64, i64> {
    t.contents.iter().map(|(r, _)| (number(r, "Counter"), number(r, "DrawingType"))).collect()
}

/// The source writes at each interruption the place of its neighbour (page, column and row), and names no other. From
/// that: how the project writes cross references, and which way each interruption leads.
fn cross_references(p: &mut Pages) {
    let mut by_name: HashMap<(Option<i64>, &str), usize> = HashMap::new();
    for (i, s) in p.out.pages.iter().enumerate() {
        by_name.entry((Some(p.drawn[i].kind), &s.name)).or_insert(i);
        by_name.entry((None, &s.name)).or_insert(i);
    }
    let grid = |page: usize| p.out.frames.get(&p.out.pages[page].drawn_frame).and_then(|f| f.grid.as_ref()).filter(|g| !g.columns.is_empty());
    let mut found = Vec::new();
    for r in &p.references {
        let kind = p.drawn[r.page].kind;
        let to = place_of(&r.text).and_then(|(page, column)| Some((*by_name.get(&(Some(kind), page)).or_else(|| by_name.get(&(None, page)))?, column)));
        found.push(to.map(|(page, column)| {
            let there = grid(page).and_then(|g| g.columns.iter().position(|c| c == column)).unwrap_or(0);
            let x = p.out.pages[r.page].placements.iter().find(|q| q.id == r.id).map_or(0.0, |q| q.at.0);
            let here = grid(r.page).map_or(0, |g| {
                let n = g.columns.len();
                (((x - g.a.0) / ((g.b.0 - g.a.0) / n as f64)) as usize).min(n - 1)
            });
            // On one page the source names at an arriving one that which goes on.
            let out = if page == r.page { here >= there } else { page > r.page };
            (out, page == r.page)
        }));
    }
    let read = found.iter().flatten().count();
    for (r, way) in p.references.iter().zip(&found) {
        let Some(q) = p.out.pages[r.page].placements.iter_mut().find(|q| q.id == r.id) else { continue };
        match way {
            Some((out, same)) => {
                q.values.insert("function.interruption_direction".into(), if *out { "Outgoing" } else { "Incoming" }.into());
                if *same {
                    q.source.insert("import.reference_direction".into(), "derived".into());
                }
            }
            None => {
                q.source.insert("import.reference_direction".into(), "open".into());
            }
        }
    }
    if read > 0 && read * 2 >= found.len() {
        p.out.xref = json!({ "prefix": "", "separator": ".", "row": true, "row_separator": "/", "interruptions": "Chain" });
    }
}

/// Page and column of a cross reference `page.column/row`.
fn place_of(reference: &str) -> Option<(&str, &str)> {
    let (rest, row) = reference.rsplit_once('/')?;
    let (page, column) = rest.rsplit_once('.')?;
    (!page.is_empty() && !column.is_empty() && !row.is_empty() && !row.contains('.') && !column.contains('/')).then_some((page, column))
}

/// The connection between a device and the symbol of a cable in an installation plan: no wire between two connection
/// points. Such a record elsewhere is of a meaning not known.
pub fn cable_at_device(t: &Tables, r: &Row) -> bool {
    let kind = |column: &str| t.connections.get(&number(r, column)).map(|c| number(c, "ObjectType") == CABLE_SYMBOL);
    number(r, "Internal") == CABLE_AT_DEVICE && matches!((kind("ConnectionCounter"), kind("TargetCounter")), (Some(true), Some(false)) | (Some(false), Some(true)))
}

/// What a wire shows of a connection.
fn shown(c: &Connection) -> [&str; 6] {
    [&c.color, &c.cross_section, &c.wire_type, &c.number, &c.cable, &c.core]
}

const SHOWN: [&str; 6] = ["colour", "cross-section", "type", "number", "cable", "core"];

fn of_wire(w: &mut Wire) -> [&mut String; 6] {
    [&mut w.color, &mut w.cross_section, &mut w.wire_type, &mut w.number, &mut w.cable, &mut w.core]
}

/// `of_interruptions`: how many of the nets known so far are of interruptions; the others are points drawn twice.
fn connections(t: &Tables, p: &mut Pages, of_interruptions: usize) {
    let drawn = std::mem::take(&mut p.drawn);
    let nets: Vec<HashMap<&Node, usize>> = drawn.iter().enumerate().map(|(i, d)| {
        let mut nets = drawn_nets(&p.out.pages[i].wires, &d.pins, true);
        d.pins.iter().map(|(n, _)| (n, nets.root(Part::Pin(n)))).collect()
    }).collect();
    let mut ways: HashMap<usize, Ways> = HashMap::new();
    // The connections over each wire.
    let mut over: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    let mut all: Vec<Connection> = Vec::with_capacity(t.targets.len());
    for r in &t.targets {
        let node = |column: &str| { let c = number(r, column); p.nodes.get(&c).cloned().unwrap_or_else(|| (format!("C{c}"), 0)) };
        let (a, b) = (node("ConnectionCounter"), node("TargetCounter"));
        let on_page = p.places.get(&a).zip(p.places.get(&b)).filter(|(a, b)| a.0 == b.0).map(|(a, b)| (a.0, a.1, b.1));
        let value = |column: &str| text(r, column).trim().to_owned();
        let mut c = Connection { id: format!("CT{}", number(r, "Counter")), color: value("WireColor"), cross_section: value("WireSize"), potential: value("Potential"), wire_type: value("WireType"), draw: true, ..Default::default() };
        c.number = Some(value("WireNumber")).filter(|n| n != NO_NUMBER).unwrap_or_default();
        c.page = p.places.get(&a).map(|(page, _)| p.out.pages[*page].full_name()).unwrap_or_default();
        c.drawn = on_page.is_some_and(|(page, ..)| nets[page].get(&a) == nets[page].get(&b));
        for (column, name) in [("Internal", "see.internal"), ("BridgeID", "see.bridge"), ("Signal", "see.signal")] {
            c.source.insert(name.into(), r.get(column).cloned().unwrap_or_default());
        }
        if let Some((tag, core)) = p.cores.get(&a).or_else(|| p.cores.get(&b)) {
            crate::cables::core_of_connection(t, p.out.cables.get_mut(tag), core, r, &c, &p.open_cores, &mut p.out.raw);
            (c.cable, c.core) = (tag.clone(), core.clone());
        }
        (c.a, c.b) = (a, b);
        if let Some((page, from, to)) = on_page.filter(|_| c.drawn) {
            let ways = ways.entry(page).or_insert_with(|| Ways::new(&p.out.pages[page].wires, &drawn[page].pins, &p.out.pages[page].junctions));
            for wire in ways.between(from, to) {
                over.entry((page, wire)).or_default().push(all.len());
            }
        }
        all.push(c);
    }
    let own = data_at_wires(p, &all, &over);
    crate::cables::installation_cables(t, p, &mut all);

    // Over several pages: joined by wires and interruptions of one name already.
    #[derive(Clone, PartialEq, Eq, Hash)]
    enum Whole<'a> {
        Node(&'a Node),
        Net(usize, usize),
    }
    let same = p.out.same_net.clone();
    let mut whole: Union<Whole> = Union::default();
    for (page, d) in drawn.iter().enumerate() {
        for (node, _) in &d.pins {
            whole.join(Whole::Node(node), Whole::Net(page, nets[page][node]));
        }
    }
    for c in all.iter().filter(|c| c.drawn) {
        whole.join(Whole::Node(&c.a), Whole::Node(&c.b));
    }
    let (interruptions, points) = same.split_at(of_interruptions);
    for g in interruptions {
        g[1..].iter().for_each(|n| whole.join(Whole::Node(&g[0]), Whole::Node(n)));
    }
    let apart: Vec<&Node> = points.iter().filter(|g| g[1..].iter().any(|n| whole.root(Whole::Node(n)) != whole.root(Whole::Node(&g[0])))).map(|g| &g[0]).collect();
    for g in points {
        g[1..].iter().for_each(|n| whole.join(Whole::Node(&g[0]), Whole::Node(n)));
    }
    let joined: Vec<bool> = all.iter().map(|c| c.drawn || (p.places.contains_key(&c.a) && p.places.contains_key(&c.b) && whole.root(Whole::Node(&c.a)) == whole.root(Whole::Node(&c.b)))).collect();
    drop(whole);
    for node in apart {
        let place = p.places.get(node).map_or_else(|| node.0.clone(), |(page, _)| pin_name(p, *page, node));
        p.find(LossKind::Different, "connection point of a device drawn at several places without a wire between them: a net at each", place);
    }
    for (i, (c, joined)) in all.iter_mut().zip(joined).enumerate() {
        c.drawn = joined;
        // A wire at one of its ends shows its values already: that of the same wire on another page.
        let values = shown(c);
        if joined && !own.contains(&i) && values.iter().any(|v| !v.is_empty()) {
            let at = [&c.a, &c.b].into_iter().filter_map(|n| p.places.get(n)).find_map(|(page, q)| p.out.pages[*page].wires.iter_mut().find_map(|w| {
                let here = w.points.iter().any(|e| key(*e) == key(*q));
                (here && of_wire(w).into_iter().zip(&values).all(|(at, v)| v.is_empty() || at == v)).then(|| w.id.clone())
            }));
            if let Some(id) = at {
                c.source.insert("import.data_at_wire".into(), id.into());
            }
        }
    }
    defaults(t, p);
    contradictions(p, &drawn, &all, &same);
    p.out.connections = all;
    p.drawn = drawn;
}

/// Writes the values of the connections at the wires they lead over. A wire of several has a value only where all name
/// the same: one of them without a value would else get that of another. The connections that have a wire of their own.
fn data_at_wires(p: &mut Pages, all: &[Connection], over: &BTreeMap<(usize, usize), Vec<usize>>) -> HashSet<usize> {
    let (mut own, mut differ) = (HashSet::new(), Vec::new());
    for (&(page, wire), of) in over {
        let w = &mut p.out.pages[page].wires[wire];
        let mut different = Vec::new();
        for (i, at) in of_wire(w).into_iter().enumerate() {
            let values: BTreeSet<&str> = of.iter().map(|&c| shown(&all[c])[i]).collect();
            match values.first() {
                Some(v) if values.len() == 1 => {
                    if !v.is_empty() {
                        *at = (*v).to_owned();
                    }
                }
                _ => different.push(format!("{} {}", SHOWN[i], values.into_iter().map(|v| if v.is_empty() { "-" } else { v }).collect::<Vec<_>>().join("/"))),
            }
        }
        if of.len() == 1 || different.is_empty() {
            w.connection.clone_from(&all[of[0]].id);
            own.extend(of.iter().copied());
        }
        if !different.is_empty() {
            differ.push(format!("{}: {}", p.out.pages[page].full_name(), different.join(", ")));
        }
    }
    for place in differ {
        p.find(LossKind::Note, "wire of several connections with different data: these are at the wires of one connection only", place);
    }
    own
}

/// A place in hundredths of a millimetre.
type At = (i64, i64);

fn key(q: Point) -> At {
    ((q.0 * 100.0).round() as i64, (q.1 * 100.0).round() as i64)
}

/// The ways over the wires of a page.
struct Ways {
    next: HashMap<At, Vec<(At, usize)>>,
    pins: HashSet<At>,
}

impl Ways {
    fn new(wires: &[Wire], pins: &[(Node, Point)], junctions: &[Point]) -> Ways {
        let pins: HashSet<At> = pins.iter().map(|(_, q)| key(*q)).collect();
        let mut points: BTreeSet<At> = wires.iter().flat_map(|w| &w.points).chain(junctions).map(|q| key(*q)).collect();
        points.extend(&pins);
        let mut next: HashMap<At, Vec<(At, usize)>> = HashMap::new();
        for (i, w) in wires.iter().enumerate() {
            let (a, b) = (w.points[0], w.points[1]);
            let mut along: Vec<At> = points.iter().copied().filter(|q| on((q.0 as f64 / 100.0, q.1 as f64 / 100.0), a, b)).collect();
            let from = key(a);
            along.sort_by_key(|q| (q.0 - from.0).pow(2) + (q.1 - from.1).pow(2));
            for p in along.windows(2) {
                next.entry(p[0]).or_default().push((p[1], i));
                next.entry(p[1]).or_default().push((p[0], i));
            }
        }
        Ways { next, pins }
    }

    /// The wires of the shortest way that leads past no other connection point; none where there is no such way.
    fn between(&self, from: Point, to: Point) -> BTreeSet<usize> {
        let (from, to) = (key(from), key(to));
        let mut before: HashMap<At, Option<(At, usize)>> = HashMap::from([(from, None)]);
        let mut open = VecDeque::from([from]);
        while let Some(q) = open.pop_front().filter(|_| !before.contains_key(&to)) {
            if q != from && self.pins.contains(&q) {
                continue;
            }
            for &(r, wire) in self.next.get(&q).into_iter().flatten() {
                before.entry(r).or_insert_with(|| {
                    open.push_back(r);
                    Some((q, wire))
                });
            }
        }
        let (mut out, mut at) = (BTreeSet::new(), to);
        while let Some(Some((q, wire))) = before.get(&at) {
            out.insert(*wire);
            at = *q;
        }
        out
    }
}

/// The source writes the default of its kind of signal at a connection as it does a value of its own, and does not say
/// which it is.
fn defaults(t: &Tables, p: &mut Pages) {
    let value = |r: &Row, column: &str| text(r, column).trim().replace(',', ".");
    let of = |counter: i64| t.signals.iter().find(|s| number(s, "Counter") == counter);
    for r in &t.targets {
        let Some(s) = of(number(r, "Signal")).or_else(|| of(1)) else { continue };
        let (color, size) = (value(s, "DefaultWireColor"), value(s, "DefaultWireSize"));
        if (value(r, "WireColor"), value(r, "WireSize")) == (color.clone(), size.clone()) {
            p.find(LossKind::Note, "colour and cross-section are those of the kind of signal: the source does not say whether they were entered", format!("{}: {color} {size}", value(s, "Signal")));
        }
    }
    if !t.signals.is_empty() {
        let all: BTreeMap<String, serde_json::Value> = t.signals.iter().map(|s| (value(s, "Signal"), json!({ "color": text(s, "DefaultWireColor"), "cross_section": text(s, "DefaultWireSize") }))).collect();
        p.out.raw.insert("see:signal_defaults".into(), json!(all));
    }
}

/// Connection points the wires join and the table of connections does not: the program reads the drawing.
fn contradictions(p: &mut Pages, drawn: &[crate::pages::Drawn], all: &[Connection], same: &[Vec<Node>]) {
    let mut table: Union<&Node> = Union::default();
    all.iter().for_each(|c| table.join(&c.a, &c.b));
    for g in same {
        g[1..].iter().for_each(|n| table.join(&g[0], n));
    }
    let placed: HashMap<&str, (&Placement, &Definition)> = p.out.pages.iter().flat_map(|s| &s.placements).map(|q| (q.id.as_str(), (q, &p.out.definitions[&q.definition]))).collect();
    let name = |n: &Node| {
        let (q, d) = placed[n.0.as_str()];
        if d.function == Function::Interruption {
            return format!("-> {}", q.label);
        }
        let pin = q.pin_names.get(n.1).cloned().unwrap_or_else(|| (n.1 + 1).to_string());
        let terminal = if d.function == Function::Terminal && !q.label.is_empty() { format!("{}.", q.label) } else { String::new() };
        format!("{}:{terminal}{pin}", if q.tag.is_empty() { "?" } else { &q.tag })
    };
    let in_table: HashSet<&Node> = p.nodes.values().collect();
    let mut found: Vec<(&'static str, String)> = Vec::new();
    for (page, d) in drawn.iter().enumerate() {
        let mut nets = drawn_nets(&p.out.pages[page].wires, &d.pins, false);
        #[derive(Default)]
        struct Net<'a> {
            known: Vec<&'a Node>,
            unknown: Vec<&'a Node>,
            parts: BTreeMap<usize, Vec<&'a Node>>,
        }
        let mut groups: BTreeMap<usize, Net> = BTreeMap::new();
        for (node, _) in &d.pins {
            let Some(function) = placed.get(node.0.as_str()).map(|q| q.1.function).filter(|f| *f != Function::Graphic) else { continue };
            let net = groups.entry(nets.root(Part::Pin(node))).or_default();
            let known = in_table.contains(node);
            if known {
                net.known.push(node);
            }
            match (known, function) {
                (_, Function::Interruption) => {}
                (true, _) => net.parts.entry(table.root(node)).or_default().push(node),
                (false, _) => net.unknown.push(node),
            }
        }
        let list = |nodes: &[&Node]| {
            let mut names: Vec<String> = nodes.iter().map(|n| name(n)).collect();
            names.sort();
            names.join(", ")
        };
        let sheet = p.out.pages[page].full_name();
        for net in groups.values() {
            if !net.known.is_empty() {
                found.extend(net.unknown.iter().map(|n| ("connection point drawn at a wire, but not in the tables: joined as drawn", format!("{sheet}: {} – {}", name(n), list(&net.known)))));
            }
            if net.parts.len() > 1 {
                let mut parts: Vec<String> = net.parts.values().map(|n| list(n)).collect();
                parts.sort();
                found.push(("wire drawn, but its connection is not in the table: joined as drawn", format!("{sheet}: {}", parts.join(" | "))));
            }
        }
    }
    found.into_iter().for_each(|(text, place)| p.find(LossKind::Different, text, place));
}

/// Devices with connection points of which none is drawn or connected: there is nothing to place. And what else the
/// source does not say of connection points.
fn undrawn(t: &Tables, p: &mut Pages) {
    let connected: HashSet<i64> = t.targets.iter().flat_map(|r| [number(r, "ConnectionCounter"), number(r, "TargetCounter")]).collect();
    let kinds = kinds_of_pages(t);
    let mut of: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    let mut unnamed: BTreeMap<(i64, String), Vec<i64>> = BTreeMap::new();
    let mut cards = BTreeSet::new();
    for (&counter, r) in &t.connections {
        let (kind, component, page) = (number(r, "ObjectType"), number(r, "CompCounter"), kinds.get(&number(r, "PageCounter")).copied().unwrap_or(0));
        if page != LAYOUT && page != SPACE && !LISTS.contains(&page) && kind != TERMINAL && kind != DUCT {
            of.entry(component).or_default().push(counter);
        }
        if let (true, Err(name)) = (kind != CABLE && !connected.contains(&counter), t.pin_name(r)) {
            unnamed.entry((component, name)).or_default().push(number(r, "PageCounter"));
        }
        if kind == CARD {
            cards.insert(t.tag(component));
        }
    }
    let mut left = Vec::new();
    for (component, points) in of {
        let Some(c) = t.components.get(&component).filter(|c| !text(c, "Name").starts_with('#')) else { continue };
        if points.iter().any(|c| p.nodes.contains_key(c) || connected.contains(c)) {
            continue;
        }
        let names: Vec<String> = points.iter().map(|c| t.pin_name(&t.connections[c]).unwrap_or_else(|n| n)).collect();
        left.push(json!({ "component": component, "tag": t.tag(component), "name": text(c, "Name"), "connection_points": names }));
        p.find(LossKind::Missing, "device with connection points, but without a symbol or a connection: kept with the project only", format!("{} ({})", t.called(component), names.len()));
    }
    if !left.is_empty() {
        p.out.raw.insert("see:devices_without_symbol".into(), json!(left));
    }
    let names: HashMap<i64, String> = t.contents.iter().map(|(r, _)| (number(r, "Counter"), page_name(r))).collect();
    for ((component, name), pages) in unnamed {
        let tag = t.tag(component);
        if pages.len() > 1 && !tag.is_empty() {
            let mut on: Vec<&str> = pages.iter().filter_map(|c| names.get(c)).map(String::as_str).collect::<BTreeSet<_>>().into_iter().collect();
            on.sort_by_key(|n| natural(n));
            for _ in &pages {
                p.find(LossKind::Ambiguous, "connection points of a device without a name or connection that have one number", format!("{tag}:{name} ({})", on.join(", ")));
            }
        }
    }
    for tag in cards.into_iter().filter(|t| !t.is_empty()) {
        p.find(LossKind::Note, "PLC card without an address in the source", tag);
    }
}

