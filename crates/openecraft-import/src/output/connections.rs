//! The connections the source does not draw.

use crate::union::Union;
use super::pages::{dress, truth};
use super::path::{overlap, Owner, Taken};
use super::{key, place, At, Single, Writer, INTERRUPTION};
use crate::model::{Connection, Node};
use openecraft_core::model::{SymbolInst, Wire};
use std::collections::{HashMap, HashSet};

/// What joins connection points in the project as it is written.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Joint {
    Pin(Node),
    At(usize, At),
    /// Interruptions of one scope and name.
    Name(String, String),
}

const SCOPE: &str = "function.connection_scope";

fn scope(s: &SymbolInst) -> String {
    s.values.get(SCOPE).cloned().unwrap_or_default()
}

fn has_data(c: &Connection) -> bool {
    [&c.color, &c.cross_section, &c.cable, &c.core, &c.wire_type, &c.number, &c.potential].iter().any(|v| !v.trim().is_empty())
}

/// A connection without a way, its ends with their page and place, and its net.
type Open<'a> = (&'a Connection, (usize, At), (usize, At), usize);

impl<'a> Writer<'a> {
    pub(super) fn write_connections(&mut self) {
        let src = self.src;
        let mut taken: Vec<Taken> = self.pages.iter().map(|_| Taken::default()).collect();
        let mut pins: Vec<HashSet<At>> = vec![HashSet::new(); self.pages.len()];
        for node in &self.pins {
            let (page, q) = self.pin_at[node];
            let net = self.nets.root(node.clone());
            taken[page].places.entry(q).or_default().insert(Owner::Net(net));
            pins[page].insert(q);
        }
        for (page, taken) in self.pages.iter().zip(&mut taken) {
            taken.lines.extend(page.wires.iter().map(|w| (key(w.a), key(w.b), Owner::Wire(w.id))));
        }
        let mut open = Vec::new();
        for c in &src.connections {
            let rest: serde_json::Map<_, _> = c.source.iter().filter(|(_, v)| !super::pages::text(v).is_empty()).map(|(k, v)| (k.clone(), v.clone())).collect();
            if !rest.is_empty() {
                self.keep("connections", &c.id, rest.into());
            }
            if c.drawn {
                self.count("connection drawn by the source");
                continue;
            }
            let net = self.nets.root(c.a.clone());
            let (a, b) = (self.pin_at.get(&c.a).copied(), self.pin_at.get(&c.b).copied());
            if !c.draw {
                self.lose(c, "not drawn by the source");
                if a != b {
                    for (page, q) in [a, b].into_iter().flatten() {
                        self.interrupt(page, q, net, "");
                    }
                }
                continue;
            }
            let (a, b) = match (a, b) {
                (Some(a), Some(b)) => (a, b),
                (None, None) => {
                    self.count("connection without a placed end");
                    self.lose(c, "neither end placed");
                    continue;
                }
                (Some((page, q)), None) | (None, Some((page, q))) => {
                    let (symbol, held) = self.interrupt_with_data(page, q, c, net, &mut taken[page], "");
                    if !held {
                        self.lose(c, "one end not placed");
                    }
                    let other = if a.is_some() { &c.b.0 } else { &c.a.0 };
                    self.singles.push(Single { page, symbol, net, other: other.clone() });
                    self.count("connection with one placed end");
                    continue;
                }
            };
            if a == b {
                self.count("connection of one place");
                self.lose(c, "both ends at one place");
                continue;
            }
            if a.0 == b.0 {
                if let Some(way) = self.way(a.1, b.1, Owner::Net(net), &taken[a.0], &pins[a.0]) {
                    self.wire(a.0, &way, c, net, &mut taken[a.0]);
                    self.count("connection drawn");
                    continue;
                }
            }
            if self.is_interruption(&c.a.0) && self.is_interruption(&c.b.0) {
                self.lose(c, "between two interruptions");
                let label = |n: &Node| &self.placed[n.0.as_str()].placement.label;
                if label(&c.a).is_empty() || label(&c.a) != label(&c.b) {
                    self.count("interruptions of two names not joined");
                }
                continue;
            }
            open.push((c, a, b, net));
        }
        self.pair(open, &mut taken);
    }

    /// The way of a connection. With junctions of their own on the sheets, wires are joined where their ends meet: no
    /// corner may be at a connection point or a wire end of the net, and no part along one of its wires, or the
    /// connection would lead there. Only where there is no such way, one that does.
    fn way(&mut self, a: At, b: At, net: Owner, taken: &Taken, pins: &HashSet<At>) -> Option<Vec<At>> {
        let way = taken.way(a, b, net, None)?;
        let own: Vec<(At, At)> = taken.lines.iter().filter(|l| l.2 == net).map(|l| (l.0, l.1)).collect();
        let mut avoid = pins.clone();
        avoid.extend(own.iter().flat_map(|l| [l.0, l.1]));
        avoid.remove(&a);
        avoid.remove(&b);
        let corner = way[1..way.len() - 1].iter().any(|q| avoid.contains(q));
        if !corner && !way.windows(2).any(|p| own.iter().any(|l| overlap(p[0], p[1], l.0, l.1))) {
            return Some(way);
        }
        let other = taken.way(a, b, net, Some(&avoid));
        self.count(if other.is_some() { "way past its own net" } else { "way over its own net" });
        other.or(Some(way))
    }

    fn lose(&mut self, c: &'a Connection, why: &'static str) {
        if has_data(c) {
            self.without_wire.push((why, c));
        }
    }

    fn wire(&mut self, page: usize, way: &[At], c: &Connection, net: usize, taken: &mut Taken) {
        let first = self.pages[page].wires.len();
        for q in way.windows(2) {
            let mut w = Wire { id: self.id(), a: place(q[0]), b: place(q[1]), wire_type: c.wire_type.clone(), ..Default::default() };
            dress(&mut w, &c.color, &c.cross_section, &c.cable, &c.core);
            w.hide_labels = c.source.get("hide_labels").is_some_and(truth);
            self.wire_source.insert(w.id, c.id.clone());
            self.pages[page].wires.push(w);
            taken.lines.push((q[0], q[1], Owner::Net(net)));
        }
        self.number(page, Some(first), &c.number);
        for &q in way {
            taken.places.entry(q).or_default().insert(Owner::Net(net));
        }
    }

    /// An interruption with the name of the net; the number of its symbol.
    fn interrupt(&mut self, page: usize, q: At, net: usize, scope: &str) -> usize {
        self.uses_interruption = true;
        let label = self.net_name(net);
        let mut s = SymbolInst { id: self.id(), sym: crate::symbols::key(INTERRUPTION), pos: place(q), label, ..Default::default() };
        if !scope.is_empty() {
            s.values.insert(SCOPE.into(), scope.into());
        }
        self.pages[page].symbols.push(s);
        self.count("interruption added");
        self.pages[page].symbols.len() - 1
    }

    /// An interruption at `q`, at the end of a short wire where the connection has data only a wire can hold; whether
    /// there was room for that.
    fn interrupt_with_data(&mut self, page: usize, q: At, c: &Connection, net: usize, taken: &mut Taken, scope: &str) -> (usize, bool) {
        if has_data(c) {
            for length in [400, 300, 200, 100] {
                for (dx, dy) in [(0, 1), (0, -1), (1, 0), (-1, 0)] {
                    let end = (q.0 + dx * length, q.1 + dy * length);
                    let line = taken.lines.iter().any(|&(a, b, _)| overlap(q, end, a, b) || end == a || end == b);
                    if line || taken.places.keys().any(|&p| p == end || super::path::inside(p, q, end)) {
                        continue;
                    }
                    self.wire(page, &[q, end], c, net, taken);
                    return (self.interrupt(page, end, net, scope), true);
                }
            }
        }
        (self.interrupt(page, q, net, scope), false)
    }

    /// Connections between sheets or without a way. Where what is drawn joins their ends already they get nothing of
    /// their own; else two interruptions that join each other only.
    fn pair(&mut self, open: Vec<Open<'a>>, taken: &mut [Taken]) {
        if open.is_empty() {
            return;
        }
        let mut joints = Union::default();
        for (a, b) in self.drawn_joints() {
            joints.join(a, b);
        }
        for (c, a, b, net) in open {
            if joints.root(Joint::Pin(c.a.clone())) == joints.root(Joint::Pin(c.b.clone())) {
                self.count("connection drawn over other wires");
                self.lose(c, "way drawn already");
                continue;
            }
            self.count(if a.0 == b.0 { "connection without a free way" } else { "connection between pages" });
            let scope = format!("import:{}", c.id);
            let mut held = false;
            for (page, q) in [a, b] {
                held |= self.interrupt_with_data(page, q, c, net, &mut taken[page], &scope).1;
            }
            if !held {
                self.lose(c, "no room for a wire");
            }
        }
    }

    /// What the written sheets join: wires at their ends, connection points at their place, interruptions of the
    /// source of one name, bridges of symbols.
    fn drawn_joints(&self) -> Vec<(Joint, Joint)> {
        let mut out = Vec::new();
        for (page, written) in self.pages.iter().enumerate() {
            out.extend(written.wires.iter().map(|w| (Joint::At(page, key(w.a)), Joint::At(page, key(w.b)))));
        }
        for node in &self.pins {
            let (page, q) = self.pin_at[node];
            out.push((Joint::Pin(node.clone()), Joint::At(page, q)));
            if node.1 == 0 && self.is_interruption(&node.0) {
                let (page, symbol) = self.symbol_of[node.0.as_str()];
                let s = &self.pages[page].symbols[symbol];
                if !s.label.is_empty() {
                    out.push((Joint::Pin(node.clone()), Joint::Name(scope(s), s.label.clone())));
                }
            }
        }
        for id in &self.order {
            for &(i, j) in self.definition(id).map_or(&[][..], |d| &d.bridges) {
                out.push((Joint::Pin((id.to_string(), i)), Joint::Pin((id.to_string(), j))));
            }
        }
        out
    }

    /// The interruptions of connections with one placed end all have the name of their net and would join points the
    /// source does not join by a wire. They get the scope of the end without a place, where the net stays as whole as it
    /// was without.
    pub(super) fn scope_singles(&mut self) {
        if self.singles.is_empty() {
            return;
        }
        let single: HashMap<(usize, usize), usize> = self.singles.iter().enumerate().map(|(i, s)| ((s.page, s.symbol), i)).collect();
        let drawn = self.drawn_joints();
        let parts = |scoped: bool| {
            let mut joints = Union::default();
            for (a, b) in &drawn {
                joints.join(a.clone(), b.clone());
            }
            for (page, written) in self.pages.iter().enumerate() {
                for (i, s) in written.symbols.iter().enumerate().filter(|(_, s)| s.sym == crate::symbols::key(INTERRUPTION)) {
                    let scope = match single.get(&(page, i)) {
                        Some(&n) if scoped => format!("import:ende:{}", self.singles[n].other),
                        _ => scope(s),
                    };
                    joints.join(Joint::At(page, key(s.pos)), Joint::Name(scope, s.label.clone()));
                }
            }
            joints
        };
        let (mut before, mut after) = (parts(false), parts(true));
        let mut pieces: HashMap<usize, (HashSet<usize>, HashSet<usize>)> = HashMap::new();
        for node in &self.pins {
            let (a, b) = pieces.entry(self.nets.root(node.clone())).or_default();
            a.insert(before.root(Joint::Pin(node.clone())));
            b.insert(after.root(Joint::Pin(node.clone())));
        }
        for s in std::mem::take(&mut self.singles) {
            if pieces.get(&s.net).is_none_or(|(a, b)| a.len() == b.len()) {
                self.pages[s.page].symbols[s.symbol].values.insert(SCOPE.into(), format!("import:ende:{}", s.other));
            } else {
                self.count("interruption without a scope");
            }
        }
    }
}
