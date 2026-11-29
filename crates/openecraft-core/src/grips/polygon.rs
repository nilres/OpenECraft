//! Grips of an item drawn as a list of points, a closed outline (machines and buildings
//! of the field wiring) or an open path (routing paths of the panel layout): its
//! corners are dragged, it is picked on its edges (a closed one also inside) and turns
//! about the middle of its extent.

use super::Grip;
use crate::geom::{dist_to_segment, p, P, R};
use crate::graphics::turn_about;

/// The corners as grips.
pub fn grips(pts: &[P]) -> Vec<(Grip, P)> {
    pts.iter().enumerate().map(|(i, q)| (Grip::Point(i), *q)).collect()
}

/// Distance from `q` to the edges; 0 inside a closed outline.
pub fn distance(pts: &[P], closed: bool, q: P) -> f32 {
    let n = pts.len();
    let edges = if closed && n > 2 { n } else { n.saturating_sub(1) };
    let d = (0..edges).map(|i| dist_to_segment(q, pts[i], pts[(i + 1) % n])).fold(f32::INFINITY, f32::min);
    if closed && n > 2 && inside(pts, q) { 0.0 } else if n == 1 { q.dist(pts[0]) } else { d }
}

fn inside(pts: &[P], q: P) -> bool {
    let mut c = false;
    let mut j = pts.len() - 1;
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[j]);
        if (a.y > q.y) != (b.y > q.y) && q.x < (b.x - a.x) * (q.y - a.y) / (b.y - a.y) + a.x {
            c = !c;
        }
        j = i;
    }
    c
}

/// The middle the points turn about and the point the turning handle grows from (the
/// top middle of their extent); none for fewer than two points.
pub fn turn_handle(pts: &[P]) -> Option<(P, P)> {
    let mut r = R::nothing();
    pts.iter().for_each(|q| r.extend(*q));
    (pts.len() > 1 && r.is_valid()).then(|| (r.center(), p(r.center().x, r.min.y)))
}

/// The points turned by `deg` degrees counter-clockwise about `pivot`.
pub fn turned(pts: &[P], pivot: P, deg: f32) -> Vec<P> {
    pts.iter().map(|q| turn_about(pivot, *q, deg)).collect()
}

#[cfg(test)]
mod tests;
