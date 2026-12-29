//! A route laid by hand is drawn where its points lead it, but for the stretches the automatic
//! routing lays: those lie in the cable ducts as the other routes do, on their layer and from the
//! floor up where that is set. For that its line is taken apart where they begin and end.

use openecraft_core::parts::vec3::{add, dist, dot, norm, scale, sub, V3};

/// How far (mm) a line may run beside the way it was routed on.
const ON_IT: f32 = 0.75;
/// The least length (mm) of a piece that is laid beside the others.
const LEAST: f32 = 20.0;

/// How far a line runs for every mm it changes its height.
const RAMP: f32 = 3.0;

/// A part of a line: its corners, their bend radii, whether it stays where it is, and the directions out of
/// its ends where those are to stay as they are.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Part {
    pub points: Vec<V3>,
    pub bends: Vec<f32>,
    pub held: bool,
    pub leave: [V3; 2],
}

fn from_segment(q: V3, a: V3, b: V3) -> f32 {
    let d = sub(b, a);
    let t = if dot(d, d) > 0.0 { (dot(sub(q, a), d) / dot(d, d)).clamp(0.0, 1.0) } else { 0.0 };
    dist(q, add(a, scale(d, t)))
}

fn on_way(way: &[V3], q: V3) -> bool {
    way.windows(2).any(|s| from_segment(q, s[0], s[1]) <= ON_IT)
}

/// The length the bend at corner `k` takes of the stretches beside it.
fn cut_by(points: &[V3], bends: &[f32], k: usize) -> f32 {
    if k == 0 || k + 1 >= points.len() {
        return 0.0;
    }
    let (u, v) = (norm(sub(points[k], points[k - 1])), norm(sub(points[k + 1], points[k])));
    let half = dot(u, v).clamp(-1.0, 1.0).acos() / 2.0;
    if half < 0.02 { 0.0 } else { bends.get(k).copied().unwrap_or(0.0) * half.min(1.5).tan() }
}

/// The line `points` taken apart into what is held and what lies on one of the ways `open`. A bend
/// where they meet belongs to the held part.
pub(super) fn pieces(points: &[V3], bends: &[f32], open: &[Vec<V3>]) -> Vec<Part> {
    // With the ends of the open ways as points of the line.
    let mut line: Vec<(V3, f32)> = Vec::new();
    for (k, &p) in points.iter().enumerate() {
        line.push((p, bends.get(k).copied().unwrap_or(0.0)));
        let Some(&q) = points.get(k + 1) else { break };
        let mut ends: Vec<V3> = open.iter().flat_map(|w| w.first().into_iter().chain(w.last())).copied().filter(|e| from_segment(*e, p, q) <= ON_IT && dist(*e, p) > ON_IT && dist(*e, q) > ON_IT).collect();
        ends.sort_by(|a, b| dist(*a, p).total_cmp(&dist(*b, p)));
        ends.dedup_by(|a, b| dist(*a, *b) <= ON_IT);
        line.extend(ends.into_iter().map(|e| (e, 0.0)));
    }
    let (points, bends): (Vec<V3>, Vec<f32>) = line.into_iter().unzip();
    let whole = |held| vec![Part { points: points.clone(), bends: bends.clone(), held, ..Default::default() }];
    let free: Vec<bool> = points.windows(2).map(|s| open.iter().any(|w| on_way(w, s[0]) && on_way(w, s[1]) && on_way(w, scale(add(s[0], s[1]), 0.5)))).collect();
    if !free.contains(&true) {
        return whole(true);
    }
    // The runs of stretches alike, the free ones without the bends at their ends.
    let mut out: Vec<Part> = Vec::new();
    let mut at = 0;
    let mut start: Option<V3> = None;
    let mut held = Part { points: vec![points[0]], bends: vec![bends[0]], held: true, ..Default::default() };
    while at < free.len() {
        let mut till = at + free[at..].iter().take_while(|f| **f == free[at]).count();
        if free[at] {
            let toward = |from: usize, to: usize, by: f32| add(points[from], scale(norm(sub(points[to], points[from])), by));
            let [cut, back] = [if at > 0 { cut_by(&points, &bends, at) } else { 0.0 }, if till < free.len() { cut_by(&points, &bends, till) } else { 0.0 }];
            let room = |by: f32, k: usize| by + cut_by(&points, &bends, k) + 1.0 < dist(points[at], points[at + 1]);
            let short = if till == at + 1 { cut + back + LEAST > dist(points[at], points[till]) } else { !room(cut, at + 1) || back + cut_by(&points, &bends, till - 1) + 1.0 >= dist(points[till - 1], points[till]) };
            if !short {
                let (first, last) = (toward(at, at + 1, cut), toward(till, till - 1, back));
                if at > 0 {
                    if cut > 0.0 {
                        held.points.push(first);
                        held.bends.push(0.0);
                    } else if let Some(b) = held.bends.last_mut() {
                        *b = 0.0;
                    }
                    out.push(held);
                }
                let inner = at + 1..till;
                let way = std::iter::once(first).chain(points[inner.clone()].iter().copied()).chain([last]).collect();
                let radii = std::iter::once(0.0).chain(bends[inner].iter().copied()).chain([0.0]).collect();
                out.push(level(way, radii, [at > 0, till < free.len()]));
                start = Some(last);
                held = Part { points: vec![last], bends: vec![0.0], held: true, ..Default::default() };
                if back > 0.0 && till < free.len() {
                    held.points.push(points[till]);
                    held.bends.push(bends[till]);
                }
                at = till;
                continue;
            }
            // No room on its first stretch: that is held, too.
            till = at + 1;
        }
        held.points.extend(&points[at + 1..=till]);
        held.bends.extend(&bends[at + 1..=till]);
        at = till;
    }
    if start.is_none() || held.points.len() > 1 {
        out.push(held);
    }
    if out.is_empty() { whole(true) } else { out }
}

/// The open way `way` of the line `points` without its stretches outside of the cable ducts (`inside`) between it and
/// what is held: those stay where they are, too. Where it comes down to the duct from above (`up`), it is open from
/// halfway down: it goes down as far as its layer lies, and runs level from there.
pub(super) fn from_ducts(way: &[V3], points: &[V3], up: V3, inside: &dyn Fn(V3) -> bool) -> Vec<V3> {
    let ends = |a: Option<&V3>, b: Option<&V3>| a.zip(b).is_some_and(|(a, b)| dist(*a, *b) <= ON_IT);
    let within = |s: &[V3]| inside(scale(add(s[0], s[1]), 0.5));
    let (Some(first), Some(last)) = (way.windows(2).position(within), way.windows(2).rposition(within)) else { return Vec::new() };
    let from = if ends(way.first(), points.first()) { 0 } else { first };
    let to = if ends(way.last(), points.last()) { way.len() - 1 } else { last + 1 };
    let mut out = way[from..=to].to_vec();
    let halfway = |k: usize, outer: usize| (dot(norm(sub(way[outer], way[k])), up).abs() > 0.9).then(|| scale(add(way[k], way[outer]), 0.5));
    if let Some(q) = from.checked_sub(1).and_then(|outer| halfway(from, outer)) {
        out.insert(0, q);
    }
    if let Some(q) = (to + 1 < way.len()).then(|| halfway(to, to + 1)).flatten() {
        out.push(q);
    }
    out
}

/// The way `points` with its long stretches along an axis: one that slopes a little all the way comes
/// to its level near its first end, near its last one where only that is `held`. It runs straight on
/// from an end held first.
fn level(points: Vec<V3>, bends: Vec<f32>, held: [bool; 2]) -> Part {
    let last = points.len() - 1;
    let mut out = Part { points: vec![points[0]], bends: vec![bends[0]], ..Default::default() };
    for k in 1..=last {
        let (a, b) = (points[k - 1], points[k]);
        let d = sub(b, a);
        let axis = (0..3).fold(0, |m, n| if d[n].abs() > d[m].abs() { n } else { m });
        let aside: V3 = std::array::from_fn(|n| if n == axis { 0.0 } else { d[n] });
        let along: V3 = std::array::from_fn(|n| if n == axis { d[n].signum() } else { 0.0 });
        let off = dist(aside, [0.0; 3]);
        let bend = bends.iter().copied().fold(0.0, f32::max);
        let (ramp, stub) = (RAMP * off, 0.2 * bend + 3.0);
        if off > 1e-3 && 2.0 * (ramp + stub) + LEAST < d[axis].abs() {
            let at_end = k == last && held[1];
            let from_start = k == 1 && held[0] && !at_end;
            let stub = if at_end || from_start { stub } else { 0.0 };
            let (near, far) = (scale(along, stub), scale(along, stub + ramp));
            let steps = if at_end { [sub(sub(b, aside), far), sub(b, near)] } else { [add(a, near), add(add(a, aside), far)] };
            let steps = if at_end || from_start { &steps[..] } else { &steps[1..] };
            out.points.extend(steps);
            out.bends.extend(steps.iter().map(|_| bend));
            if from_start {
                out.leave[0] = along;
            }
            if at_end {
                out.leave[1] = scale(along, -1.0);
            }
        }
        out.points.push(b);
        out.bends.push(bends[k]);
    }
    out
}

/// The parts laid, as one line again.
pub(super) fn joined<'a>(laid: impl IntoIterator<Item = &'a Vec<V3>>) -> Vec<V3> {
    let mut out: Vec<V3> = Vec::new();
    for way in laid {
        let skip = usize::from(out.last().zip(way.first()).is_some_and(|(a, b)| dist(*a, *b) < 0.05));
        out.extend(&way[skip..]);
    }
    out
}

#[cfg(test)]
mod tests;
