//! Points and lines in the plane, in tenths of a millimetre.

use crate::file::{Kind, Object, Point};

pub fn length(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// The point of segment `a`–`b` nearest to `p`.
pub fn foot(p: Point, a: Point, b: Point) -> Point {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let square = dx * dx + dy * dy;
    let t = if square == 0.0 { 0.0 } else { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / square).clamp(0.0, 1.0) };
    (a.0 + t * dx, a.1 + t * dy)
}

pub fn distance(p: Point, a: Point, b: Point) -> f64 {
    length(p, foot(p, a, b))
}

pub fn segments(points: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    points.windows(2).map(|w| (w[0], w[1]))
}

pub fn on_line(p: Point, line: &[Point], near: f64) -> bool {
    segments(line).any(|(a, b)| distance(p, a, b) <= near)
}

/// The sides of a closed shape.
pub fn sides(points: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    points.iter().copied().zip(points.iter().copied().cycle().skip(1))
}

/// The lines an object draws itself.
pub fn drawn(o: &Object) -> Vec<(Point, Point)> {
    match o.kind {
        Kind::Line | Kind::Bezier => segments(&o.points).collect(),
        Kind::Rectangle | Kind::Polygon | Kind::Ellipse | Kind::Image => sides(&o.points).collect(),
        _ => Vec::new(),
    }
}

/// The insides of both segments meet.
pub fn cross(p: Point, q: Point, a: Point, b: Point) -> bool {
    let side = |u: Point, v: Point, w: Point| (v.0 - u.0) * (w.1 - u.1) - (v.1 - u.1) * (w.0 - u.0);
    side(p, q, a) * side(p, q, b) < 0.0 && side(a, b, p) * side(a, b, q) < 0.0
}

/// Where the lines through both segments meet.
pub fn meet(p: Point, q: Point, a: Point, b: Point) -> Option<Point> {
    let d = (p.0 - q.0) * (a.1 - b.1) - (p.1 - q.1) * (a.0 - b.0);
    let t = ((p.0 - a.0) * (a.1 - b.1) - (p.1 - a.1) * (a.0 - b.0)) / d;
    (d.abs() >= 1e-9).then_some((p.0 + t * (q.0 - p.0), p.1 + t * (q.1 - p.1)))
}

/// An upright rectangle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub a: Point,
    pub b: Point,
}

impl Area {
    pub fn of(points: &[Point]) -> Area {
        let first = points.first().copied().unwrap_or_default();
        points.iter().fold(Area { a: first, b: first }, |r, p| Area { a: (r.a.0.min(p.0), r.a.1.min(p.1)), b: (r.b.0.max(p.0), r.b.1.max(p.1)) })
    }

    pub fn width(&self) -> f64 {
        self.b.0 - self.a.0
    }

    pub fn height(&self) -> f64 {
        self.b.1 - self.a.1
    }

    pub fn longest(&self) -> f64 {
        self.width().max(self.height())
    }

    pub fn middle(&self) -> Point {
        ((self.a.0 + self.b.0) / 2.0, (self.a.1 + self.b.1) / 2.0)
    }

    pub fn holds(&self, p: Point, margin: f64) -> bool {
        self.a.0 - margin <= p.0 && p.0 <= self.b.0 + margin && self.a.1 - margin <= p.1 && p.1 <= self.b.1 + margin
    }

    /// From its edge, 0 inside.
    pub fn distance(&self, p: Point) -> f64 {
        let beyond = |lo: f64, v: f64, hi: f64| (lo - v).max(0.0).max(v - hi);
        beyond(self.a.0, p.0, self.b.0).hypot(beyond(self.a.1, p.1, self.b.1))
    }
}

/// Things that belong together, by their index.
pub struct Groups(Vec<usize>);

impl Groups {
    pub fn new(n: usize) -> Groups {
        Groups((0..n).collect())
    }

    pub fn root(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }

    pub fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.0[b] = a;
    }
}
