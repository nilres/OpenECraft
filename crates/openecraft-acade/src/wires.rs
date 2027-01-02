//! Which wires belong together, and their numbers.

use crate::geometry::{distance, foot, on, same, Grid, TOL};
use openecraft_import::model::Point;
use openecraft_import::union::Union;
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub type Segment = (Point, Point);

/// A wire number with the block it is in.
pub struct Number {
    pub at: Point,
    pub text: String,
    pub block: String,
}

/// A wire number that belongs to no wire for sure: where, which, and why.
pub type Unplaced = (Point, String, &'static str);

pub fn touches(p: Point, (a, b): Segment) -> bool {
    same(p, a) || same(p, b) || on(p, a, b, TOL)
}

/// Lets ends that are one lie at one place, so that they still do in millimetres.
pub fn meet(lines: &mut [Segment]) {
    let ends: Vec<Point> = lines.iter().flat_map(|l| [l.0, l.1]).collect();
    let grid = Grid::new(ends.iter().map(|&p| (p, p)), TOL);
    let mut to: Vec<Point> = Vec::with_capacity(ends.len());
    for (i, &p) in ends.iter().enumerate() {
        to.push(grid.near(p).iter().find(|&&j| j < i && same(ends[j], p)).map_or(p, |&j| to[j]));
    }
    for (line, p) in lines.iter_mut().zip(to.chunks_exact(2)) {
        *line = (p[0], p[1]);
    }
}

/// The wires that touch each other with an end. A crossing without an end joins nothing.
pub fn trains(lines: &[Segment], grid: &Grid) -> Union<usize> {
    let mut out = Union::default();
    for (i, &(a, b)) in lines.iter().enumerate() {
        out.root(i);
        for p in [a, b] {
            for &j in grid.near(p).iter().filter(|&&j| j != i && touches(p, lines[j])) {
                out.join(i, j);
            }
        }
    }
    out
}

/// The wire each number belongs to, and the numbers that belong to none for sure. First those at the wires of one
/// train only; at a crossing then the one whose train has no other number and that runs the way the block says.
pub fn numbers(numbers: &[Number], lines: &[Segment], reach: f64) -> (HashMap<usize, String>, Vec<Unplaced>) {
    let grid = Grid::new(lines.iter().copied(), reach);
    let mut trains = trains(lines, &grid);
    let horizontal = |i: usize| {
        let (a, b) = lines[i];
        if (a.1 - b.1).abs() <= TOL { Some(true) } else if (a.0 - b.0).abs() <= TOL { Some(false) } else { None }
    };
    let best = |found: &[usize], way: Option<bool>| found.iter().copied().min_by(|&i, &j| {
        let key = |i: usize| (way.is_some() && horizontal(i) != way, lines[i]);
        key(i).partial_cmp(&key(j)).unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut sorted: Vec<&Number> = numbers.iter().collect();
    sorted.sort_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal).then_with(|| (&a.text, &a.block).cmp(&(&b.text, &b.block))));
    let mut left = Vec::new();
    let mut of_train: HashMap<usize, BTreeSet<&str>> = HashMap::new();
    let mut chosen: Vec<(usize, &Number)> = Vec::new();
    let mut crossings = Vec::new();
    for n in sorted {
        let way = if n.block.starts_with("WD_WNH") { Some(true) } else if n.block.starts_with("WD_WNV") { Some(false) } else { None };
        let found: Vec<usize> = grid.near(n.at).iter().copied().filter(|&i| on(n.at, lines[i].0, lines[i].1, reach)).collect();
        let roots: BTreeSet<usize> = found.iter().map(|&i| trains.root(i)).collect();
        match (best(&found, way), roots.len()) {
            (Some(i), 1) => {
                of_train.entry(trains.root(i)).or_default().insert(&n.text);
                chosen.push((i, n));
            }
            (None, _) => left.push((n.at, n.text.clone(), "wire number on no wire")),
            _ => crossings.push((n, way, found)),
        }
    }
    for (n, way, found) in crossings {
        let fitting: Vec<usize> = found.into_iter().filter(|&i| {
            let free = of_train.get(&trains.root(i)).is_none_or(|t| t.iter().all(|t| *t == n.text));
            free && (way.is_none() || horizontal(i) == way)
        }).collect();
        let roots: BTreeSet<usize> = fitting.iter().map(|&i| trains.root(i)).collect();
        match best(&fitting, way).filter(|_| roots.len() == 1) {
            Some(i) => chosen.push((i, n)),
            None => left.push((n.at, n.text.clone(), "wire number at a crossing: which wire it belongs to is not certain")),
        }
    }
    let mut at: HashMap<usize, BTreeSet<&str>> = HashMap::new();
    for (i, n) in &chosen {
        at.entry(*i).or_default().insert(&n.text);
    }
    let mut out = HashMap::new();
    for (i, n) in chosen {
        if at[&i].len() > 1 {
            left.push((n.at, n.text.clone(), "several different numbers at one wire"));
        } else {
            out.insert(i, n.text.clone());
        }
    }
    (out, left)
}

/// The arcs that lead a wire over another. An arc between wires of different numbers joins nothing.
/// Returns the places of those left out and of those with a number on one side at most.
pub fn hops(arcs: Vec<Segment>, lines: &[Segment], of: &HashMap<usize, String>) -> (Vec<usize>, Vec<(Point, String)>, Vec<Point>) {
    let grid = Grid::new(lines.iter().copied(), TOL);
    let mut trains = trains(lines, &grid);
    let mut names: HashMap<usize, BTreeSet<String>> = HashMap::new();
    for (&i, text) in of {
        names.entry(trains.root(i)).or_default().insert(text.clone());
    }
    let (mut joined, mut apart, mut assumed) = (Vec::new(), Vec::new(), Vec::new());
    for (k, (a, b)) in arcs.into_iter().enumerate() {
        let sides = [a, b].map(|p| grid.near(p).iter().copied().filter(|&i| touches(p, lines[i])).collect::<Vec<usize>>());
        let numbers = [0, 1].map(|s| sides[s].iter().filter_map(|&i| names.get(&trains.root(i))).flatten().cloned().collect::<BTreeSet<String>>());
        let middle = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        let [one, two] = &numbers;
        if !one.is_empty() && !two.is_empty() && one != two {
            let text = |s: &BTreeSet<String>| s.iter().map(String::as_str).collect::<Vec<_>>().join("/");
            apart.push((middle, format!("{} / {}", text(one), text(two))));
            continue;
        }
        if one.is_empty() || two.is_empty() {
            assumed.push(middle);
        }
        joined.push(k);
        for &i in sides.iter().flatten() {
            trains.join(i, sides.iter().flatten().next().copied().unwrap_or(i));
        }
        if let Some(&i) = sides.iter().flatten().next() {
            names.entry(trains.root(i)).or_default().extend(numbers.into_iter().flatten());
        }
    }
    (joined, apart, assumed)
}

/// A connection point a wire can end on.
pub struct Target {
    pub at: Point,
    /// Where the wire comes from.
    pub from: Option<Point>,
    /// The wire number the program has written at it.
    pub number: String,
    /// The name of an interruption.
    pub signal: String,
}

#[derive(Default)]
pub struct Snapped {
    /// Ends moved: wire and end to where they lie now.
    pub ends: BTreeMap<(usize, usize), Point>,
    /// Ends that lie on a connection point: wire and end to the point.
    pub targets: BTreeMap<(usize, usize), usize>,
    /// Points inside wires where another ends, by the wire.
    pub inside: HashMap<usize, Vec<Point>>,
    pub junctions: Vec<Point>,
    /// Ends that touch another wire.
    pub taken: BTreeSet<(usize, usize)>,
    pub report: Vec<(&'static str, Point, String)>,
}

fn joined(set: &BTreeSet<String>) -> String {
    set.iter().map(String::as_str).collect::<Vec<_>>().join(", ")
}

/// Joins the wires with the connection points and with each other as the program does: an end within `trap` of a
/// connection point belongs to it if it comes from its side, one within `trap` of another wire to that wire. An
/// end others claim as well, or that the wire numbers speak against, joins nothing.
pub fn snap(lines: &[Segment], targets: &[Target], numbers: &HashMap<usize, String>, dots: &[Point], trap: f64) -> Snapped {
    let mut out = Snapped::default();
    let grid = Grid::new(lines.iter().copied(), TOL);
    let mut trains = trains(lines, &grid);
    for (i, &(a, b)) in lines.iter().enumerate() {
        for (end, p) in [a, b].into_iter().enumerate() {
            for &j in grid.near(p).iter().filter(|&&j| j != i) {
                let (c, d) = lines[j];
                if same(p, c) || same(p, d) {
                    out.taken.insert((i, end));
                } else if on(p, c, d, TOL) {
                    out.taken.insert((i, end));
                    out.junctions.push(p);
                    out.inside.entry(j).or_default().push(p);
                }
            }
        }
    }
    for &p in dots {
        out.junctions.push(p);
        for &j in grid.near(p).iter().filter(|&&j| touches(p, lines[j]) && !same(p, lines[j].0) && !same(p, lines[j].1)) {
            out.inside.entry(j).or_default().push(p);
        }
    }
    let mut connected = BTreeSet::new();
    for (k, t) in targets.iter().enumerate() {
        for &i in grid.near(t.at) {
            for (end, p) in [lines[i].0, lines[i].1].into_iter().enumerate() {
                if same(p, t.at) {
                    out.ends.insert((i, end), t.at);
                    out.targets.insert((i, end), k);
                    connected.insert(k);
                }
            }
        }
    }
    if trap <= TOL {
        return out;
    }
    let mut at_wires: HashMap<usize, BTreeSet<String>> = HashMap::new();
    for (&i, text) in numbers {
        at_wires.entry(trains.root(i)).or_default().insert(text.clone());
    }
    let mut known = at_wires.clone();
    let mut signals: HashMap<usize, BTreeSet<String>> = HashMap::new();
    for (&(i, _), &k) in &out.targets {
        let root = trains.root(i);
        if !targets[k].number.is_empty() {
            known.entry(root).or_default().insert(targets[k].number.clone());
        }
        if !targets[k].signal.is_empty() {
            signals.entry(root).or_default().insert(targets[k].signal.clone());
        }
    }
    let none = BTreeSet::new();
    for (k, t) in targets.iter().enumerate() {
        let Some(from) = t.from.filter(|_| !connected.contains(&k)) else { continue };
        let mut found = Vec::new();
        for (i, &(a, b)) in lines.iter().enumerate() {
            for (end, (p, q)) in [(a, b), (b, a)].into_iter().enumerate() {
                let d = distance(t.at, p);
                if !(TOL..trap).contains(&d) || out.ends.contains_key(&(i, end)) || out.taken.contains(&(i, end)) {
                    continue;
                }
                let length = distance(p, q);
                if length <= TOL || ((q.0 - p.0) * from.0 + (q.1 - p.1) * from.1) / length < std::f64::consts::FRAC_1_SQRT_2 - 1e-9 {
                    continue;
                }
                let others = targets.iter().enumerate().filter(|(o, _)| *o != k).map(|(_, o)| distance(o.at, p)).fold(f64::MAX, f64::min);
                if others <= d + TOL {
                    continue;
                }
                let numbers = known.get(&trains.root(i)).unwrap_or(&none);
                found.push((i, end, !t.number.is_empty() && numbers.contains(&t.number), joined(numbers)));
            }
        }
        if found.len() > 1 {
            found.retain(|f| f.2);
        }
        for (i, end, confirmed, numbers) in found {
            out.ends.insert((i, end), t.at);
            out.targets.insert((i, end), k);
            connected.insert(k);
            if !confirmed && !numbers.is_empty() && !t.number.is_empty() {
                out.report.push(("wire end within the trap distance of a connection point that has another wire number: joined, check it in the source", t.at, format!("{} / {numbers}", t.number)));
            }
        }
    }
    for (i, &(a, b)) in lines.iter().enumerate() {
        for (end, (p, q)) in [(a, b), (b, a)].into_iter().enumerate() {
            if out.taken.contains(&(i, end)) || out.ends.contains_key(&(i, end)) || same(a, b) {
                continue;
            }
            let mut near: Vec<(f64, usize)> = lines.iter().enumerate().filter(|&(m, &(c, d))| m != i && !same(c, d)).map(|(m, &(c, d))| (distance(p, foot(p, c, d)), m)).filter(|n| (TOL..trap).contains(&n.0)).collect();
            near.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let Some(&(_, m)) = near.first() else { continue };
            if targets.iter().any(|t| distance(t.at, p) < trap) {
                continue;
            }
            if near.iter().map(|n| trains.root(n.1)).collect::<BTreeSet<_>>().len() > 1 {
                out.report.push(("wire end within the trap distance of several wires: not joined", p, String::new()));
                continue;
            }
            let (c, d) = lines[m];
            let to = foot(p, c, d);
            let side = |g: Point| (d.0 - c.0) * (g.1 - c.1) - (d.1 - c.1) * (g.0 - c.0);
            let length = distance(p, q);
            let way = ((p.0 - q.0) / length, (p.1 - q.1) / length);
            // The wire goes on behind the other: a gap at a crossing.
            let crossing = lines.iter().enumerate().filter(|&(n, _)| n != i && n != m).flat_map(|(_, &(g, h))| [g, h]).any(|g| {
                let v = (g.0 - p.0, g.1 - p.1);
                let ahead = v.0 * way.0 + v.1 * way.1;
                ahead > 0.0 && ahead < 6.0 * trap && (v.0 * way.1 - v.1 * way.0).abs() < TOL * 10.0 && side(g) * side(p) < 0.0
            });
            if crossing {
                continue;
            }
            let (own, other) = (trains.root(i), trains.root(m));
            let differ = |sets: &HashMap<usize, BTreeSet<String>>| matches!((sets.get(&own), sets.get(&other)), (Some(x), Some(y)) if x.is_disjoint(y));
            if differ(&at_wires) || differ(&signals) {
                let all = |r: usize| joined(&at_wires.get(&r).unwrap_or(&none).union(signals.get(&r).unwrap_or(&none)).cloned().collect());
                out.report.push(("wire end within the trap distance of a wire with another number or signal: not joined", p, format!("{} / {}", all(own), all(other))));
                continue;
            }
            out.ends.insert((i, end), to);
            out.taken.insert((i, end));
            if same(to, c) || same(to, d) {
                out.taken.insert((m, usize::from(!same(to, c))));
            } else {
                out.junctions.push(to);
                out.inside.entry(m).or_default().push(to);
            }
            if own != other {
                trains.join(i, m);
                let root = trains.root(m);
                for sets in [&mut at_wires, &mut signals] {
                    let both: BTreeSet<String> = [own, other].iter().filter_map(|r| sets.get(r)).flatten().cloned().collect();
                    if !both.is_empty() {
                        sets.insert(root, both);
                    }
                }
            }
        }
    }
    out
}
