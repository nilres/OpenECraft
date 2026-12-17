//! The floor plan in the drawing of a sheet: the old program draws walls as lines and
//! rectangles, the swing of a door as a curve and the name of a room as a text. The
//! rooms are the areas the walls close in that hold a name; a wall is closed across a
//! door and across an opening between two ends of walls that face each other.
//! Everything is in the units of the drawing; nothing here knows the file.

use std::collections::{BTreeMap, BTreeSet};

type Q = [f64; 2];
type Node = (i64, i64);

/// Parts of a unit two points may differ by to be the same.
const GRID: f64 = 100.0;
const EPS: f64 = 0.02;
/// How far beside its wall a door may be drawn and how far short of the next wall a
/// wall may end, as a part of the widest opening.
const DOOR_REACH: f64 = 0.02;

/// A room: its name and the corners of its outline, walls at right angles.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Room {
    pub name: String,
    pub outline: Vec<[f32; 2]>,
    /// A slanted wall was replaced by a corner.
    pub squared: bool,
}

/// A door: where its leaf is hinged, where the leaf ends when it is closed (the two
/// lie in the wall) and where when it is open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Door {
    pub hinge: [f32; 2],
    pub closed: [f32; 2],
    pub open: [f32; 2],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Found {
    pub rooms: Vec<Room>,
    pub doors: Vec<Door>,
}

fn sub(a: Q, b: Q) -> Q {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: Q, b: Q) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: Q, b: Q) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn length(a: Q) -> f64 {
    dot(a, a).sqrt()
}

fn node(q: Q) -> Node {
    ((q[0] * GRID).round() as i64, (q[1] * GRID).round() as i64)
}

fn point(n: Node) -> Q {
    [n.0 as f64 / GRID, n.1 as f64 / GRID]
}

/// How far `q` is from the segment, and where along it (0 at `a`, 1 at `b`).
fn beside(q: Q, (a, b): (Q, Q)) -> (f64, f64) {
    let d = sub(b, a);
    let t = if dot(d, d) > 0.0 { (dot(sub(q, a), d) / dot(d, d)).clamp(0.0, 1.0) } else { 0.0 };
    (length(sub(q, [a[0] + d[0] * t, a[1] + d[1] * t])), t)
}

fn touches(q: Q, s: (Q, Q)) -> bool {
    beside(q, s).0 <= EPS
}

fn same(a: Q, b: Q) -> bool {
    length(sub(a, b)) <= EPS
}

/// Where two segments cross, if they do in one point.
fn crossing((a, b): (Q, Q), (c, d): (Q, Q)) -> Option<Q> {
    let (r, s) = (sub(b, a), sub(d, c));
    let det = cross(r, s);
    if det.abs() < 1e-9 {
        return None;
    }
    let (t, u) = (cross(sub(c, a), s) / det, cross(sub(c, a), r) / det);
    ((-1e-9..=1.0 + 1e-9).contains(&t) && (-1e-9..=1.0 + 1e-9).contains(&u)).then(|| [a[0] + r[0] * t, a[1] + r[1] * t])
}

/// The door a curve is the swing of: a quarter circle about the hinge, from the end
/// of the open leaf to where the closed leaf ends in the wall. Hinge and closed end
/// are put onto the wall they are drawn at, not farther from it than `reach`: doors
/// are not always drawn exactly on their walls. Returns the hinge as drawn too.
fn door(curve: &[Q; 4], walls: &[(Q, Q)], reach: f64) -> Option<(Q, Q, Q, Q)> {
    let [p0, p1, p2, p3] = *curve;
    // The tangents at the two ends meet in the corner opposite the hinge.
    let (r, s) = (sub(p1, p0), sub(p2, p3));
    let det = cross(r, s);
    if det.abs() < 1e-9 {
        return None;
    }
    let t = cross(sub(p3, p0), s) / det;
    let corner = [p0[0] + r[0] * t, p0[1] + r[1] * t];
    let hinge = [p0[0] + p3[0] - corner[0], p0[1] + p3[1] - corner[1]];
    let (a, b) = (length(sub(p0, hinge)), length(sub(p3, hinge)));
    if a <= EPS || (a - b).abs() > 0.2 * a.max(b) || dot(sub(p0, hinge), sub(p3, hinge)).abs() > 0.2 * a * b {
        return None;
    }
    let reach = reach.max(EPS);
    let near = |a: Q, b: Q| length(sub(a, b)) <= reach;
    // The leaf drawn open is no wall.
    let leaf = |s: &(Q, Q)| [p0, p3].iter().any(|end| (near(s.0, hinge) && near(s.1, *end)) || (near(s.1, hinge) && near(s.0, *end)));
    // The point of a wall a point is drawn at: an end of the wall before a point along it.
    let on_wall = |q: Q| {
        let at = |s: &(Q, Q)| {
            let (off, t) = beside(q, *s);
            let along = [s.0[0] + (s.1[0] - s.0[0]) * t, s.0[1] + (s.1[1] - s.0[1]) * t];
            let end = [s.0, s.1].into_iter().find(|e| near(*e, q));
            (off <= reach).then_some((end.is_none(), off, end.unwrap_or(along)))
        };
        walls.iter().filter(|s| !leaf(s)).filter_map(at).min_by(|a, b| (a.0, a.1).partial_cmp(&(b.0, b.1)).unwrap_or(std::cmp::Ordering::Equal)).map(|found| found.2)
    };
    let at_hinge = on_wall(hinge)?;
    match (on_wall(p0), on_wall(p3)) {
        (Some(closed), None) => Some((at_hinge, closed, p3, hinge)),
        (None, Some(closed)) => Some((at_hinge, closed, p0, hinge)),
        _ => None,
    }
}

/// The walls with their ends put onto the wall they stop just short of or reach just
/// over: lines are not always drawn up to each other. A wall keeps its direction.
fn joined(walls: &[(Q, Q)], reach: f64) -> Vec<(Q, Q)> {
    let onto = |i: usize, q: Q, from: Q| {
        let others = || walls.iter().enumerate().filter(move |(j, _)| *j != i).map(|(_, w)| *w);
        if others().any(|w| touches(q, w)) {
            return q;
        }
        // Only along the wall itself.
        let l = length(sub(q, from)).max(EPS);
        let straight = |t: &Q| length(sub(*t, q)) <= reach && cross(sub(q, from), sub(*t, q)).abs() <= EPS * l;
        let ends = others().flat_map(|w| [w.0, w.1]);
        let along = others().map(|w| {
            let t = beside(q, w).1;
            [w.0[0] + (w.1[0] - w.0[0]) * t, w.0[1] + (w.1[1] - w.0[1]) * t]
        });
        ends.chain(along).filter(straight).min_by(|a, b| length(sub(*a, q)).total_cmp(&length(sub(*b, q)))).unwrap_or(q)
    };
    walls.iter().enumerate().map(|(i, w)| (onto(i, w.0, w.1), onto(i, w.1, w.0))).filter(|(a, b)| !same(*a, *b)).collect()
}

/// The openings without a door: two ends of walls no other wall touches that face
/// each other on one line, not farther apart than `gap`.
fn openings(walls: &[(Q, Q)], gap: f64) -> Vec<(Q, Q)> {
    let mut ends: Vec<(Q, Q)> = Vec::new();
    for (i, s) in walls.iter().enumerate() {
        for (end, other) in [(s.0, s.1), (s.1, s.0)] {
            let l = length(sub(end, other));
            if l > EPS && !walls.iter().enumerate().any(|(j, w)| j != i && touches(end, *w)) {
                let d = sub(end, other);
                ends.push((end, [d[0] / l, d[1] / l]));
            }
        }
    }
    let mut out = Vec::new();
    for (i, (a, da)) in ends.iter().enumerate() {
        for (b, db) in &ends[i + 1..] {
            let ab = sub(*b, *a);
            let l = length(ab);
            if l > EPS && l <= gap && dot(*da, *db) < -0.999 && dot(ab, *da) > 0.999 * l {
                out.push((*a, *b));
            }
        }
    }
    out
}

/// The walls cut where they meet, as edges between nodes, each once.
fn edges(walls: &[(Q, Q)]) -> BTreeSet<(Node, Node)> {
    let mut out = BTreeSet::new();
    for (i, s) in walls.iter().enumerate() {
        let mut cuts: Vec<(f64, Q)> = vec![(0.0, s.0), (1.0, s.1)];
        for (_, w) in walls.iter().enumerate().filter(|(j, _)| *j != i) {
            for q in [w.0, w.1].into_iter().chain(crossing(*s, *w)) {
                let (off, t) = beside(q, *s);
                if off <= EPS {
                    cuts.push((t, q));
                }
            }
        }
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        for pair in cuts.windows(2) {
            let (a, b) = (node(pair[0].1), node(pair[1].1));
            if a != b {
                out.insert((a.min(b), a.max(b)));
            }
        }
    }
    out
}

/// Twice the area of a polygon, with its sense of rotation.
fn area(pts: &[Q]) -> f64 {
    (0..pts.len()).map(|i| cross(pts[i], pts[(i + 1) % pts.len()])).sum()
}

fn inside(pts: &[Q], q: Q) -> bool {
    let mut inside = false;
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < a[0] + (q[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            inside = !inside;
        }
    }
    inside
}

/// The areas the edges close in: walls that end in the open are left out first, then
/// every area is walked around by always taking the next edge to one side.
fn faces(edges: &BTreeSet<(Node, Node)>) -> Vec<Vec<Q>> {
    let mut next: BTreeMap<Node, Vec<Node>> = BTreeMap::new();
    for (a, b) in edges {
        next.entry(*a).or_default().push(*b);
        next.entry(*b).or_default().push(*a);
    }
    while let Some(end) = next.iter().find(|(_, to)| to.len() == 1).map(|(n, _)| *n) {
        let other = next.remove(&end).unwrap_or_default();
        for o in other {
            if let Some(to) = next.get_mut(&o) {
                to.retain(|n| *n != end);
            }
        }
        next.retain(|_, to| !to.is_empty());
    }
    let angle = |from: Node, to: Node| ((to.1 - from.1) as f64).atan2((to.0 - from.0) as f64);
    for (n, to) in next.iter_mut() {
        to.sort_by(|a, b| angle(*n, *a).total_cmp(&angle(*n, *b)));
    }
    let mut seen: BTreeSet<(Node, Node)> = BTreeSet::new();
    let mut cycles: Vec<Vec<Q>> = Vec::new();
    let starts: Vec<(Node, Node)> = next.iter().flat_map(|(a, to)| to.iter().map(|b| (*a, *b))).collect();
    for start in starts {
        if seen.contains(&start) {
            continue;
        }
        let mut cycle = Vec::new();
        let (mut from, mut at) = start;
        while seen.insert((from, at)) {
            cycle.push(point(from));
            let to = &next[&at];
            let back = to.iter().position(|n| *n == from).unwrap_or(0);
            let on = to[(back + to.len() - 1) % to.len()];
            (from, at) = (at, on);
        }
        cycles.push(cycle);
    }
    // Taking the edge before the one walked back keeps the area on one side: the
    // areas inside are walked one way round, the area around them the other.
    cycles.retain(|c| area(c) > 0.0);
    cycles
}

/// The outline without corners on a straight wall, a slanted wall replaced by the
/// corner outside the room; whether a wall was slanted.
fn squared(pts: &[Q]) -> (Vec<Q>, bool) {
    let mut out: Vec<Q> = Vec::new();
    let mut slanted = false;
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        out.push(a);
        if (a[0] - b[0]).abs() > EPS && (a[1] - b[1]).abs() > EPS {
            slanted = true;
            let corners = [[b[0], a[1]], [a[0], b[1]]];
            out.push(if inside(pts, corners[0]) { corners[1] } else { corners[0] });
        }
    }
    loop {
        let n = out.len();
        let straight = (0..n).find(|i| {
            let (a, b, c) = (out[(i + n - 1) % n], out[*i], out[(i + 1) % n]);
            same(a, b) || cross(sub(b, a), sub(c, b)).abs() <= EPS
        });
        match straight {
            Some(i) if n > 4 => {
                out.remove(i);
            }
            _ => break,
        }
    }
    (out, slanted)
}

/// The rooms and doors of a drawing: `lines` are its lines and the sides of its
/// rectangles, `curves` its curves, `names` its texts with a point inside each;
/// `gap` is the widest opening without a door.
pub(super) fn find(lines: &[([f32; 2], [f32; 2])], curves: &[[[f32; 2]; 4]], names: &[([f32; 2], String)], gap: f32) -> Found {
    let wide = |q: [f32; 2]| [q[0] as f64, q[1] as f64];
    let narrow = |q: Q| [q[0] as f32, q[1] as f32];
    let mut walls: Vec<(Q, Q)> = lines.iter().map(|(a, b)| (wide(*a), wide(*b))).filter(|(a, b)| !same(*a, *b)).collect();
    let mut found = Found::default();
    let mut leaves: Vec<(Q, Q)> = Vec::new();
    // What a door may be drawn beside its wall, and a wall short of the next: a small
    // part of an opening.
    let reach = gap as f64 * DOOR_REACH;
    let drawn = walls.clone();
    for curve in curves {
        let Some((hinge, closed, open, at)) = door(&curve.map(wide), &drawn, reach) else { continue };
        let door = Door { hinge: narrow(hinge), closed: narrow(closed), open: narrow(open) };
        // A swing drawn twice is one door.
        if !found.doors.contains(&door) && !same(hinge, closed) {
            found.doors.push(door);
            leaves.push((at, open));
            walls.push((hinge, closed));
        }
    }
    // A leaf drawn open is no wall and no end of one.
    let is = |s: &(Q, Q), l: &(Q, Q)| (same(s.0, l.0) && same(s.1, l.1)) || (same(s.0, l.1) && same(s.1, l.0));
    walls.retain(|s| !leaves.iter().any(|l| is(s, l)));
    walls = joined(&walls, reach);
    let bridges = openings(&walls, gap as f64);
    walls.extend(bridges);
    let mut areas = faces(&edges(&walls));
    areas.sort_by(|a, b| area(a).abs().total_cmp(&area(b).abs()));
    // A name belongs to the smallest area around it; an area has the first name in it.
    let mut named: BTreeMap<usize, String> = BTreeMap::new();
    for (at, name) in names {
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        if let Some(i) = areas.iter().position(|a| inside(a, wide(*at))).filter(|_| !name.is_empty()) {
            named.entry(i).or_insert(name);
        }
    }
    for (i, name) in named {
        let (outline, slanted) = squared(&areas[i]);
        found.rooms.push(Room { name, outline: outline.into_iter().map(narrow).collect(), squared: slanted });
    }
    found
}

#[cfg(test)]
mod tests;
