//! Tells terminals, whose connections are all one potential, and the connections of overviews that show
//! devices without conductors.

use crate::page::{dist, Page, Point, Segment};
use crate::symbols::{Group, Pin};
use crate::tags::is_connector;
use crate::wires::Union;

/// Largest radius of a terminal, and how exact its parts are.
const RADIUS: f64 = 1.0;
const EDGE: f64 = 0.1;
const AXIS: f64 = 0.01;
const RING: f64 = 0.05;
const BEFORE: f64 = 0.35;
const MIDDLE: f64 = 0.15;
/// A connection without a conductor: a short line with a circle at its end.
const MARK: std::ops::RangeInclusive<f64> = 1.5..=5.0;
const MARK_RADIUS: f64 = 1.5;
const MARK_TOUCH: f64 = 0.15;
const MARKS: usize = 2;

type Line = (Point, Point);

/// A circle made of arcs or curves whose ends are all as far from their middle.
fn ring(segments: &[Segment]) -> Option<(Point, f64)> {
    if segments.len() < 2 || !segments.iter().all(|s| matches!(s, Segment::Arc { .. } | Segment::Bezier(_))) {
        return None;
    }
    let ends: Vec<Point> = segments.iter().filter_map(Segment::ends).flat_map(|(a, b)| [a, b]).collect();
    let n = ends.len() as f64;
    let c = [ends.iter().map(|p| p[0]).sum::<f64>() / n, ends.iter().map(|p| p[1]).sum::<f64>() / n];
    let r = ends.iter().map(|p| dist(*p, c)).sum::<f64>() / n;
    (r > 0.0 && ends.iter().all(|p| (dist(*p, c) - r).abs() <= RING)).then_some((c, r))
}

/// The axis along which a line runs: 0 level, 1 upright.
fn axis(l: &Line) -> Option<usize> {
    (0..2).find(|k| (l.0[1 - k] - l.1[1 - k]).abs() <= AXIS)
}

/// The line lies on another one, longer than itself.
fn covered(l: &Line, by: &Line) -> bool {
    let Some(k) = axis(l).filter(|k| axis(by) == Some(*k)) else { return false };
    (l.0[1 - k] - by.0[1 - k]).abs() <= AXIS && by.0[k].min(by.1[k]) - AXIS <= l.0[k].min(l.1[k]) && l.0[k].max(l.1[k]) <= by.0[k].max(by.1[k]) + AXIS && dist(by.0, by.1) > dist(l.0, l.1) + AXIS
}

/// The symbol is a terminal: nothing but circles of one small size and upright or level lines from
/// their edges, all of it joined, with the connections at the circles or the lines. With two
/// connections it may be where a device is connected; then only a tag of a terminal or plug says so.
pub fn is_terminal(page: &Page, g: &Group, tag: &str) -> bool {
    if g.pins.len() < 2 || g.pins.len() == 2 && !is_connector(tag) {
        return false;
    }
    let (mut circles, mut lines) = (Vec::new(), Vec::new());
    for p in g.paths.iter().map(|i| &page.paths[*i]) {
        if let Some(r) = ring(&p.segments) {
            circles.push(r);
            continue;
        }
        for s in &p.segments {
            match s {
                Segment::Circle { c, r } => circles.push((*c, *r)),
                Segment::Line(a, b) if axis(&(*a, *b)).is_some() => lines.push((*a, *b)),
                _ => return false,
            }
        }
    }
    let Some(first) = circles.first().map(|c| c.1).filter(|r| *r <= RADIUS) else { return false };
    let extent = circles.iter().fold((first, first), |e, c| (e.0.min(c.1), e.1.max(c.1)));
    if extent.1 - extent.0 > RING {
        return false;
    }
    let lines: Vec<Line> = lines.iter().filter(|l| !lines.iter().any(|m| covered(l, m))).copied().collect();
    let edge = |p: Point| circles.iter().position(|(c, r)| (dist(p, *c) - r).abs() <= EDGE);
    let mut same = Union::new(circles.len());
    let mut free = Vec::new();
    for &(a, b) in &lines {
        match (edge(a), edge(b)) {
            (Some(i), Some(j)) => same.join(i, j),
            (Some(_), None) => free.push((b, a)),
            (None, Some(_)) => free.push((a, b)),
            (None, None) => return false,
        }
    }
    if (1..circles.len()).any(|i| same.find(i) != same.find(0)) {
        return false;
    }
    // At the end of a line or a little before it in its line.
    let at_line = |p: Point| free.iter().any(|&(e, o)| {
        let k = usize::from((e[0] - o[0]).abs() <= AXIS);
        dist(p, e) <= EDGE || (p[1 - k] - e[1 - k]).abs() <= AXIS * 10.0 && (0.0..=BEFORE).contains(&((p[k] - o[k]).abs() - (e[k] - o[k]).abs()))
    });
    g.pins.iter().all(|p| edge(p.at).is_some() || circles.iter().any(|(c, _)| dist(p.at, *c) <= MIDDLE) || at_line(p.at))
}

/// The connections of a sheet without conductors, as overviews of cards show them: each a symbol with
/// one connection at the free end of its line.
pub fn marks(page: &Page) -> Vec<Group> {
    let circles: Vec<(usize, Point, f64)> = page.paths.iter().enumerate().filter_map(|(i, p)| match p.segments[..] {
        [Segment::Circle { c, r }] if r > 0.0 && r <= MARK_RADIUS => Some((i, c, r)),
        _ => None,
    }).collect();
    let mut taken = std::collections::HashSet::new();
    let mut out = Vec::new();
    for (i, p) in page.paths.iter().enumerate() {
        let [Segment::Line(a, b)] = p.segments[..] else { continue };
        let long = dist(a, b);
        if circles.is_empty() || !MARK.contains(&long) || (a[0] - b[0]).abs() >= 0.01 && (a[1] - b[1]).abs() >= 0.01 {
            continue;
        }
        for (end, free) in [(a, b), (b, a)] {
            let d = [(end[0] - free[0]) / long, (end[1] - free[1]) / long];
            let mut hit = circles.iter().filter(|(_, c, r)| dist(*c, [end[0] + d[0] * r, end[1] + d[1] * r]) <= MARK_TOUCH);
            let (Some(&(k, c, r)), None) = (hit.next(), hit.next()) else { continue };
            if taken.insert(k) {
                let frame = [free[0].min(c[0] - r), free[1].min(c[1] - r), free[0].max(c[0] + r), free[1].max(c[1] + r)];
                out.push(Group { frame, paths: vec![i, k], pins: vec![Pin { at: free, wire: None, dir: None }], mark: true });
                break;
            }
        }
    }
    if out.len() < MARKS {
        out.clear();
    }
    out
}
