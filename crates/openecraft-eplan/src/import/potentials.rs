//! Potentials of the nets, and what definition points say about connections.

use openecraft_import::union::Union;
use openecraft_import::sort::natural;
use super::{Import, TEXTS};
use crate::eod::{Prop, Value};
use openecraft_import::model::{Connection, LossKind, Node, Point};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// User properties: name and kind of the potential, color and cross-section.
const NAME: u16 = 33000;
const KIND: u16 = 31006;
const COLOR: u16 = 31004;
const SECTION: u16 = 31002;
/// User property of a conductor: the number of its connection.
const NUMBER: u16 = 31011;
/// How far a point may lie beside a wire.
const BESIDE: f64 = 0.5;
/// Sheets a report names.
const SHEETS: usize = 6;

type Names = BTreeSet<String>;

impl Import<'_> {
    pub(super) fn potentials(&mut self) {
        self.definition_points();
        self.name_nets();
        self.numbers_of_conductors();
    }

    fn nets(&self) -> Union<Node> {
        let mut nets: Union<Node> = Union::default();
        self.out.connections.iter().for_each(|c| nets.join(&c.a, &c.b));
        for g in self.out.same_net.iter().filter(|g| g.len() > 1) {
            g[1..].iter().for_each(|k| nets.join(&g[0], k));
        }
        nets
    }

    /// The numbers of the connections by their ids in the project.
    fn record(c: &Connection) -> Option<u32> {
        c.id.strip_prefix('C')?.parse().ok()
    }

    /// What points say about the connections at them, on them or named with them.
    fn definition_points(&mut self) {
        let point = |id: u32| (format!("P{id}"), 0usize);
        let project = self.project;
        let stated: BTreeMap<Node, [&str; 3]> = project.potentials.iter().filter(|(_, p)| p.readable).map(|(id, p)| (point(id), [NAME, COLOR, SECTION].map(|n| p.fields.text(n).trim()))).filter(|(_, d)| d.iter().any(|t| !t.is_empty())).collect();
        if stated.is_empty() {
            return;
        }
        let ends: HashSet<&Node> = self.out.connections.iter().flat_map(|c| [&c.a, &c.b]).collect();
        let mut nets = self.nets();
        // Points on a connection: the source names them, otherwise their place on a single one says it.
        let mut on: Vec<Vec<&Node>> = vec![Vec::new(); self.out.connections.len()];
        let mut named: HashSet<&Node> = HashSet::new();
        for (i, c) in self.out.connections.iter().enumerate() {
            let points = Self::record(c).and_then(|id| project.connections.get(id)).map_or(&[][..], |c| &c.points);
            for (node, _) in points.iter().filter_map(|&p| stated.get_key_value(&point(p))) {
                if *node != c.a && *node != c.b && !ends.contains(node) {
                    on[i].push(node);
                    named.insert(node);
                }
            }
        }
        let mut by_sheet: HashMap<usize, Vec<(usize, Point, Point)>> = HashMap::new();
        for (i, c) in self.out.connections.iter().enumerate() {
            if let (Some(a), Some(b)) = (self.pin_place(&c.a), self.pin_place(&c.b)) {
                if a.0 == b.0 {
                    by_sheet.entry(a.0).or_default().push((i, a.1, b.1));
                }
            }
        }
        // Potentials and colors a net has already: a point that says something else is on another wire.
        let mut potentials: HashMap<usize, Names> = HashMap::new();
        let mut colors: HashMap<usize, Names> = HashMap::new();
        for (node, d) in stated.iter().filter(|(n, d)| ends.contains(n) && !d[0].is_empty()) {
            potentials.entry(nets.root(node)).or_default().insert(d[0].into());
        }
        for c in self.out.connections.iter().filter(|c| !c.color.is_empty()) {
            colors.entry(nets.root(&c.a)).or_default().insert(c.color.clone());
        }
        let mut unclear = Vec::new();
        for (node, d) in stated.iter().filter(|(n, _)| !ends.contains(n) && !named.contains(n)) {
            let Some((sheet, at)) = self.pin_place(node) else { continue };
            let mut below = by_sheet.get(&sheet).into_iter().flatten().filter(|(_, a, b)| lies_on(at, *a, *b)).map(|l| l.0);
            let (Some(i), None) = (below.next(), below.next()) else {
                unclear.push(self.out.pages[sheet].full_name());
                continue;
            };
            let net = nets.root(&self.out.connections[i].a);
            let other = |known: &HashMap<usize, Names>, text: &str| !text.is_empty() && known.get(&net).is_some_and(|k| !k.contains(text));
            if other(&potentials, d[0]) || other(&colors, d[1]) {
                unclear.push(self.out.pages[sheet].full_name());
                continue;
            }
            on[i].push(node);
        }
        for (c, points) in self.out.connections.iter().zip(&on) {
            points.iter().for_each(|p| nets.join(*p, &c.a));
        }
        let mut names: HashMap<usize, Names> = HashMap::new();
        for (node, d) in stated.iter().filter(|(_, d)| !d[0].is_empty()) {
            names.entry(nets.root(node)).or_default().insert(d[0].into());
        }
        let mut values = Vec::with_capacity(on.len());
        for (c, points) in self.out.connections.iter().zip(&on) {
            let at: Vec<&[&str; 3]> = [&c.a, &c.b].into_iter().chain(points.iter().copied()).filter_map(|n| stated.get(n)).collect();
            let first = |own: &str, i: usize| if own.is_empty() { at.iter().map(|d| d[i]).find(|t| !t.is_empty()).unwrap_or_default().to_string() } else { own.to_string() };
            let (color, section) = (first(&c.color, 1), first(&c.cross_section, 2));
            let net = names.get(&nets.root(&c.a)).filter(|n| n.len() == 1 && c.potential.is_empty());
            values.push((color, section, net.and_then(|n| n.first()).cloned().unwrap_or_else(|| c.potential.clone())));
        }
        for (c, v) in self.out.connections.iter_mut().zip(values) {
            (c.color, c.cross_section, c.potential) = v;
        }
        for sheet in unclear {
            self.find(LossKind::Ambiguous, "definition point that is not clearly at one connection, its data left out", sheet);
        }
    }

    /// The sheet and the place of a connection point.
    fn pin_place(&self, node: &Node) -> Option<(usize, Point)> {
        let &(sheet, i) = self.placed.get(&node.0)?;
        let q = &self.out.pages[sheet].placements[i];
        let pin = self.out.definitions.get(&q.definition)?.pins.get(node.1)?;
        Some((sheet, (q.at.0 + pin.at.0, q.at.1 + pin.at.1)))
    }

    /// The name of a potential goes to all connections of its net, unless the net has several.
    fn name_nets(&mut self) {
        let mut nets = self.nets();
        let mut names: HashMap<usize, Names> = HashMap::new();
        for c in &self.out.connections {
            let own = Self::record(c).and_then(|id| self.project.connections.get(id)).map_or("", |c| c.potential.trim());
            for name in [own, c.potential.as_str()].into_iter().filter(|n| !n.is_empty()) {
                names.entry(nets.root(&c.a)).or_default().insert(name.into());
            }
        }
        for (id, p) in self.project.potentials.iter().filter(|(_, p)| p.readable && !p.name.trim().is_empty()) {
            let node = (format!("P{id}"), 0);
            if nets.knows(&node) {
                names.entry(nets.root(&node)).or_default().insert(p.name.trim().into());
            }
        }
        let mut several: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
        for c in &mut self.out.connections {
            let net = nets.root(&c.a);
            let Some(all) = names.get(&net) else { continue };
            c.potential = all.first().filter(|_| all.len() == 1).cloned().unwrap_or_default();
            if all.len() > 1 {
                several.entry(net).or_default().extend(Some(c.page.clone()).filter(|p| !p.is_empty()));
            }
        }
        for (net, sheets) in several {
            let mut sheets: Vec<String> = sheets.into_iter().collect();
            sheets.sort_by_cached_key(|s| natural(s));
            sheets.truncate(SHEETS);
            let all = names[&net].iter().cloned().collect::<Vec<_>>().join(", ");
            self.find(LossKind::Ambiguous, "net with several names of potentials, none taken over", format!("{all} ({})", sheets.join(", ")));
        }
        // Points without a connection name potentials of the project too.
        let points = self.project.potentials.iter().filter(|(_, p)| p.readable).map(|(_, p)| p.name.trim().to_string()).filter(|n| !n.is_empty());
        let names = names.into_values().flatten().chain(points).collect();
        self.kinds(names);
    }

    /// Some projects have the number of a connection at its conductor only.
    fn numbers_of_conductors(&mut self) {
        let mut other = Vec::new();
        for i in 0..self.out.connections.len() {
            let c = &self.out.connections[i];
            let Ok(conductor) = c.core_id.parse::<u32>() else { continue };
            let number = super::connections::stated(self.function_props(conductor), NUMBER);
            if !number.is_empty() && c.number.is_empty() {
                self.out.connections[i].number = number.into();
            } else if !number.is_empty() && c.number != number {
                other.push(format!("{}: {} / {number}", c.id, c.number));
            }
        }
        for place in other {
            self.find(LossKind::Different, "number of a connection that its conductor has another one for", place);
        }
    }

    /// The kind of each potential: from the source, otherwise by its name.
    fn kinds(&mut self, names: Names) {
        let mut stated: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
        let mut without_name: HashMap<String, &str> = HashMap::new();
        for table in ["Connection", "Potential"] {
            for r in self.project.records(table) {
                let p = r.props.as_deref().unwrap_or_default();
                let Some(kind) = kind(p) else { continue };
                match super::connections::stated(p, NAME) {
                    "" if table == "Connection" => {
                        without_name.insert(format!("C{}", r.id), kind);
                    }
                    "" => {}
                    name => {
                        stated.entry(name.into()).or_default().insert(kind);
                    }
                }
            }
        }
        for c in self.out.connections.iter_mut().filter(|c| c.potential.is_empty()) {
            c.potential_kind = without_name.get(&c.id).map(|k| k.to_string()).unwrap_or_default();
        }
        let mut names: Vec<String> = names.into_iter().collect();
        names.sort_by_cached_key(|n| natural(n));
        for name in names {
            let by_name = match name.as_str() {
                "PE" => Some("Pe"),
                "N" => Some("N"),
                "L1" | "L2" | "L3" => Some("L"),
                _ => None,
            };
            let kinds = stated.remove(&name).unwrap_or_default();
            let one = kinds.first().copied().filter(|_| kinds.len() == 1);
            if kinds.len() > 1 || one.is_some() && by_name.is_some() && one != by_name {
                self.find(LossKind::Ambiguous, "kind of a potential that is not clear", format!("{name}: {}", kinds.iter().copied().collect::<Vec<_>>().join(", ")));
            }
            let kind = by_name.or(one).unwrap_or("Other");
            self.out.potentials.push(json!({ "name": name, "kind": kind, "voltage": "", "description": "" }));
        }
    }
}

/// The kind of a potential an object states: 1 to 3; the meaning of others is not known. Lists that say different
/// things say nothing.
fn kind(p: &[Prop]) -> Option<&'static str> {
    let mut kinds = p.iter().filter(|q| matches!(q.id, TEXTS | super::TAG)).filter_map(|q| if let Value::List(l) = &q.value { Some(l) } else { None }).flatten().filter(|e| e.0 == KIND && e.1 == 0).map(|e| e.2.trim());
    let first = kinds.next()?;
    if kinds.any(|k| k != first) {
        return None;
    }
    match first {
        "1" => Some("L"),
        "2" => Some("N"),
        "3" => Some("Pe"),
        _ => None,
    }
}

/// Whether a point lies on the straight or one of the right-angled ways between two others.
fn lies_on(p: Point, a: Point, b: Point) -> bool {
    let on = |a: Point, b: Point| {
        let within = |v: f64, a: f64, b: f64| (a.min(b) - BESIDE..=a.max(b) + BESIDE).contains(&v);
        (a.1 - b.1).abs() <= BESIDE && (p.1 - a.1).abs() <= BESIDE && within(p.0, a.0, b.0) || (a.0 - b.0).abs() <= BESIDE && (p.0 - a.0).abs() <= BESIDE && within(p.1, a.1, b.1)
    };
    let (c, d) = ((b.0, a.1), (a.0, b.1));
    if (a.0 - b.0).abs() < BESIDE || (a.1 - b.1).abs() < BESIDE { on(a, b) } else { on(a, c) || on(c, b) || on(a, d) || on(d, b) }
}
