//! The wires: on the way the source draws, else on a free one. A connection without a free way stays without a wire.
//!
//! The source has a connection from point to point for each wire of a tee, and several share a line. The line gets one
//! wire, where its data are the same.

use super::*;
use crate::project::{right_angled, Connection};
use openecraft_import::model::Wire;

pub(super) type Segment = (Point, Point);

/// A drawn segment with its net, data and connection.
pub(super) struct Drawn {
    pub(super) line: Segment,
    pub(super) net: usize,
    pub(super) data: usize,
    pub(super) connection: i64,
    /// Which piece of its connection.
    pub(super) run: usize,
}

/// A connection to draw: its page, whether the source draws no way for it, the distance, its place in the list, both
/// ends and the drawn way.
type Waiting = (usize, bool, f64, usize, Point, Point, Option<Vec<Point>>);

/// What lies on a page.
#[derive(Default)]
pub(super) struct Sheet {
    /// Nets of the points at a place, in hundredths of a millimetre.
    pub(super) taken: HashMap<(i64, i64), (Point, BTreeSet<usize>)>,
    pub(super) drawn: Vec<Drawn>,
}

fn key(p: Point) -> (i64, i64) {
    ((p.0 * 100.0).round() as i64, (p.1 * 100.0).round() as i64)
}

/// Whether `q` lies within a segment, not at its end.
fn within(q: Point, (a, b): Segment) -> bool {
    let between = |q: f64, a: f64, b: f64| a.min(b) < q && q < a.max(b);
    q != a && q != b && (a.0 == b.0 && q.0 == a.0 && between(q.1, a.1, b.1) || a.1 == b.1 && q.1 == a.1 && between(q.0, a.0, b.0))
}

fn overlap((a, b): Segment, (c, d): Segment) -> bool {
    let common = |a: f64, b: f64, c: f64, d: f64| a.min(b).max(c.min(d)) < a.max(b).min(c.max(d));
    within(a, (c, d)) || within(b, (c, d)) || within(c, (a, b)) || within(d, (a, b))
        || a.0 == b.0 && c.0 == d.0 && a.0 == c.0 && common(a.1, b.1, c.1, d.1)
        || a.1 == b.1 && c.1 == d.1 && a.1 == c.1 && common(a.0, b.0, c.0, d.0)
}

fn straightened(points: &[Point]) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::new();
    for &q in points {
        let q = at(q);
        if out.last() == Some(&q) {
            continue;
        }
        while let [.., a, b] = out[..] {
            if !(a.0 == b.0 && b.0 == q.0 || a.1 == b.1 && b.1 == q.1) {
                break;
            }
            out.pop();
        }
        out.push(q);
    }
    out
}

impl Sheet {
    pub(super) fn free(&self, way: &[Point], net: usize) -> bool {
        let foreign = |n: &BTreeSet<usize>| n.iter().any(|&n| n != net);
        let corners = way.iter().skip(1).take(way.len().saturating_sub(2));
        corners.into_iter().all(|&q| !self.taken.get(&key(q)).is_some_and(|t| foreign(&t.1)) && !self.drawn.iter().any(|d| d.net != net && within(q, d.line)))
            && way.windows(2).all(|w| {
                let s = (w[0], w[1]);
                !self.taken.values().any(|(q, nets)| foreign(nets) && within(*q, s)) && !self.drawn.iter().any(|d| d.net != net && overlap(s, d.line))
            })
    }

    /// A free way with at most two corners.
    fn way(&self, a: Point, b: Point, net: usize) -> Option<Vec<Point>> {
        let straight = (a.0 == b.0 || a.1 == b.1).then(|| vec![a, b]);
        let corner = [vec![a, (a.0, b.1), b], vec![a, (b.0, a.1), b]];
        let shifted = [0.0, 1.25, -1.25, 2.5, -2.5, 3.75, -3.75].into_iter().flat_map(|k| {
            let (x, y) = (r2((a.0 + b.0) / 2.0 + k), r2((a.1 + b.1) / 2.0 + k));
            [vec![a, (a.0, y), (b.0, y), b], vec![a, (x, a.1), (x, b.1), b]]
        });
        straight.into_iter().chain(corner).chain(shifted).map(|w| straightened(&w)).find(|w| self.free(w, net))
    }

    /// The pieces of a segment on no wire of the same net and data, and the connection of the first such wire.
    pub(super) fn uncovered(&self, (a, b): Segment, net: usize, data: usize) -> (Vec<Segment>, Option<i64>) {
        let level = a.1 == b.1;
        if !level && a.0 != b.0 {
            return (vec![(a, b)], None);
        }
        let split = |p: Point| if level { (p.0, p.1) } else { (p.1, p.0) };
        let ((from, place), (to, _)) = (split(a), split(b));
        let (low, high) = (from.min(to), from.max(to));
        let mut covered: Vec<(f64, f64)> = Vec::new();
        let mut carrier = None;
        for d in self.drawn.iter().filter(|d| d.net == net && d.data == data) {
            let ((c, p), (e, q)) = (split(d.line.0), split(d.line.1));
            if p == place && q == place && high.min(c.max(e)) - low.max(c.min(e)) > 0.01 {
                covered.push((low.max(c.min(e)), high.min(c.max(e))));
                carrier = carrier.or(Some(d.connection));
            }
        }
        if covered.is_empty() {
            return (vec![(a, b)], None);
        }
        covered.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let (mut free, mut x) = (Vec::new(), low);
        for (start, end) in covered.into_iter().chain([(high, high)]) {
            if start - x > 0.01 {
                free.push((x, start));
            }
            x = x.max(end);
        }
        let point = |v: f64| if level { (v, place) } else { (place, v) };
        let mut pieces: Vec<Segment> = free.into_iter().map(|(s, e)| (point(s), point(e))).collect();
        if from > to {
            pieces = pieces.into_iter().rev().map(|(s, e)| (e, s)).collect();
        }
        (pieces, carrier)
    }
}

/// `1.5 mm²` for `1,5`.
pub(super) fn cross_section(q: &str) -> String {
    let (whole, part) = q.split_once(['.', ',']).unwrap_or((q, "0"));
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|c| c.is_ascii_digit());
    if digits(whole) && digits(part) { q.replace(',', ".") + " mm²" } else { q.to_owned() }
}

impl Writer {
    pub(super) fn wires(&mut self) {
        let mut sheets: Vec<Sheet> = self.p.pages.iter().map(|_| Sheet::default()).collect();
        for (&node, &(page, q)) in &self.points {
            let net = self.p.nets.root(node);
            sheets[page].taken.entry(key(q)).or_insert_with(|| (q, BTreeSet::new())).1.insert(net);
        }
        let mut waiting: Vec<Waiting> = Vec::new();
        for (i, c) in self.p.connections.iter().enumerate() {
            let (Some(&(page, a)), Some(&(other, b))) = (self.points.get(&c.a), self.points.get(&c.b)) else { continue };
            if page != other {
                self.undrawn.push((c.id, String::new()));
            } else if a != b {
                let way = self.p.wiring.get(&c.page).and_then(|w| w.way(a, b));
                waiting.push((page, way.is_none(), (a.0 - b.0).hypot(a.1 - b.1), i, a, b, way));
            } else {
                self.joined.insert(c.id);
            }
        }
        // The names of their nets are given in the order of the connections, those between pages first.
        let between: Vec<Node> = self.undrawn.iter().filter_map(|u| self.p.connections.iter().find(|c| c.id == u.0)).map(|c| c.a).collect();
        for (i, node) in between.into_iter().enumerate() {
            self.undrawn[i].1 = self.net_name(node, "");
        }
        waiting.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then(a.2.total_cmp(&b.2)).then_with(|| self.p.connections[a.3].id.cmp(&self.p.connections[b.3].id)));
        let mut joined: Union<(usize, i64, i64)> = Union::default();
        let mut data: HashMap<String, usize> = HashMap::new();
        for (page, _, _, i, a, b, way) in waiting {
            let ends = [a, b].map(|q| (page, key(q).0, key(q).1));
            // Between points that are joined already, one way is enough.
            if joined.root(ends[0]) == joined.root(ends[1]) {
                self.joined.insert(self.p.connections[i].id);
                continue;
            }
            joined.join(ends[0], ends[1]);
            let c = self.p.connections[i].clone();
            let net = self.p.nets.root(c.a);
            let sheet = &mut sheets[page];
            let drawn = way.map(|w| right_angled(&w)).map(|w| w.into_iter().map(at).collect::<Vec<_>>()).filter(|w| sheet.free(w, net));
            let Some(way) = drawn.or_else(|| sheet.way(a, b, net)) else {
                let name = self.net_name(c.a, "");
                self.undrawn.push((c.id, name));
                continue;
            };
            let next = data.len();
            let data = *data.entry(format!("{:?}", (&c.color, &c.cross_section, &c.kind, &c.cable, if c.cable.is_empty() { "" } else { &c.core }, &c.number, &c.potential))).or_insert(next);
            let (mut run, mut last, mut carrier) = (0, None, None);
            let mut new = Vec::new();
            for w in way.windows(2) {
                let (pieces, by) = sheet.uncovered((w[0], w[1]), net, data);
                carrier = carrier.or(by);
                for line in pieces {
                    if last.is_some_and(|l| l != line.0) {
                        run += 1;
                    }
                    last = Some(line.1);
                    new.push(Drawn { line, net, data, connection: c.id, run });
                }
            }
            if new.is_empty() {
                self.shared.extend(carrier.map(|by| (c.id, by)));
            }
            sheet.drawn.extend(new);
            for q in way {
                sheet.taken.entry(key(q)).or_insert_with(|| (q, BTreeSet::new())).1.insert(net);
            }
        }
        for (page, sheet) in sheets.into_iter().enumerate() {
            let wires = self.split(sheet);
            self.out.pages[page].wires = wires;
        }
    }

    /// The wires of a page, each piece of a connection as one, with a point where another wire or a connection point
    /// of its net meets it.
    fn split(&self, sheet: Sheet) -> Vec<Wire> {
        let mut points: HashMap<usize, Vec<Point>> = HashMap::new();
        for d in &sheet.drawn {
            points.entry(d.net).or_default().extend([d.line.0, d.line.1]);
        }
        for (q, nets) in sheet.taken.values() {
            for net in nets {
                points.entry(*net).or_default().push(*q);
            }
        }
        let connections: HashMap<i64, &Connection> = self.p.connections.iter().map(|c| (c.id, c)).collect();
        let mut out: Vec<Wire> = Vec::new();
        let mut at: HashMap<(i64, usize), usize> = HashMap::new();
        for d in &sheet.drawn {
            let (a, b) = d.line;
            let mut inner: Vec<Point> = points[&d.net].iter().copied().filter(|&q| within(q, d.line)).collect();
            inner.sort_by(|p, q| (p.0 - a.0).hypot(p.1 - a.1).total_cmp(&(q.0 - a.0).hypot(q.1 - a.1)));
            inner.dedup();
            let i = *at.entry((d.connection, d.run)).or_insert_with(|| {
                let c = connections[&d.connection];
                let id = if d.run == 0 { format!("L{}", c.id) } else { format!("L{}_{}", c.id, d.run) };
                out.push(Wire {
                    id,
                    points: vec![a],
                    color: c.color.clone(),
                    cross_section: cross_section(&c.cross_section),
                    cable: c.cable.clone(),
                    core: c.core.clone(),
                    connection: format!("C{}", c.id),
                    wire_type: c.kind.clone(),
                    number: if d.run == 0 { c.number.clone() } else { String::new() },
                    source: super::not_printed(),
                    ..Default::default()
                });
                out.len() - 1
            });
            out[i].points.extend(inner);
            out[i].points.push(b);
        }
        out
    }
}
