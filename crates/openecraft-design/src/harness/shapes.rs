//! What a harness looks like in space: its segments as tubes of their bundle diameter, the protections over them, fixings
//! and nodes, without triangles. The 3D exports (`openecraft-harness-formats`) and the 3D view of the panel layout both
//! draw these.

use super::topology::{point_at, polyline_length, Topology};
use super::{Harness, ProtectionKind};
use openecraft_parts::vec3::{dist, V3};

/// What a [`Shape`] is of: an index into the segments or nodes of the topology, or into the protections or fixings of the
/// harness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of {
    Segment(usize),
    Protection(usize),
    Fixing(usize),
    Node(usize),
}

/// The form of a shape, in the coordinates of the topology, mm.
#[derive(Clone, Debug, PartialEq)]
pub enum Form {
    /// Tubes along polylines, each with its radius.
    Tubes(Vec<(Vec<V3>, f32)>),
    /// A cube round its middle, with its edge.
    Cube(V3, f32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub of: Of,
    pub name: String,
    pub color: [u8; 3],
    pub form: Form,
}

/// The part of a polyline between the fractions `a` and `b` of its length.
pub fn sub_polyline(points: &[V3], a: f32, b: f32) -> Vec<V3> {
    let total = polyline_length(points);
    let (a, b) = (a.clamp(0.0, 1.0) * total, b.clamp(0.0, 1.0) * total);
    let mut out = vec![point_at(points, a / total.max(1e-6))];
    let mut run = 0.0;
    for w in points.windows(2) {
        run += dist(w[0], w[1]);
        if run > a && run < b {
            out.push(w[1]);
        }
    }
    out.push(point_at(points, b / total.max(1e-6)));
    out
}

/// The shapes of the harness `h` with the topology `t`: segments, protections, fixings, nodes.
pub fn of(h: &Harness, t: &Topology) -> Vec<Shape> {
    let mut out: Vec<Shape> = t
        .segments
        .iter()
        .enumerate()
        .map(|(i, s)| Shape { of: Of::Segment(i), name: s.name.clone(), color: [60, 60, 60], form: Form::Tubes(vec![(s.points.clone(), (s.diameter / 2.0).max(1.0))]) })
        .collect();
    for (i, p) in h.protections.iter().enumerate() {
        let color = match p.kind {
            ProtectionKind::Tape => [20, 20, 20],
            ProtectionKind::Tube | ProtectionKind::HeatShrink => [30, 30, 30],
            ProtectionKind::CorrugatedTube => [90, 90, 95],
            ProtectionKind::Sleeve => [40, 40, 120],
        };
        let tubes = t.covered(&p.segment).into_iter().map(|si| (sub_polyline(&t.segments[si].points, p.start.min(p.end), p.end.max(p.start)), t.segments[si].diameter / 2.0 + 1.5));
        out.push(Shape { of: Of::Protection(i), name: p.name.clone(), color, form: Form::Tubes(tubes.collect()) });
    }
    for (i, f) in h.fixings.iter().enumerate() {
        if let Some(si) = t.segment_index(&f.segment) {
            let s = &t.segments[si];
            out.push(Shape { of: Of::Fixing(i), name: f.name.clone(), color: [235, 235, 225], form: Form::Cube(point_at(&s.points, f.location), s.diameter + 6.0) });
        }
    }
    for (i, n) in t.nodes.iter().enumerate() {
        let (name, color, edge) = if n.connectors.is_empty() {
            let d = t.segments.iter().filter(|s| s.start == i || s.end == i).map(|s| s.diameter).fold(0.0, f32::max);
            (n.name.clone(), [60, 60, 60], d.max(2.0))
        } else {
            (n.connectors.join(" "), [200, 170, 60], 20.0)
        };
        out.push(Shape { of: Of::Node(i), name, color, form: Form::Cube(n.pos, edge) });
    }
    out
}

#[cfg(test)]
mod tests;
