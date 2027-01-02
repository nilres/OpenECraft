//! Points and lines in the units of a drawing.

use openecraft_import::model::Point;
use std::collections::HashMap;

/// Two points this near are one.
pub const TOL: f64 = 1e-3;

pub fn distance(p: Point, q: Point) -> f64 {
    (p.0 - q.0).hypot(p.1 - q.1)
}

pub fn same(p: Point, q: Point) -> bool {
    (p.0 - q.0).abs() < TOL && (p.1 - q.1).abs() < TOL
}

/// The nearest point of the line from `a` to `b`.
pub fn foot(p: Point, a: Point, b: Point) -> Point {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 { 0.0 } else { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length).clamp(0.0, 1.0) };
    (a.0 + t * dx, a.1 + t * dy)
}

/// Whether `p` lies on the line from `a` to `b`, its ends included.
pub fn on(p: Point, a: Point, b: Point, tol: f64) -> bool {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dy * dy;
    if length < 1e-12 {
        return distance(p, a) < tol;
    }
    let t = ((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length;
    (-1e-9..=1.0 + 1e-9).contains(&t) && distance(p, (a.0 + t * dx, a.1 + t * dy)) < tol
}

/// On the line, but on neither of its ends.
pub fn inside(p: Point, a: Point, b: Point) -> bool {
    !same(p, a) && !same(p, b) && on(p, a, b, TOL)
}

/// Lines by the cells they pass, so that a point is compared with those near it only.
pub struct Grid {
    size: f64,
    cells: HashMap<(i64, i64), Vec<usize>>,
}

impl Grid {
    pub fn new(lines: impl Iterator<Item = (Point, Point)> + Clone, tol: f64) -> Grid {
        let (mut low, mut high) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
        for p in lines.clone().flat_map(|(a, b)| [a, b]) {
            low = (low.0.min(p.0), low.1.min(p.1));
            high = (high.0.max(p.0), high.1.max(p.1));
        }
        let size = (high.0 - low.0).max(high.1 - low.1).max(1e-6) / 64.0 + 2.0 * tol;
        let mut grid = Grid { size, cells: HashMap::new() };
        for (i, (a, b)) in lines.enumerate() {
            let (from, to) = (grid.cell((a.0.min(b.0) - tol, a.1.min(b.1) - tol)), grid.cell((a.0.max(b.0) + tol, a.1.max(b.1) + tol)));
            for x in from.0..=to.0 {
                for y in from.1..=to.1 {
                    grid.cells.entry((x, y)).or_default().push(i);
                }
            }
        }
        grid
    }

    fn cell(&self, p: Point) -> (i64, i64) {
        ((p.0 / self.size).floor() as i64, (p.1 / self.size).floor() as i64)
    }

    /// The lines that may be at `p`, in their order.
    pub fn near(&self, p: Point) -> &[usize] {
        self.cells.get(&self.cell(p)).map_or(&[], Vec::as_slice)
    }
}

/// Where the coordinates of a block come to lie.
#[derive(Clone, Copy)]
pub struct Place {
    m: [f64; 4],
    d: Point,
    pub angle: f64,
}

impl Place {
    pub const HERE: Place = Place { m: [1.0, 0.0, 0.0, 1.0], d: (0.0, 0.0), angle: 0.0 };

    pub fn new(at: Point, scale: Point, angle: f64, base: Point) -> Place {
        let (s, c) = angle.sin_cos();
        let m = [c * scale.0, -s * scale.1, s * scale.0, c * scale.1];
        Place { m, d: (at.0 - m[0] * base.0 - m[1] * base.1, at.1 - m[2] * base.0 - m[3] * base.1), angle }
    }

    pub fn at(&self, p: Point) -> Point {
        (self.m[0] * p.0 + self.m[1] * p.1 + self.d.0, self.m[2] * p.0 + self.m[3] * p.1 + self.d.1)
    }

    /// `inner` is placed inside a block that is placed so.
    pub fn of(&self, inner: &Place) -> Place {
        let (a, b) = (&self.m, &inner.m);
        Place { m: [a[0] * b[0] + a[1] * b[2], a[0] * b[1] + a[1] * b[3], a[2] * b[0] + a[3] * b[2], a[2] * b[1] + a[3] * b[3]], d: self.at(inner.d), angle: self.angle + inner.angle }
    }
}
