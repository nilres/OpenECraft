//! The drawn frame of a sheet.

use super::geometry::{segments, Area};
use crate::file::{Kind, Object, Point};

/// The drawing area inside the strips with the names of columns and rows, and the title block.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    inside: Area,
    title: Option<Area>,
}

fn upright(p: &[Point]) -> bool {
    segments(p).all(|(a, b)| (a.0 - b.0).abs() <= 1.0 || (a.1 - b.1).abs() <= 1.0)
}

fn boxy(o: &Object) -> bool {
    matches!(o.kind, Kind::Line | Kind::Rectangle | Kind::Polygon) && upright(&o.points)
}

impl Frame {
    /// The largest rectangle, where it holds nearly all of the drawing. `None`: the sheet draws no frame, all on it is
    /// content.
    pub fn of(objects: &[Object]) -> Option<Frame> {
        let all: Vec<&Object> = objects.iter().flat_map(Object::walk).collect();
        // The boxes of texts often reach over the edge of the sheet.
        let mut points: Vec<Point> = all.iter().filter(|o| !o.is_text()).flat_map(|o| o.points.iter().copied()).collect();
        if points.is_empty() {
            points = all.iter().flat_map(|o| o.points.iter().copied()).collect();
        }
        let closed = |o: &&Object| {
            let p = &o.points;
            boxy(o) && p.len() >= 4 && (p[0].0 - p[p.len() - 1].0).abs() <= 1.0 && (p[0].1 - p[p.len() - 1].1).abs() <= 1.0
        };
        let mut outer: Option<Area> = None;
        for area in objects.iter().filter(closed).map(|o| Area::of(&o.points)) {
            if outer.is_none_or(|o| area.width() * area.height() > o.width() * o.height()) {
                outer = Some(area);
            }
        }
        let outer = outer.filter(|o| points.iter().filter(|p| o.holds(**p, 10.0)).count() as f64 >= 0.98 * points.len() as f64 && o.width() > 1000.0 && o.height() > 700.0)?;
        let (w, h) = (outer.width(), outer.height());
        let mut inside = outer;
        for o in objects.iter().filter(|o| o.kind == Kind::Line && o.points.len() == 2) {
            let (a, b) = (o.points[0], o.points[1]);
            if (a.1 - b.1).abs() <= 1.0 && (b.0 - a.0).abs() >= 0.8 * w {
                if a.1 < outer.a.1 + 0.1 * h {
                    inside.a.1 = inside.a.1.max(a.1);
                } else if a.1 > outer.b.1 - 0.1 * h {
                    inside.b.1 = inside.b.1.min(a.1);
                }
            } else if (a.0 - b.0).abs() <= 1.0 && (b.1 - a.1).abs() >= 0.8 * h {
                if a.0 < outer.a.0 + 0.1 * w {
                    inside.a.0 = inside.a.0.max(a.0);
                } else if a.0 > outer.b.0 - 0.1 * w {
                    inside.b.0 = inside.b.0.min(a.0);
                }
            }
        }
        // The title block: the largest field in the corner at the bottom right, with those that touch it on the left.
        let near = |a: f64, b: f64| (a - b).abs() <= 10.0;
        let low: Vec<Area> = objects
            .iter()
            .filter(|o| boxy(o) && o.points.len() >= 3)
            .map(|o| Area::of(&o.points))
            .filter(|f| (near(f.b.1, inside.b.1) || near(f.b.1, outer.b.1)) && f.a.1 > outer.a.1 + 0.6 * h && f.width() > 10.0)
            .collect();
        let mut title: Option<Area> = None;
        for f in low.iter().filter(|f| near(f.b.0, inside.b.0) || near(f.b.0, outer.b.0)) {
            if title.is_none_or(|t| f.width() * f.height() > t.width() * t.height()) {
                title = Some(*f);
            }
        }
        if let Some(t) = &mut title {
            while let Some(f) = low.iter().find(|f| f.a.0 < t.a.0 - 1.0 && f.b.0 >= t.a.0 - 10.0) {
                t.a = (f.a.0, t.a.1.min(f.a.1));
            }
            t.b = (t.b.0.max(inside.b.0), t.b.1.max(inside.b.1));
        }
        Some(Frame { inside, title })
    }

    /// The object is part of the frame, not of the content.
    pub fn holds(&self, o: &Object) -> bool {
        let i = &self.inside;
        outside(o, true, |p| p.0 <= i.a.0 + 5.0 || p.0 >= i.b.0 - 5.0 || p.1 <= i.a.1 + 5.0 || p.1 >= i.b.1 - 5.0 || self.title.is_some_and(|t| t.holds(p, 5.0)))
    }
}

/// A line is outside with all its points and the middles between them, anything else with its middle.
fn outside(o: &Object, rectangles: bool, out: impl Fn(Point) -> bool) -> bool {
    let points: Vec<Point> = o.walk().iter().flat_map(|k| k.points.iter().copied()).collect();
    if points.is_empty() {
        return false;
    }
    if matches!(o.kind, Kind::Line | Kind::Polygon) || (rectangles && o.kind == Kind::Rectangle) {
        return points.iter().all(|p| out(*p)) && segments(&points).all(|(a, b)| out(((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)));
    }
    out(Area::of(&points).middle())
}

/// The object lies in the margin of an A4 sheet as the program draws its form.
pub fn in_margin(o: &Object) -> bool {
    outside(o, false, |p| p.0 <= 80.0 || p.0 >= 2860.0 || p.1 <= 80.0 || p.1 >= 1747.0)
}
