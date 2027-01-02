//! The drawn objects of a page in millimetres from the top left of the sheet.

use crate::drawing::{Area, Kind, Object, Pen, Text};
use base64::prelude::{Engine as _, BASE64_STANDARD};
use openecraft_import::model::{Graphic, Image, Point, Rgb, Shape, Text as PageText};
use openecraft_core::symbols::Anchor;
use std::rc::Rc;

/// Layers from this one on are never printed: they hold helpers.
pub const HIDDEN: u16 = 1000;
/// Keys of the text of a cross reference, and of a drawn contact image: the program makes its own.
pub const REFERENCE: u32 = 160_500;
pub const MIRROR: u32 = 220_500;

/// Size of a text to its height in the source (from the lowest to the highest letter), and how far its baseline lies
/// above its place, measured on printed sheets.
const SIZE: f64 = 0.718;
const BASELINE: f64 = 0.214;
/// From the middle of a text to its baseline, as the program centres it.
const MIDDLE: f64 = 0.39;
const RIGHT: u16 = 0x4000;
const CENTRED: u16 = 0x8000;
/// Pen that draws nothing, and brush that does not fill.
const NO_PEN: u16 = 5;
const HOLLOW: u32 = 1;
/// Kinds of the images by their number in the source.
const IMAGES: [(u32, &str); 3] = [(1, "bmp"), (3, "jpg"), (4, "png")];

pub fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0 + 0.0
}

pub fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0 + 0.0
}

/// Where the points of the source lie: from an origin on a sheet of this height.
#[derive(Clone, Copy, Default)]
pub struct Place {
    pub height: f64,
    pub origin: Point,
}

impl Place {
    pub fn at(self, [x, y]: [f64; 2]) -> Point {
        (round3(round3(x) - self.origin.0), round3(round3(self.height - y) - self.origin.1))
    }
}

/// Where a text stands: its baseline and its middle, size, angle and anchor.
pub struct Stand {
    pub base: Point,
    pub middle: Point,
    pub size: f64,
    pub angle: f64,
    pub anchor: Option<Anchor>,
}

pub fn stand(t: &Text, place: Place) -> Stand {
    let height = if t.height == 0.0 { 2.5 } else { t.height };
    let (x, y) = place.at(t.at);
    let (sin, cos) = t.angle.to_radians().sin_cos();
    let up = |by: f64| (round3(x - by * height * sin), round3(y - by * height * cos));
    let anchor = if t.flags & RIGHT != 0 { Anchor::Right } else if t.flags & CENTRED != 0 { Anchor::Center } else { Anchor::Left };
    Stand { base: up(BASELINE), middle: up(BASELINE + MIDDLE * SIZE), size: round3(SIZE * height), angle: t.angle, anchor: Some(anchor) }
}

/// A colour of Windows (`0x00BBGGRR`).
fn colour(v: u32) -> Rgb {
    let [r, g, b, _] = v.to_le_bytes();
    [r, g, b]
}

/// The colour of a line: black is that of the program.
fn line_colour(v: u32) -> Option<Rgb> {
    (v != 0).then(|| colour(v))
}

/// What is drawn without a meaning.
#[derive(Default)]
pub struct Free {
    pub shapes: Vec<Shape>,
    pub texts: Vec<PageText>,
    pub images: Vec<Image>,
    /// Names of images that lie in files beside the project.
    pub missing: Vec<String>,
    /// Curves drawn as straight lines, and hatched areas as filled ones.
    pub curves: usize,
    pub hatched: usize,
}

impl Free {
    fn shape(&mut self, kind: &str, points: Vec<Point>, width: f64, dashed: bool, color: Option<Rgb>) -> &mut Shape {
        self.shapes.push(Shape { kind: kind.into(), points, width, dashed, color, ..Default::default() });
        self.shapes.last_mut().expect("just added")
    }

    /// `o` and all that belongs to it.
    pub fn add(&mut self, key: Option<u32>, o: &Object, place: Place) {
        if o.layer >= HIDDEN {
            return;
        }
        let width = |w: u16| if w == 0 { 0.25 } else { f64::from(w) / 1000.0 };
        match &o.kind {
            Kind::Line { pen, points } => {
                if pen.style != NO_PEN {
                    self.shape("Line", points.iter().map(|&p| place.at(p)).collect(), width(pen.width), dashed(pen.style), line_colour(pen.colour));
                }
            }
            Kind::Area { shape, pen, brush, fill, points, .. } if points.len() > 1 => {
                let at: Vec<Point> = points.iter().map(|&p| place.at(p)).collect();
                match shape {
                    Area::Polyline | Area::Spline | Area::Bezier | Area::DoublePolyline => {
                        if pen.style != NO_PEN {
                            self.shape("Polyline", at, width(pen.width), dashed(pen.style), line_colour(pen.colour));
                        }
                        self.curves += usize::from(*shape != Area::Polyline);
                    }
                    Area::Polygon | Area::Background | Area::Hatch => {
                        if *brush != HOLLOW {
                            self.hatched += usize::from(*brush > HOLLOW);
                            self.shape("Polygon", at.clone(), width(pen.width), false, Some(colour(*fill))).filled = true;
                        }
                        // (Only a polygon has an outline.)
                        if *shape == Area::Polygon && pen.style != NO_PEN && (*brush == HOLLOW || pen.colour != *fill) {
                            self.shape("Polygon", at, width(pen.width), dashed(pen.style), line_colour(pen.colour));
                        }
                    }
                }
            }
            Kind::Ellipse { pen, filled, values } => self.ellipse(pen, *filled == Some(0), values, width(pen.width), place),
            Kind::Text(t) => {
                if key != Some(REFERENCE) {
                    self.texts.extend(text(t, place));
                }
            }
            Kind::Image { rect: [x0, y0, x1, y1], path, format, data } => {
                if data.is_empty() {
                    let name = path.rsplit(['\\', '/']).next().unwrap_or_default();
                    self.missing.push(if name.is_empty() { "without a name".into() } else { name.into() });
                } else {
                    let ending = IMAGES.iter().find(|i| i.0 == *format).map_or("bin", |i| i.1);
                    let (a, b) = (place.at([*x0, *y0]), place.at([*x1, *y1]));
                    self.images.push(Image { a: (a.0.min(b.0), a.1.min(b.1)), b: (a.0.max(b.0), a.1.max(b.1)), name: format!("image.{ending}"), data: BASE64_STANDARD.encode(data) });
                }
            }
            Kind::Group | Kind::Symbol { .. } if key != Some(MIRROR) => {
                let from = self.shapes.len();
                self.add_all(&o.children, place);
                back_first(&mut self.shapes[from..]);
            }
            _ => {}
        }
    }

    pub fn add_all(&mut self, objects: &[Rc<Object>], place: Place) {
        objects.iter().for_each(|o| self.add(o.key, o, place));
    }

    fn ellipse(&mut self, pen: &Pen, filled: bool, v: &[f64; 8], width: f64, place: Place) {
        let [_, x, y, rx, ry, from, to, turned] = *v;
        let (rx, ry, turn) = (rx.abs(), ry.abs(), to - from);
        let whole = turn.abs() > 1e-6 && (turn.rem_euclid(360.0) < 1e-6 || turn.rem_euclid(360.0) > 360.0 - 1e-6);
        let (filled, color, dash) = (filled && whole, line_colour(pen.colour), dashed(pen.style));
        if whole && (rx - ry).abs() < 1e-6 && turned == 0.0 {
            self.shape("Circle", vec![place.at([x, y]), place.at([x + rx, y])], width, dash, color).filled = filled;
            return;
        }
        let span = Some(turn.rem_euclid(360.0)).filter(|s| *s > 1e-9).unwrap_or(360.0);
        let steps = ((span / 5.0) as u32).max(8);
        let (sin, cos) = turned.to_radians().sin_cos();
        let points = (0..=steps).map(|i| {
            let (s, c) = (from + span * f64::from(i) / f64::from(steps)).to_radians().sin_cos();
            place.at([x + rx * c * cos - ry * s * sin, y + rx * c * sin + ry * s * cos])
        }).collect();
        self.shape(if filled { "Polygon" } else { "Polyline" }, points, width, dash, color).filled = filled;
    }

    /// As the graphic of a symbol: the shapes, then the texts and images.
    pub fn into_graphics(mut self) -> Vec<Graphic> {
        back_first(&mut self.shapes);
        let mut out: Vec<Graphic> = self.shapes.into_iter().map(|s| match (s.kind.as_str(), &s.points[..]) {
            ("Circle", [c, e]) => Graphic::Circle { center: *c, radius: round3((e.0 - c.0).hypot(e.1 - c.1)), filled: s.filled, color: s.color },
            _ => Graphic::Path { closed: s.kind == "Polygon", filled: s.filled, dashed: s.dashed, width: s.width, color: s.color, points: s.points },
        }).collect();
        out.extend(self.texts.into_iter().map(|t| Graphic::Text { at: t.at, text: t.text, size: t.size, angle: t.angle, anchor: t.anchor, color: None }));
        out.extend(self.images.into_iter().map(|i| Graphic::Image { corners: [i.a, (i.b.0, i.a.1), i.b, (i.a.0, i.b.1)], name: i.name, data: i.data }));
        out
    }
}

fn dashed(style: u16) -> bool {
    (1..NO_PEN).contains(&style)
}

/// Areas filled with a colour lie behind the lines of their symbol.
fn back_first(shapes: &mut [Shape]) {
    shapes.sort_by_key(|s| !(s.kind == "Polygon" && s.filled && s.color.is_some()));
}

/// A text of the page, none where it is empty.
pub fn text(t: &Text, place: Place) -> Option<PageText> {
    if t.text.trim().is_empty() {
        return None;
    }
    let s = stand(t, place);
    Some(PageText { at: s.base, text: t.text.clone(), size: s.size, angle: s.angle, anchor: s.anchor, ..Default::default() })
}
