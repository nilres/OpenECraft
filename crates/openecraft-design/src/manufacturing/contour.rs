//! The path of a round tool along the inside of a cutout: straight runs and the arcs of its corners, for turned
//! cutouts and those with rounded corners.

use crate::geom::{p, P};
use crate::model::manufacturing::{ContourMove, OpKind, Operation};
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

/// The point at the part `f` of the move `m` from `from`.
fn part(from: P, m: &ContourMove, f: f32) -> P {
    match m.centre {
        Some(c) => {
            let (s, cos) = (sweep(from, m, c) * f).sin_cos();
            let d = from - c;
            // Counter-clockwise with y down.
            p(c.x + d.x * cos + d.y * s, c.y + d.y * cos - d.x * s)
        }
        None => from + (m.to - from) * f,
    }
}

/// The path of the centre of a milling tool of diameter `d` in an operation, as the programs run it; none for other
/// operations.
pub fn tool_path(o: &Operation, d: f32) -> Option<Vec<ContourMove>> {
    let line = |x: f32, y: f32| ContourMove { to: o.pos + p(x, y), centre: None, clockwise: false };
    match &o.kind {
        OpKind::MillCircle { diameter } => {
            let r = (diameter - d) / 2.0;
            let arc = |x: f32, y: f32| ContourMove { centre: Some(o.pos), clockwise: true, ..line(x, y) };
            Some(vec![line(r, 0.0), arc(0.0, r), arc(-r, 0.0), arc(0.0, -r), arc(r, 0.0)])
        }
        OpKind::MillRect { w, h } => {
            let (x, y) = ((w - d) / 2.0, (h - d) / 2.0);
            Some(vec![line(-x, y), line(x, y), line(x, -y), line(-x, -y), line(-x, y)])
        }
        OpKind::MillContour { path, .. } => Some(path.clone()),
        _ => None,
    }
}

/// The edges of a path as stretches of it, from and to in mm: a straight run, an arc, or short runs that follow a
/// curve, up to a quarter turn.
fn edges(path: &[ContourMove]) -> Vec<[f32; 2]> {
    // A sharper turn between two runs is a corner, degrees.
    const CORNER: f32 = 30.0;
    let mut v: Vec<[f32; 2]> = Vec::new();
    let mut at = 0.0;
    // The direction of the last straight run and how far its edge has turned.
    let mut run: Option<(P, f32)> = None;
    for w in path.windows(2) {
        let end = at + length(w);
        if w[1].centre.is_some() {
            run = None;
            v.push([at, end]);
        } else {
            let d = w[1].to - w[0].to;
            let turn = run.map(|(b, turned)| {
                let by = (b.x * d.y - b.y * d.x).atan2(b.x * d.x + b.y * d.y).to_degrees();
                (by, turned + by)
            });
            match (turn.filter(|(by, all)| by.abs() <= CORNER && all.abs() <= 90.0), v.last_mut()) {
                (Some((_, all)), Some(edge)) => {
                    edge[1] = end;
                    run = Some((d, all));
                }
                _ => {
                    v.push([at, end]);
                    run = Some((d, 0.0));
                }
            }
        }
        at = end;
    }
    v
}

/// The point `at` mm along a path.
fn along(path: &[ContourMove], at: f32) -> P {
    let mut left = at;
    for w in path.windows(2) {
        let long = length(w);
        if left <= long {
            return part(w[0].to, &w[1], left / long.max(1e-6));
        }
        left -= long;
    }
    path.last().map_or(P::default(), |m| m.to)
}

/// Where a tool of diameter `d` is lifted on its path so that holding tabs of `width` stay: one, two or three spread
/// evenly on each edge at least as long as `from` says. The length of an edge is how far the tool cuts along
/// it. An edge without room for its tabs gets fewer. A piece on only one or two tabs would tilt out of the sheet: then
/// each of these edges gets one more. None: an edge is long enough, but no tab fits.
pub fn tabs(path: &[ContourMove], d: f32, width: f32, from: [f32; 3]) -> Option<Vec<[f32; 2]>> {
    let edges: Vec<([f32; 2], usize)> = edges(path)
        .into_iter()
        .map(|[start, end]| ([start, end], from.iter().filter(|f| end - start + d >= **f - 1e-3).count()))
        .filter(|(_, most)| *most > 0)
        .collect();
    let v = spread(path, &edges, d, width);
    if edges.is_empty() || v.len() > 2 {
        return Some(v);
    }
    let more: Vec<_> = edges.iter().map(|(edge, most)| (*edge, most + 1)).collect();
    Some(spread(path, &more, d, width)).filter(|v| !v.is_empty())
}

/// The tabs of each edge, as many as it says or as fit.
fn spread(path: &[ContourMove], edges: &[([f32; 2], usize)], d: f32, width: f32) -> Vec<[f32; 2]> {
    // At least this much is cut between two tabs, mm.
    const CUT: f32 = 1.0;
    let mut v = Vec::new();
    for &([start, end], most) in edges {
        let long = end - start;
        for n in (1..=most).rev() {
            let share = long / n as f32;
            // The tool leaves its own width less than it is lifted for; on a curve the straight way across counts.
            let lifted = |k: usize| {
                let middle = start + share * (k as f32 + 0.5);
                let mut half = (width + d) / 2.0;
                while 2.0 * half + CUT <= share {
                    let gap = [middle - half, middle + half];
                    if along(path, gap[0]).dist(along(path, gap[1])) >= width + d - 1e-3 {
                        return Some(gap);
                    }
                    half += 0.05;
                }
                None
            };
            if let Some(found) = (0..n).map(lifted).collect::<Option<Vec<_>>>() {
                v.extend(found);
                break;
            }
        }
    }
    v
}

/// The path without the stretches `tabs`: each piece begins with its start.
pub fn pieces(path: &[ContourMove], tabs: &[[f32; 2]]) -> Vec<Vec<ContourMove>> {
    let Some(first) = path.first() else { return Vec::new() };
    let mut v = vec![vec![*first]];
    let mut at = 0.0;
    for w in path.windows(2) {
        let long = length(w);
        let end = at + long;
        let here = |s: f32| part(w[0].to, &w[1], (s - at) / long.max(1e-6));
        for [from, to] in tabs {
            if (at..end).contains(from) {
                let to = here(*from);
                v.last_mut().unwrap().push(ContourMove { to, ..w[1] });
            }
            if (at..end).contains(to) {
                v.push(vec![ContourMove { to: here(*to), centre: None, clockwise: false }]);
            }
        }
        // Not on a tab.
        if !tabs.iter().any(|[from, to]| *from < end && end <= *to) {
            v.last_mut().unwrap().push(w[1]);
        }
        at = end;
    }
    v
}

/// The path only where `tabs` are: what a program for the rework of the holding tabs cuts.
pub fn tab_pieces(path: &[ContourMove], tabs: &[[f32; 2]]) -> Vec<Vec<ContourMove>> {
    let starts = std::iter::once(0.0).chain(tabs.iter().map(|t| t[1]));
    let ends = tabs.iter().map(|t| t[0]).chain([length(path)]);
    let rest: Vec<[f32; 2]> = starts.zip(ends).map(|(from, to)| [from, to]).collect();
    // The start of the path is a piece without a length.
    pieces(path, &rest).into_iter().filter(|p| length(p) > 1e-3).collect()
}

/// Hits of a punch along a path, at most `pitch` apart.
pub fn hits(path: &[ContourMove], pitch: f32) -> Vec<P> {
    let mut v = Vec::new();
    for w in path.windows(2) {
        let n = (length(w) / pitch).ceil().max(1.0) as usize;
        v.extend((0..n).map(|k| part(w[0].to, &w[1], k as f32 / n as f32)));
    }
    if v.is_empty() {
        v.extend(path.first().map(|m| m.to));
    }
    v
}

#[cfg(test)]
mod tests;
