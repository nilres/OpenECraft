//! Finds the symbols on a page and where conductors meet them, and tells the lines of symbols from
//! the conductors.
//!
//! CAD programs draw a symbol as a row of shapes, one after the other, and conductors as paths of
//! their own. So paths that follow each other, touch and stay small together make a symbol when some
//! of them cannot be a conductor, when they are three or more, or when they are a closed outline.
//! A line of a symbol that joins two of its connections is reported and connects nothing.

use crate::labels::{self, from_line, Line};
use crate::page::{dist, holds, union, within, Page, Path, Point, Rect, Segment};
use crate::wires::{self, points, r3, Dir, Doubt, End, Ends, Finding, NodeKind, Paths, Width, Wiring, SKEW, TOUCH};
use openecraft_import::union::Groups;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Largest side of a symbol, and of one with nothing but lines as wide as conductors.
const SYMBOL_SIZE: f64 = 40.0;
const PLAIN_SIZE: f64 = 10.0;
/// Paths of a symbol touch, and are at most this many apart in the drawing order.
const PATHS_TOUCH: f64 = 0.3;
const ORDER: usize = 25;
/// Short neighbours in the drawing order may be apart a little, as the bars of an earth symbol.
const NEIGHBOUR_SIZE: f64 = 5.0;
const NEIGHBOUR_GAP: f64 = 1.0;
const NEIGHBOUR_ORDER: usize = 2;
/// End of a conductor at the graphics of a symbol, and how far along the conductor to look for them.
const REACH: f64 = 0.35;
const SEARCH: f64 = 1.5;
/// Arms of an open arrow, the largest filled one, and the shortest line an arrow ends.
const ARROW: std::ops::RangeInclusive<f64> = 0.4..=2.5;
/// How far the arms of an arrow made of two paths are from being mirror images.
const ARM_SKEW: f64 = 0.1;
/// The sides of a box made of four paths are at most this many apart in the drawing order.
const BOX_ORDER: usize = 5;
const TRIANGLE: f64 = 4.0;
const ARROW_LINE: f64 = 5.0;
/// Largest circle of a terminal, and how close to its middle a conductor ends.
const TERMINAL: f64 = 2.5;
const MIDDLE: f64 = 0.15;
/// The open blade of a contact: how far its tip is from the leg across, and along it.
const BLADE: f64 = 5.0;
const BLADE_TIP: f64 = 1.0;
/// The slant of a joint of conductors on each axis, and how close its lines stand in the order of the paths.
const NODE: std::ops::RangeInclusive<f64> = 0.9..=2.05;
const NODE_ORDER: usize = 4;
/// Lines from a symbol to its connections, with room for rounding.
const LEG: std::ops::RangeInclusive<f64> = 1.35..=5.002;
/// Part of the sheet a box may take to be a device.
const BOX_AREA: f64 = 0.1;
const INNER_SIZE: f64 = 5.0;
const CORNER: f64 = 5.0;
const BOX_SIDE: f64 = 2.0;
const BOX_EDGE: f64 = 1.0;

pub type Stretch = (Point, Point);

/// Where a conductor meets a symbol.
#[derive(Clone, Debug)]
pub struct Pin {
    pub at: Point,
    pub wire: Option<usize>,
    /// From here into the conductor; none when it runs through.
    pub dir: Option<Dir>,
}

#[derive(Clone, Debug, Default)]
pub struct Group {
    pub frame: Rect,
    pub paths: Vec<usize>,
    pub pins: Vec<Pin>,
    /// A mark of a connection on a sheet without conductors.
    pub mark: bool,
}

/// The end of a conductor that goes on elsewhere.
#[derive(Clone, Debug)]
pub struct Interruption {
    pub at: Point,
    pub target: String,
    pub name: Option<String>,
    pub net: usize,
    /// The arrow points away from the conductor.
    pub leaves: bool,
    /// Its arrow and its texts.
    pub path: usize,
    pub texts: Vec<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct Drawing {
    pub groups: Vec<Group>,
    pub wiring: Wiring,
    pub interruptions: Vec<Interruption>,
    pub findings: Vec<Finding>,
    /// Recognised wires that are not taken over, as the page shows no circuit.
    pub dropped: usize,
}

#[derive(Clone, Debug, Default)]
struct Symbol {
    paths: Vec<usize>,
    /// Those of them that could be conductors, and those that could with a bevelled corner.
    plain: Vec<usize>,
    bevelled: Vec<usize>,
    legs: Vec<usize>,
    /// The outline of a device made of pieces, with round corners.
    outline: bool,
    round: bool,
}

impl Symbol {
    fn take(&mut self, path: usize) {
        self.paths.push(path);
        self.plain.push(path);
    }
}

pub fn is_line(s: &Segment) -> Option<Stretch> {
    match s {
        Segment::Line(a, b) => Some((*a, *b)),
        _ => None,
    }
}

pub fn only_line(p: &Path) -> Option<Stretch> {
    match &p.segments[..] {
        [s] => is_line(s),
        _ => None,
    }
}

/// A segment as straight stretches; curves by the points on them.
fn stretches(s: &Segment) -> Vec<Stretch> {
    match s {
        Segment::Arc { c, r, start, end, .. } => {
            let on = |deg: f64| [c[0] + r * deg.to_radians().cos(), c[1] + r * deg.to_radians().sin()];
            let n = ((end - start) / 22.5).ceil().max(2.0);
            let p: Vec<Point> = (0..=n as usize).map(|k| on(start + (end - start) * k as f64 / n)).collect();
            let mut out: Vec<Stretch> = p.windows(2).map(|w| (w[0], w[1])).collect();
            // Its uppermost points and the like as short tangents: a conductor meets them squarely.
            for k in 0..4 {
                let deg = f64::from(k) * 90.0;
                if (deg - start).rem_euclid(360.0) <= end - start + 1e-7 {
                    let (q, (sin, cos)) = (on(deg), deg.to_radians().sin_cos());
                    out.push(([q[0] + sin * 0.2, q[1] - cos * 0.2], [q[0] - sin * 0.2, q[1] + cos * 0.2]));
                }
            }
            out
        }
        Segment::Circle { .. } | Segment::Rect(..) => {
            let q = points(s);
            let ([x0, y0], [x1, y1]) = (q[0], q[1]);
            vec![([x0, y0], [x1, y0]), ([x1, y0], [x1, y1]), ([x1, y1], [x0, y1]), ([x0, y1], [x0, y0])]
        }
        Segment::Line(a, b) => vec![(*a, *b)],
        Segment::Bezier(p) => p.windows(2).map(|w| (w[0], w[1])).collect(),
    }
}

fn all_stretches(p: &Path) -> Vec<Stretch> {
    p.segments.iter().flat_map(stretches).collect()
}

fn touching(a: &[Stretch], b: &[Stretch], slack: f64) -> bool {
    let frame = |s: &Stretch| [s.0[0].min(s.1[0]), s.0[1].min(s.1[1]), s.0[0].max(s.1[0]), s.0[1].max(s.1[1])];
    // Only what is close enough by its frame is measured.
    let close = |a: Rect, b: Rect| (0..2).all(|k| a[k] - slack - TOUCH <= b[k + 2] && b[k] - slack - TOUCH <= a[k + 2]);
    let (Some(whole_a), Some(whole_b)) = (a.iter().map(frame).reduce(union), b.iter().map(frame).reduce(union)) else { return false };
    let a: Vec<(Rect, &Stretch)> = a.iter().map(|s| (frame(s), s)).filter(|s| close(s.0, whole_b)).collect();
    let b: Vec<(Rect, &Stretch)> = b.iter().map(|t| (frame(t), t)).filter(|t| close(t.0, whole_a)).collect();
    if a.len() * b.len() > MANY && slack < SQUARE {
        // An end of one is close to the other.
        let ends_on = |a: &[(Rect, &Stretch)], b: &[(Rect, &Stretch)]| {
            let cells = Cells::new(b.iter().map(|t| *t.1));
            a.iter().flat_map(|s| [s.1 .0, s.1 .1]).any(|p| cells.at(p).any(|k| from_line(p, b[k].1 .0, b[k].1 .1) <= slack))
        };
        return ends_on(&a, &b) || ends_on(&b, &a);
    }
    a.iter().any(|(r, s)| b.iter().filter(|t| close(*r, t.0)).any(|(_, t)| from_line(s.0, t.0, t.1) <= slack || from_line(s.1, t.0, t.1) <= slack || from_line(t.0, s.0, s.1) <= slack || from_line(t.1, s.0, s.1) <= slack))
}

/// Smallest distance of two stretches.
fn between(a: Point, b: Point, c: Point, d: Point) -> f64 {
    let turn = |o: Point, p: Point, q: Point| (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0]) > 0.0;
    if turn(c, d, a) != turn(c, d, b) && turn(a, b, c) != turn(a, b, d) {
        return 0.0;
    }
    from_line(a, c, d).min(from_line(b, c, d)).min(from_line(c, a, b)).min(from_line(d, a, b))
}

fn conductor_width(p: &Path, widths: &BTreeSet<Width>) -> bool {
    p.fill.is_none() && wires::width_of(p).is_some_and(|w| widths.contains(&w))
}

/// Nothing but upright lines as wide as conductors.
fn could_be_wire(p: &Path, widths: &BTreeSet<Width>) -> bool {
    conductor_width(p, widths) && !p.segments.is_empty() && wires::upright(&p.segments)
}

/// Not upright only for a bevelled corner.
fn bevelled_wire(p: &Path, widths: &BTreeSet<Width>, ends: (&Ends, usize)) -> bool {
    if !conductor_width(p, widths) {
        return false;
    }
    let s = wires::without_bevels(&p.segments, Some(ends));
    s != p.segments && wires::upright(&s)
}

fn closed(p: &Path) -> bool {
    let lines: Vec<Stretch> = p.segments.iter().filter_map(is_line).collect();
    lines.len() >= 3 && dist(lines[0].0, lines[lines.len() - 1].1) <= TOUCH
}

/// An open run with level and upright parts: so CAD programs draw conductors.
fn is_run(p: &Path, widths: &BTreeSet<Width>) -> bool {
    could_be_wire(p, widths) && !closed(p) && p.segments.iter().filter_map(is_line).any(|(a, b)| (a[1] - b[1]).abs() <= SKEW) && p.segments.iter().filter_map(is_line).any(|(a, b)| (a[0] - b[0]).abs() <= SKEW)
}

/// An open arrow: its point and the ends of its arms.
fn arrow(p: &Path) -> Option<(Point, [Point; 2])> {
    let [s, t] = &p.segments[..] else { return None };
    let ((a1, b1), (a2, b2)) = (is_line(s)?, is_line(t)?);
    if p.fill.is_some() {
        return None;
    }
    let (x, o1, o2) = [(a1, b1, a2, b2), (a1, b1, b2, a2), (b1, a1, a2, b2), (b1, a1, b2, a2)].into_iter().find(|(x, _, y, _)| dist(*x, *y) <= TOUCH).map(|(x, o1, _, o2)| (x, o1, o2))?;
    let (l1, l2) = (dist(x, o1), dist(x, o2));
    let cos = ((o1[0] - x[0]) * (o2[0] - x[0]) + (o1[1] - x[1]) * (o2[1] - x[1])) / (l1 * l2);
    (ARROW.contains(&l1) && ARROW.contains(&l2) && (l1 - l2).abs() <= 0.2 * l1.max(l2) && (-0.2..=0.97).contains(&cos)).then_some((x, [o1, o2]))
}

/// Makes one path of the arms of an open arrow drawn one after the other as paths of their own, as some printers write
/// each line alone.
pub fn join_arrows(page: &mut Page) {
    let slanted = |p: &Path| only_line(p).is_some_and(|(a, b)| (a[0] - b[0]).abs() > SKEW && (a[1] - b[1]).abs() > SKEW);
    let mut paths = std::mem::take(&mut page.paths).into_iter().peekable();
    while let Some(mut p) = paths.next() {
        let next = paths.next_if(|q| {
            if q.z.abs_diff(p.z) != 1 || p.stroke != q.stroke || p.group != q.group || !slanted(&p) || !slanted(q) {
                return false;
            }
            let both = Path { segments: [&p.segments[..], &q.segments[..]].concat(), ..p.clone() };
            arrow(&both).is_some_and(|(tip, arms)| (0..2).any(|k| (arms[0][k] - arms[1][k]).abs() <= ARM_SKEW && (arms[0][1 - k] + arms[1][1 - k] - 2.0 * tip[1 - k]).abs() <= ARM_SKEW))
        });
        p.segments.extend(next.into_iter().flat_map(|q| q.segments));
        page.paths.push(p);
    }
}

/// Makes one path of a shape that a printer filled first and then drew its outline.
pub fn join_fills(page: &mut Page) {
    let mut paths = std::mem::take(&mut page.paths).into_iter().peekable();
    while let Some(mut p) = paths.next() {
        if let Some(q) = paths.next_if(|q| q.z.abs_diff(p.z) == 1 && p.group == q.group && p.fill.is_some() && p.stroke.is_none() && q.fill.is_none() && q.stroke.is_some() && p.segments == q.segments) {
            p.stroke = q.stroke;
        }
        page.paths.push(p);
    }
}

/// The line of a path, also when it is drawn in several pieces one after the other.
fn one_line(p: &Path) -> Option<Stretch> {
    let lines: Vec<Stretch> = p.segments.iter().map(is_line).collect::<Option<_>>()?;
    let (a, b) = (lines.first()?.0, lines.last()?.1);
    let on = lines.windows(2).all(|w| dist(w[0].1, w[1].0) <= SKEW) && (0..2).any(|k| lines.iter().all(|(p, q)| (p[1 - k] - a[1 - k]).abs() <= SKEW && (q[1 - k] - a[1 - k]).abs() <= SKEW && (q[k] - p[k]) * (b[k] - a[k]) > 0.0));
    on.then_some((a, b))
}

/// Makes square what stands for a joint of conductors: a slant of 45° from the end of one to the side of another becomes
/// the lines over their corner. A printer writes it and the ends of the conductors as paths of their own, on top of
/// the conductors themselves; what lies on another line goes.
pub fn join_nodes(page: &mut Page) {
    let lines: Vec<(usize, Stretch)> = page.paths.iter().enumerate().filter(|(_, p)| p.fill.is_none() && p.stroke.as_ref().is_some_and(|s| s.dash.is_empty())).filter_map(|(k, p)| Some((k, only_line(p)?))).collect();
    let cells = Cells::new(lines.iter().map(|l| l.1));
    let at = |p: Point| cells.at(p).map(|k| &lines[k]);
    let is_upright = |(a, b): Stretch| (a[0] - b[0]).abs() <= SKEW || (a[1] - b[1]).abs() <= SKEW;
    let short = |l: Stretch| (NODE.start() - SKEW..=NODE.end() + SKEW).contains(&dist(l.0, l.1));
    let mut gone: HashSet<usize> = HashSet::new();
    let covered = |a: Point, b: Point, of: usize, gone: &HashSet<usize>| at(a).any(|&(k, (c, d))| k != of && !gone.contains(&k) && page.paths[k].stroke == page.paths[of].stroke && is_upright((c, d)) && from_line(a, c, d) <= SKEW && from_line(b, c, d) <= SKEW);
    let mut made: Vec<(usize, Vec<Segment>)> = Vec::new();
    let mut nodes: Vec<(usize, Point)> = Vec::new();
    for &(k, (a, b)) in &lines {
        let d = [(a[0] - b[0]).abs(), (a[1] - b[1]).abs()];
        if (d[0] - d[1]).abs() > 2.0 * SKEW || !NODE.contains(&d[0]) {
            continue;
        }
        // Lines the slant goes on from: a level one at one end, a plumb one at the other, both towards one corner.
        let touches = |p: Point, corner: Point| at(p).any(|&(i, (c, e))| i != k && is_upright((c, e)) && page.paths[i].stroke == page.paths[k].stroke && dist(c, e) > NODE.end() + SKEW && from_line(p, c, e) <= SKEW && from_line([2.0 * p[0] - corner[0], 2.0 * p[1] - corner[1]], c, e) <= SKEW);
        let corners: Vec<Point> = [[b[0], a[1]], [a[0], b[1]]].into_iter().filter(|c| touches(a, *c) && touches(b, *c)).collect();
        let [corner] = corners[..] else { continue };
        nodes.push((k, corner));
    }
    for &(k, corner) in &nodes {
        let Some((a, b)) = only_line(&page.paths[k]) else { continue };
        let near = |i: usize| page.paths[i].z.abs_diff(page.paths[k].z) <= NODE_ORDER;
        let mut there: Vec<(usize, Stretch)> = at(corner).copied().collect();
        there.sort_by_key(|l| l.0);
        for (i, l) in there {
            if near(i) && is_upright(l) && short(l) && dist(l.0, corner).min(dist(l.1, corner)) <= SKEW && covered(l.0, l.1, i, &gone) {
                gone.insert(i);
            }
        }
        let parts: Vec<Segment> = [(a, corner), (b, corner)].into_iter().filter(|(p, q)| !covered(*p, *q, k, &gone)).map(|(p, q)| Segment::Line(p, q)).collect();
        made.push((k, parts));
    }
    // The corner of two conductors: both short lines lie on them.
    for w in lines.windows(2) {
        let [(i, l), (j, m)] = [w[0], w[1]];
        let meet = [l.0, l.1].into_iter().any(|p| dist(p, m.0).min(dist(p, m.1)) <= SKEW);
        if page.paths[j].z.abs_diff(page.paths[i].z) == 1 && is_upright(l) && is_upright(m) && short(l) && short(m) && meet && covered(l.0, l.1, i, &gone) && covered(m.0, m.1, j, &gone) {
            gone.extend([i, j]);
        }
    }
    for (k, parts) in made {
        if parts.is_empty() {
            continue;
        }
        page.paths[k].segments = parts;
    }
    let mut k = 0;
    page.paths.retain(|_| {
        k += 1;
        !gone.contains(&(k - 1))
    });
}

/// Makes one path of the four sides of a box drawn one after the other as paths of their own.
pub fn join_boxes(page: &mut Page) {
    let corner = |a: Point, b: Point| dist(a, b) <= SKEW;
    let mut gone = HashSet::new();
    // The paths come in the drawing order; the parts of one that was taken apart have the same place in it.
    let lines: Vec<(usize, Stretch)> = page.paths.iter().enumerate().filter(|p| wires::upright(&p.1.segments)).filter_map(|(k, p)| Some((k, only_line(p)?))).filter(|l| dist(l.1 .0, l.1 .1) > TOUCH).collect();
    let cells = Cells::new(lines.iter().map(|l| l.1));
    for &(k, (start, end)) in &lines {
        let p = &page.paths[k];
        if gone.contains(&k) || p.fill.is_some() {
            continue;
        }
        let near = |j: usize| j > k && page.paths[j].z.abs_diff(p.z) <= BOX_ORDER && !gone.contains(&j) && page.paths[j].stroke == p.stroke && page.paths[j].group == p.group;
        // From corner to corner, each side square to the one before.
        let (mut ring, mut at) = (vec![(k, (start, end))], end);
        while ring.len() < 4 {
            let last = ring[ring.len() - 1].1;
            let level = |l: Stretch| (l.0[1] - l.1[1]).abs() <= SKEW;
            let next = cells.at(at).map(|i| lines[i]).filter(|&(j, (a, b))| (corner(a, at) || corner(b, at)) && level((a, b)) != level(last) && ring.iter().all(|r| r.0 != j) && near(j)).min_by_key(|l| l.0);
            let next = next.map(|(j, (a, b))| if corner(a, at) { (j, (a, b)) } else { (j, (b, a)) });
            let Some(next) = next else { break };
            at = next.1 .1;
            ring.push(next);
        }
        if ring.len() == 4 && corner(at, start) {
            gone.extend(ring[1..].iter().map(|r| r.0));
            page.paths[k].segments = ring.into_iter().map(|(_, (a, b))| Segment::Line(a, b)).collect();
        }
    }
    // The sides far apart in the order: a ring of four lines with nothing else at its corners and no dot on it.
    let lines: Vec<(usize, Stretch)> = page.paths.iter().enumerate().filter(|(k, p)| !gone.contains(k) && p.fill.is_none() && wires::upright(&p.segments)).filter_map(|(k, p)| Some((k, only_line(p)?))).filter(|l| dist(l.1 .0, l.1 .1) >= BOX_SIDE).collect();
    let key = |p: Point| ((p[0] * 10.0).round() as i64, (p[1] * 10.0).round() as i64);
    let mut at: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
    for (n, (_, (a, b))) in lines.iter().enumerate() {
        at.entry(key(*a)).or_default().push(n);
        at.entry(key(*b)).or_default().push(n);
    }
    let dots: Vec<Point> = page.paths.iter().filter(|p| wires::is_dot(p)).filter_map(Path::bounds).map(|r| [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]).collect();
    for (n, &(k, (start, end))) in lines.iter().enumerate() {
        if gone.contains(&k) {
            continue;
        }
        let (mut ring, mut tip) = (vec![(n, (start, end))], end);
        while ring.len() < 5 {
            let last = ring[ring.len() - 1].0;
            let [i, j] = at[&key(tip)][..] else { break };
            let next = if i == last { j } else { i };
            let (id, (a, b)) = lines[next];
            if next == last || page.paths[id].stroke != page.paths[k].stroke {
                break;
            }
            let side = if key(a) == key(tip) { (a, b) } else { (b, a) };
            if next == n {
                break;
            }
            tip = side.1;
            ring.push((next, side));
        }
        let level = |l: Stretch| (l.0[1] - l.1[1]).abs() <= SKEW;
        if ring.len() != 4 || key(tip) != key(start) || at[&key(start)].len() != 2 || (0..4).any(|i| level(ring[i].1) == level(ring[(i + 1) % 4].1)) || dots.iter().any(|d| ring.iter().any(|r| from_line(*d, r.1 .0, r.1 .1) <= TOUCH)) {
            continue;
        }
        // The lines of a table end at its frame, those through a device go on as conductors.
        let r = ring.iter().map(|r| [r.1 .0[0].min(r.1 .1[0]), r.1 .0[1].min(r.1 .1[1]), r.1 .0[0].max(r.1 .1[0]), r.1 .0[1].max(r.1 .1[1])]).reduce(union).unwrap_or_default();
        let table = lines.iter().enumerate().any(|(m, &(id, (a, b)))| {
            let k = usize::from(!level((a, b)));
            let across = a[k].min(b[k]) - r[k] <= TOUCH && r[k + 2] - a[k].max(b[k]) <= TOUCH && within([a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])], r, TOUCH);
            let goes_on = |p: Point| at[&key(p)].iter().any(|o| *o != m && !within(page.paths[lines[*o].0].bounds().unwrap_or_default(), r, TOUCH));
            !gone.contains(&id) && ring.iter().all(|s| s.0 != m) && across && r[1 - k] + TOUCH < a[1 - k] && a[1 - k] < r[3 - k] - TOUCH && !goes_on(a) && !goes_on(b)
        });
        if table {
            continue;
        }
        gone.extend(ring[1..].iter().map(|r| lines[r.0].0));
        page.paths[k].segments = ring.into_iter().map(|(_, (a, b))| Segment::Line(a, b)).collect();
    }
    let mut k = 0;
    page.paths.retain(|_| {
        k += 1;
        !gone.contains(&(k - 1))
    });
}

/// `line` goes straight on from the leg of a contact that is one path with its blade: it is its conductor.
fn goes_on(contact: &Path, line: &Path) -> bool {
    let Some((a, b)) = only_line(line) else { return false };
    let Some(k) = crate::strokes::axis((a, b)) else { return false };
    let lines: Vec<Stretch> = contact.segments.iter().filter_map(is_line).collect();
    lines.iter().any(|l| crate::strokes::axis(*l).is_none())
        && lines.iter().filter(|l| crate::strokes::axis(**l) == Some(k)).any(|(c, d)| [(c, d), (d, c)].iter().any(|(end, far)| [(a, b), (b, a)].iter().any(|(p, q)| dist(**end, *p) <= TOUCH && (q[k] - p[k]) * (end[k] - far[k]) > 0.0)))
}

/// `line` is a conductor ending at the open arrow `head`; they are no symbol together.
fn ends_in_arrow(head: &Path, line: &Path, widths: &BTreeSet<Width>) -> bool {
    let (Some((x, arms)), Some((a, b))) = (arrow(head), only_line(line)) else { return false };
    let long = dist(a, b);
    if !could_be_wire(line, widths) || long < ARROW_LINE || dist(a, x).min(dist(b, x)) > TOUCH {
        return false;
    }
    let d = [(b[0] - a[0]) / long, (b[1] - a[1]) / long];
    let [q1, q2] = arms.map(|o| (o[1] - x[1]) * d[0] - (o[0] - x[0]) * d[1]);
    let [l1, l2] = arms.map(|o| (o[0] - x[0]) * d[0] + (o[1] - x[1]) * d[1]);
    q1 * q2 < 0.0 && l1 * l2 > 0.0 && (q1.abs() - q2.abs()).abs() <= 0.2
}

/// The small circle of a terminal; its middle.
fn terminal_circle(p: &Path) -> Option<Point> {
    let r = p.bounds()?;
    let (w, h) = (r[2] - r[0], r[3] - r[1]);
    if !(w > 0.0 && h > 0.0 && w <= TERMINAL && h <= TERMINAL && (w - h).abs() <= 0.2 * w.max(h)) {
        return None;
    }
    let round = p.segments.iter().all(|s| matches!(s, Segment::Circle { .. } | Segment::Arc { .. } | Segment::Bezier(_)));
    let whole = p.segments.iter().any(|s| matches!(s, Segment::Circle { .. }));
    // Arcs may run against the way of the path.
    let ends: Vec<Point> = p.segments.iter().filter_map(Segment::ends).flat_map(|(a, b)| [a, b]).collect();
    let back = || ends.iter().enumerate().all(|(i, a)| ends.iter().enumerate().any(|(j, b)| i != j && (i / 2 != j / 2 || p.segments.len() == 1) && dist(*a, *b) <= TOUCH));
    (round && (whole || back())).then_some([(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0])
}

/// The end of a conductor meets the graphics: a line of the symbol goes on outwards in the same
/// line, or the conductor ends squarely on an edge. Touching a slant, as the blade of a contact, it
/// is a part of the symbol itself.
fn meets(p: Point, dir: Dir, graphics: &[Stretch]) -> bool {
    let d = dir.vector();
    graphics.iter().any(|&(a, b)| {
        let v = [b[0] - a[0], b[1] - a[1]];
        let long = v[0].hypot(v[1]);
        if long < 1e-9 || from_line(p, a, b) > REACH {
            return false;
        }
        let across = (v[0] * d[1] - v[1] * d[0]).abs() / long;
        let far = if dist(p, a) >= dist(p, b) { a } else { b };
        across >= 0.999 || across <= 0.05 && (p[0] - far[0]) * d[0] + (p[1] - far[1]) * d[1] > REACH
    })
}

/// A conductor goes on as a slanted line to the circle of a motor, both one path.
fn meets_slant(p: Point, dir: Dir, path: &Path) -> bool {
    let d = dir.vector();
    path.segments.iter().any(|s| matches!(s, Segment::Circle { .. }))
        && path.segments.iter().any(|s| match s {
            Segment::Line(a, b) => [(a, b), (b, a)].iter().any(|(end, far)| dist(**end, p) <= TOUCH && (p[0] - far[0]) * d[0] + (p[1] - far[1]) * d[1] > REACH),
            _ => false,
        })
}

pub fn meet(a: Rect, b: Rect) -> bool {
    a[0] - TOUCH <= b[2] && b[0] - TOUCH <= a[2] && a[1] - TOUCH <= b[3] && b[1] - TOUCH <= a[3]
}

fn size(r: Rect) -> f64 {
    (r[2] - r[0]).max(r[3] - r[1])
}

fn area(r: Rect) -> f64 {
    (r[2] - r[0]) * (r[3] - r[1])
}

struct Sheet<'a> {
    page: &'a Page,
    paths: Vec<(usize, &'a Path)>,
    frames: Vec<Option<Rect>>,
    widths: &'a BTreeSet<Width>,
}

impl Sheet<'_> {
    fn frame(&self, ids: &[usize]) -> Rect {
        ids.iter().filter_map(|i| self.frames[*i]).reduce(union).unwrap_or_default()
    }

    fn graphics(&self, ids: &[usize]) -> Vec<Stretch> {
        ids.iter().flat_map(|i| all_stretches(&self.page.paths[*i])).collect()
    }

    fn z(&self, id: usize) -> usize {
        self.page.paths[id].z
    }

    /// Small enough to be a device and not the frame of a sheet or a place.
    fn box_sized(&self, r: Rect) -> bool {
        area(r) < BOX_AREA * self.page.width * self.page.height
    }

    fn wires(&self, without: &HashSet<usize>) -> Wiring {
        wires::recognise(&self.paths, &self.page.texts, self.widths, without)
    }

    /// Paths that follow each other and touch, in the drawing order.
    fn bundles(&self) -> Vec<Vec<usize>> {
        let mut ids: Vec<usize> = (0..self.page.paths.len()).filter(|i| self.frames[*i].is_some()).collect();
        ids.sort_by_key(|i| self.z(*i));
        let path = |k: usize| &self.page.paths[ids[k]];
        let frame = |k: usize| self.frames[ids[k]].unwrap_or_default();
        let alone: Vec<bool> = (0..ids.len()).map(|k| is_run(path(k), self.widths) || wires::is_dot(path(k))).collect();
        let plain: Vec<bool> = (0..ids.len()).map(|k| could_be_wire(path(k), self.widths)).collect();
        let graphics: Vec<Vec<Stretch>> = (0..ids.len()).map(|k| all_stretches(path(k))).collect();
        let frames: Vec<Rect> = (0..ids.len()).map(frame).collect();
        let mut hull = frames.clone();
        let mut same = Groups::new(ids.len());
        for i in (0..ids.len()).filter(|i| !alone[*i]) {
            for j in i + 1..ids.len() {
                let apart = self.z(ids[j]) - self.z(ids[i]);
                if apart > ORDER {
                    break;
                }
                // What is farther apart than any gap within a symbol; most are.
                let (a, b) = (frames[i], frames[j]);
                if alone[j] || (0..2).any(|k| a[k] - NEIGHBOUR_GAP > b[k + 2] || b[k] - NEIGHBOUR_GAP > a[k + 2]) {
                    continue;
                }
                let (ri, rj) = (same.find(i), same.find(j));
                if ri == rj {
                    continue;
                }
                let both = union(hull[ri], hull[rj]);
                if size(both) > SYMBOL_SIZE {
                    continue;
                }
                // Lines of symbols touch exactly, conductors often end just before them.
                let mut slack = if plain[i] || plain[j] { TOUCH } else { PATHS_TOUCH };
                if apart <= NEIGHBOUR_ORDER && size(a) <= NEIGHBOUR_SIZE && size(b) <= NEIGHBOUR_SIZE {
                    slack = NEIGHBOUR_GAP;
                }
                if a[0] - slack > b[2] || b[0] - slack > a[2] || a[1] - slack > b[3] || b[1] - slack > a[3] {
                    continue;
                }
                if goes_on(path(i), path(j)) || goes_on(path(j), path(i)) || ends_in_arrow(path(i), path(j), self.widths) || ends_in_arrow(path(j), path(i), self.widths) || !touching(&graphics[i], &graphics[j], slack) {
                    continue;
                }
                same.join(ri, rj);
                hull[ri.min(rj)] = both;
            }
        }
        let mut out: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (k, id) in ids.iter().enumerate() {
            out.entry(same.find(k)).or_default().push(*id);
        }
        self.interleaved(self.with_bars(self.with_lines_through(out.into_values().flat_map(|g| self.without_conductors(g)).flat_map(|g| self.beyond_terminal(g)).collect())))
    }

    /// Parts of one symbol: they touch and were drawn by turns.
    fn interleaved(&self, mut groups: Vec<Vec<usize>>) -> Vec<Vec<usize>> {
        let span = |g: &[usize]| (g.iter().map(|i| self.z(*i)).min().unwrap_or(0), g.iter().map(|i| self.z(*i)).max().unwrap_or(0));
        // By their first path, so that only those that begin before the end of one are looked at.
        groups.sort_by_key(|g| span(g).0);
        let mut parts: Vec<_> = groups.iter().enumerate().filter(|g| g.1.len() > 1).map(|(k, g)| (k, span(g), self.frame(g), self.graphics(g))).collect();
        let mut a = 0;
        while a < parts.len() {
            let (own, from, end) = (parts[a].0, parts[a].2, parts[a].1 .1);
            let more = (a + 1..parts.len()).take_while(|b| parts[*b].1 .0 < end).find(|b| {
                let (_, _, r, graphics) = &parts[*b];
                meet(from, *r) && size(union(from, *r)) <= SYMBOL_SIZE && touching(&parts[a].3, graphics, SKEW)
            });
            let Some(b) = more else {
                a += 1;
                continue;
            };
            let (other, (_, last), r, graphics) = parts.remove(b);
            let taken = std::mem::take(&mut groups[other]);
            groups[own].extend(taken);
            parts[a].1 .1 = end.max(last);
            parts[a].2 = union(from, r);
            parts[a].3.extend(graphics);
        }
        groups.retain(|g| !g.is_empty());
        groups
    }

    /// The groups by the place of their paths in the drawing order.
    fn by_order(&self, groups: &[Vec<usize>]) -> BTreeMap<usize, Vec<(usize, usize)>> {
        let mut out: BTreeMap<usize, Vec<(usize, usize)>> = BTreeMap::new();
        for (g, i) in groups.iter().enumerate().flat_map(|(g, ids)| ids.iter().map(move |i| (g, *i))) {
            out.entry(self.z(i)).or_default().push((g, i));
        }
        out
    }

    /// The bar a contact rests on: a short upright line drawn next to its blade, which passes through it.
    fn with_bars(&self, mut groups: Vec<Vec<usize>>) -> Vec<Vec<usize>> {
        let line = |i: usize| only_line(&self.page.paths[i]);
        let slanted = |(a, b): Stretch| (a[0] - b[0]).abs() > SKEW && (a[1] - b[1]).abs() > SKEW;
        // Blades stay in their group.
        let order = self.by_order(&groups);
        for g in 0..groups.len() {
            let [bar] = groups[g][..] else { continue };
            let Some((a, b)) = line(bar).filter(|l| !slanted(*l) && dist(l.0, l.1) <= BLADE) else { continue };
            let near = order.range(self.z(bar).saturating_sub(BOX_ORDER)..=self.z(bar) + BOX_ORDER).flat_map(|o| o.1);
            let through = |i: usize| line(i).is_some_and(|(c, d)| slanted((c, d)) && dist(c, d) <= BLADE && between(a, b, c, d) <= SKEW && [a, b].iter().all(|p| from_line(*p, c, d) > TOUCH) && [c, d].iter().all(|p| from_line(*p, a, b) > TOUCH));
            if let Some(t) = near.filter(|(t, i)| *t != g && through(*i)).map(|(t, _)| *t).min() {
                groups[g].clear();
                groups[t].push(bar);
            }
        }
        groups.retain(|g| !g.is_empty());
        groups
    }

    /// The line through the body of a fuse touches it with no end: drawn with the body and hardly longer, it is a part
    /// of the symbol.
    fn with_lines_through(&self, mut groups: Vec<Vec<usize>>) -> Vec<Vec<usize>> {
        let mut frames: Vec<Rect> = groups.iter().map(|g| self.frame(g)).collect();
        let through = |(a, b): Stretch, g: &[usize], r: Rect| {
            let k = usize::from((a[0] - b[0]).abs() <= SKEW);
            let (from, to) = (a[k].min(b[k]), a[k].max(b[k]));
            let ahead = [r[k] - from, to - r[k + 2]];
            if size(r) > NEIGHBOUR_SIZE || !ahead.iter().all(|d| (0.0..=*LEG.end()).contains(d)) {
                return false;
            }
            let graphics = self.graphics(g);
            let crossed = |at: f64| graphics.iter().any(|s| (s.0[k] - at).abs() <= SKEW && (s.1[k] - at).abs() <= SKEW && between(a, b, s.0, s.1) == 0.0);
            crossed(r[k]) && crossed(r[k + 2])
        };
        let mut order = self.by_order(&groups);
        for n in 0..groups.len() {
            let [id] = groups[n][..] else { continue };
            let path = &self.page.paths[id];
            let Some(line) = only_line(path).filter(|_| could_be_wire(path, self.widths)) else { continue };
            let near: BTreeSet<usize> = order.range(self.z(id).saturating_sub(BOX_ORDER)..=self.z(id) + BOX_ORDER).flat_map(|o| o.1).map(|o| o.0).filter(|g| *g != n).collect();
            if let Some(g) = near.into_iter().find(|g| through(line, &groups[*g], frames[*g])) {
                order.entry(self.z(id)).or_default().iter_mut().filter(|o| o.1 == id).for_each(|o| o.0 = g);
                groups[g].push(id);
                frames[g] = self.frame(&groups[g]);
                groups[n].clear();
            }
        }
        groups.retain(|g| !g.is_empty());
        groups
    }

    /// Printers that write each line alone draw conductors right after the symbol they lead to. A line longer than a
    /// leg that nothing but its ends holds, and without which the bundle falls apart there, is a conductor.
    fn without_conductors(&self, ids: Vec<usize>) -> Vec<Vec<usize>> {
        let path = |i: usize| &self.page.paths[i];
        let long: Vec<(usize, Stretch)> = ids.iter().filter(|i| could_be_wire(path(**i), self.widths)).filter_map(|i| Some((*i, one_line(path(*i))?))).filter(|(_, l)| dist(l.0, l.1) > *LEG.end()).collect();
        if long.is_empty() || ids.len() < 2 {
            return vec![ids];
        }
        let graphics: Vec<Vec<Stretch>> = ids.iter().map(|i| all_stretches(path(*i))).collect();
        let pairs: Vec<(usize, usize)> = (0..ids.len()).flat_map(|i| (i + 1..ids.len()).map(move |j| (i, j))).filter(|(i, j)| touching(&graphics[*i], &graphics[*j], PATHS_TOUCH)).collect();
        let mut free = HashSet::new();
        for (id, (a, b)) in long {
            let others: Vec<usize> = (0..ids.len()).filter(|k| ids[*k] != id).collect();
            let near = |k: usize, p: Point| graphics[k].iter().any(|s| from_line(p, s.0, s.1) <= PATHS_TOUCH);
            // Something of the bundle on the line itself, away from its ends.
            let held = others.iter().any(|k| graphics[*k].iter().any(|s| between(a, b, s.0, s.1) <= TOUCH) && !near(*k, a) && !near(*k, b));
            if held {
                continue;
            }
            let mut same = Groups::new(ids.len());
            for &(i, j) in pairs.iter().filter(|(i, j)| ids[*i] != id && ids[*j] != id) {
                same.join(i, j);
            }
            let at = |p: Point| others.iter().copied().filter(|k| near(*k, p)).collect::<Vec<_>>();
            let (at_a, at_b) = (at(a), at(b));
            let joined = at_a.iter().any(|i| at_b.iter().any(|j| same.find(*i) == same.find(*j)));
            if !joined {
                free.insert(id);
            }
        }
        if free.is_empty() {
            return vec![ids];
        }
        let rest: Vec<usize> = (0..ids.len()).filter(|k| !free.contains(&ids[*k])).collect();
        let mut same = Groups::new(ids.len());
        for (i, j) in pairs.into_iter().filter(|(i, j)| !free.contains(&ids[*i]) && !free.contains(&ids[*j])) {
            same.join(i, j);
        }
        let mut out: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for k in rest {
            out.entry(same.find(k)).or_default().push(ids[k]);
        }
        out.into_values().chain(free.into_iter().map(|i| vec![i])).collect()
    }

    /// The lines of a terminal begin at its circle; what goes on from them is a conductor, however short.
    fn beyond_terminal(&self, ids: Vec<usize>) -> Vec<Vec<usize>> {
        let circles: Vec<usize> = ids.iter().copied().filter(|i| self.page.paths[*i].fill.is_none() && terminal_circle(&self.page.paths[*i]).is_some()).collect();
        let [circle] = circles[..] else { return vec![ids] };
        if ids.iter().any(|i| *i != circle && !(could_be_wire(&self.page.paths[*i], self.widths) && only_line(&self.page.paths[*i]).is_some())) {
            return vec![ids];
        }
        let edge = all_stretches(&self.page.paths[circle]);
        let (own, rest): (Vec<usize>, Vec<usize>) = ids.into_iter().partition(|i| *i == circle || touching(&edge, &all_stretches(&self.page.paths[*i]), PATHS_TOUCH));
        [own].into_iter().chain(rest.into_iter().map(|i| vec![i])).collect()
    }

    /// The symbols among the bundles, and dashed lines, which stay graphics.
    fn symbols(&self) -> (Vec<Symbol>, HashSet<usize>) {
        let (mut out, mut dashes, mut boxes) = (Vec::new(), HashSet::new(), Vec::new());
        let ends = Ends::of(&self.paths);
        for g in self.bundles() {
            let path = |i: &usize| &self.page.paths[*i];
            if g.len() == 1 && is_run(path(&g[0]), self.widths) {
                continue;
            }
            let plain: Vec<usize> = g.iter().copied().filter(|i| could_be_wire(path(i), self.widths)).collect();
            let bevelled: Vec<usize> = g.iter().copied().filter(|i| !plain.contains(i) && bevelled_wire(path(i), self.widths, (&ends, *i))).collect();
            let graphics = plain.len() + bevelled.len() < g.len();
            let r = self.frame(&g);
            let symbol = Symbol { paths: g, plain, bevelled, ..Symbol::default() };
            if graphics || symbol.paths.len() >= 3 && size(r) <= PLAIN_SIZE || symbol.plain.iter().any(|i| closed(path(i))) {
                let straight = (r[2] - r[0]).min(r[3] - r[1]) <= 0.05 && !graphics;
                if !straight {
                    out.push(symbol);
                } else if self.gaps(&symbol.paths) {
                    dashes.extend(symbol.paths);
                }
            } else if self.is_box(&symbol.paths) {
                boxes.push((symbol, false));
            } else if symbol.bevelled.is_empty() {
                if let Some(paths) = self.box_with_legs(&symbol.paths) {
                    boxes.push((Symbol { plain: paths.clone(), paths, ..Symbol::default() }, true));
                }
            }
        }
        if !boxes.is_empty() {
            // A box of single lines is a symbol only when none of them would be a conductor.
            let w = self.wires(&excluded(&out));
            for (b, legs) in boxes {
                let of = |k: &usize| w.wires[*k].paths.iter().any(|p| b.paths.contains(p));
                let hit: Vec<usize> = (0..w.wires.len()).filter(of).collect();
                let hull = self.frame(&b.paths);
                let inside = || hit.iter().flat_map(|k| &w.nets[w.net_of[*k]].wires).all(|k| holds(hull, w.wires[*k].a, BOX_EDGE) && holds(hull, w.wires[*k].b, BOX_EDGE));
                if if legs { inside() } else { hit.is_empty() } {
                    out.push(b);
                }
            }
        }
        self.outlines(&mut out);
        self.inward(&mut out);
        (out, dashes)
    }

    /// Lines that begin on the outline of a device and run into it are a part of the device: conductors end there or
    /// go on across it.
    fn inward(&self, symbols: &mut [Symbol]) {
        let mut taken = excluded(symbols);
        for s in symbols.iter_mut().filter(|s| self.is_device_box(s)) {
            let r = self.frame(&s.paths);
            for (i, p) in &self.paths {
                let Some((a, b)) = only_line(p).filter(|_| !taken.contains(i) && could_be_wire(p, self.widths)) else { continue };
                let starts = |a: Point, b: Point| {
                    let k = usize::from((a[0] - b[0]).abs() <= SKEW);
                    let from = if b[k] > a[k] { r[k] } else { r[k + 2] };
                    let to = r[k] + r[k + 2] - from;
                    let beyond = (b[k] - to) * (to - from).signum();
                    (a[k] - from).abs() <= TOUCH && beyond <= *LEG.end() && r[1 - k] + TOUCH < a[1 - k] && a[1 - k] < r[3 - k] - TOUCH
                };
                if starts(a, b) || starts(b, a) {
                    s.take(*i);
                    taken.insert(*i);
                }
            }
        }
    }

    /// The pieces of a straight line have gaps.
    fn gaps(&self, ids: &[usize]) -> bool {
        let r = self.frame(ids);
        let k = usize::from(r[3] - r[1] > 0.05);
        let mut parts: Vec<(f64, f64)> = ids.iter().filter_map(|i| self.frames[*i]).map(|f| (f[k], f[k + 2])).collect();
        parts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let mut to = parts[0].1;
        parts[1..].iter().any(|p| {
            let gap = p.0 - to > TOUCH;
            to = to.max(p.1);
            gap
        })
    }

    /// The lines of paths that consist of nothing else, as rectangles without width or height.
    fn upright_lines(&self, ids: &[usize]) -> Option<Vec<(usize, Rect)>> {
        let mut out = Vec::new();
        for &i in ids {
            for s in &self.page.paths[i].segments {
                let (a, b) = is_line(s)?;
                if (a[0] - b[0]).abs() > 0.05 && (a[1] - b[1]).abs() > 0.05 {
                    return None;
                }
                out.push((i, s.bounds()));
            }
        }
        Some(out)
    }

    /// Only upright lines, four of them the whole hull.
    fn is_box(&self, ids: &[usize]) -> bool {
        let Some(lines) = self.upright_lines(ids) else { return false };
        let [x0, y0, x1, y1] = self.frame(ids);
        let there = |r: Rect| lines.iter().any(|(_, l)| (0..4).all(|k| (l[k] - r[k]).abs() <= 0.2));
        lines.len() >= 4 && x1 - x0 >= BOX_SIDE && y1 - y0 >= BOX_SIDE && there([x0, y0, x1, y0]) && there([x0, y1, x1, y1]) && there([x0, y0, x0, y1]) && there([x1, y0, x1, y1])
    }

    /// A box of single lines with short legs out of it: the paths of the box.
    fn box_with_legs(&self, ids: &[usize]) -> Option<Vec<usize>> {
        if ids.iter().any(|i| self.page.paths[*i].segments.len() != 1) {
            return None;
        }
        let lines = self.upright_lines(ids)?;
        let level: Vec<Rect> = lines.iter().map(|l| l.1).filter(|r| r[3] - r[1] <= 0.05).collect();
        let steep: Vec<Rect> = lines.iter().map(|l| l.1).filter(|r| r[2] - r[0] <= 0.05).collect();
        if level.len() < 2 || steep.len() < 2 {
            return None;
        }
        // The longest lines both ways make the hull.
        let hull = |all: &[Rect], k: usize| {
            let long = all.iter().map(|r| r[k + 2] - r[k]).fold(0.0, f64::max);
            let ends = all.iter().filter(|r| r[k + 2] - r[k] >= long - 0.2);
            ends.fold((f64::MAX, f64::MIN), |e, r| (e.0.min(r[k]), e.1.max(r[k + 2])))
        };
        let ((x0, x1), (y0, y1)) = (hull(&level, 0), hull(&steep, 1));
        // An edge may consist of several pieces.
        let covered = |all: &[Rect], k: usize, at: f64, from: f64, to: f64| {
            let mut parts: Vec<(f64, f64)> = all.iter().filter(|r| (r[1 - k] - at).abs() <= 0.2).map(|r| (r[k], r[k + 2])).collect();
            parts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let end = parts.iter().try_fold(from, |end, p| (p.0 <= end + 0.2).then_some(end.max(p.1)));
            end.is_some_and(|e| e >= to - 0.2)
        };
        if x1 - x0 < BOX_SIDE || y1 - y0 < BOX_SIDE || !(covered(&level, 0, y0, x0, x1) && covered(&level, 0, y1, x0, x1) && covered(&steep, 1, x0, y0, y1) && covered(&steep, 1, x1, y0, y1)) {
            return None;
        }
        let near = |a: f64, b: f64| (a - b).abs() <= 0.2;
        let (inner, legs): (Vec<_>, Vec<_>) = lines.into_iter().partition(|(_, l)| within(*l, [x0, y0, x1, y1], BOX_EDGE));
        let leg = |l: Rect| {
            let on = if l[2] - l[0] <= 0.05 { x0 < l[0] && l[0] < x1 && (near(l[1], y1) || near(l[3], y0)) } else { y0 < l[1] && l[1] < y1 && (near(l[0], x1) || near(l[2], x0)) };
            on && size(l) <= *LEG.end()
        };
        (!legs.is_empty() && legs.iter().all(|(_, l)| leg(*l))).then(|| inner.into_iter().map(|l| l.0).collect())
    }

    /// Adds the outlines of devices larger than a symbol, drawn in pieces: upright lines and small
    /// round corners, end to end in a closed ring.
    fn outlines(&self, symbols: &mut Vec<Symbol>) {
        let mut pieces: Vec<(usize, Point, Point)> = Vec::new();
        for (i, p) in &self.paths {
            let (Some(r), Some(s)) = (self.frames[*i], &p.stroke) else { continue };
            if p.fill.is_some() || !s.dash.is_empty() || is_run(p, self.widths) {
                continue;
            }
            let round = p.segments.iter().all(|s| matches!(s, Segment::Arc { .. } | Segment::Bezier(_)));
            if !(only_line(p).is_some() && (r[2] - r[0]).min(r[3] - r[1]) <= 0.05 || round && size(r) <= CORNER) {
                continue;
            }
            if let (Some((a, _)), Some((_, b))) = (p.segments[0].ends(), p.segments[p.segments.len() - 1].ends()) {
                pieces.push((*i, a, b));
            }
        }
        let key = |p: Point| ((p[0] * 10.0).round() as i64, (p[1] * 10.0).round() as i64);
        let mut at: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
        for (k, (_, a, b)) in pieces.iter().enumerate() {
            at.entry(key(*a)).or_default().push(k);
            at.entry(key(*b)).or_default().push(k);
        }
        let mut same = Groups::new(pieces.len());
        for ks in at.values() {
            for k in &ks[1..] {
                same.join(ks[0], *k);
            }
        }
        let mut rings: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for k in 0..pieces.len() {
            rings.entry(same.find(k)).or_default().push(k);
        }
        for ring in rings.into_values().filter(|r| r.len() >= 4) {
            let closed = ring.iter().all(|k| [pieces[*k].1, pieces[*k].2].into_iter().all(|p| at[&key(p)].len() == 2));
            let ids: Vec<usize> = ring.iter().map(|k| pieces[*k].0).collect();
            let r = self.frame(&ids);
            if !closed || size(r) <= SYMBOL_SIZE || !self.box_sized(r) {
                continue;
            }
            for s in symbols.iter_mut() {
                for list in [&mut s.paths, &mut s.plain, &mut s.bevelled] {
                    list.retain(|i| !ids.contains(i));
                }
            }
            let round = ids.iter().any(|i| only_line(&self.page.paths[*i]).is_none());
            symbols.push(Symbol { plain: ids.clone(), paths: ids, outline: true, round, ..Symbol::default() });
        }
        symbols.retain(|s| !s.paths.is_empty());
    }

    /// A closed, solid path larger than a symbol but small against the sheet: what lies in it belongs
    /// to a device.
    fn is_device_box(&self, s: &Symbol) -> bool {
        let [i] = s.paths[..] else { return s.round };
        let p = &self.page.paths[i];
        s.round || closed(p) && p.stroke.as_ref().is_some_and(|s| s.dash.is_empty()) && self.box_sized(self.frame(&s.paths))
    }

    /// Nets lying wholly in one symbol are a part of it. Those in the box of a device that may be
    /// wires are returned.
    fn inner_nets(&self, symbols: &mut [Symbol], w: &mut Wiring) -> Vec<Rect> {
        let mut doubtful = Vec::new();
        for _ in 0..3 {
            let hulls: Vec<Rect> = symbols.iter().map(|s| self.frame(&s.paths)).map(|r| [r[0] - 0.5, r[1] - 0.5, r[2] + 0.5, r[3] + 0.5]).collect();
            let boxes: Vec<bool> = symbols.iter().map(|s| self.is_device_box(s)).collect();
            let mut without = excluded(symbols);
            let mut found = false;
            for n in &w.nets {
                let ids: BTreeSet<usize> = n.wires.iter().flat_map(|k| w.wires[*k].paths.iter().copied()).collect();
                let frames: Vec<Rect> = ids.iter().filter_map(|i| self.frames[*i]).collect();
                let k = hulls.iter().enumerate().position(|(k, h)| (size(*h) <= SYMBOL_SIZE + 1.0 || boxes[k]) && frames.iter().all(|r| within(*r, *h, 0.0)));
                let Some(k) = k else { continue };
                if boxes[k] && !inner_life(n, &hulls, k, &boxes) {
                    doubtful.push(wires::extent(n, &w.wires));
                }
                for i in ids {
                    if without.insert(i) {
                        symbols[k].take(i);
                        found = true;
                    }
                }
            }
            if !found {
                break;
            }
            *w = self.wires(&without);
        }
        doubtful
    }

    /// The symbol is a terminal and one of its lines ends there already.
    fn leg_ends(&self, s: &Symbol, p: Point) -> bool {
        let path = |i: &usize| &self.page.paths[*i];
        let circles = s.paths.iter().filter(|i| terminal_circle(path(i)).is_some()).count();
        circles == 1 && s.paths.iter().filter_map(|i| only_line(path(i))).any(|(a, b)| dist(a, p).min(dist(b, p)) <= TOUCH)
    }

    /// Gives symbols their legs: a short straight path of its own out of the symbol that one
    /// conductor of another path goes on from. The connection is at its outer end. A line with a number
    /// is a wire.
    fn legs(&self, symbols: &mut [Symbol], w: &Wiring) -> bool {
        let key = |p: Point| ((p[0] * 10.0).round() as i64, (p[1] * 10.0).round() as i64);
        let mut at: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (k, l) in w.wires.iter().enumerate() {
            at.entry(key(l.a)).or_default().push(k);
            at.entry(key(l.b)).or_default().push(k);
        }
        let graphics: Vec<Vec<Stretch>> = symbols.iter().map(|s| self.graphics(&s.paths)).collect();
        let frames: Vec<Rect> = symbols.iter().map(|s| self.frame(&s.paths)).collect();
        let mut without = excluded(symbols);
        let mut found = false;
        for e in &w.ends {
            let l = &w.wires[e.wire];
            let [id] = l.paths[..] else { continue };
            if !l.texts.is_empty() || without.contains(&id) || self.page.paths[id].segments.len() != 1 || !LEG.contains(&dist(l.a, l.b)) {
                continue;
            }
            let (p, outer) = (e.at, if dist(l.a, e.at) < dist(l.b, e.at) { l.b } else { l.a });
            let mut shapes = HashSet::new();
            let next: Vec<usize> = at[&key(outer)].iter().copied().filter(|k| *k != e.wire && shapes.insert(shape(&w.wires[*k]))).collect();
            let [next] = next[..] else { continue };
            let next = &w.wires[next];
            let steep = (l.a[0] - l.b[0]).abs() < 0.05;
            let axis = usize::from(!steep);
            if next.paths.contains(&id) || (next.a[axis] - next.b[axis]).abs() >= 0.05 {
                continue;
            }
            // Drawn with the symbol and apart from the conductor.
            let far = |ids: &[usize], order: usize| ids.iter().all(|i| self.z(*i).abs_diff(self.z(id)) > order);
            let apart = far(&next.paths, ORDER);
            for (k, s) in symbols.iter_mut().enumerate() {
                let r = frames[k];
                if size(r) > SYMBOL_SIZE && !self.box_sized(r) || far(&s.paths, 2 * ORDER) || !holds(r, p, 1.0) {
                    continue;
                }
                // Within the open gap of a contact its blade stands beside the leg.
                let (m, q) = (1 - axis, axis);
                let inside = r[m] + 0.1 < p[m] && p[m] < r[m + 2] - 0.1 && r[q] - 0.1 <= p[q] && p[q] <= r[q + 2] + 0.1;
                // Unless the symbol has a leg there already.
                let over_gap = || !meets(p, e.dir, &graphics[k]) && graphics[k].iter().flat_map(|(u, v)| [(u, v), (v, u)]).any(|(u, v)| {
                    let away = (v[q] - p[q]).abs();
                    (u[q] - p[q]).abs() <= TOUCH && (SKEW..=BLADE).contains(&away) && (v[m] - p[m]).abs() <= BLADE_TIP && (u[m] - p[m]) * (p[m] - outer[m]) > 0.0 && (u[m] - p[m]).abs() > BLADE_TIP
                });
                if apart && (meets(p, e.dir, &graphics[k]) && !self.leg_ends(s, p) || inside && !holds(r, outer, 0.0)) || !far(&s.paths, NEIGHBOUR_ORDER) && over_gap() {
                    s.take(id);
                    s.legs.push(id);
                    without.insert(id);
                    found = true;
                    break;
                }
            }
        }
        found
    }

    /// Boxes of single lines, one of them in a symbol: a net that only goes round between two corners
    /// of the same side is the rest of the outline.
    fn box_edges(&self, symbols: &mut [Symbol], w: &Wiring) -> bool {
        let mut ends: BTreeMap<usize, Vec<&End>> = BTreeMap::new();
        for e in &w.ends {
            ends.entry(w.net_of[e.wire]).or_default().push(e);
        }
        let mut without = excluded(symbols);
        let mut found = false;
        for (n, ends) in ends {
            let [a, b] = ends[..] else { continue };
            let d = a.dir.vector();
            if a.dir != b.dir || dist(a.at, b.at) < 1.0 || ((b.at[0] - a.at[0]) * d[0] + (b.at[1] - a.at[1]) * d[1]).abs() > 0.05 {
                continue;
            }
            let ids: BTreeSet<usize> = w.nets[n].wires.iter().flat_map(|k| w.wires[*k].paths.iter().copied()).collect();
            if ids.iter().any(|i| without.contains(i)) {
                continue;
            }
            let corner = |r: Rect, p: Point| [[r[0], r[1]], [r[2], r[1]], [r[0], r[3]], [r[2], r[3]]].into_iter().any(|q| dist(p, q) <= REACH);
            if let Some(s) = symbols.iter_mut().find(|s| { let r = self.frame(&s.paths); corner(r, a.at) && corner(r, b.at) }) {
                for i in ids {
                    s.take(i);
                    without.insert(i);
                }
                found = true;
            }
        }
        found
    }

    /// The middles of the open terminal circles of a symbol.
    fn middles(&self, s: &Symbol) -> Vec<Point> {
        s.paths.iter().map(|i| &self.page.paths[*i]).filter(|p| p.fill.is_none()).filter_map(terminal_circle).collect()
    }
}

/// The paths of symbols that are no conductors.
fn excluded(symbols: &[Symbol]) -> HashSet<usize> {
    symbols.iter().flat_map(|s| s.plain.iter().chain(&s.bevelled)).copied().collect()
}

fn shape(w: &wires::Wire) -> [i64; 4] {
    let (a, b) = if (w.a[0], w.a[1]) <= (w.b[0], w.b[1]) { (w.a, w.b) } else { (w.b, w.a) };
    [a[0], a[1], b[0], b[1]].map(|v| (v * 10.0).round() as i64)
}

/// A net in the box of a device goes out from one symbol only or joins small parts only.
fn inner_life(n: &wires::Net, hulls: &[Rect], k: usize, boxes: &[bool]) -> bool {
    let inner = |j: &usize| *j != k && within(hulls[*j], hulls[k], 0.0);
    let hit: Vec<usize> = (0..hulls.len()).filter(inner).filter(|j| n.ends.iter().any(|p| holds(hulls[*j], *p, 0.0))).collect();
    hit.len() == 1 || !hit.is_empty() && hit.iter().all(|j| boxes[*j] || size(hulls[*j]) - 1.0 <= INNER_SIZE)
}

/// Loose ends, and the places where only a piece and its double end.
fn ends_with_doubles(w: &Wiring) -> Vec<End> {
    let mut out = w.ends.clone();
    for n in w.nodes.iter().filter(|n| n.kind != NodeKind::Dot && n.wires.len() >= 2) {
        let first = shape(&w.wires[n.wires[0]]);
        if n.wires.iter().any(|k| shape(&w.wires[*k]) != first) {
            continue;
        }
        let l = &w.wires[n.wires[0]];
        let other = if dist(l.a, n.at) < dist(l.b, n.at) { l.b } else { l.a };
        let d = [other[0] - n.at[0], other[1] - n.at[1]];
        let dir = match (d[0].abs() > d[1].abs(), d[0] > 0.0, d[1] > 0.0) {
            (true, true, _) => Dir::Right,
            (true, false, _) => Dir::Left,
            (false, _, true) => Dir::Down,
            (false, _, false) => Dir::Up,
        };
        out.push(End { wire: n.wires[0], at: n.at, dir });
    }
    out
}

fn m3(m: Point) -> (i64, i64) {
    ((m[0] * 1000.0).round() as i64, (m[1] * 1000.0).round() as i64)
}

/// Conductors running through the middles of several terminals, as a bridge does: by the middles, the
/// conductor and the place on it. One running through a single circle meets nothing.
fn bridged(w: &Wiring, middles: &[Vec<Point>]) -> HashMap<(i64, i64), Vec<(usize, Point)>> {
    let mut out: HashMap<_, Vec<_>> = HashMap::new();
    for (k, l) in w.wires.iter().enumerate() {
        let d = [l.b[0] - l.a[0], l.b[1] - l.a[1]];
        let n = d[0] * d[0] + d[1] * d[1];
        let hit: Vec<Point> = middles.iter().flatten().copied().filter(|m| n > 0.0 && dist(l.a, *m).min(dist(l.b, *m)) > MIDDLE && from_line(*m, l.a, l.b) <= MIDDLE).collect();
        if hit.len() < 2 {
            continue;
        }
        for m in hit {
            let t = ((m[0] - l.a[0]) * d[0] + (m[1] - l.a[1]) * d[1]) / n;
            out.entry(m3(m)).or_default().push((k, [r3(l.a[0] + t * d[0]), r3(l.a[1] + t * d[1])]));
        }
    }
    out
}

struct Reach {
    graphics: Vec<Stretch>,
    frame: Rect,
    /// Without the legs: conductors ending in it come from inside.
    body: Rect,
}

/// How far before the end of a conductor the graphics lie, met squarely or in line.
fn gap_before(p: Point, d: Point, graphics: &[Stretch]) -> Option<f64> {
    let out = [-d[0], -d[1]];
    let along = |q: Point| (q[0] - p[0]) * out[0] + (q[1] - p[1]) * out[1];
    let hits = graphics.iter().filter_map(|&(a, b)| {
        let v = [b[0] - a[0], b[1] - a[1]];
        let long = v[0].hypot(v[1]);
        if long < 1e-9 {
            return None;
        }
        let across = (v[0] * d[1] - v[1] * d[0]).abs() / long;
        let (ta, tb) = (along(a), along(b));
        if across >= 0.999 {
            let t = (ta + tb) / 2.0;
            (from_line([p[0] + t * out[0], p[1] + t * out[1]], a, b) <= SKEW).then_some(t)
        } else if across <= 0.05 {
            let aside = ((a[0] - p[0]) * out[1] - (a[1] - p[1]) * out[0]).abs();
            (aside <= SKEW && (ta - tb).abs() > REACH).then_some(ta.min(tb))
        } else {
            None
        }
    });
    hits.filter(|t| *t > REACH && *t <= SEARCH).min_by(f64::total_cmp)
}

/// Joins loose ends with a symbol straight ahead over a small, empty gap, when only one is there.
fn over_gaps(w: &Wiring, ends: &[End], reach: &[Reach], groups: &mut [Group]) {
    let key = |p: Point| ((p[0] * 100.0).round() as i64, (p[1] * 100.0).round() as i64);
    let mut done: HashSet<_> = groups.iter().flat_map(|g| &g.pins).map(|p| key(p.at)).collect();
    let lines: Vec<Stretch> = reach.iter().flat_map(|r| r.graphics.iter().copied()).chain(w.wires.iter().map(|l| (l.a, l.b))).collect();
    let own = lines.len() - w.wires.len();
    for e in ends {
        let (p, d) = (e.at, e.dir.vector());
        if done.contains(&key(p)) {
            continue;
        }
        let hits: Vec<(f64, usize)> = reach.iter().enumerate().filter(|(_, r)| holds(r.frame, p, SEARCH) && !holds(r.body, p, -SKEW)).filter_map(|(k, r)| gap_before(p, d, &r.graphics).map(|t| (t, k))).collect();
        let [(t, k)] = hits[..] else { continue };
        if reach[k].graphics.iter().any(|(a, b)| from_line(p, *a, *b) <= REACH) {
            continue;
        }
        let on = |t: f64| [p[0] - d[0] * t, p[1] - d[1] * t];
        let (q0, q1) = (on(TOUCH), on(TOUCH.max(t - 2.0 * TOUCH)));
        if lines.iter().enumerate().any(|(i, (a, b))| i != own + e.wire && between(q0, q1, *a, *b) <= TOUCH) {
            continue;
        }
        groups[k].pins.push(Pin { at: p, wire: Some(e.wire), dir: Some(e.dir) });
        done.insert(key(p));
    }
}

/// An end at two symbols, one a pin in a plug box or a device within the other, belongs to the inner one alone:
/// otherwise the device and the pin would be connected.
fn inner_first(groups: &mut [Group], plugs: &[Rect]) {
    let key = |p: &Pin| ((p.at[0] * 100.0).round() as i64, (p.at[1] * 100.0).round() as i64, p.wire);
    let mut at: BTreeMap<_, Vec<usize>> = BTreeMap::new();
    for (g, group) in groups.iter().enumerate() {
        for p in group.pins.iter().filter(|p| p.dir.is_some()) {
            at.entry(key(p)).or_default().push(g);
        }
    }
    let mut gone = HashSet::new();
    for (k, gs) in at {
        for i in gs.iter().map(|g| groups[*g].frame).filter(|r| plugs.iter().any(|s| within(*r, *s, 0.3))) {
            gone.extend(gs.iter().filter(|g| within(i, groups[**g].frame, 0.0) && area(i) < area(groups[**g].frame)).map(|g| (*g, k)));
        }
    }
    for (g, group) in groups.iter_mut().enumerate() {
        group.pins.retain(|p| p.dir.is_none() || !gone.contains(&(g, key(p))));
    }
}

/// A conductor that leads over the edge of a box to a part in it is not connected with the edge.
fn not_at_the_edge(groups: &mut [Group], boxes: &[Rect], w: &Wiring) {
    let net = |p: &Pin| p.wire.map(|k| w.net_of[k]);
    for b in boxes {
        let inner: Vec<(Point, usize)> = groups.iter().filter(|g| within(g.frame, *b, 0.3) && area(g.frame) < area(*b) / 2.0).flat_map(|g| &g.pins).filter_map(|p| Some((p.at, net(p)?))).collect();
        for g in groups.iter_mut().filter(|g| within(*b, g.frame, 0.3) && within(g.frame, *b, 0.3)) {
            g.pins.retain(|p| !inner.iter().any(|(at, n)| net(p) == Some(*n) && dist(p.at, *at) <= *LEG.end()));
        }
    }
}

/// Recognises the symbols of a page and the conductors between them.
pub fn recognise(page: &Page) -> Drawing {
    let paths: Vec<(usize, &Path)> = page.paths.iter().enumerate().collect();
    let widths = wires::widths(&paths);
    let sheet = Sheet { page, frames: page.paths.iter().map(Path::bounds).collect(), paths, widths: &widths };
    let (mut symbols, dashes) = sheet.symbols();
    let mut w = sheet.wires(&excluded(&symbols));
    let mut doubtful = sheet.inner_nets(&mut symbols, &mut w);
    if sheet.legs(&mut symbols, &w) {
        w = sheet.wires(&excluded(&symbols));
    }
    if sheet.box_edges(&mut symbols, &w) {
        w = sheet.wires(&excluded(&symbols));
    }
    let mut findings = Vec::new();
    doubtful.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    doubtful.dedup();
    for r in doubtful {
        findings.push(Finding { doubt: Doubt::InBox, at: [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0], text: "A line in the box of a device may be a wire; it is not connected".to_string() });
    }
    let ends = ends_with_doubles(&w);
    let middles: Vec<Vec<Point>> = symbols.iter().map(|s| sheet.middles(s)).collect();
    let bridges = bridged(&w, &middles);
    let (mut reach, mut groups) = (Vec::new(), Vec::new());
    for (s, middles) in symbols.iter().zip(&middles) {
        let (graphics, frame) = (sheet.graphics(&s.paths), sheet.frame(&s.paths));
        let bare: Vec<usize> = s.paths.iter().copied().filter(|i| !s.legs.contains(i)).collect();
        let body = if s.outline { sheet.frame(&bare) } else { frame };
        let from_inside = |e: &End| {
            let d = e.dir.vector();
            let q = [e.at[0] + d[0], e.at[1] + d[1]];
            body[0] < q[0] && q[0] < body[2] && body[1] < q[1] && q[1] < body[3]
        };
        let mut pins: Vec<Pin> = ends
            .iter()
            .filter(|e| holds(frame, e.at, 1.0) && !(s.outline && from_inside(e)))
            .filter(|e| meets(e.at, e.dir, &graphics) || s.paths.iter().any(|i| meets_slant(e.at, e.dir, &page.paths[*i])) || middles.iter().any(|m| dist(e.at, *m) <= MIDDLE))
            .map(|e| Pin { at: e.at, wire: Some(e.wire), dir: Some(e.dir) })
            .collect();
        for m in middles {
            if !pins.iter().any(|p| dist(p.at, *m) <= MIDDLE) {
                pins.extend(bridges.get(&m3(*m)).into_iter().flatten().map(|(k, at)| Pin { at: *at, wire: Some(*k), dir: None }));
            }
        }
        findings.extend(joined_inside(&sheet, s, &pins));
        reach.push(Reach { graphics, frame, body });
        groups.push(Group { frame: frame.map(r3), paths: s.paths.clone(), pins, mark: false });
    }
    over_gaps(&w, &ends, &reach, &mut groups);
    let mut plugs: Vec<Rect> = crate::tags::plug_boxes(page, &w).into_iter().map(|p| p.frame).collect();
    plugs.extend(crate::tags::device_boxes(page, &crate::tags::blocks(page, crate::tags::Style::Signed)).into_iter().map(|b| b.frame));
    inner_first(&mut groups, &plugs);
    not_at_the_edge(&mut groups, &plugs, &w);
    let mut out = Drawing { groups, wiring: w, interruptions: Vec::new(), findings, dropped: 0 };
    take_over(&mut out, page, &dashes);
    out
}

/// Reports lines of a symbol that join its connections.
fn joined_inside(sheet: &Sheet, s: &Symbol, pins: &[Pin]) -> Vec<Finding> {
    if s.plain.is_empty() || pins.len() < 2 {
        return Vec::new();
    }
    let paths: Vec<(usize, &Path)> = s.plain.iter().map(|i| (*i, &sheet.page.paths[*i])).collect();
    let w = wires::recognise(&paths as &Paths, &[], sheet.widths, &HashSet::new());
    let places: Vec<(Point, usize)> = w.ends.iter().map(|e| (e.at, w.net_of[e.wire])).chain(w.nodes.iter().map(|n| (n.at, w.net_of[n.wires[0]]))).collect();
    let mut by: BTreeMap<usize, Vec<Point>> = BTreeMap::new();
    for p in pins {
        if let Some((_, n)) = places.iter().find(|(q, _)| dist(p.at, *q) <= REACH) {
            by.entry(*n).or_default().push(p.at);
        }
    }
    by.into_values().filter(|p| p.len() >= 2).map(|p| Finding { doubt: Doubt::Connection, at: p[0], text: "A line of a symbol joins several of its connections; it is not taken over as a wire".to_string() }).collect()
}

struct Mark {
    a: Point,
    b: Point,
    net: Option<usize>,
    /// Not upright, as the blade of a contact.
    slant: bool,
}

/// Side of the squares lines are looked up by, and the longest line entered in them.
const SQUARE: f64 = 2.0;
/// From so many pairs of lines on they are looked up by their squares.
const MANY: usize = 100_000;
const LONGEST: f64 = 3000.0;

/// Lines by the squares along them, with one more around.
pub struct Cells {
    by: HashMap<(i64, i64), Vec<usize>>,
    /// Lines longer than any sheet: near everything.
    long: Vec<usize>,
}

impl Cells {
    pub fn new(lines: impl Iterator<Item = (Point, Point)>) -> Cells {
        let mut out = Cells { by: HashMap::new(), long: Vec::new() };
        for (k, (a, b)) in lines.enumerate() {
            if dist(a, b) <= LONGEST {
                along(a, b).for_each(|c| out.by.entry(c).or_default().push(k));
            } else {
                out.long.push(k);
            }
        }
        out
    }

    /// The lines that may be less than a square away.
    pub fn at(&self, p: Point) -> impl Iterator<Item = usize> + '_ {
        self.by.get(&(square(p[0]), square(p[1]))).into_iter().flatten().chain(&self.long).copied()
    }
}

fn square(v: f64) -> i64 {
    (v / SQUARE).floor() as i64
}

/// The squares along a line and those beside them.
fn along(a: Point, b: Point) -> impl Iterator<Item = (i64, i64)> {
    let d = [b[0] - a[0], b[1] - a[1]];
    (square(a[0].min(b[0])).saturating_sub(1)..=square(a[0].max(b[0])).saturating_add(1)).flat_map(move |x| {
        // Only as high as the line is within this column and those beside it.
        let at = |x: f64| ((x * SQUARE - a[0]) / d[0]).clamp(0.0, 1.0);
        let (t0, t1) = if d[0].abs() < SQUARE { (0.0, 1.0) } else { (at(x as f64 - 1.0), at(x as f64 + 2.0)) };
        let (y0, y1) = (a[1] + t0 * d[1], a[1] + t1 * d[1]);
        (square(y0.min(y1)).saturating_sub(1)..=square(y0.max(y1)).saturating_add(1)).map(move |y| (x, y))
    })
}

/// Decides which nets are taken over: those with at least one end where something else is, a symbol
/// or an arrow with a reference, and that are no part of a symbol. The others stay graphics.
fn take_over(d: &mut Drawing, page: &Page, dashes: &HashSet<usize>) {
    let w = &mut d.wiring;
    let used: HashSet<usize> = w.wires.iter().flat_map(|l| l.paths.iter().copied()).collect();
    let mut marks: Vec<Mark> = Vec::new();
    let (mut arrows, mut triangles) = (Vec::new(), Vec::new());
    for (i, p) in page.paths.iter().enumerate().filter(|(i, _)| !used.contains(i)) {
        let head = arrow(p);
        let small = terminal_circle(p).is_some();
        for s in &p.segments {
            let may = head.is_none() && !matches!(s, Segment::Arc { .. }) && (matches!(s, Segment::Line(..)) || !small);
            for (a, b) in stretches(s) {
                let long = dist(a, b);
                marks.push(Mark { a, b, net: None, slant: may && long > 1e-9 && (b[0] - a[0]).abs().min((b[1] - a[1]).abs()) / long > 0.05 });
            }
        }
        arrows.extend(head.map(|(tip, arms)| (i, tip, arms)));
        triangles.extend(triangle(p).map(|(r, tip)| (i, r, tip)));
    }
    marks.extend(w.wires.iter().enumerate().map(|(k, l)| Mark { a: l.a, b: l.b, net: Some(w.net_of[k]), slant: false }));
    let cells = Cells::new(marks.iter().map(|m| (m.a, m.b)));
    let near = |p: Point| cells.at(p).map(|k| &marks[k]);
    let lines: Vec<Line> = labels::lines(&page.texts);
    // A conductor that leads away from the edge of a symbol is no part of it.
    let from_edge = |e: &End| {
        let v = e.dir.vector();
        let k = usize::from(v[0] == 0.0);
        d.groups.iter().any(|g| g.pins.iter().any(|p| p.wire == Some(e.wire) && dist(p.at, e.at) <= TOUCH) && (e.at[k] - if v[k] > 0.0 { g.frame[k + 2] } else { g.frame[k] }).abs() <= TOUCH)
    };
    let (mut inner, mut held, mut goes_on) = (HashSet::new(), HashSet::new(), HashSet::new());
    for (k, e) in w.ends.iter().enumerate() {
        let (p, net, dir) = (e.at, w.net_of[e.wire], e.dir.vector());
        if !from_edge(e) && near(p).any(|m| m.net.is_none() && m.slant && dist(p, m.a).min(dist(p, m.b)) <= TOUCH) {
            inner.insert(net);
        }
        let along = |q: Point| (q[0] - p[0]) * dir[0] + (q[1] - p[1]) * dir[1];
        let open = arrows.iter().filter(|a| dist(a.1, p) <= REACH).min_by(|a, b| dist(a.1, p).total_cmp(&dist(b.1, p)));
        // The point of an arrow, the path and whether the arrow points away from the conductor.
        let head = match open {
            Some((i, tip, arms)) if arms.iter().all(|a| along(*a) > 0.0) => Some((*tip, *i, true)),
            Some((i, tip, arms)) if arms.iter().all(|a| along(*a) < 0.0) => Some((*tip, *i, false)),
            Some(_) => None,
            None => triangles.iter().filter(|t| holds(t.1, p, REACH) && along(t.2) != 0.0).find(|t| ((t.2[0] - p[0]) * dir[1] - (t.2[1] - p[1]) * dir[0]).abs() <= REACH).map(|(i, _, tip)| (*tip, *i, along(*tip) < 0.0)),
        };
        if let Some((label, (_, path, leaves))) = head.and_then(|h| labels::at_end(p, &lines, h.0).map(|l| (l, h))) {
            held.insert(k);
            goes_on.insert(net);
            d.interruptions.push(Interruption { at: p, target: label.target, name: label.name, net, leaves, path, texts: label.ids });
            continue;
        }
        let q = [p[0] - dir[0] * SEARCH, p[1] - dir[1] * SEARCH];
        if near(p).chain(near(q)).any(|m| m.net != Some(net) && between(p, q, m.a, m.b) <= REACH) {
            held.insert(k);
        }
    }
    let mut by: Vec<Vec<usize>> = vec![Vec::new(); w.nets.len()];
    for (k, e) in w.ends.iter().enumerate() {
        by[w.net_of[e.wire]].push(k);
    }
    // A dashed line that joins the poles of a device mechanically: over two symbols, at the connection of none.
    let coupling = |n: usize| {
        let [k] = w.nets[n].wires[..] else { return false };
        let l = &w.wires[k];
        let r = [l.a[0].min(l.b[0]), l.a[1].min(l.b[1]), l.a[0].max(l.b[0]), l.a[1].max(l.b[1])];
        let on = |g: &&Group| meet(r, g.frame) && union(r, g.frame) != g.frame;
        l.dashed && !d.groups.iter().flat_map(|g| &g.pins).any(|p| p.wire == Some(k)) && d.groups.iter().filter(on).count() >= 2
    };
    let couplings: HashSet<usize> = (0..w.nets.len()).filter(|n| coupling(*n)).collect();
    let mut graphics = Vec::new();
    for (n, ends) in by.iter().enumerate() {
        let long: f64 = w.nets[n].wires.iter().map(|k| dist(w.wires[*k].a, w.wires[*k].b)).sum();
        let real = !couplings.contains(&n) && (!inner.contains(&n) || goes_on.contains(&n)) && long >= *LEG.start() && ends.iter().any(|k| held.contains(k));
        w.nets[n].real = real;
        if real {
            d.findings.extend(ends.iter().filter(|k| !held.contains(k)).map(|k| Finding { doubt: Doubt::OpenEnd, at: w.ends[*k].at, text: "The end of a wire without anything there".to_string() }));
            continue;
        }
        graphics.push(n);
        for &k in &w.nets[n].wires {
            w.wires[k].graphic = true;
        }
    }
    for n in w.nodes.iter().filter(|n| n.kind == NodeKind::Corner) {
        let dashed = n.wires.iter().filter(|k| w.wires[**k].paths.iter().all(|p| dashes.contains(p))).count();
        if dashed > 0 && dashed < n.wires.len() {
            d.findings.push(Finding { doubt: Doubt::OpenEnd, at: n.at, text: "A dashed line begins at the end of a wire; a connection there is not recognised".to_string() });
        }
    }
    if let Some(n) = graphics.first() {
        d.findings.push(Finding { doubt: Doubt::Graphics, at: w.nets[*n].ends.first().copied().unwrap_or_default(), text: format!("Runs of lines as wide as wires that lead to nothing are taken over as graphics: {}", graphics.len()) });
    }
}

/// A small filled triangle: its frame and its point, the corner across from the shortest side.
fn triangle(p: &Path) -> Option<(Rect, Point)> {
    p.fill?;
    let [a, b, c] = &p.segments[..] else { return None };
    let (a, b, c) = (is_line(a)?, is_line(b)?, is_line(c)?);
    let r = p.bounds()?;
    if dist(c.1, a.0) > TOUCH || size(r) > TRIANGLE {
        return None;
    }
    let q = [a.0, b.0, c.0];
    let k = (0..3).min_by(|i, j| dist(q[*i], q[(i + 1) % 3]).total_cmp(&dist(q[*j], q[(j + 1) % 3])))?;
    Some((r, q[(k + 2) % 3]))
}

#[cfg(test)]
mod tests;
