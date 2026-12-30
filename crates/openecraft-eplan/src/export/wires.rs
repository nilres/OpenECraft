//! The wires as drawn, and which connection of the source each piece is.

use super::page::{ends, on, on_sheet, Placed};
use super::{key, Broken, Export, Key, Named};
use openecraft_import::union::Union;
use crate::svg::{Line, Point};
use openecraft_import::model::Wire;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap, HashSet};

/// The wires of a sheet from point to point.
#[derive(Default)]
pub(super) struct Ways {
    /// The points next to each one, with their distance; none between the sides of a terminal.
    next: BTreeMap<Key, BTreeMap<Key, u64>>,
    /// The wire between two points, by its index on the sheet, and the connection each one is.
    pieces: HashMap<(Key, Key), usize>,
    of: Vec<Option<usize>>,
}

fn pair(a: Key, b: Key) -> (Key, Key) {
    (a.min(b), a.max(b))
}

impl Ways {
    /// The shortest way.
    fn way(&self, from: Key, to: Key) -> Option<Vec<Key>> {
        if from == to || !self.next.contains_key(&from) || !self.next.contains_key(&to) {
            return None;
        }
        let mut distance: HashMap<Key, u64> = [(from, 0)].into();
        let mut before: HashMap<Key, Key> = HashMap::new();
        let mut open = BinaryHeap::from([Reverse((0, from))]);
        while let Some(Reverse((d, k))) = open.pop() {
            if k == to {
                break;
            }
            if d > distance[&k] {
                continue;
            }
            for (&n, length) in &self.next[&k] {
                if distance.get(&n).is_none_or(|&known| d + length < known) {
                    distance.insert(n, d + length);
                    before.insert(n, k);
                    open.push(Reverse((d + length, n)));
                }
            }
        }
        let mut way = vec![to];
        while way[way.len() - 1] != from {
            way.push(*before.get(&way[way.len() - 1])?);
        }
        way.reverse();
        Some(way)
    }
}

/// A way on a sheet.
type OnSheet = (usize, Vec<Key>);

/// The places on a sheet that have the name of a connection point.
type Places<'a> = HashMap<&'a Named, Vec<(Key, String)>>;

impl Export<'_> {
    /// Color, cross-section, cable and core of a connection, as far as it states them itself.
    pub(super) fn values(&self, connection: usize) -> [String; 4] {
        let c = &self.m.connections[connection];
        let in_cable = !c.cable.is_empty();
        // The color of a core that is a number is its name.
        let color = if in_cable && c.colour.bytes().all(|b| b.is_ascii_digit()) { "" } else { &c.colour };
        let core = match () {
            _ if !in_cable || c.core_open => "",
            _ if c.core.is_empty() => &c.colour,
            _ => &c.core,
        };
        [color.into(), c.section.clone(), c.cable.clone(), core_name(core)]
    }

    pub(super) fn wires(&mut self, page: usize, height: f64, lines: &[&Line], placed: &[Placed], nets: &mut Union<Key>) {
        let mut ways = Ways::default();
        let mut wires: Vec<Wire> = Vec::new();
        let mut at: HashMap<Key, Point> = HashMap::new();
        let all: Vec<Point> = lines.iter().flat_map(|l| ends(l)).collect();
        for s in lines.iter().flat_map(|l| l.points.windows(2)) {
            let mut points: Vec<Point> = [s[0], s[1]].into_iter().chain(all.iter().copied().filter(|&p| on(p, s[0], s[1]))).collect();
            points.sort_by(|p, q| (p[0] - s[0][0]).hypot(p[1] - s[0][1]).total_cmp(&(q[0] - s[0][0]).hypot(q[1] - s[0][1])));
            for q in points.windows(2) {
                let (a, b) = (key(q[0]), key(q[1]));
                if a == b || ways.pieces.contains_key(&pair(a, b)) {
                    continue;
                }
                at.entry(a).or_insert(q[0]);
                at.entry(b).or_insert(q[1]);
                ways.pieces.insert(pair(a, b), wires.len());
                wires.push(Wire { id: format!("{page}:W{}", wires.len()), points: vec![on_sheet(q[0], height), on_sheet(q[1], height)], ..Default::default() });
                let length = (((q[0][0] - q[1][0]).hypot(q[0][1] - q[1][1]) * 1e4) as u64).max(1);
                ways.next.entry(a).or_default().insert(b, length);
                ways.next.entry(b).or_default().insert(a, length);
            }
        }
        ways.of = vec![None; wires.len()];
        // Three or four wires that meet beside a connection point; which way they lead the connections say.
        let pins: HashSet<Key> = placed.iter().map(|p| key(p.at)).collect();
        let junctions = ways.next.iter().filter(|(k, next)| matches!(next.len(), 3 | 4) && !pins.contains(k)).map(|(k, _)| on_sheet(at[k], height)).collect();
        (self.out.pages[page].junctions, self.out.pages[page].wires) = (junctions, wires);
        // A connection may lead through a terminal.
        for &(a, b) in self.bridges.get(&page).into_iter().flatten() {
            if a != b && ways.next.contains_key(&a) && ways.next.contains_key(&b) {
                ways.next.entry(a).or_default().insert(b, 0);
                ways.next.entry(b).or_default().insert(a, 0);
            }
        }
        let mut hang: Union<Key> = Union::default();
        for (a, next) in &ways.next {
            next.keys().for_each(|b| hang.join(a, b));
        }
        let mut joined = |a: Key, b: Key| a != b && (nets.root(&a) == nets.root(&b) || (hang.knows(&a) && hang.knows(&b) && hang.root(&a) == hang.root(&b)));
        let mut places: Places = HashMap::new();
        for p in placed {
            if let Some(name) = &p.name {
                places.entry(name).or_default().push((key(p.at), self.shown(&p.node)));
            }
        }
        self.ways.push(ways);
        debug_assert_eq!(self.ways.len(), page + 1);
        for (i, ends) in self.ends.clone().iter().enumerate() {
            let Some([a, b]) = ends else { continue };
            let (Some(from), Some(to)) = (places.get(a), places.get(b)) else { continue };
            let pairs: Vec<_> = from.iter().flat_map(|x| to.iter().map(move |y| (x, y))).filter(|(x, y)| joined(x.0, y.0) && (a != b || x.1 != y.1)).collect();
            let functions: BTreeSet<_> = pairs.iter().map(|(x, y)| (&x.1, &y.1)).collect();
            if functions.len() > 1 && [a, b].iter().any(|n| self.ambiguous.contains_key(*n)) {
                continue;
            }
            let Some(way) = pairs.first().and_then(|(x, y)| self.ways[page].way(x.0, y.0)) else { continue };
            self.is_drawn(i, &[(page, way)]);
        }
    }

    /// The pieces of the ways that are no other connection yet are this one.
    fn is_drawn(&mut self, connection: usize, ways: &[OnSheet]) {
        self.drawn.insert(connection);
        let [color, cross_section, cable, core] = self.values(connection);
        let c = &self.m.connections[connection];
        for (page, way) in ways {
            for s in way.windows(2) {
                let Some(&piece) = self.ways[*page].pieces.get(&pair(s[0], s[1])) else { continue };
                if self.ways[*page].of[piece].is_some() {
                    continue;
                }
                self.ways[*page].of[piece] = Some(connection);
                let w = &mut self.out.pages[*page].wires[piece];
                w.connection = format!("C{}", c.row);
                (w.color, w.cross_section, w.cable, w.core) = (color.clone(), cross_section.clone(), cable.clone(), core.clone());
                if !c.wire_number.is_empty() && self.numbered.insert(connection) {
                    w.number = c.wire_number.clone();
                }
            }
        }
    }

    /// The pairs of interruptions with one name: the cross reference of one names the place of the other. Only where it
    /// is that of just one.
    fn pairs(&self) -> HashMap<usize, usize> {
        let mut out = HashMap::new();
        for (i, b) in self.broken.iter().enumerate().filter(|(_, b)| !b.shows.is_empty()) {
            // It names only what differs from its own place.
            let (parts, place) = reference(&b.shows);
            let mut whole = reference(&b.place).0;
            whole.extend(parts);
            let is_it = |(j, o): &(usize, &Broken)| *j != i && o.label == b.label && reference(&o.place) == (whole.clone(), place.clone());
            let mut found = self.broken.iter().enumerate().filter(is_it);
            if let (Some((j, _)), None) = (found.next(), found.next()) {
                out.insert(i, j);
            }
        }
        out
    }

    /// The ways of the connections that only names found later say, and of those over a pair of interruptions.
    pub(super) fn ways_across_sheets(&mut self) {
        let pairs = self.pairs();
        let mut pins: HashMap<&Named, Vec<(usize, Key)>> = HashMap::new();
        for (name, nodes) in &self.places {
            pins.insert(name, nodes.iter().filter_map(|n| self.point_at.get(n).copied()).collect());
        }
        let taken: HashSet<(usize, Key)> = self.point_at.values().copied().collect();
        // None that leads past another connection point.
        let way = |page: usize, a: Key, b: Key| self.ways[page].way(a, b).filter(|w| !w[1..w.len() - 1].iter().any(|&k| taken.contains(&(page, k))));
        let mut found: Vec<(usize, Vec<OnSheet>)> = Vec::new();
        for (i, ends) in self.ends.iter().enumerate().filter(|(i, _)| !self.drawn.contains(i)) {
            let Some([a, b]) = ends.as_ref().filter(|e| e[0] != e[1]) else { continue };
            let [from, to] = [a, b].map(|n| pins.get(n).map_or(&[][..], Vec::as_slice));
            let mut direct: Vec<_> = from.iter().flat_map(|x| to.iter().map(move |y| (x, y))).filter(|(x, y)| x.0 == y.0).filter_map(|(x, y)| Some((x.0, way(x.0, x.1, y.1)?))).collect();
            if !direct.is_empty() {
                if direct.len() == 1 {
                    found.push((i, vec![direct.remove(0)]));
                }
                continue;
            }
            let [from, to] = [from, to].map(|points| {
                let ways = points.iter().flat_map(|x| self.broken.iter().enumerate().filter(|(_, b)| b.page == x.0).map(move |(j, b)| (x, j, b)));
                ways.filter(|(_, j, _)| pairs.contains_key(j)).filter_map(|(x, j, b)| Some((j, (x.0, way(x.0, x.1, b.at)?)))).collect::<Vec<_>>()
            });
            let mut both: Vec<_> = from.iter().flat_map(|x| to.iter().map(move |y| (x, y))).filter(|(x, y)| pairs.get(&x.0) == Some(&y.0) && pairs.get(&y.0) == Some(&x.0)).collect();
            if both.len() == 1 {
                let (x, y) = both.remove(0);
                found.push((i, vec![x.1.clone(), y.1.clone()]));
            }
        }
        for (connection, ways) in found {
            self.is_drawn(connection, &ways);
        }
    }
}

/// The program divides the cores of a cable by spaces.
pub(super) fn core_name(text: &str) -> String {
    text.trim().replace(' ', "_")
}

/// The parts of the structure in a cross reference by their signs, and the page with the column.
fn reference(text: &str) -> (BTreeMap<String, String>, String) {
    let text: String = text.split_whitespace().collect();
    let (structure, place) = text.rsplit_once('/').unwrap_or(("", &text));
    let is_sign = |c: char| "=+&#".contains(c);
    let (mut parts, mut rest) = (BTreeMap::new(), structure);
    while let Some(i) = rest.find(is_sign) {
        rest = &rest[i..];
        let sign = if rest.starts_with("==") { 2 } else { 1 };
        let end = rest[sign..].find(is_sign).map_or(rest.len(), |e| e + sign);
        parts.insert(rest[..sign].to_string(), rest[sign..end].to_string());
        rest = &rest[end..];
    }
    (parts, place.to_string())
}
