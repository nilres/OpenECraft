//! The connections of the project, jumpers and what is only drawn.

use super::cables::Choice;
use super::functions::is_terminal;
use openecraft_import::union::Union;
use openecraft_import::sort::natural;
use super::{r2, Import, TEXTS};
use crate::project::{Connection, End, EndKind, Props};
use openecraft_import::model::{self, LineEnd, LossKind, Node};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The longest way through objects without a function.
const WAY: usize = 50;

/// How two terminals of a strip are joined, by the definition of the connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Jumper {
    PlugIn,
    Wire,
}

fn jumper(c: &Connection) -> Option<Jumper> {
    match c.definition {
        (Some(4), Some(1), Some(5..=8)) => Some(Jumper::PlugIn),
        (Some(4), Some(1), Some(9)) => Some(Jumper::Wire),
        _ => None,
    }
}

/// A piece of a connection that ends at an object without a function.
struct Piece {
    id: u32,
    ends: [End; 2],
    conductor: Option<u32>,
}

/// An object at the end of a connection.
type Object = (EndKind, u32);

/// The end of a piece.
type PieceEnd = (u32, End);

fn object(e: End) -> Object {
    (e.kind, e.id)
}

fn pair(a: &Node, b: &Node) -> (Node, Node) {
    if a <= b { (a.clone(), b.clone()) } else { (b.clone(), a.clone()) }
}

impl Import<'_> {
    pub(super) fn connections(&mut self) {
        let project = self.project;
        // A terminal with the key it has in its strip, and whether others have its number.
        let mut same_number: HashMap<(&str, &str), usize> = HashMap::new();
        let mut terminals: HashMap<u32, (&str, &str)> = HashMap::new();
        for (id, f) in project.functions.iter().filter(|(_, f)| f.readable && !f.tag.is_empty() && is_terminal(f)) {
            let key = (f.tag.as_str(), f.terminal.name.as_str());
            *same_number.entry(key).or_default() += 1;
            terminals.insert(id, key);
        }
        let mut pieces = Vec::new();
        let mut by_name: BTreeMap<&str, Vec<(&str, &str, Jumper)>> = BTreeMap::new();
        let mut by_symbol: BTreeMap<&str, Vec<Vec<String>>> = BTreeMap::new();
        for (id, c) in project.connections.iter() {
            if !c.readable {
                self.out.unread_connections.push(format!("C{id}"));
                continue;
            }
            let [Some(a), Some(b)] = c.ends else {
                self.open_end(id, c);
                continue;
            };
            if [a, b].iter().any(|e| e.kind == EndKind::Unknown || e.pin < 0) {
                self.open_end(id, c);
                continue;
            }
            if c.page.is_none() && [a, b].iter().any(|e| e.kind == EndKind::Function && project.functions.get(e.id).is_none()) {
                self.find(LossKind::Missing, "connection to a function that is not in the project", texts(c));
                continue;
            }
            let (cable, core, core_id) = match self.conductor(id, c) {
                Choice::None => Default::default(),
                Choice::Conductor(a) => (None, self.cores.get(&a).cloned().unwrap_or_default(), Some(a)),
                Choice::Cable(tag) => (Some(tag), Default::default(), None),
            };
            let (Some(from), Some(to)) = (self.node(a), self.node(b)) else {
                // The program has the whole connection of two functions as another one.
                pieces.push(Piece { id, ends: [a, b], conductor: core_id });
                continue;
            };
            let or = |own: &str, other: &str| if own.trim().is_empty() { other.to_string() } else { own.trim().to_string() };
            let mut out = model::Connection {
                id: format!("C{id}"),
                a: from,
                b: to,
                page: self.sheet_name(c.page),
                color: or(&c.color, &core.color),
                cross_section: or(&c.section, &core.section),
                potential: c.potential.trim().to_string(),
                designation: c.number.trim().to_string(),
                number: c.number.trim().to_string(),
                draw: true,
                ..Default::default()
            };
            if let Some(tag) = cable {
                out.cable = tag;
            } else if let Some(a) = core_id.filter(|_| !core.cable.is_empty()) {
                (out.cable, out.core, out.core_id) = (core.cable, core.name, a.to_string());
            }
            if !out.number.is_empty() {
                // The number is a text of the sheet already.
                out.source.insert("hide_labels".into(), true.into());
            }
            let ends = [a, b].map(|e| (e.kind == EndKind::Function).then(|| terminals.get(&e.id)).flatten());
            if let ([Some(x), Some(y)], Some(kind)) = (ends, jumper(c).filter(|_| a.id != b.id)) {
                if x.0 == y.0 {
                    if kind == Jumper::PlugIn {
                        out.source.insert("kind".into(), "jumper".into());
                    }
                    if x.1 != y.1 && same_number[x] == 1 && same_number[y] == 1 {
                        by_name.entry(x.0).or_default().push((x.1, y.1, kind));
                    } else {
                        // The number does not say which one: the symbols do.
                        let link = vec![out.a.0.clone(), out.b.0.clone()];
                        let links = by_symbol.entry(x.0).or_default();
                        if !links.iter().any(|l| *l == link || l.iter().eq(link.iter().rev())) {
                            links.push(link);
                        }
                    }
                }
            }
            self.out.connections.push(out);
        }
        for (tag, links) in by_symbol {
            self.out.strips.entry(tag.to_string()).or_default().jumper_symbols = links;
        }
        for (tag, pairs) in by_name {
            self.jumpers(tag, &pairs);
        }
        self.pieces = pieces.iter().map(|p| (p.id, p.ends, p.conductor)).collect();
        let unread = self.out.unread_connections.len();
        self.find_some(LossKind::Missing, "connection that is not readable", unread, "");
    }

    fn open_end(&mut self, id: u32, c: &Connection) {
        self.find(LossKind::Missing, "connection with an open end", format!("C{id} {}", texts(c)));
    }

    /// Terminals that are joined, one group for all that hang together.
    fn jumpers(&mut self, tag: &str, pairs: &[(&str, &str, Jumper)]) {
        let mut joined: Union<&str> = Union::default();
        pairs.iter().for_each(|(a, b, _)| joined.join(*a, *b));
        let mut groups: Vec<(usize, BTreeSet<&str>, BTreeSet<Jumper>)> = Vec::new();
        for (a, b, kind) in pairs {
            let root = joined.root(*a);
            let i = groups.iter().position(|g| g.0 == root).unwrap_or_else(|| {
                groups.push((root, BTreeSet::new(), BTreeSet::new()));
                groups.len() - 1
            });
            groups[i].1.extend([a, b]);
            groups[i].2.insert(*kind);
        }
        for (i, (_, names, kinds)) in groups.into_iter().enumerate() {
            let mut names: Vec<String> = names.into_iter().map(String::from).collect();
            names.sort_by_cached_key(|n| natural(n));
            if kinds.len() > 1 {
                self.find(LossKind::Ambiguous, "terminals joined by a jumper and by a wire", format!("{tag}: {}", names.join(", ")));
            }
            let strip = self.out.strips.entry(tag.to_string()).or_default();
            strip.jumpers.push(names);
            if kinds.into_iter().eq([Jumper::Wire]) {
                strip.jumper_kinds.insert(i, "Wire".into());
            }
        }
    }

    /// Connections in pieces with objects between them that have no function: corners and bundles. A corner goes on
    /// to one other end only; in a bundle the conductor says where a connection goes on.
    pub(super) fn chains(&mut self) {
        let pieces: Vec<Piece> = std::mem::take(&mut self.pieces).into_iter().map(|(id, ends, conductor)| Piece { id, ends, conductor }).collect();
        let is_object = |e: End| matches!(e.kind, EndKind::Other(_));
        let mut at: HashMap<Object, Vec<(u32, End)>> = HashMap::new();
        let mut bundles: Union<Object> = Union::default();
        for p in &pieces {
            for [e, other] in [p.ends, [p.ends[1], p.ends[0]]] {
                if is_object(e) {
                    at.entry(object(e)).or_default().push((p.id, other));
                }
            }
            if p.ends.iter().all(|&e| is_object(e)) {
                bundles.join(object(p.ends[0]), object(p.ends[1]));
            }
        }
        let mut known: HashSet<(Node, Node)> = self.out.connections.iter().map(|c| pair(&c.a, &c.b)).collect();
        let mut done: HashSet<(u32, End)> = HashSet::new();
        // The ends at functions of each bundle by their conductor.
        let several: HashSet<Object> = at.iter().filter(|(_, l)| l.len() > 2).map(|(o, _)| *o).collect();
        let several: HashSet<usize> = several.iter().map(|o| bundles.root(o)).collect();
        let mut ends: BTreeMap<(usize, Option<u32>), Vec<PieceEnd>> = BTreeMap::new();
        for p in &pieces {
            for [e, other] in [p.ends, [p.ends[1], p.ends[0]]] {
                if e.kind == EndKind::Function && is_object(other) {
                    let root = bundles.root(object(other));
                    if several.contains(&root) {
                        ends.entry((root, p.conductor)).or_default().push((p.id, e));
                    }
                }
            }
        }
        for ((_, conductor), ends) in ends {
            done.extend(&ends);
            if let ([(id, a), (_, b)], true) = (&ends[..], conductor.is_some()) {
                self.chain(format!("C{id}-bundle"), *a, *b, false, &mut known);
                continue;
            }
            for (_, e) in ends {
                let place = self.end_place(e);
                self.find(LossKind::Missing, "end of a connection at a bundle whose conductor does not say where it goes on", place);
            }
        }
        for p in &pieces {
            for [e, other] in [p.ends, [p.ends[1], p.ends[0]]] {
                if e.kind != EndKind::Function || !is_object(other) {
                    continue;
                }
                let (mut from, mut here, mut target) = (p.id, other, None);
                for _ in 0..WAY {
                    let [x, y] = at.get(&object(here)).map_or(&[][..], |l| &l[..]) else { break };
                    let next = if x.0 == from { *y } else { *x };
                    (from, here) = next;
                    if !is_object(here) {
                        target = Some(here).filter(|t| t.kind == EndKind::Function);
                        break;
                    }
                }
                if let Some(target) = target {
                    done.insert((p.id, e));
                    self.chain(format!("C{}-chain", p.id), e, target, true, &mut known);
                } else if !done.contains(&(p.id, e)) {
                    let place = self.end_place(e);
                    self.find(LossKind::Missing, "end of a connection that leads to no other function", place);
                }
            }
        }
        for p in pieces {
            let page = self.project.connections.get(p.id).and_then(|c| c.page);
            let ends = p.ends.map(|e| if is_object(e) { self.object_place(e, page).map(LineEnd::At) } else { self.node(e).map(LineEnd::Node) });
            if let ([Some(a), Some(b)], sheet) = (ends, self.sheet_name(page)) {
                if !sheet.is_empty() {
                    self.out.drawn_lines.push((sheet, a, b));
                }
            }
        }
    }

    fn chain(&mut self, id: String, a: End, b: End, draw: bool, known: &mut HashSet<(Node, Node)>) {
        let (Some(a), Some(b)) = (self.node(a), self.node(b)) else { return };
        if a != b && known.insert(pair(&a, &b)) {
            self.out.connections.push(model::Connection { id, a, b, draw, ..Default::default() });
        }
    }

    fn end_place(&self, e: End) -> String {
        let Some(f) = self.project.functions.get(e.id) else { return String::new() };
        let pin = f.pins.get(e.pin as usize).filter(|n| !n.is_empty()).map(|n| format!(":{n}")).unwrap_or_default();
        format!("{}{pin} ({})", f.tag, self.sheet_name(f.page))
    }

    /// The place of a connection point of an object without a function, if it is on this page.
    fn object_place(&self, e: End, page: Option<u32>) -> Option<model::Point> {
        let p = self.graphics.instances.get(e.id)?.props.as_deref()?;
        let on = crate::graphics::reference(p, 0xEBF2).filter(|r| r.0 == 4 && Some(r.1) == page)?.1;
        let at = crate::graphics::place(p)?;
        let pins = self.libraries.variant(crate::project::symbol(p)).map(|v| self.libraries.pins(v)).unwrap_or_default();
        let to = pins.get((e.pin as usize).min(pins.len().saturating_sub(1))).map_or((0.0, 0.0), |p| p.pos);
        let scale = self.project.pages.get(on)?.scale;
        let (x, y) = self.on_sheet(((at.0 + to.0) / scale, (at.1 + to.1) / scale), page);
        Some((r2(x), r2(y)))
    }
}

/// Both ends as the program names them.
fn texts(c: &Connection) -> String {
    c.texts.each_ref().map(|t| t.as_deref().unwrap_or("?")).join(" – ")
}

/// The text of a user property of a connection or point with the index 0.
pub(super) fn stated(p: &[crate::eod::Prop], id: u16) -> &str {
    p.entries(TEXTS).into_iter().find(|e| e.0 == id && e.1 == 0 && !e.2.trim().is_empty()).map_or("", |e| e.2.trim())
}
