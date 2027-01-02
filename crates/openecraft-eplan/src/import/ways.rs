//! The connections on the way the sheet shows them, over its corners and T-pieces.
//!
//! The program of the source draws no wires: they follow from where the symbols are. A connection whose way is not
//! certain, or would touch that of another net, is left to the writer, which looks for a free one.

#[cfg(test)]
mod tests;

use openecraft_import::union::Union;
use super::{r2, Import};
use crate::autoconnect::Found;
use openecraft_import::model::{Connection, Node, Point, Wire};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// How far the end of a way may be from its connection point.
const NEAR: f64 = 0.03;

/// A place in hundredths of a millimetre.
type Key = (i64, i64);
/// A straight piece of a way, the smaller end first.
type Piece = (Key, Key);
/// The index of a sheet and a way on it.
type OnSheet = (usize, Vec<Key>);

fn key(p: Point) -> Key {
    ((p.0 * 100.0).round() as i64, (p.1 * 100.0).round() as i64)
}

fn point(k: Key) -> Point {
    (k.0 as f64 / 100.0, k.1 as f64 / 100.0)
}

fn pieces(way: &[Key]) -> impl Iterator<Item = Piece> + '_ {
    way.windows(2).map(|p| (p[0].min(p[1]), p[0].max(p[1])))
}

/// `q` is on the upright or level piece, its ends included.
fn on(q: Key, (a, b): Piece) -> bool {
    (a.0..=b.0).contains(&q.0) && (a.1.min(b.1)..=a.1.max(b.1)).contains(&q.1)
}

/// A connection that may be drawn: its index and its way on the sheet.
struct Drawn {
    connection: usize,
    net: usize,
    way: Vec<Key>,
}

/// Removes the ways that touch a connection point or a way of another net otherwise than by crossing it.
fn without_contact(mut ways: Vec<Drawn>, pins: &HashMap<Key, BTreeSet<usize>>) -> Vec<Drawn> {
    loop {
        let mut places: HashMap<Key, BTreeSet<usize>> = pins.clone();
        for d in &ways {
            d.way.iter().for_each(|&q| {
                places.entry(q).or_default().insert(d.net);
            });
        }
        let touched = |d: &Drawn| pieces(&d.way).any(|p| places.iter().any(|(&q, nets)| on(q, p) && nets.iter().any(|&n| n != d.net)));
        let before = ways.len();
        let bad: Vec<bool> = ways.iter().map(touched).collect();
        let mut bad = bad.into_iter();
        ways.retain(|_| !bad.next().unwrap_or_default());
        if ways.len() == before {
            return ways;
        }
    }
}

/// The value all of these have.
fn common<'a>(of: &[&'a Connection], value: impl Fn(&'a Connection) -> &'a str) -> String {
    let first = of.first().map(|c| value(c)).unwrap_or_default();
    if of.iter().all(|c| value(c) == first) { first.to_string() } else { String::new() }
}

/// The wires of the ways, each piece once, and the places where three or more meet beside a connection point.
fn wires(ways: &[Drawn], connections: &[Connection], pins: &HashSet<Key>) -> (Vec<Wire>, Vec<Point>) {
    let mut of: BTreeMap<Piece, Vec<&Connection>> = BTreeMap::new();
    let mut order: Vec<Piece> = Vec::new();
    let mut arms: BTreeMap<Key, BTreeSet<Key>> = BTreeMap::new();
    for d in ways {
        for p in pieces(&d.way) {
            let entry = of.entry(p).or_default();
            if entry.is_empty() {
                order.push(p);
            }
            entry.push(&connections[d.connection]);
            arms.entry(p.0).or_default().insert(p.1);
            arms.entry(p.1).or_default().insert(p.0);
        }
    }
    let mut numbered: HashSet<&str> = HashSet::new();
    let wires = order.iter().map(|p| {
        let all = &of[p];
        // What only one connection has is on a piece that is its own.
        let own = if let [c] = all[..] { Some(c) } else { None };
        let number = own.filter(|c| !c.number.is_empty() && numbered.insert(&c.id)).map(|c| c.number.clone()).unwrap_or_default();
        Wire {
            id: format!("{}:{}:{}", all[0].id, p.0 .0, p.0 .1),
            points: vec![point(p.0), point(p.1)],
            color: common(all, |c| &c.color),
            cross_section: common(all, |c| &c.cross_section),
            cable: common(all, |c| &c.cable),
            core: common(all, |c| &c.core),
            connection: own.map(|c| c.id.clone()).unwrap_or_default(),
            wire_type: common(all, |c| &c.wire_type),
            number,
            source: own.map(|c| c.source.clone()).unwrap_or_default(),
            ..Default::default()
        }
    }).collect();
    let junctions = arms.iter().filter(|(q, to)| to.len() > 2 && !pins.contains(q)).map(|(&q, _)| point(q)).collect();
    (wires, junctions)
}

impl Import<'_> {
    pub(super) fn ways(&mut self, found: &Found) {
        let mut way_of: HashMap<(Node, Node), Option<OnSheet>> = HashMap::new();
        for (c, way) in found.connections.iter().zip(&found.ways) {
            let (Some(page), [Some(a), Some(b)]) = (c.page, c.ends) else { continue };
            let (Some(a), Some(b)) = (self.node(a), self.node(b)) else { continue };
            let (Some(&sheet), Some(scale)) = (self.sheets.get(&page), self.project.pages.get(page).map(|p| p.scale)) else { continue };
            let mut way: Vec<Key> = way.iter().map(|p| key(self.on_sheet((p.0 / scale, p.1 / scale), Some(page)))).collect();
            way.dedup();
            // Two ways between the same points: which one it is, nothing says.
            way_of.entry((a, b)).and_modify(|w| *w = None).or_insert(Some((sheet, way)));
        }
        let mut nets: Union<Node> = Union::default();
        self.out.connections.iter().for_each(|c| nets.join(&c.a, &c.b));
        self.out.same_net.iter().for_each(|g| g.iter().skip(1).for_each(|n| nets.join(&g[0], n)));
        let mut numbers: HashMap<usize, usize> = HashMap::new();
        let mut net = |n: &Node| {
            let (root, next) = (nets.root(n), numbers.len());
            *numbers.entry(root).or_insert(next)
        };
        let mut pins: Vec<HashMap<Key, BTreeSet<usize>>> = Vec::new();
        let mut at: HashMap<Node, (usize, Key)> = HashMap::new();
        for (sheet, page) in self.out.pages.iter().enumerate() {
            let mut here: HashMap<Key, BTreeSet<usize>> = HashMap::new();
            for q in &page.placements {
                for (i, pin) in self.out.definitions.get(&q.definition).iter().flat_map(|d| d.pins.iter().enumerate()) {
                    let (node, place) = ((q.id.clone(), i), key((r2(q.at.0 + pin.at.0), r2(q.at.1 + pin.at.1))));
                    here.entry(place).or_default().insert(net(&node));
                    at.entry(node).or_insert((sheet, place));
                }
            }
            pins.push(here);
        }
        let mut ways: BTreeMap<usize, Vec<Drawn>> = BTreeMap::new();
        for (connection, c) in self.out.connections.iter().enumerate().filter(|(_, c)| c.draw && !c.drawn && c.a != c.b) {
            let (forth, back) = ((c.a.clone(), c.b.clone()), (c.b.clone(), c.a.clone()));
            let (Some(Some((sheet, way))), turned) = (match way_of.get(&forth) {
                Some(w) => (Some(w), false),
                None => (way_of.get(&back), true),
            }) else { continue };
            let mut way = way.clone();
            if turned {
                way.reverse();
            }
            let (Some(from), Some(to)) = (at.get(&c.a), at.get(&c.b)) else { continue };
            let near = |p: Option<&Key>, q: Key| p.is_some_and(|p| (p.0 - q.0).abs().max((p.1 - q.1).abs()) as f64 <= NEAR * 100.0);
            if from.0 != *sheet || to.0 != *sheet || !near(way.first(), from.1) || !near(way.last(), to.1) || way.len() < 2 {
                continue;
            }
            let last = way.len() - 1;
            (way[0], way[last]) = (from.1, to.1);
            if way.windows(2).any(|p| p[0].0 != p[1].0 && p[0].1 != p[1].1) {
                continue;
            }
            ways.entry(*sheet).or_default().push(Drawn { connection, net: net(&c.a), way });
        }
        for (sheet, ways) in ways {
            let ways = without_contact(ways, &pins[sheet]);
            let places: HashSet<Key> = pins[sheet].keys().copied().collect();
            let (wires, junctions) = wires(&ways, &self.out.connections, &places);
            self.out.pages[sheet].wires.extend(wires);
            self.out.pages[sheet].junctions.extend(junctions);
            for d in ways {
                self.out.connections[d.connection].drawn = true;
            }
        }
        self.out.tees_from_connections = true;
    }
}
