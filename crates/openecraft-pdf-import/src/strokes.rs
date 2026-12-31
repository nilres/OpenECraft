//! Drawing habits of CAD programs made plain before symbols and conductors are looked for: rings that fill a dot, lines a
//! trace off their axis, arcs over which a conductor passes another one, the element of an overload release drawn in
//! one line with its conductors.

use crate::page::{dist, union, Page, Path, Point, Rect, Segment};
use crate::symbols::{is_line, meet, only_line, Stretch};
use crate::wires::{SKEW, TOUCH};

/// A dot of rings: its largest radius and the widest gap between two of them.
const RING: f64 = 1.0;
const RING_GAP: f64 = 0.35;
/// How far the ends of a line may be off its axis, and in parts of its length.
const OFF_AXIS: f64 = 0.4;
const OFF_AXIS_SHARE: f64 = 0.015;
/// The way over another conductor: from one end of the arc to the other, how much of a half circle it is.
const HOP: std::ops::RangeInclusive<f64> = 1.0..=5.0;
const HALF: f64 = 0.15;
/// The element of an overload release: its sides, and the sides of the box around it.
const ELEMENT: std::ops::RangeInclusive<f64> = 1.0..=4.0;
const ELEMENT_BOX: std::ops::RangeInclusive<f64> = 2.0..=12.0;

pub fn tidy(page: &mut Page) {
    join_rings(page);
    over_others(page);
    apart(page);
    elements(page);
    crate::contacts::join(page);
}

/// The axis along which a line runs: 0 level, 1 upright.
pub fn axis((a, b): Stretch) -> Option<usize> {
    (0..2).find(|k| (a[1 - k] - b[1 - k]).abs() <= SKEW && (a[*k] - b[*k]).abs() > SKEW)
}

/// The half circles by which a conductor passes another one become straight.
fn over_others(page: &mut Page) {
    let lines: Vec<Stretch> = page.paths.iter().filter(|p| p.fill.is_none() && p.stroke.is_some()).flat_map(|p| p.segments.iter().filter_map(is_line)).collect();
    // The ends of all arcs: one may follow another.
    let chord = |p: &Path| -> Option<Stretch> {
        if p.fill.is_some() || p.stroke.is_none() || p.segments.is_empty() || p.segments.iter().any(|s| !matches!(s, Segment::Arc { .. } | Segment::Bezier(_))) {
            return None;
        }
        let (a, b) = (p.segments.first()?.ends()?.0, p.segments.last()?.ends()?.1);
        let k = axis((a, b))?;
        let r: Rect = p.segments.iter().map(Segment::bounds).reduce(union)?;
        let long = (a[k] - b[k]).abs();
        let deep = r[3 - k] - r[1 - k];
        (HOP.contains(&long) && (deep - long / 2.0).abs() <= HALF * long && (r[k + 2] - r[k] - long).abs() <= HALF * long).then_some((a, b))
    };
    let hops: Vec<(usize, Stretch)> = page.paths.iter().enumerate().filter_map(|(i, p)| Some((i, chord(p)?))).collect();
    let straight: Vec<(usize, Stretch)> = hops.into_iter().filter(|(_, (a, b))| {
        let Some(k) = axis((*a, *b)) else { return false };
        let middle = (a[k] + b[k]) / 2.0;
        let across = lines.iter().any(|(c, d)| axis((*c, *d)) == Some(1 - k) && (c[k] - middle).abs() <= HALF * (a[k] - b[k]).abs() && c[1 - k].min(d[1 - k]) < a[1 - k] - TOUCH && c[1 - k].max(d[1 - k]) > a[1 - k] + TOUCH);
        // A conductor leads on in the same line at both ends.
        let on = |p: Point, o: Point| lines.iter().any(|(c, d)| axis((*c, *d)) == Some(k) && [(c, d), (d, c)].into_iter().any(|(e, f)| dist(*e, p) <= TOUCH && (f[k] - p[k]) * (p[k] - o[k]) > 0.0));
        across && on(*a, *b) && on(*b, *a)
    }).collect();
    for (i, (a, b)) in straight {
        page.paths[i].segments = vec![Segment::Line(a, b)];
    }
}

/// Some programs write what lies end to end as one path: a conductor, the leg of a symbol and the symbol itself. It is
/// taken apart where the line goes straight on.
fn apart(page: &mut Page) {
    for mut p in std::mem::take(&mut page.paths) {
        let lines: Option<Vec<Stretch>> = p.segments.iter().map(is_line).collect();
        let Some(lines) = lines.filter(|l| l.len() >= 2 && p.fill.is_none() && p.stroke.is_some()) else {
            page.paths.push(p);
            continue;
        };
        let mut parts: Vec<Vec<Segment>> = vec![Vec::new()];
        for (k, l) in lines.iter().enumerate() {
            let on = k > 0 && dist(lines[k - 1].1, l.0) <= SKEW && axis(*l).is_some_and(|x| axis(lines[k - 1]) == Some(x) && (l.1[x] - l.0[x]) * (lines[k - 1].1[x] - lines[k - 1].0[x]) > 0.0);
            if on {
                parts.push(Vec::new());
            }
            if let Some(last) = parts.last_mut() {
                last.push(Segment::Line(l.0, l.1));
            }
        }
        p.segments.clear();
        page.paths.extend(parts.into_iter().map(|segments| Path { segments, ..p.clone() }));
    }
}

/// The element of an overload release, a step aside and back in a conductor within a box, belongs to the box with what of
/// the conductor is in it. It would else be a conductor with corners past the device.
fn elements(page: &mut Page) {
    let boxes: Vec<(usize, Rect)> = page.paths.iter().enumerate().filter_map(|(i, p)| {
        let lines: Vec<Stretch> = p.segments.iter().map(is_line).collect::<Option<_>>()?;
        let r = p.bounds()?;
        (p.fill.is_none() && lines.len() == 4 && lines.iter().all(|l| axis(*l).is_some()) && dist(lines[0].0, lines[3].1) <= TOUCH && ELEMENT_BOX.contains(&(r[2] - r[0])) && ELEMENT_BOX.contains(&(r[3] - r[1]))).then_some((i, r))
    }).collect();
    let mut frames: Vec<Option<Rect>> = page.paths.iter().map(Path::bounds).collect();
    for (i, r) in boxes {
        let inside = |p: Point| r[0] + TOUCH < p[0] && p[0] < r[2] - TOUCH && r[1] + TOUCH < p[1] && p[1] < r[3] - TOUCH;
        let stroke = page.paths[i].stroke.clone();
        let near: Vec<(usize, Vec<Stretch>)> = page.paths.iter().enumerate().filter(|(j, p)| *j != i && frames[*j].is_some_and(|f| meet(f, r)) && p.fill.is_none() && p.stroke == stroke).filter_map(|(j, p)| {
            let lines: Vec<Stretch> = p.segments.iter().map(is_line).collect::<Option<_>>()?;
            lines.iter().any(|(a, b)| inside(*a) || inside(*b)).then_some((j, lines))
        }).collect();
        let all: Vec<Stretch> = near.iter().flat_map(|n| n.1.iter().copied()).collect();
        if !(0..2).any(|k| is_element(&all, k, inside)) {
            continue;
        }
        let mut inner = Vec::new();
        for (j, lines) in near {
            let mut outer = Vec::new();
            for l in lines {
                let (within, out) = cut(l, r);
                inner.extend(within.map(|l| Segment::Line(l.0, l.1)));
                outer.extend(out.into_iter().map(|l| Segment::Line(l.0, l.1)));
            }
            page.paths[j].segments = outer;
            frames[j] = page.paths[j].bounds();
        }
        let at = 2.min(page.paths[i].segments.len());
        page.paths[i].segments.splice(at..at, inner);
        frames[i] = page.paths[i].bounds();
    }
    page.paths.retain(|p| !p.segments.is_empty());
}

/// The lines in a box are one conductor along the axis `k` with one step aside and back.
fn is_element(lines: &[Stretch], k: usize, inside: impl Fn(Point) -> bool) -> bool {
    let m = 1 - k;
    let across: Vec<&Stretch> = lines.iter().filter(|l| axis(**l) == Some(m)).collect();
    let along: Vec<&Stretch> = lines.iter().filter(|l| axis(**l) == Some(k)).collect();
    if across.len() != 2 || across.len() + along.len() != lines.len() || !across.iter().all(|l| inside(l.0) && inside(l.1) && ELEMENT.contains(&dist(l.0, l.1))) {
        return false;
    }
    let from = |l: &Stretch| [l.0[m], l.1[m]];
    let row = from(across[0]).into_iter().find(|v| from(across[1]).iter().any(|w| (v - w).abs() <= TOUCH) && along.iter().any(|l| (l.0[m] - v).abs() <= TOUCH && !(inside(l.0) && inside(l.1))));
    let Some(row) = row else { return false };
    let (outside, step): (Vec<&Stretch>, Vec<&Stretch>) = along.into_iter().partition(|l| (l.0[m] - row).abs() <= TOUCH);
    let [side] = step[..] else { return false };
    let gap = (across[0].0[k] - across[1].0[k]).abs();
    // Nothing leads straight on past the step.
    let (low, high) = (across[0].0[k].min(across[1].0[k]), across[0].0[k].max(across[1].0[k]));
    let past = outside.iter().any(|l| l.0[k].min(l.1[k]) < high - TOUCH && l.0[k].max(l.1[k]) > low + TOUCH);
    ELEMENT.contains(&gap) && (dist(side.0, side.1) - gap).abs() <= TOUCH && !past
}

/// What of an upright line is in a box, and the rest.
fn cut((a, b): Stretch, r: Rect) -> (Option<Stretch>, Vec<Stretch>) {
    let Some(k) = axis((a, b)) else { return (Some((a, b)), Vec::new()) };
    let (low, high) = (a[k].min(b[k]), a[k].max(b[k]));
    let point = |v: f64| {
        let mut p = a;
        p[k] = v;
        p
    };
    let (from, to) = (low.max(r[k]), high.min(r[k + 2]));
    let within = (to - from > SKEW).then(|| (point(from), point(to)));
    let out = [(low, high.min(r[k])), (low.max(r[k + 2]), high)].into_iter().filter(|(u, v)| v - u > SKEW).map(|(u, v)| (point(u), point(v))).collect();
    (within, out)
}

/// A dot some programs fill with rings around one middle, each as far from the next as they are wide, becomes one.
fn join_rings(page: &mut Page) {
    let ring = |p: &Path| match p.segments[..] {
        [Segment::Circle { c, r }] if p.fill.is_none() => p.stroke.as_ref().filter(|s| s.dash.is_empty()).map(|_| (c, r)),
        _ => None,
    };
    let mut k = 0;
    while k < page.paths.len() {
        let Some((c, outer)) = ring(&page.paths[k]) else {
            k += 1;
            continue;
        };
        let same = |p: &Path| p.stroke == page.paths[k].stroke && ring(p).is_some_and(|(o, _)| dist(o, c) <= TOUCH / 2.0);
        let end = (k + 1..page.paths.len()).find(|j| !same(&page.paths[*j])).unwrap_or(page.paths.len());
        let mut radii: Vec<f64> = page.paths[k..end].iter().filter_map(|p| ring(p).map(|r| r.1)).collect();
        radii.sort_by(f64::total_cmp);
        let most = radii.last().copied().unwrap_or(outer);
        if radii.len() >= 2 && most <= RING && radii[0] <= RING_GAP && radii.windows(2).all(|w| w[1] - w[0] <= RING_GAP) {
            page.paths[k].segments = vec![Segment::Circle { c, r: most }];
            page.paths[k].fill = page.paths[k].stroke.as_ref().map(|s| s.color);
            page.paths.drain(k + 1..end);
            k += 1;
        } else {
            k = end;
        }
    }
}

/// A long line that is off its axis by a trace, as conductors drawn without a grid are, becomes two on it with a step
/// in the middle. Its ends stay where they are.
pub fn square_up(page: &mut Page) {
    for p in page.paths.iter_mut().filter(|p| p.fill.is_none() && p.stroke.is_some()) {
        let Some((a, b)) = only_line(p) else { continue };
        let d = [(b[0] - a[0]).abs(), (b[1] - a[1]).abs()];
        let (off, k) = if d[0] < d[1] { (d[0], 0) } else { (d[1], 1) };
        if off <= SKEW || off > OFF_AXIS || off > OFF_AXIS_SHARE * d[1 - k] {
            continue;
        }
        let half = (a[1 - k] + b[1 - k]) / 2.0;
        let on = |p: Point| if k == 0 { [p[0], half] } else { [half, p[1]] };
        p.segments = vec![Segment::Line(a, on(a)), Segment::Line(on(a), on(b)), Segment::Line(on(b), b)];
    }
}

#[cfg(test)]
mod tests;
