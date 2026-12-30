//! Graphics and texts of KiCad as drawn on the sheet: y downwards, turned and mirrored with their symbol.

use super::files::Pin;
use super::{given, num, point, points};
use crate::sexpr::Sexpr;
use openecraft_core::symbols::{Anchor, FieldKind};
use openecraft_import::model::{Graphic, Point, Rgb, Shape};

/// Width of a line that has none of its own.
pub(super) const LINE: f64 = 0.25;
pub(super) const FONT: f64 = 1.27;
/// Between a line and the text on it, in sizes of the text.
const GAP: f64 = 0.25;
const SEGMENTS: usize = 12;

pub(super) fn r4(v: f64) -> f64 {
    (v * 1e4).round() / 1e4 + 0.0
}

/// How a symbol lies on the sheet.
#[derive(Clone, Copy)]
pub(super) struct Turn {
    pub at: Point,
    /// Where the directions right and down of the library lead.
    right: Point,
    down: Point,
}

impl Default for Turn {
    fn default() -> Turn {
        Turn { at: (0.0, 0.0), right: (1.0, 0.0), down: (0.0, 1.0) }
    }
}

impl Turn {
    pub fn of(symbol: &Sexpr) -> Option<Turn> {
        let at = symbol.child("at")?;
        let (s, c) = num(at, 2).unwrap_or(0.0).to_radians().sin_cos();
        let (s, c) = (s.round(), c.round());
        let mirror = |p: Point| match symbol.value("mirror") {
            Some("x") => (p.0, -p.1),
            Some("y") => (-p.0, p.1),
            _ => p,
        };
        Some(Turn { at: point(Some(at))?, right: mirror((c, -s)), down: mirror((s, c)) })
    }

    fn apply(self, p: Point) -> Point {
        (p.0 * self.right.0 + p.1 * self.down.0, p.0 * self.right.1 + p.1 * self.down.1)
    }

    /// A point of the library, y upwards, from the insertion point.
    pub fn local(self, p: Point) -> Point {
        let q = self.apply((p.0, -p.1));
        (r4(q.0), r4(q.1))
    }

    pub fn sheet(self, local: Point) -> Point {
        (r4(self.at.0 + local.0), r4(self.at.1 + local.1))
    }

    pub fn to_symbol(self, p: Point) -> Point {
        (r4(p.0 - self.at.0), r4(p.1 - self.at.1))
    }
}

pub(super) fn hidden(e: &Sexpr) -> bool {
    e.flag("hide") || e.child("effects").is_some_and(|x| x.flag("hide"))
}

/// A text where it stands: on its base line, `vertical` for more than one line.
#[derive(Clone, Copy)]
pub(super) struct Placed {
    pub at: Point,
    pub size: f64,
    pub angle: f64,
    pub anchor: Option<Anchor>,
    pub vertical: &'static str,
}

impl Placed {
    /// With a gap from the point it names.
    pub fn beside(self) -> Placed {
        let d = match self.anchor {
            Some(Anchor::Left) => self.size / 2.0,
            Some(Anchor::Right) => -self.size / 2.0,
            _ => 0.0,
        };
        let (s, c) = self.angle.to_radians().sin_cos();
        Placed { at: (r4(self.at.0 + d * c), r4(self.at.1 - d * s)), ..self }
    }

    /// With a gap from the wire it stands on.
    pub fn over(self) -> Placed {
        let gap = GAP * self.size;
        let (s, c) = self.angle.to_radians().sin_cos();
        Placed { at: (r4(self.at.0 - gap * s), r4(self.at.1 - gap * c)), ..self }
    }

    pub fn text(self, text: String) -> Graphic {
        Graphic::Text { at: self.at, text, size: self.size, angle: self.angle, anchor: self.anchor, color: None }
    }

    pub fn field(self, kind: FieldKind) -> Graphic {
        Graphic::Field { kind, at: self.at, size: self.size, angle: self.angle, anchor: self.anchor }
    }
}

/// The text of `e` at `at`: KiCad turns it with its symbol, but always draws it upright or from below, and writes on
/// which side of `at` it stands as if it were not turned.
pub(super) fn justified(e: &Sexpr, at: Point, angle: f64, turn: Turn) -> Placed {
    let effects = e.child("effects");
    let size = effects.and_then(|x| num(x.child("font")?.child("size")?, 0)).unwrap_or(FONT);
    let is = |side: &str| effects.and_then(|x| x.child("justify")).is_some_and(|j| j.flag(side));
    let side = |a: &str, b: &str| f64::from(is(a)) - f64::from(is(b));
    placed(at, size, angle, (side("left", "right"), side("bottom", "top")), turn)
}

/// `side`: 1 for a text that starts at `at` or stands on it, -1 for one that ends there or hangs from it, 0 for one
/// centred on it.
fn placed(at: Point, size: f64, angle: f64, side: (f64, f64), turn: Turn) -> Placed {
    let half = angle.rem_euclid(180.0);
    let (angle, side) = if half % 90.0 != 0.0 {
        (angle, side)
    } else {
        let (along, up) = if half == 0.0 { ((1.0, 0.0), (0.0, -1.0)) } else { ((0.0, -1.0), (-1.0, 0.0)) };
        let (along, up) = (turn.apply(along), turn.apply(up));
        if along.0.abs() > 0.5 { (0.0, (side.0 * along.0, side.1 * -up.1)) } else { (90.0, (side.0 * -along.1, side.1 * -up.0)) }
    };
    let anchor = if side.0 > 0.0 { Anchor::Left } else if side.0 < 0.0 { Anchor::Right } else { Anchor::Center };
    let (vertical, below) = if side.1 > 0.0 { ("Bottom", 0.0) } else if side.1 < 0.0 { ("Top", size) } else { ("Middle", size / 2.0) };
    let (s, c) = angle.to_radians().sin_cos();
    Placed { at: (r4(at.0 + below * s), r4(at.1 + below * c)), size, angle, anchor: Some(anchor), vertical }
}

/// Older libraries give the angle in tenths of a degree.
fn library_angle(at: &Sexpr) -> f64 {
    let a = num(at, 2).unwrap_or(0.0);
    if a.abs() > 360.0 { a / 10.0 } else { a }
}

/// The name of a pin in the symbol, where the pin ends; without an offset above the pin.
pub(super) fn pin_name(library: &Sexpr, e: &Sexpr, pin: &Pin, turn: Turn) -> Option<Graphic> {
    let names = library.child("pin_names");
    let name = given(Some(pin.name)).filter(|_| !names.is_some_and(|n| n.flag("hide")))?;
    let offset = names.and_then(|n| num(n.child("offset")?, 0)).unwrap_or(0.508);
    let size = e.child("name").and_then(|n| num(n.child("effects")?.child("font")?.child("size")?, 0)).unwrap_or(FONT);
    if size <= 0.0 {
        return None;
    }
    let starts = if pin.angle.rem_euclid(360.0) < 135.0 { 1.0 } else { -1.0 };
    let placed = if offset > 0.0 {
        placed(turn.local(pin.along(pin.length + offset)), size, pin.angle, (starts, 0.0), turn)
    } else {
        placed(turn.local(pin.along(pin.length / 2.0)), size, pin.angle, (0.0, 1.0), turn).over()
    };
    // A line above the name: KiCad writes `~{RST}`, before that `~RST`.
    Some(placed.text(name.replace("~{", "~").replace(['{', '}'], "")))
}

/// The points of the arc from `a` over `b` to `c`.
fn arc(a: Point, b: Point, c: Point) -> Vec<Point> {
    let d = 2.0 * (a.0 * (b.1 - c.1) + b.0 * (c.1 - a.1) + c.0 * (a.1 - b.1));
    if d.abs() < 1e-9 {
        return vec![a, c];
    }
    let q = |p: Point| p.0 * p.0 + p.1 * p.1;
    let center = ((q(a) * (b.1 - c.1) + q(b) * (c.1 - a.1) + q(c) * (a.1 - b.1)) / d, (q(a) * (c.0 - b.0) + q(b) * (a.0 - c.0) + q(c) * (b.0 - a.0)) / d);
    let angle = |p: Point| (p.1 - center.1).atan2(p.0 - center.0);
    let (r, start) = ((a.0 - center.0).hypot(a.1 - center.1), angle(a));
    let turn = |to: f64| (to - start).rem_euclid(std::f64::consts::TAU);
    let (middle, end) = (turn(angle(b)), turn(angle(c)));
    let sweep = if middle <= end { end } else { end - std::f64::consts::TAU };
    (0..=SEGMENTS).map(|i| start + sweep * i as f64 / SEGMENTS as f64).map(|w| (center.0 + r * w.cos(), center.1 + r * w.sin())).collect()
}

fn bezier(p: &[Point]) -> Vec<Point> {
    let [a, b, c, d] = p else { return p.to_vec() };
    (0..=SEGMENTS)
        .map(|i| {
            let t = i as f64 / SEGMENTS as f64;
            let u = 1.0 - t;
            let at = |f: fn(&Point) -> f64| u * u * u * f(a) + 3.0 * u * u * t * f(b) + 3.0 * u * t * t * f(c) + t * t * t * f(d);
            (at(|p| p.0), at(|p| p.1))
        })
        .collect()
}

enum Drawn {
    Path { points: Vec<Point>, closed: bool },
    Circle { center: Point, radius: f64 },
}

fn drawn(e: &Sexpr) -> Option<Drawn> {
    let at = |name: &str| point(e.child(name));
    let path = |points: Vec<Point>, closed| (points.len() >= 2).then_some(Drawn::Path { points, closed });
    match e.name() {
        "polyline" => {
            let points = points(e);
            let closed = points.len() > 2 && points.first() == points.last();
            path(points, closed)
        }
        "bezier" => path(bezier(&points(e)), false),
        "rectangle" => {
            let (a, b) = (at("start")?, at("end")?);
            path(vec![a, (b.0, a.1), b, (a.0, b.1), a], true)
        }
        "circle" => Some(Drawn::Circle { center: at("center")?, radius: num(e.child("radius")?, 0)?.abs() }),
        "arc" => path(at("mid").map_or_else(|| Some(vec![at("start")?, at("end")?]), |m| Some(arc(at("start")?, m, at("end")?)))?, false),
        _ => None,
    }
}

/// Width, dashes and colour of a line.
pub(super) fn strokes(e: &Sexpr) -> (f64, bool, Option<Rgb>) {
    let stroke = e.child("stroke");
    let width = stroke.and_then(|s| num(s.child("width")?, 0)).filter(|w| *w > 0.0).unwrap_or(LINE);
    let dashed = stroke.and_then(|s| s.value("type")).is_some_and(|t| !matches!(t, "default" | "solid" | "none"));
    (width, dashed, super::super::sym::color(stroke))
}

fn filled(e: &Sexpr) -> bool {
    matches!(e.child("fill").and_then(|f| f.value("type")), Some("outline" | "color"))
}

/// A graphic of a symbol, or a text in it.
pub(super) fn symbol(e: &Sexpr, turn: Turn) -> Option<Graphic> {
    if matches!(e.name(), "text" | "text_box") {
        let at = e.child("at").filter(|_| !hidden(e))?;
        let text = e.arg(0).filter(|t| !t.trim().is_empty())?;
        return Some(justified(e, turn.local(point(Some(at))?), library_angle(at), turn).text(text.into()));
    }
    let (width, dashed, color) = strokes(e);
    Some(match drawn(e)? {
        Drawn::Path { points, closed } => Graphic::Path { points: points.into_iter().map(|p| turn.local(p)).collect(), closed, filled: filled(e), dashed, width, color },
        Drawn::Circle { center, radius } => Graphic::Circle { center: turn.local(center), radius, filled: filled(e), color },
    })
}

/// A graphic of the sheet.
pub(super) fn shapes(e: &Sexpr) -> Option<Shape> {
    let drawn = drawn(e)?;
    let (width, dashed, color) = strokes(e);
    let (kind, points) = match drawn {
        Drawn::Path { points, closed } => (if closed { "Polygon" } else { "Polyline" }, points),
        Drawn::Circle { center, radius } => ("Circle", vec![center, (center.0 + radius, center.1)]),
    };
    Some(Shape { kind: kind.into(), points, filled: filled(e), dashed, width, color, ..Default::default() })
}
