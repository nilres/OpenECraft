//! The ways of the conductors. What lies on one place is joined in the project, so a way must not touch the points of
//! another net.

use crate::file::{Attributes, Link};
use crate::names::{color_code, cross_section};
use crate::symbols::r2;
use crate::Reader;
use openecraft_import::model::{LossKind, Point, Wire};
use std::collections::{BTreeMap, HashMap, HashSet};

type Place = (i64, i64);

fn key(q: Point) -> Place {
    ((q.0 * 100.0).round() as i64, (q.1 * 100.0).round() as i64)
}

/// `q` is on the way from `a` to `b`, not at an end.
fn inside(q: Place, a: Place, b: Place) -> bool {
    if q == a || q == b {
        return false;
    }
    let (dx, dy, x, y) = ((b.0 - a.0) as f64, (b.1 - a.1) as f64, (q.0 - a.0) as f64, (q.1 - a.1) as f64);
    let square = dx * dx + dy * dy;
    let along = x * dx + y * dy;
    square > 0.0 && along > 0.0 && along < square && (x * dy - y * dx).abs() <= 0.5 * square.sqrt()
}

/// Without points that say nothing.
fn clean(points: &[Point]) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::new();
    for &q in points {
        let q = (r2(q.0), r2(q.1));
        if out.last().is_some_and(|&l| key(l) == key(q)) {
            continue;
        }
        while let [.., a, b] = out[..] {
            let (a, b, c) = (key(a), key(b), key(q));
            if !((a.0 == b.0 && b.0 == c.0) || (a.1 == b.1 && b.1 == c.1)) {
                break;
            }
            out.pop();
        }
        out.push(q);
    }
    out
}

/// What a way must not touch.
struct Taken {
    places: HashMap<Place, HashSet<usize>>,
    /// Points that are joined to a wire that only passes them too.
    sides: Vec<(Place, usize)>,
}

impl Taken {
    fn free(&self, way: &[Point], net: usize) -> bool {
        let corners = way.get(1..way.len().max(2) - 1).unwrap_or_default();
        corners.iter().all(|&q| self.places.get(&key(q)).is_none_or(|nets| nets.iter().all(|&n| n == net)))
            && way.windows(2).all(|l| !self.sides.iter().any(|&(q, n)| n != net && inside(q, key(l[0]), key(l[1]))))
    }
}

/// The way as the file has it, then the ways with right angles.
fn ways(a: Point, b: Point, stored: &[(bool, f64)], upright: bool) -> Vec<Vec<Point>> {
    let mut out = Vec::new();
    if let Some(&(last, _)) = stored.last() {
        let mut way = vec![a];
        let mut q = a;
        for &(horizontal, length) in stored {
            q = if horizontal { (r2(q.0 + length), q.1) } else { (q.0, r2(q.1 + length)) };
            way.push(q);
        }
        if key(q) != key(b) {
            let end = way.len() - 1;
            way[end] = if last { (b.0, q.1) } else { (q.0, b.1) };
            way.push(b);
        }
        out.push(way);
    }
    let (ka, kb) = (key(a), key(b));
    if ka.0 == kb.0 || ka.1 == kb.1 {
        out.push(vec![a, b]);
    }
    let corners = [(a.0, b.1), (b.0, a.1)];
    out.extend([corners[usize::from(!upright)], corners[usize::from(upright)]].map(|q| vec![a, q, b]));
    for shift in [1, 2, 3, -1, -2, 4, -3, 5, -4, 6, -5, 8, -6, 10, -8, -10] {
        let (x, y) = (r2((a.0 + b.0) / 2.0 + f64::from(shift)), r2((a.1 + b.1) / 2.0 + f64::from(shift)));
        out.push(vec![a, (a.0, y), (b.0, y), b]);
        out.push(vec![a, (x, a.1), (x, b.1), b]);
    }
    out
}

/// A slanted line has no corner; else one with a corner beside its middle.
fn slanted(a: Point, b: Point) -> Vec<Vec<Point>> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx.hypot(dy).max(0.01);
    let shifts = (1..=30).flat_map(|k| [f64::from(k), -f64::from(k)]);
    let beside = shifts.map(|k| vec![a, (r2((a.0 + b.0) / 2.0 - dy / length * k), r2((a.1 + b.1) / 2.0 + dx / length * k)), b]);
    std::iter::once(vec![a, b]).chain(beside).collect()
}

impl Reader<'_> {
    /// The conductors of a folio between the places of its connection points.
    pub(crate) fn wires(&mut self, page: usize, scale: f64, at: &BTreeMap<(usize, usize), Point>) -> Vec<Wire> {
        let file = self.file;
        let mut taken = Taken { places: HashMap::new(), sides: Vec::new() };
        let mut points: BTreeMap<Place, Vec<(usize, usize)>> = BTreeMap::new();
        for (&node, &q) in at {
            let net = self.nets.root(node);
            taken.places.entry(key(q)).or_default().insert(net);
            points.entry(key(q)).or_default().push(node);
            if matches!(file.elements[node.0].link(), Link::Junction | Link::Report) {
                taken.sides.push((key(q), net));
            }
        }
        self.touching_points(page, &points, &taken);
        let mut out: Vec<Wire> = Vec::new();
        let mut nets = Vec::new();
        for (c, ends) in file.folios[page].conductors.iter().zip(self.ends[page].clone()) {
            let Some([a, b]) = ends else { continue };
            let net = self.nets.root(a);
            let (from, to) = (at[&a], at[&b]);
            let stored: Vec<(bool, f64)> = c.node.children("segment").map(|s| (!s.text("orientation").starts_with('v'), s.number("length") * scale)).collect();
            let e = &file.elements[a.0];
            let upright = e.definition.as_ref().is_none_or(|d| (d.terminals[a.1].direction + e.turn).is_multiple_of(2));
            let place = format!("{} {}", self.folio_names[page], c.node.text("num"));
            let straight = ways(from, to, &stored, upright).iter().map(|w| clean(w)).find(|w| taken.free(w, net));
            let way = if let Some(way) = straight {
                way
            } else if let Some(way) = slanted(from, to).iter().map(|w| clean(w)).find(|w| taken.free(w, net)) {
                self.find(LossKind::Different, "conductor drawn slanted: every way with right angles touches another net", place.clone());
                way
            } else {
                clean(&[from, to])
            };
            let mut wire = self.wire(c.node, &c.key);
            if way.len() < 2 {
                let data = !(wire.number.is_empty() && wire.color.is_empty() && wire.cross_section.is_empty() && wire.cable.is_empty());
                self.find(if data { LossKind::Missing } else { LossKind::Note }, if data { "conductor without length: joined by its place, its data has no wire" } else { "conductor without length: joined by its place" }, place);
                continue;
            }
            for &q in &way[1..way.len() - 1] {
                taken.places.entry(key(q)).or_default().insert(net);
            }
            wire.points = way;
            nets.push(net);
            out.push(wire);
        }
        self.touching_wires(page, &out, &nets, &points, &taken);
        out
    }

    fn wire(&self, c: &openecraft_core::xml::Element, key: &str) -> Wire {
        let mut out = Wire { id: key.into(), color: c.text("conductor_color").trim().into(), cross_section: cross_section(c.text("conductor_section")), number: c.text("num").trim().into(), ..Default::default() };
        if out.number == "_" {
            out.number.clear();
        }
        if let Some((cable, core, color)) = self.cores.get(key) {
            out.cable.clone_from(cable);
            out.core.clone_from(core);
            if out.color.is_empty() {
                out.color = color_code(color).unwrap_or_default();
            }
        }
        // The colour of the line on the sheet is no colour of the wire.
        let drawn = c.text("color");
        let shown = if matches!(drawn.to_lowercase().as_str(), "#000000" | "black") { "" } else { drawn };
        for (name, value) in ["function", "tension_protocol", "bus", "formula"].map(|n| (n, c.text(n))).into_iter().chain([("line_color", shown)]) {
            if !value.is_empty() {
                out.source.insert(name.into(), value.into());
            }
        }
        out
    }

    /// Connection points of several nets at one place: the program joins them there.
    fn touching_points(&mut self, page: usize, points: &BTreeMap<Place, Vec<(usize, usize)>>, taken: &Taken) {
        for (q, nodes) in points {
            let nets = &taken.places[q];
            if nets.len() < 2 {
                continue;
            }
            let names: Vec<String> = nodes.iter().map(|&(i, k)| {
                let name = self.point_names(i).get(k).filter(|n| !n.is_empty()).cloned().unwrap_or_else(|| (k + 1).to_string());
                format!("{}:{name}", if self.tags[i].is_empty() { "?" } else { &self.tags[i] })
            }).collect();
            let place = format!("{} {}", self.folio_names[page], names.join(" = "));
            if nets.iter().filter(|n| self.wired_nets.contains(n)).count() > 1 {
                self.find(LossKind::Ambiguous, "connection points of several nets at one place: joined there, not joined in QElectroTech", place);
            } else {
                self.find(LossKind::Note, "open connection point on one of a net: joined there, not joined in QElectroTech", place);
            }
        }
    }

    fn touching_wires(&mut self, page: usize, wires: &[Wire], nets: &[usize], points: &BTreeMap<Place, Vec<(usize, usize)>>, taken: &Taken) {
        for (w, &net) in wires.iter().zip(nets) {
            let known = |q: Place| points.contains_key(&q) && taken.places[&q].len() > 1;
            let foreign = |q: Place| !known(q) && taken.places.get(&q).is_some_and(|n| n.iter().any(|&n| n != net));
            let corner = w.points.iter().any(|&q| foreign(key(q)));
            let passing = w.points.windows(2).any(|l| taken.sides.iter().any(|&(q, n)| n != net && inside(q, key(l[0]), key(l[1]))));
            if corner || passing {
                let place = format!("{} {}", self.folio_names[page], w.number);
                self.find(LossKind::Ambiguous, "conductor touches another net: joined there, not joined in QElectroTech", place);
            }
        }
    }
}
