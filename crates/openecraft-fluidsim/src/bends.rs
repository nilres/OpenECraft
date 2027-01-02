//! The project joins lines where their ends, bends and connection points meet, a circuit only where the file says so.
//! A bend that meets another net is moved a little.

use crate::file::{r2, Point};

/// Points closer than this are one.
const MEETS: f64 = 0.011;
/// What a moved bend keeps away from other nets.
const FREE: f64 = 0.1;
const STEP: f64 = 0.75;

pub(crate) struct Line {
    pub net: usize,
    pub page: usize,
    pub index: usize,
    pub points: Vec<Point>,
}

pub(crate) struct Contact {
    pub net: usize,
    pub page: usize,
    pub at: Point,
    /// It joins lines that pass it, not only those that end there.
    pub beside: bool,
}

fn same(p: Point, q: Point) -> bool {
    (p.0 - q.0).abs() < MEETS && (p.1 - q.1).abs() < MEETS
}

fn gap(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn distance(q: Point, (a, b): (Point, Point)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = dx * dx + dy * dy;
    let t = if l == 0.0 { 0.0 } else { (((q.0 - a.0) * dx + (q.1 - a.1) * dy) / l).clamp(0.0, 1.0) };
    gap((a.0 + t * dx, a.1 + t * dy), q)
}

/// `None`: they cross away from their ends, which joins nothing.
fn between(s: (Point, Point), t: (Point, Point)) -> Option<f64> {
    let side = |(p, q): (Point, Point), r: Point| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    let least = distance(s.0, t).min(distance(s.1, t)).min(distance(t.0, s)).min(distance(t.1, s));
    if side(s, t.0) * side(s, t.1) < 0.0 && side(t, s.0) * side(t, s.1) < 0.0 {
        return (least < FREE).then_some(0.0);
    }
    Some(least)
}

fn segments(points: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    points.windows(2).map(|w| (w[0], w[1])).filter(|s| !same(s.0, s.1))
}

/// The points where a line meets another net.
pub(crate) fn meetings(line: &Line, lines: &[Line], contacts: &[Contact]) -> Vec<Point> {
    let others = lines.iter().filter(|l| l.net != line.net && l.page == line.page).flat_map(|l| l.points.iter().copied());
    let pins: Vec<&Contact> = contacts.iter().filter(|c| c.net != line.net && c.page == line.page).collect();
    let mut out: Vec<Point> = others.chain(pins.iter().map(|c| c.at)).filter(|&q| line.points.iter().any(|&p| same(p, q))).collect();
    out.extend(pins.iter().filter(|c| c.beside && !line.points.iter().any(|&p| same(p, c.at)) && segments(&line.points).any(|s| distance(c.at, s) < MEETS)).map(|c| c.at));
    out
}

/// Moves one bend of `lines[n]` if that parts it from another net: where it was and where it is.
pub(crate) fn part(n: usize, lines: &mut [Line], contacts: &[Contact]) -> Option<(Point, Point)> {
    let line = &lines[n];
    let before = meetings(line, lines, contacts).len();
    let points = line.points.clone();
    let end = points.len().checked_sub(1)?;
    if before == 0 {
        return None;
    }
    let foreign = || lines.iter().filter(|l| l.net != line.net && l.page == line.page);
    let mut i = 1;
    while i < end {
        let bend = points[i];
        let mut j = i;
        while j + 1 < end && same(points[j + 1], bend) {
            j += 1;
        }
        let (from, to) = (points[i - 1], points[j + 1]);
        let span = i..=j;
        i = j + 1;
        if same(bend, points[0]) || same(bend, points[end]) {
            continue;
        }
        // What meets the fixed points already is no obstacle for the bend.
        let strokes: Vec<_> = foreign().flat_map(|l| segments(&l.points)).filter(|&s| distance(from, s).min(distance(to, s)) >= FREE).collect();
        let dots: Vec<Point> = foreign().flat_map(|l| l.points.iter().copied()).chain(contacts.iter().filter(|c| c.net != line.net && c.page == line.page).map(|c| c.at)).filter(|&q| gap(q, from).min(gap(q, to)) >= FREE).collect();
        for step in 1..5 {
            let mut best: Option<(usize, f64, Point)> = None;
            for (dx, dy) in [(1f64, 1f64), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                let f = STEP * f64::from(step) / dx.hypot(dy);
                let q = (r2(bend.0 + dx * f), r2(bend.1 + dy * f));
                let way = [(from, q), (q, to)];
                let gaps: Vec<Option<f64>> = way.iter().flat_map(|&w| strokes.iter().map(move |&s| between(w, s))).collect();
                let free = gaps.iter().flatten().copied().chain(way.iter().flat_map(|&w| dots.iter().map(move |&d| distance(d, w)))).fold(1e9, f64::min);
                let crossings = gaps.iter().filter(|g| g.is_none()).count();
                if free >= FREE && best.is_none_or(|b| crossings < b.0 || crossings == b.0 && free > b.1) {
                    best = Some((crossings, free, q));
                }
            }
            if let Some((_, _, q)) = best {
                let mut moved = Line { points: points.clone(), ..*line };
                moved.points[span.clone()].fill(q);
                if meetings(&moved, lines, contacts).len() < before {
                    lines[n].points = moved.points;
                    return Some((bend, q));
                }
            }
        }
    }
    None
}
