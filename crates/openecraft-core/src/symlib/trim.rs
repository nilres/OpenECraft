//! Trimming of symbol strokes at their intersections with other strokes.

use std::borrow::Cow;

use crate::geom::{p, CircularArc, P};
use crate::symbols::Prim;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrimMode {
    #[default]
    Remove,
    Keep,
}

/// The indicated span, its endpoints, and the replacement at the original draw order.
#[derive(Debug)]
pub struct TrimPlan {
    index: usize,
    pub section: Prim,
    pub ends: [P; 2],
    replacement: Vec<Prim>,
}

impl TrimPlan {
    /// Apply to the same strokes used to make the plan.
    pub fn apply(self, prims: &mut Vec<Prim>) -> usize {
        let count = self.replacement.len();
        prims.splice(self.index..=self.index, self.replacement);
        count
    }
}

#[derive(Clone, Copy)]
struct Segment(P, P);

fn dot(a: P, b: P) -> f64 {
    f64::from(a.x) * f64::from(b.x) + f64::from(a.y) * f64::from(b.y)
}

fn cross(a: P, b: P) -> f64 {
    dot(p(-a.y, a.x), b)
}

impl Segment {
    fn at(self, t: f32) -> P {
        self.0 + (self.1 - self.0) * t
    }

    fn project(self, q: P) -> f32 {
        let d = self.1 - self.0;
        let length = dot(d, d);
        if length == 0.0 {
            0.0
        } else {
            (dot(q - self.0, d) / length).clamp(0.0, 1.0) as f32
        }
    }
}

// Each polyline edge occupies one unit; a circular contour occupies [0, 1].
enum Contour<'a> {
    Poly { points: Cow<'a, [P]>, closed: bool },
    Round { arc: CircularArc, closed: bool },
}

impl<'a> Contour<'a> {
    fn of(prim: &'a Prim) -> Option<Self> {
        match prim {
            Prim::Line { a, b, .. } => Some(Self::Poly {
                points: Cow::Owned(vec![*a, *b]),
                closed: false,
            }),
            Prim::Poly {
                pts,
                closed,
                fill: false,
            }
            | Prim::Path {
                pts,
                closed,
                fill: false,
                ..
            } if pts.len() >= 2 => {
                let mut points = Cow::Borrowed(pts.as_slice());
                if pts.windows(2).any(|ab| ab[0] == ab[1]) {
                    points.to_mut().dedup();
                }
                if *closed && points.len() > 2 && points.first() == points.last() {
                    points.to_mut().pop();
                }
                let closed = *closed && points.len() > 2;
                (points.len() >= 2).then_some(Self::Poly { points, closed })
            }
            Prim::Circle {
                c, r, fill: false, ..
            } if *r > 0.0 => Some(Self::Round {
                arc: CircularArc {
                    c: *c,
                    r: *r,
                    start: 0.0,
                    sweep: 360.0,
                },
                closed: true,
            }),
            Prim::Arc { arc, .. }
                if arc.r > 0.0 && arc.sweep.abs() > 0.0 && arc.sweep.abs() <= 360.0 =>
            {
                Some(Self::Round {
                    arc: *arc,
                    closed: arc.sweep.abs() == 360.0,
                })
            }
            _ => None,
        }
    }

    fn domain(&self) -> (f32, bool) {
        match self {
            Self::Poly { points, closed } => {
                ((points.len() - usize::from(!closed)) as f32, *closed)
            }
            Self::Round { closed, .. } => (1.0, *closed),
        }
    }

    fn segments(points: &[P], closed: bool) -> impl Iterator<Item = Segment> + '_ {
        let n = points.len() - usize::from(!closed);
        (0..n).map(|i| Segment(points[i], points[(i + 1) % points.len()]))
    }

    fn nearest(&self, q: P) -> Option<(f32, f32)> {
        match self {
            Self::Poly { points, closed } => Self::segments(points, *closed)
                .enumerate()
                .filter(|(_, s)| s.0 != s.1)
                .map(|(i, s)| {
                    let t = s.project(q);
                    (i as f32 + t, q.dist(s.at(t)))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1)),
            Self::Round { arc, .. } => {
                let t = arc.nearest_parameter(q);
                let distance = if arc.parameter(q) <= 1.0 {
                    (q.dist(arc.c) - arc.r).abs()
                } else {
                    q.dist(arc.point(t))
                };
                Some((t, distance))
            }
        }
    }

    fn point(&self, t: f32) -> P {
        match self {
            Self::Poly { points, .. } => {
                let i = t.floor() as usize % points.len();
                Segment(points[i], points[(i + 1) % points.len()]).at(t.fract())
            }
            Self::Round { arc, .. } => arc.point(t),
        }
    }

    fn fragment(&self, prim: &Prim, from: f32, to: f32) -> Prim {
        if let Self::Round { arc, .. } = self {
            let color = match prim {
                Prim::Circle { color, .. } | Prim::Arc { color, .. } => *color,
                _ => unreachable!("a circular contour comes from a circle or an arc"),
            };
            return Prim::Arc {
                arc: arc.section(from, to),
                color,
            };
        }
        let start = self.point(from);
        let end = self.point(to);
        if let Prim::Line { dashed, .. } = prim {
            return Prim::Line {
                a: start,
                b: end,
                dashed: *dashed,
            };
        }
        let mut pts = vec![start];
        for i in from.floor() as usize + 1..to.ceil() as usize {
            pts.push(self.point(i as f32));
        }
        pts.push(end);
        pts.dedup();
        match prim {
            Prim::Path {
                color,
                width,
                dashed,
                ..
            } => Prim::Path {
                pts,
                closed: false,
                fill: false,
                color: *color,
                width: *width,
                dashed: *dashed,
            },
            _ => Prim::Poly {
                pts,
                closed: false,
                fill: false,
            },
        }
    }

    fn cuts(&self, other: &Self, mut add: impl FnMut(f32)) {
        match (self, other) {
            (
                Self::Poly { points, closed },
                Self::Poly {
                    points: other,
                    closed: other_closed,
                },
            ) => {
                for (i, a) in Self::segments(points, *closed).enumerate() {
                    for b in Self::segments(other, *other_closed) {
                        if let Some(t) = crossing(a, b) {
                            add(i as f32 + t);
                        }
                    }
                }
            }
            (Self::Poly { points, closed }, Self::Round { arc, .. }) => {
                for (i, s) in Self::segments(points, *closed).enumerate() {
                    for t in segment_circle(s, *arc).into_iter().flatten() {
                        if arc_parameter(*arc, s.at(t)).is_some() {
                            add(i as f32 + t);
                        }
                    }
                }
            }
            (Self::Round { arc, .. }, Self::Poly { points, closed }) => {
                for s in Self::segments(points, *closed) {
                    for t in segment_circle(s, *arc).into_iter().flatten() {
                        if let Some(t) = arc_parameter(*arc, s.at(t)) {
                            add(t);
                        }
                    }
                }
            }
            (Self::Round { arc, .. }, Self::Round { arc: other, .. }) => {
                for q in circle_crossings(*arc, *other).into_iter().flatten() {
                    if let (Some(t), Some(_)) = (arc_parameter(*arc, q), arc_parameter(*other, q)) {
                        add(t);
                    }
                }
            }
        }
    }
}

const PARAM_EPS: f32 = 1e-6;

fn unit(t: f64) -> Option<f32> {
    let eps = f64::from(PARAM_EPS);
    (-eps..=1.0 + eps)
        .contains(&t)
        .then_some(t.clamp(0.0, 1.0) as f32)
}

fn arc_parameter(arc: CircularArc, q: P) -> Option<f32> {
    let endpoint_eps = arc.r * (8.0 * f32::EPSILON);
    if q.dist(arc.point(0.0)) <= endpoint_eps {
        return Some(0.0);
    }
    if q.dist(arc.point(1.0)) <= endpoint_eps {
        return Some(1.0);
    }
    unit(f64::from(arc.parameter(q)))
}

fn crossing(a: Segment, b: Segment) -> Option<f32> {
    let (u, v, d) = (a.1 - a.0, b.1 - b.0, b.0 - a.0);
    let den = cross(u, v);
    if den.abs() <= 1e-12 * (dot(u, u) * dot(v, v)).sqrt() {
        return None; // Parallel or overlapping strokes do not define a unique cut.
    }
    unit(cross(d, u) / den)?;
    unit(cross(d, v) / den)
}

fn segment_circle(s: Segment, arc: CircularArc) -> [Option<f32>; 2] {
    let (d, v) = (s.1 - s.0, arc.c - s.0);
    let length2 = dot(d, d);
    if length2 == 0.0 {
        return [None; 2];
    }
    let r2 = f64::from(arc.r).powi(2);
    let height2 = r2 - cross(d, v).powi(2) / length2;
    // The radius and the input points have already been rounded to f32.
    if height2 <= r2 * f64::from(4.0 * f32::EPSILON) {
        return [None; 2]; // No crossing at a tangency.
    }
    let middle = dot(v, d) / length2;
    let offset = (height2 / length2).sqrt();
    [unit(middle - offset), unit(middle + offset)]
}

fn circle_crossings(a: CircularArc, b: CircularArc) -> [Option<P>; 2] {
    let d = b.c - a.c;
    let distance = dot(d, d).sqrt();
    if distance == 0.0 {
        return [None; 2];
    }
    let (ra, rb) = (f64::from(a.r), f64::from(b.r));
    let along = (ra * ra - rb * rb + distance * distance) / (2.0 * distance);
    let height2 = ra * ra - along * along;
    if height2 <= ra * ra * f64::from(4.0 * f32::EPSILON) {
        return [None; 2];
    }
    let center = a.c + d * (along / distance) as f32;
    let offset = p(-d.y, d.x) * (height2.sqrt() / distance) as f32;
    [Some(center - offset), Some(center + offset)]
}

/// Finds the span under the cursor. Open ends can bound a span, but at least one real
/// cut is needed (two distinct cuts for a loop). No grid snapping is applied.
pub fn plan_trim(prims: &[Prim], cursor: P, tolerance: f32, mode: TrimMode) -> Option<TrimPlan> {
    let (index, contour, at, _) = prims
        .iter()
        .enumerate()
        .filter_map(|(i, prim)| {
            let contour = Contour::of(prim)?;
            let (at, distance) = contour.nearest(cursor)?;
            (distance <= tolerance).then_some((i, contour, at, distance))
        })
        .min_by(|a, b| a.3.total_cmp(&b.3))?;
    let (end, closed) = contour.domain();
    let normalize = |t: f32| {
        if closed && t >= end - PARAM_EPS {
            0.0
        } else {
            t
        }
    };
    let mut cuts = Vec::new();
    for (_, prim) in prims.iter().enumerate().filter(|(i, _)| *i != index) {
        if let Some(other) = Contour::of(prim) {
            contour.cuts(&other, |t| cuts.push(normalize(t)));
        }
    }
    if !closed {
        cuts.retain(|t| *t > PARAM_EPS && *t < end - PARAM_EPS);
    }
    cuts.sort_by(f32::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() <= PARAM_EPS);
    let required_cuts = if closed { 2 } else { 1 };
    if cuts.len() < required_cuts {
        return None;
    }
    let at = normalize(at);
    let next = cuts.partition_point(|t| *t <= at);
    let from = if next > 0 {
        cuts[next - 1]
    } else if closed {
        cuts[cuts.len() - 1] - end
    } else {
        0.0
    };
    let to = cuts
        .get(next)
        .copied()
        .unwrap_or(if closed { cuts[0] + end } else { end });
    if (next != 0 && at - from <= PARAM_EPS) || (next < cuts.len() && to - at <= PARAM_EPS) {
        return None;
    }
    // Shift intervals across the seam to non-negative parameters before slicing.
    let (from, to) = if from < 0.0 {
        (from + end, to + end)
    } else {
        (from, to)
    };
    let fragment = |a, b| contour.fragment(&prims[index], a, b);
    let section = fragment(from, to);
    let replacement = match mode {
        TrimMode::Keep => vec![section.clone()],
        TrimMode::Remove if closed => vec![fragment(to, from + end)],
        TrimMode::Remove => [(0.0, from), (to, end)]
            .into_iter()
            .filter(|(a, b)| b - a > PARAM_EPS)
            .map(|(a, b)| fragment(a, b))
            .collect(),
    };
    Some(TrimPlan {
        index,
        section,
        ends: [contour.point(from), contour.point(to)],
        replacement,
    })
}

#[cfg(test)]
mod tests;
