//! The connections of the list, each at its connection points on the sheets.

use super::{Export, Named};
use openecraft_import::sort::natural;
use openecraft_import::union::Union;
use openecraft_import::model::{Connection, LossKind, Node};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Kinds of potentials that say what they are.
const KINDS: [(&str, &str); 6] = [("L", "L"), ("N", "N"), ("PE", "Pe"), ("+", "DcPlus"), ("-", "DcMinus"), ("M", "DcMinus")];

fn kind(text: &str) -> &'static str {
    KINDS.iter().find(|k| k.0 == text).map_or("", |k| k.1)
}

impl Export<'_> {
    /// Names of connection points of devices that points of several functions have, which no connection joins.
    fn ambiguous_points(&self, function: &HashMap<Node, String>) -> BTreeSet<Named> {
        let mut own: HashMap<&Named, usize> = HashMap::new();
        for [a, _] in self.ends.iter().flatten().filter(|e| e[0] == e[1]) {
            *own.entry(a).or_default() += 1;
        }
        let is_one = |(name, nodes): &(&Named, &Vec<Node>)| {
            let of: BTreeSet<&String> = nodes.iter().map(|n| &function[n]).collect();
            let is_strip = self.m.strips.contains_key(&name.0);
            !is_strip && !self.ambiguous.contains_key(name) && of.len() > 1 && own.get(name).copied().unwrap_or_default() < of.len() - 1
        };
        self.places.iter().filter(is_one).map(|(name, _)| name.clone()).collect()
    }

    pub(super) fn connections(&mut self) {
        let m = self.m;
        let function: HashMap<Node, String> = self.places.values().flatten().map(|n| (n.clone(), self.shown(n))).collect();
        let points = self.ambiguous_points(&function);
        let bridges: HashMap<usize, bool> = m.bridges.iter().map(|b| (b.connection, b.wire)).collect();
        let mut own: HashMap<Named, usize> = HashMap::new();
        for (i, c) in m.connections.iter().enumerate() {
            let Some([a, b]) = self.ends[i].clone() else { continue };
            let mut nodes = [&a, &b].map(|n| self.places.get(n).cloned().unwrap_or_default());
            let is_joined = |s: &mut Self, nodes: &[Vec<Node>; 2]| -> Vec<(Node, Node)> {
                let pairs = nodes[0].iter().flat_map(|x| nodes[1].iter().map(move |y| (x, y)));
                pairs.filter(|(x, y)| s.joined.root(*x) == s.joined.root(*y)).map(|(x, y)| (x.clone(), y.clone())).collect()
            };
            let mut pairs = is_joined(self, &nodes);
            let terminals = [&a, &b].map(|n| self.ambiguous.contains_key(n));
            // Which point of a device it is does not matter where all of them are one net on the sheet.
            let is_one = !terminals.contains(&true) && nodes.iter().flatten().map(|n| self.joined.root(n)).collect::<HashSet<_>>().len() == 1;
            if terminals.contains(&true) || (!is_one && (points.contains(&a) || points.contains(&b))) {
                // Several functions have the name: only the drawing says which one it is.
                let of: BTreeSet<[&String; 2]> = pairs.iter().map(|(x, y)| [&function[x], &function[y]]).collect();
                let one = of.first().filter(|_| of.len() == 1).map(|f| f.map(String::clone));
                if terminals.contains(&true) {
                    let at = one.clone().map(|[x, y]| [terminals[0].then_some(x), terminals[1].then_some(y)]);
                    self.chosen.insert(i, at);
                }
                let Some(one) = one else {
                    self.not_placed(i, &nodes);
                    continue;
                };
                for (nodes, f) in nodes.iter_mut().zip(&one) {
                    nodes.retain(|n| function[n] == *f);
                }
                pairs.sort();
            }
            if a == b {
                // Several terminals of one name that are joined: from one to the next.
                let of: BTreeMap<&String, &Node> = nodes[0].iter().rev().map(|n| (&function[n], n)).collect();
                let of: Vec<&Node> = of.into_values().collect();
                let n = own.entry(a.clone()).or_insert(0);
                if let Some(two) = of.get(*n..*n + 2) {
                    (nodes[0], nodes[1]) = (vec![two[0].clone()], vec![two[1].clone()]);
                    pairs = is_joined(self, &nodes);
                }
                *n += 1;
            }
            // Where it is drawn; one that is on no sheet counts for the net.
            let first = pairs.first().cloned();
            let place = |nodes: &[Node], n: &Named| nodes.first().cloned().unwrap_or_else(|| (format!("?{}:{}", n.0, n.1), 0));
            let (from, to) = first.unwrap_or_else(|| (place(&nodes[0], &a), place(&nodes[1], &b)));
            let [color, cross_section, cable, core] = self.values(i);
            let id = format!("C{}", c.row);
            let mut out = Connection {
                a: from,
                b: to,
                color,
                cross_section,
                core_id: if cable.is_empty() { String::new() } else { id.clone() },
                cable,
                core,
                potential: c.potential.clone(),
                // Of one without a name the kind only, and only if the program has it.
                potential_kind: if c.potential.is_empty() { kind(&c.potential_kind).into() } else { String::new() },
                designation: c.wire_number.clone(),
                number: if self.numbered.contains(&i) { String::new() } else { c.wire_number.clone() },
                draw: true,
                drawn: (a != b && self.drawn.contains(&i)) || !pairs.is_empty(),
                id,
                ..Default::default()
            };
            if bridges.get(&i) == Some(&false) {
                out.source.insert("kind".into(), "jumper".into());
            }
            let treatment = c.ends.iter().map(|e| e.trim()).filter(|e| !e.is_empty()).collect::<Vec<_>>().join(" / ");
            for (name, value) in [("length", c.length.trim()), ("route", c.route.trim()), ("end_treatment", &treatment)] {
                if !value.is_empty() {
                    out.source.insert(name.into(), value.into());
                }
            }
            self.out.connections.push(out);
        }
        self.report.find_some(LossKind::Missing, "connection with an open end", m.connections_without_ends, "");
        self.same_nets(&function);
    }

    /// A connection whose end several points of one name may be: its data stay with the project.
    fn not_placed(&mut self, connection: usize, nodes: &[Vec<Node>; 2]) {
        let c = &self.m.connections[connection];
        let sheets: BTreeSet<String> = nodes.iter().flatten().filter_map(|n| Some(self.out.pages[self.point_at.get(n)?.0].full_name())).collect();
        let sheets = if sheets.is_empty() { String::new() } else { format!(" ({})", sheets.into_iter().collect::<Vec<_>>().join(", ")) };
        self.report.find(LossKind::Ambiguous, "connection to one of several connection points of one name: neither list nor drawing say which one", format!("{} – {}{sheets}", c.from, c.to));
        let [color, section, cable, core] = self.values(connection);
        let data = [("from", &c.from), ("to", &c.to), ("color", &color), ("cross_section", &section), ("cable", &cable), ("core", &core), ("potential", &c.potential), ("number", &c.wire_number)];
        let data: Map<String, Value> = data.into_iter().filter(|d| !d.1.is_empty()).map(|(k, v)| (k.to_string(), v.as_str().into())).collect();
        let all = self.out.raw.entry("eplan:connections_not_placed".into()).or_insert_with(|| json!({}));
        all[format!("C{}", c.row)] = data.into();
    }

    /// All points with one name are one, but those of several terminals of one name.
    fn same_nets(&mut self, function: &HashMap<Node, String>) {
        type Of = (Named, Option<String>);
        let mut nets: Union<Of> = Union::default();
        for (i, ends) in self.ends.iter().enumerate() {
            let Some([a, b]) = ends else { continue };
            let [f, g] = match self.chosen.get(&i) {
                Some(None) => continue,
                Some(Some(at)) => at.clone(),
                None => [None, None],
            };
            nets.join((a.clone(), f), (b.clone(), g));
        }
        let mut groups: BTreeMap<usize, Vec<Node>> = BTreeMap::new();
        for (name, nodes) in &self.places {
            for n in nodes {
                let of = self.ambiguous.contains_key(name).then(|| function[n].clone());
                groups.entry(nets.root((name.clone(), of))).or_default().push(n.clone());
            }
        }
        self.out.same_net = groups.into_values().filter(|g| g.len() > 1).collect();
    }

    /// A potential is that of its whole net; two in one say nothing.
    pub(super) fn potentials(&mut self) {
        let mut nets: Union<Node> = Union::default();
        self.out.connections.iter().for_each(|c| nets.join(&c.a, &c.b));
        for g in &self.out.same_net {
            g[1..].iter().for_each(|n| nets.join(&g[0], n));
        }
        let mut names: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
        for c in self.out.connections.iter().filter(|c| !c.potential.is_empty()) {
            names.entry(nets.root(&c.a)).or_default().insert(c.potential.clone());
        }
        for c in &mut self.out.connections {
            let of = names.get(&nets.root(&c.a)).filter(|n| n.len() == 1);
            c.potential = of.and_then(|n| n.first()).cloned().unwrap_or_default();
        }
        for several in names.values().filter(|n| n.len() > 1) {
            let mut several: Vec<_> = several.iter().map(String::as_str).collect();
            several.sort_by_cached_key(|n| natural(n));
            self.report.find(LossKind::Ambiguous, "net with several potentials, none taken over", several.join(", "));
        }
        let mut kinds: Vec<(&str, BTreeSet<&str>)> = Vec::new();
        for c in self.m.connections.iter().filter(|c| !c.potential.is_empty()) {
            let i = kinds.iter().position(|k| k.0 == c.potential).unwrap_or_else(|| {
                kinds.push((&c.potential, BTreeSet::new()));
                kinds.len() - 1
            });
            kinds[i].1.extend(Some(c.potential_kind.as_str()).filter(|k| !k.is_empty()));
        }
        for (name, kinds) in kinds {
            if kinds.len() > 1 {
                self.report.find(LossKind::Ambiguous, "kind of a potential that is not clear", format!("{name}: {}", kinds.iter().copied().collect::<Vec<_>>().join(", ")));
            }
            let one = kinds.first().filter(|_| kinds.len() == 1).map_or("", |k| kind(k));
            self.out.potentials.push(json!({ "name": name, "kind": if one.is_empty() { "Other" } else { one }, "voltage": "", "description": "" }));
        }
    }
}
