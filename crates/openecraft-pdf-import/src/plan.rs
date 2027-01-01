//! Prepares the wires and symbols of a page for the project, which joins them by their places alone.
//!
//! The wires of a net become runs from joint to joint, their ends on one point where they meet. What
//! would be joined in the project although the drawing keeps it apart stays a drawing.

use crate::page::{dist, Point};
use crate::symbols::Drawing;
use crate::wires::Wiring;
use openecraft_import::union::Groups;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Ends of one net this close are one point.
const SNAP: f64 = 0.1;
/// The end of a wire and the joint it belongs to.
const JOINT: f64 = 0.5;
/// A project joins an end this close to a wire.
const TOUCH: f64 = 0.015;
const CELL: f64 = 5.0;
const ROUNDS: usize = 10;

/// Hundredths of a millimetre, as the project holds places.
pub type Place = (i64, i64);

pub fn place(p: Point) -> Place {
    ((p[0] * 100.0).round() as i64, (p[1] * 100.0).round() as i64)
}

pub fn point(p: Place) -> Point {
    [p.0 as f64 / 100.0, p.1 as f64 / 100.0]
}

#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub net: usize,
    pub points: Vec<Place>,
    pub number: String,
}

#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub runs: Vec<Run>,
    /// The groups that become symbols.
    pub symbols: Vec<bool>,
    /// Nets that stay a drawing as they touch another one, and symbols over others.
    pub touching: usize,
    pub overlaid: usize,
}

/// A wire of a net with its ends.
#[derive(Clone)]
struct Piece {
    a: Point,
    b: Point,
    number: String,
}

/// How far `p` is from the line, and where along it from 0 to 1.
fn from_line(p: Point, a: Point, b: Point) -> (f64, f64) {
    let d = [b[0] - a[0], b[1] - a[1]];
    let n = d[0] * d[0] + d[1] * d[1];
    let t = if n == 0.0 { 0.0 } else { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / n).clamp(0.0, 1.0) };
    (dist(p, [a[0] + t * d[0], a[1] + t * d[1]]), t)
}

/// A project joins connections with the ends of wires only: a wire through one is cut there.
fn cut(pieces: Vec<Piece>, pins: &[Point]) -> Vec<Piece> {
    pieces.into_iter().flat_map(|l| {
        let mut at: Vec<(f64, Point)> = pins.iter().filter(|p| dist(**p, l.a).min(dist(**p, l.b)) > SNAP).map(|p| (from_line(*p, l.a, l.b), *p)).filter(|d| d.0 .0 <= TOUCH).map(|d| (d.0 .1, d.1)).collect();
        at.sort_by(|a, b| a.0.total_cmp(&b.0));
        at.dedup_by(|a, b| a.0 == b.0);
        let points: Vec<Point> = [l.a].into_iter().chain(at.into_iter().map(|p| p.1)).chain([l.b]).collect();
        points.windows(2).map(|w| Piece { a: w[0], b: w[1], number: l.number.clone() }).collect::<Vec<_>>()
    }).collect()
}

/// The ends of the pieces of a net on common places: that of a connection, else the most frequent one.
fn snapped(pieces: &[Piece], pins: &[Point]) -> Vec<(Place, Place)> {
    let points: Vec<Point> = pieces.iter().flat_map(|l| [l.a, l.b]).chain(pins.iter().copied()).collect();
    let ends = 2 * pieces.len();
    let mut same = Groups::new(points.len());
    let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, p) in points.iter().enumerate() {
        let c = ((p[0] / SNAP).floor() as i64, (p[1] / SNAP).floor() as i64);
        for (x, y) in (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x, y))) {
            for &j in cells.get(&(c.0 + x, c.1 + y)).into_iter().flatten() {
                if (points[j][0] - p[0]).abs() <= SNAP && (points[j][1] - p[1]).abs() <= SNAP {
                    same.join(i, j);
                }
            }
        }
        cells.entry(c).or_default().push(i);
    }
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..points.len() {
        groups.entry(same.find(i)).or_default().push(i);
    }
    let mut to = vec![(0, 0); points.len()];
    for ids in groups.values() {
        let at = ids.iter().find(|i| **i >= ends).map(|i| place(points[*i])).unwrap_or_else(|| {
            let mut count: BTreeMap<Place, usize> = BTreeMap::new();
            for i in ids {
                *count.entry(place(points[*i])).or_default() += 1;
            }
            count.into_iter().max_by_key(|c| (c.1, c.0)).map(|c| c.0).unwrap_or_default()
        });
        for i in ids {
            to[*i] = at;
        }
    }
    (0..pieces.len()).map(|k| (to[2 * k], to[2 * k + 1])).collect()
}

/// Without the points on a straight line.
fn straight(points: &[Place]) -> Vec<Place> {
    let mut out = vec![points[0]];
    for w in points.windows(3) {
        let (a, b, c) = (out[out.len() - 1], w[1], w[2]);
        if (b.0 - a.0) * (c.1 - a.1) != (b.1 - a.1) * (c.0 - a.0) {
            out.push(b);
        }
    }
    out.push(points[points.len() - 1]);
    out
}

/// The runs of a net: through each place where just two pieces of one number end and nothing is
/// connected. Pieces end at crossings with other nets too, where ends in the project would join them.
fn runs(net: usize, pieces: &[Piece], ends: &[(Place, Place)], pins: &HashSet<Place>) -> Vec<Run> {
    let mut seen = HashSet::new();
    let list: Vec<(Place, Place, &str)> = ends.iter().zip(pieces).filter(|((a, b), _)| a != b && seen.insert((*a.min(b), *a.max(b)))).map(|((a, b), l)| (*a, *b, l.number.as_str())).collect();
    let mut at: HashMap<Place, Vec<usize>> = HashMap::new();
    let mut order = Vec::new();
    for (i, (a, b, _)) in list.iter().enumerate() {
        for p in [a, b] {
            at.entry(*p).or_insert_with(|| {
                order.push(*p);
                Vec::new()
            }).push(i);
        }
    }
    let mut free = vec![true; list.len()];
    let mut out: Vec<(Vec<Place>, String)> = Vec::new();
    let mut walk = |start: Place, mut i: usize, free: &mut Vec<bool>| {
        let (mut points, mut number) = (vec![start], "");
        let mut p = start;
        loop {
            free[i] = false;
            let (a, b, n) = list[i];
            if number.is_empty() {
                number = n;
            }
            p = if p == a { b } else { a };
            points.push(p);
            let next = at[&p].iter().copied().find(|j| free[*j]);
            match next.filter(|j| at[&p].len() == 2 && !pins.contains(&p) && (number.is_empty() || list[*j].2.is_empty() || list[*j].2 == number)) {
                Some(j) => i = j,
                None => break,
            }
        }
        out.push((points, number.to_string()));
    };
    for p in order.iter().filter(|p| at[*p].len() != 2 || pins.contains(p)) {
        for &i in &at[p] {
            if free[i] {
                walk(*p, i, &mut free);
            }
        }
    }
    for i in 0..list.len() {
        if free[i] {
            walk(list[i].0, i, &mut free);
        }
    }
    // The number stands once in the drawing.
    let mut told = HashSet::new();
    out.into_iter().map(|(points, number)| Run { net, points: straight(&points), number: if told.insert(number.clone()) { number } else { String::new() } }).collect()
}

fn cells(a: Point, b: Point) -> impl Iterator<Item = (i64, i64)> {
    let c = move |k: usize| (a[k].min(b[k]) / CELL).floor() as i64 - 1..=(a[k].max(b[k]) / CELL).floor() as i64 + 1;
    c(0).flat_map(move |x| c(1).map(move |y| (x, y)))
}

/// The nets one of whose corners or connections lies on a wire of another one.
fn touching(runs: &[Run], pins: &[(Option<usize>, Point)]) -> HashSet<usize> {
    let mut grid: HashMap<Place, Vec<(usize, Point, Point)>> = HashMap::new();
    for r in runs {
        for w in r.points.windows(2) {
            let (a, b) = (point(w[0]), point(w[1]));
            for c in cells(a, b) {
                grid.entry(c).or_default().push((r.net, a, b));
            }
        }
    }
    let real: HashSet<usize> = runs.iter().map(|r| r.net).collect();
    let corners = runs.iter().flat_map(|r| r.points.iter().map(|p| (Some(r.net), point(*p))));
    let mut out = HashSet::new();
    for (n, p) in corners.chain(pins.iter().map(|(n, p)| (n.filter(|n| real.contains(n)), *p))) {
        for (m, a, b) in grid.get(&((p[0] / CELL).floor() as i64, (p[1] / CELL).floor() as i64)).into_iter().flatten() {
            if n != Some(*m) && from_line(p, *a, *b).0 <= TOUCH {
                out.extend(n.into_iter().chain([*m]));
            }
        }
    }
    out
}

fn all_runs(w: &Wiring, pins: &[(Option<usize>, Point)]) -> Vec<Run> {
    let mut wires: Vec<Piece> = w.wires.iter().map(|l| Piece { a: l.a, b: l.b, number: l.number.clone().unwrap_or_default() }).collect();
    for n in &w.nodes {
        for &k in &n.wires {
            let l = &mut wires[k];
            let end = if dist(l.a, n.at) <= dist(l.b, n.at) { &mut l.a } else { &mut l.b };
            if dist(*end, n.at) <= JOINT {
                *end = n.at;
            }
        }
    }
    (0..w.nets.len()).filter(|n| w.nets[*n].real).flat_map(|n| {
        let own: Vec<Point> = pins.iter().filter(|p| p.0 == Some(n)).map(|p| p.1).collect();
        let pieces = cut(w.nets[n].wires.iter().map(|k| wires[*k].clone()).collect(), &own);
        let ends = snapped(&pieces, &own);
        runs(n, &pieces, &ends, &own.iter().map(|p| place(*p)).collect())
    }).collect()
}

/// `circuit`: the page has symbols; else only marks of connections.
pub fn plan(d: &mut Drawing, circuit: bool) -> Plan {
    let mut out = Plan { symbols: d.groups.iter().map(|g| !g.pins.is_empty() && (circuit || g.mark)).collect(), ..Plan::default() };
    let w = &mut d.wiring;
    let pins: Vec<(Option<usize>, Point)> = d.groups.iter().flat_map(|g| &g.pins).map(|p| (p.wire.map(|k| w.net_of[k]), p.at)).collect();
    for _ in 0..ROUNDS {
        out.runs = all_runs(w, &pins);
        let away = touching(&out.runs, &pins);
        if away.is_empty() {
            break;
        }
        out.touching += away.len();
        for n in away {
            w.nets[n].real = false;
            for k in w.nets[n].wires.clone() {
                w.wires[k].graphic = true;
            }
        }
        out.runs.retain(|r| w.nets[r.net].real);
    }
    // Connections of different symbols at one place are joined: without a common net only the largest symbol stays.
    #[derive(Clone, Copy, PartialEq)]
    enum Of {
        Net(usize),
        Pin(usize, usize),
    }
    for _ in 0..ROUNDS {
        let mut at: BTreeMap<Place, Vec<(usize, Of)>> = BTreeMap::new();
        for (g, group) in d.groups.iter().enumerate().filter(|g| out.symbols[g.0]) {
            for (i, p) in group.pins.iter().enumerate() {
                let net = p.wire.map(|k| w.net_of[k]).filter(|n| w.nets[*n].real);
                at.entry(place(p.at)).or_default().push((g, net.map_or(Of::Pin(g, i), Of::Net)));
            }
        }
        let mut away = HashSet::new();
        for list in at.values() {
            if list.iter().all(|l| l.0 == list[0].0) || list.iter().all(|l| l.1 == list[0].1) {
                continue;
            }
            let Some(&stays) = list.iter().max_by_key(|l| (d.groups[l.0].paths.len(), l.0)) else { continue };
            away.extend(list.iter().filter(|l| l.0 != stays.0 && l.1 != stays.1).map(|l| l.0));
        }
        if away.is_empty() {
            break;
        }
        out.overlaid += away.len();
        for g in away {
            out.symbols[g] = false;
        }
    }
    out
}

#[cfg(test)]
mod tests;
