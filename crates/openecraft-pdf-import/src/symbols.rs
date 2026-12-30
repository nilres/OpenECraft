//! Finds the symbols on a page and where conductors meet them, and tells the lines of symbols from
//! the conductors.
//!
//! CAD programs draw a symbol as a row of shapes, one after the other, and conductors as paths of
//! their own. So paths that follow each other, touch and stay small together make a symbol when some
//! of them cannot be a conductor, when they are three or more, or when they are a closed outline.
//! A line of a symbol that joins two of its connections is reported and connects nothing.

use crate::labels::{self, from_line, Line};
use crate::page::{dist, holds, union, within, Page, Path, Point, Rect, Segment};
use crate::wires::{self, points, r3, Dir, Doubt, End, Ends, Finding, NodeKind, Paths, Union, Width, Wiring, SKEW, TOUCH};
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
const TRIANGLE: f64 = 4.0;
const ARROW_LINE: f64 = 5.0;
/// Largest circle of a terminal, and how close to its middle a conductor ends.
const TERMINAL: f64 = 2.5;
const MIDDLE: f64 = 0.15;
/// Lines from a symbol to its connections, with room for rounding.
const LEG: std::ops::RangeInclusive<f64> = 1.499..=5.002;
/// Part of the sheet a box may take to be a device.
const BOX_AREA: f64 = 0.1;
const INNER_SIZE: f64 = 5.0;
const CORNER: f64 = 5.0;
const BOX_SIDE: f64 = 2.0;
const BOX_EDGE: f64 = 1.0;

type Stretch = (Point, Point);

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

fn is_line(s: &Segment) -> Option<Stretch> {
    match s {
        Segment::Line(a, b) => Some((*a, *b)),
        _ => None,
    }
}

fn only_line(p: &Path) -> Option<Stretch> {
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
    a.iter().any(|s| b.iter().any(|t| from_line(s.0, t.0, t.1) <= slack || from_line(s.1, t.0, t.1) <= slack || from_line(t.0, s.0, s.1) <= slack || from_line(t.1, s.0, s.1) <= slack))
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
    let back = || matches!((p.segments[0].ends(), p.segments[p.segments.len() - 1].ends()), (Some((a, _)), Some((_, b))) if dist(a, b) <= TOUCH);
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
        let mut hull: Vec<Rect> = (0..ids.len()).map(frame).collect();
        let mut same = Union::new(ids.len());
        for i in (0..ids.len()).filter(|i| !alone[*i]) {
            for j in i + 1..ids.len() {
                let apart = self.z(ids[j]) - self.z(ids[i]);
                if apart > ORDER {
                    break;
                }
                let (ri, rj) = (same.find(i), same.find(j));
                if alone[j] || ri == rj {
                    continue;
                }
                let both = union(hull[ri], hull[rj]);
                if size(both) > SYMBOL_SIZE {
                    continue;
                }
                // Lines of symbols touch exactly, conductors often end just before them.
                let mut slack = if plain[i] || plain[j] { TOUCH } else { PATHS_TOUCH };
                let (a, b) = (frame(i), frame(j));
                if apart <= NEIGHBOUR_ORDER && size(a) <= NEIGHBOUR_SIZE && size(b) <= NEIGHBOUR_SIZE {
                    slack = NEIGHBOUR_GAP;
                }
                if a[0] - slack > b[2] || b[0] - slack > a[2] || a[1] - slack > b[3] || b[1] - slack > a[3] {
                    continue;
                }
                if ends_in_arrow(path(i), path(j), self.widths) || ends_in_arrow(path(j), path(i), self.widths) || !touching(&graphics[i], &graphics[j], slack) {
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
        out.into_values().collect()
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
        (out, dashes)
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
        let mut same = Union::new(pieces.len());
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
            if !far(&next.paths, ORDER) {
                continue;
            }
            for (k, s) in symbols.iter_mut().enumerate() {
                let r = frames[k];
                if size(r) > SYMBOL_SIZE && !self.box_sized(r) || far(&s.paths, 2 * ORDER) || !holds(r, p, 1.0) {
                    continue;
                }
                // Within the open gap of a contact its blade stands beside the leg.
                let (m, q) = (1 - axis, axis);
                let inside = r[m] + 0.1 < p[m] && p[m] < r[m + 2] - 0.1 && r[q] - 0.1 <= p[q] && p[q] <= r[q + 2] + 0.1;
                if meets(p, e.dir, &graphics[k]) || inside && !holds(r, outer, 0.0) {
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

/// An end at two symbols, one a pin in a plug box within the other, belongs to the inner one alone:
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
            .filter(|e| meets(e.at, e.dir, &graphics) || middles.iter().any(|m| dist(e.at, *m) <= MIDDLE))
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
    let plugs: Vec<Rect> = crate::tags::plug_boxes(page, &w).into_iter().map(|p| p.frame).collect();
    inner_first(&mut groups, &plugs);
    let mut out = Drawing { groups, wiring: w, interruptions: Vec::new(), findings };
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
    let cell = |v: f64| (v / 2.0).floor() as i64;
    let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (k, m) in marks.iter().enumerate() {
        for x in cell(m.a[0].min(m.b[0])) - 1..=cell(m.a[0].max(m.b[0])) + 1 {
            for y in cell(m.a[1].min(m.b[1])) - 1..=cell(m.a[1].max(m.b[1])) + 1 {
                cells.entry((x, y)).or_default().push(k);
            }
        }
    }
    let near = |p: Point| cells.get(&(cell(p[0]), cell(p[1]))).into_iter().flatten().map(|k| &marks[*k]);
    let lines: Vec<Line> = labels::lines(&page.texts);
    let (mut inner, mut held, mut goes_on) = (HashSet::new(), HashSet::new(), HashSet::new());
    for (k, e) in w.ends.iter().enumerate() {
        let (p, net, dir) = (e.at, w.net_of[e.wire], e.dir.vector());
        if near(p).any(|m| m.net.is_none() && m.slant && dist(p, m.a).min(dist(p, m.b)) <= TOUCH) {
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
    let mut graphics = Vec::new();
    for (n, ends) in by.iter().enumerate() {
        let long: f64 = w.nets[n].wires.iter().map(|k| dist(w.wires[*k].a, w.wires[*k].b)).sum();
        let real = (!inner.contains(&n) || goes_on.contains(&n)) && long >= *LEG.start() && ends.iter().any(|k| held.contains(k));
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

