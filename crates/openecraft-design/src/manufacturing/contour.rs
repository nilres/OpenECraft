//! The path of a round tool along the inside of a cutout: straight runs and the arcs of its corners, for turned
//! cutouts and those with rounded corners.

use crate::geom::{p, P};
use crate::model::manufacturing::ContourMove;
use crate::production::Opening;

type Point = [f64; 2];

/// Shorter than this is no move, mm.
const SMALL: f64 = 1e-3;

/// A move of the path: its end, the centre of its arc and whether that runs clockwise.
type Move = (Point, Option<Point>, bool);

/// The path of the centre of a tool of radius `tool` along the inside of an outline. `corners` run
/// counter-clockwise (y up) and are rounded with `radius`; the path runs the same way round, from behind the first
/// corner on and back to there. A corner sharper than the tool keeps the radius of the tool, and the tool rolls round
/// a corner that points inwards (which is not rounded).
fn inside(corners: &[Point], radius: f64, tool: f64) -> Vec<Move> {
    let n = corners.len();
    let unit = |a: Point, b: Point| {
        let d = [b[0] - a[0], b[1] - a[1]];
        let l = d[0].hypot(d[1]).max(1e-9);
        [d[0] / l, d[1] / l]
    };
    let rest = (radius - tool).max(0.0);
    // The way into each corner, its centre, the way out and whether it points inwards.
    let turns: Vec<([Point; 3], bool)> = (0..n)
        .map(|i| {
            let (from, at, to) = (corners[(i + n - 1) % n], corners[i], corners[(i + 1) % n]);
            let (come, go) = (unit(from, at), unit(at, to));
            let left = |d: Point, r: f64, c: Point| [c[0] - d[1] * r, c[1] + d[0] * r];
            let turn = come[0] * go[1] - come[1] * go[0];
            if turn < -1e-9 {
                return ([left(come, tool, at), at, left(go, tool, at)], true);
            }
            let half = [go[0] - come[0], go[1] - come[1]];
            // |half| is twice the cosine of half the corner's angle, the cross product the sine of all of it.
            let long = half[0].hypot(half[1]);
            if long < 1e-6 {
                // Straight on.
                let q = left(go, tool, at);
                return ([q, q, q], false);
            }
            let far = radius.max(tool) / (turn / long).max(1e-9) / long;
            let centre = [at[0] + half[0] * far, at[1] + half[1] * far];
            ([left(come, -rest, centre), centre, left(go, -rest, centre)], false)
        })
        .collect();
    let mut path: Vec<Move> = vec![(turns[0].0[2], None, false)];
    let mut go = |to: Point, centre: Option<Point>, clockwise: bool| {
        let last = path[path.len() - 1].0;
        if (to[0] - last[0]).hypot(to[1] - last[1]) > SMALL {
            path.push((to, centre, clockwise));
        }
    };
    for i in 1..=n {
        let ([come, centre, out], inwards) = turns[i % n];
        go(come, None, false);
        go(out, Some(centre), inwards);
    }
    path
}

/// A tool may come this much nearer to a free outline than its radius, mm.
const CLOSE: f32 = 0.01;

fn sides(corners: &[P]) -> impl Iterator<Item = (P, P)> + '_ {
    corners.iter().enumerate().map(|(i, a)| (*a, corners[(i + 1) % corners.len()]))
}

/// Whether a point `q` within a free outline is at least `off` away from its sides.
fn within(corners: &[P], q: P, off: f32) -> bool {
    crate::geom::inside_polygon(corners, q) && sides(corners).all(|(a, b)| crate::geom::dist_to_segment(q, a, b) > off)
}

/// Whether the centre of a tool of radius `tool` may be at `q` within a free outline.
fn clear(corners: &[P], q: P, tool: f32) -> bool {
    within(corners, q, tool - CLOSE)
}

/// The path within a free outline (counter-clockwise from the front, y down) where the tool is wider than some of its
/// sides: every side moved in by the radius of the tool and an arc round every corner that points inwards, cut where
/// they cross, and of the pieces those the tool may be on. None where they are not one closed path: the tool
/// does not get from one part of the outline to another.
fn offset(corners: &[P], tool: f32) -> Option<Vec<ContourMove>> {
    // Degrees of a piece of an arc: at a radius of 20 mm it is off by 0.005 mm.
    const STEP: f32 = 2.5;
    let n = corners.len();
    // To the left of the way with y up.
    let normal = |i: usize| {
        let d = corners[(i + 1) % n] - corners[i];
        let l = d.x.hypot(d.y).max(1e-6);
        p(d.y / l * tool, -d.x / l * tool)
    };
    // Each piece with the part of it that counts: a side ends where the next one crosses it.
    let mut raw: Vec<(P, P, [f32; 2])> = Vec::new();
    // What a piece of an arc is nearer to its middle than the arc, and what rounding needs.
    const ROUNDING: f32 = 0.002;
    let bent = tool * (1.0 - (STEP / 2.0).to_radians().cos()) + ROUNDING;
    let moved = |i: usize| (corners[i] + normal(i), corners[(i + 1) % n] + normal(i));
    // Where along the side `i` the side `j` beside it crosses.
    let crossed = |i: usize, j: usize| {
        let ((a, b), (c, d)) = (moved(i), moved(j));
        crate::geom::segment_crossing(a, b, c, d)
    };
    for (i, &at) in corners.iter().enumerate() {
        let (before, here) = (normal((i + n - 1) % n), normal(i));
        // Negative with y down: the way turns right there, round a corner that points inwards.
        if before.x * here.y - before.y * here.x > 1e-6 {
            let arc = ContourMove { to: at + here, centre: Some(at), clockwise: true };
            let turn = sweep(at + before, &arc, at);
            let steps = (turn.abs().to_degrees() / STEP).ceil().max(1.0) as usize;
            let point = |k: usize| {
                let (s, c) = (turn * k as f32 / steps as f32).sin_cos();
                at + p(before.x * c + before.y * s, before.y * c - before.x * s)
            };
            raw.extend((0..steps).map(|k| (point(k), point(k + 1), [0.0, 1.0])));
        }
        let (a, b) = moved(i);
        raw.push((a, b, [crossed(i, (i + n - 1) % n).unwrap_or(0.0), crossed(i, (i + 1) % n).unwrap_or(1.0)]));
    }
    // The pieces between the crossings that the tool may be on, joined to runs.
    let mut runs: Vec<Vec<P>> = Vec::new();
    for (i, &(a, b, [first, last])) in raw.iter().enumerate() {
        let mut cuts = vec![first, last];
        let crossings = raw.iter().enumerate().filter(|(j, _)| *j != i).filter_map(|(_, &(c, d, _))| crate::geom::segment_crossing(a, b, c, d));
        cuts.extend(crossings.filter(|t| first < *t && *t < last));
        cuts.sort_by(f32::total_cmp);
        for w in cuts.windows(2) {
            let (from, to) = (a + (b - a) * w[0], a + (b - a) * w[1]);
            if first >= last || from.dist(to) < 1e-4 || !within(corners, (from + to) * 0.5, tool - bent) {
                continue;
            }
            match runs.last_mut().filter(|r| r[r.len() - 1].dist(from) < CLOSE) {
                Some(r) => r.push(to),
                None => runs.push(vec![from, to]),
            }
        }
    }
    let long = |r: &[P]| r.windows(2).map(|w| w[0].dist(w[1])).sum::<f32>();
    runs.retain(|r| long(r) > 4.0 * CLOSE);
    let mut path = (!runs.is_empty()).then(|| runs.remove(0))?;
    while !runs.is_empty() {
        let end = path[path.len() - 1];
        let next = runs.iter().position(|r| r[0].dist(end) < 5.0 * CLOSE)?;
        path.extend(runs.remove(next).into_iter().skip(1));
    }
    let start = path[0];
    if path[path.len() - 1].dist(start) > 5.0 * CLOSE {
        return None;
    }
    path.push(start);
    path.dedup_by(|a, b| a.dist(*b) < 1e-3);
    // Straight on is one move.
    let mut moves: Vec<P> = Vec::new();
    for q in path {
        while moves.len() > 1 && crate::geom::dist_to_segment(moves[moves.len() - 1], moves[moves.len() - 2], q) < 1e-4 {
            moves.pop();
        }
        moves.push(q);
    }
    Some(moves.into_iter().map(|to| ContourMove { to, centre: None, clockwise: false }).collect())
}

/// How far, mm, a tool of diameter `d` on `path` stays off the outline of `o` where it leaves most.
pub fn left_over(o: &Opening, path: &[ContourMove], d: f32) -> f32 {
    gaps(o, path, d).into_iter().fold(0.0, f32::max)
}

/// How far a tool of diameter `d` on `path` stays off the outline of `o`, at points spread evenly along each side.
fn gaps(o: &Opening, path: &[ContourMove], d: f32) -> Vec<f32> {
    let outline = o.outline();
    let round: f32 = sides(&outline).map(|(a, b)| a.dist(b)).sum();
    let pitch = (round / 2000.0).max(0.5);
    // The path as straight pieces, its arcs finely.
    let mut line: Vec<P> = Vec::new();
    for w in path.windows(2) {
        match w[1].centre {
            Some(_) => line.extend(hits(w, 0.5)),
            None => line.push(w[0].to),
        }
    }
    line.extend(path.last().map(|m| m.to));
    let far = |q: P| line.windows(2).map(|w| crate::geom::dist_to_segment(q, w[0], w[1])).fold(f32::MAX, f32::min) - d / 2.0;
    sides(&outline)
        .flat_map(|(a, b)| {
            let n = (a.dist(b) / pitch).ceil().max(1.0) as usize;
            (0..n).map(move |k| a + (b - a) * (k as f32 / n as f32))
        })
        .map(far)
        .collect()
}

/// The path of a round tool of diameter `d` along the inside of an opening with corners, in the coordinates of its
/// sheet; none where the tool does not get along a free outline.
pub fn path(o: &Opening, d: f32) -> Option<Vec<ContourMove>> {
    let (hw, hh) = (f64::from(o.w) / 2.0, f64::from(o.h) / 2.0);
    let (s, c) = f64::from(o.angle).to_radians().sin_cos();
    // Turned counter-clockwise, then from y up to y down.
    let place = |[x, y]: Point| p((f64::from(o.center.x) + c * x - s * y) as f32, (f64::from(o.center.y) - s * x - c * y) as f32);
    let radius = f64::from(o.radius).clamp(0.0, hw.min(hh));
    let corners = o.corners();
    let path: Vec<ContourMove> = inside(&corners, radius, f64::from(d) / 2.0).into_iter().map(|(to, centre, clockwise)| ContourMove { to: place(to), centre: centre.map(place), clockwise }).collect();
    if o.shape != crate::production::CutoutShape::Free {
        return Some(path);
    }
    // The simple path keeps its arcs; where a side is shorter than the tool needs it leaves the outline.
    let outline: Vec<P> = corners.into_iter().map(place).collect();
    if path.len() > 2 && hits(&path, 0.5).into_iter().all(|q| clear(&outline, q, d / 2.0)) {
        return Some(path);
    }
    // A tool that reaches less than half of the outline would only cut a hole somewhere within it.
    offset(&outline, d / 2.0).filter(|path| {
        let gaps = gaps(o, path, d);
        2 * gaps.iter().filter(|g| **g < 0.1).count() > gaps.len()
    })
}

/// The angle of the arc from `from` along `m`, counter-clockwise seen with y up (clockwise: negative).
fn sweep(from: P, m: &ContourMove, centre: P) -> f32 {
    let angle = |q: P| (centre.y - q.y).atan2(q.x - centre.x);
    let turn = angle(m.to) - angle(from);
    if m.clockwise { -(-turn).rem_euclid(std::f32::consts::TAU) } else { turn.rem_euclid(std::f32::consts::TAU) }
}

/// The length of a path, mm.
pub fn length(path: &[ContourMove]) -> f32 {
    path.windows(2)
        .map(|w| match w[1].centre {
            Some(c) => c.dist(w[1].to) * sweep(w[0].to, &w[1], c).abs(),
            None => w[0].to.dist(w[1].to),
        })
        .sum()
}

/// Hits of a punch along a path, at most `pitch` apart.
pub fn hits(path: &[ContourMove], pitch: f32) -> Vec<P> {
    let mut v = Vec::new();
    for w in path.windows(2) {
        let (from, to) = (w[0].to, w[1].to);
        let n = (length(w) / pitch).ceil().max(1.0) as usize;
        for k in 0..n {
            let f = k as f32 / n as f32;
            v.push(match w[1].centre {
                Some(c) => {
                    let (s, cos) = (sweep(from, &w[1], c) * f).sin_cos();
                    let d = from - c;
                    // Counter-clockwise with y down.
                    p(c.x + d.x * cos + d.y * s, c.y + d.y * cos - d.x * s)
                }
                None => p(from.x + (to.x - from.x) * f, from.y + (to.y - from.y) * f),
            });
        }
    }
    if v.is_empty() {
        v.extend(path.first().map(|m| m.to));
    }
    v
}

#[cfg(test)]
mod tests;
