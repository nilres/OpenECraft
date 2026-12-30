//! The drawing of an element, turned as it is placed.

use crate::file::{font_size, number, Attributes, Text};
use crate::names::{color, plain};
use openecraft_core::render::{baseline, VAnchor};
use openecraft_core::symbols::Anchor;
use openecraft_core::xml::Element as Node;
use openecraft_import::model::{Graphic, Point};

/// The capitals of a font to its size.
const LETTERS: f64 = 0.95;
/// Around the text in its box.
const MARGIN: f64 = 4.0;
/// From the upper edge of a line to where the project has the place of a text, by the size of the font.
const LINE: f64 = 0.88;

pub(crate) fn r2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0 + 0.0
}

/// A quarter turn clockwise, `turns` times.
pub(crate) fn turned(at: Point, turns: usize) -> Point {
    (0..turns % 4).fold(at, |(x, y), _| (-y, x))
}

/// From units of an element to millimetres of the sheet.
#[derive(Clone, Copy)]
pub(crate) struct Scale {
    pub by: f64,
    pub turns: usize,
}

impl Scale {
    pub fn at(self, x: f64, y: f64) -> Point {
        let (x, y) = turned((r2(x * self.by), r2(y * self.by)), self.turns);
        (x + 0.0, y + 0.0)
    }

    pub fn size(self, size: f64, least: f64) -> f64 {
        r2((size * self.by * LETTERS).max(least))
    }

    /// Degrees counterclockwise from those clockwise in the element.
    pub fn angle(self, angle: f64) -> f64 {
        (-angle - 90.0 * self.turns as f64).rem_euclid(360.0)
    }
}

fn style<'a>(node: &'a Node, name: &str) -> &'a str {
    node.text("style").split(';').filter_map(|s| s.split_once(':')).find(|(k, _)| k.trim() == name).map_or("", |(_, v)| v.trim())
}

/// `None` for what draws nothing or is a place of a text.
pub(crate) fn graphic(node: &Node, scale: Scale) -> Option<Graphic> {
    let n = |name: &str| node.number(name);
    let filled = !matches!(style(node, "filling"), "none" | "");
    let width = match style(node, "line-weight") {
        "thin" => 0.13,
        "hight" | "eleve" => 0.5,
        "none" if !filled => return None,
        _ => 0.25,
    };
    let dashed = matches!(style(node, "line-style"), "dashed" | "dotted" | "dashdotted");
    let ink = color(style(node, "color"));
    let path = |points: Vec<Point>, closed: bool| Some(Graphic::Path { points: points.into_iter().map(|(x, y)| scale.at(x, y)).collect(), closed, filled: filled && closed, dashed, width, color: ink });
    let (x, y) = node.at();
    let round = |name: &str| node.attr(name).or(node.attr("diameter")).and_then(number).unwrap_or(0.0) / 2.0;
    match node.name.as_str() {
        "line" => path(vec![(n("x1"), n("y1")), (n("x2"), n("y2"))], false),
        "rect" => {
            let (w, h) = (n("width"), n("height"));
            path(vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true)
        }
        "ellipse" | "circle" => {
            let (rx, ry) = (round("width"), round("height"));
            if (rx - ry).abs() < 0.005 && !dashed {
                return Some(Graphic::Circle { center: scale.at(x + rx, y + ry), radius: r2(rx * scale.by), filled, color: ink });
            }
            path((0..36).map(|i| (f64::from(i) * 10.0).to_radians().sin_cos()).map(|(sin, cos)| (x + rx * (1.0 + cos), y + ry * (1.0 + sin))).collect(), true)
        }
        "arc" => {
            let (rx, ry, start, span) = (n("width") / 2.0, n("height") / 2.0, n("start"), n("angle").clamp(-360.0, 360.0));
            let steps = (span.abs() / 10.0) as u32 + 2;
            let point = |i: u32| (start + span * f64::from(i) / f64::from(steps)).to_radians().sin_cos();
            path((0..=steps).map(point).map(|(sin, cos)| (x + rx * (1.0 + cos), y + ry * (1.0 - sin))).collect(), false)
        }
        "polygon" => {
            let points: Vec<Point> = (1..).map_while(|i| Some((node.attr(&format!("x{i}")).and_then(number)?, n(&format!("y{i}"))))).collect();
            (points.len() > 1).then(|| path(points, node.text("closed") != "false")).flatten()
        }
        "text" => {
            let text = plain(node.attr("text").filter(|t| !t.is_empty()).unwrap_or(&node.text));
            let size = node.attr("size").and_then(number).filter(|s| *s > 0.0).or(font_size(node.text("font"))).unwrap_or(9.0);
            let ink = color(node.text("color")).or(ink).filter(|c| *c != [0, 0, 0]);
            (!text.trim().is_empty()).then(|| Graphic::Text { at: scale.at(x, y), text, size: scale.size(size, 0.8), angle: scale.angle(n("rotation")), anchor: None, color: ink })
        }
        _ => None,
    }
}

/// The baseline of a text whose place in the project is `at`.
pub(crate) fn below(at: Point, size: f64, angle: f64) -> Point {
    let down = f64::from(baseline(VAnchor::Middle)) * size;
    let (sin, cos) = angle.to_radians().sin_cos();
    (at.0 + down * sin, at.1 + down * cos)
}

/// A text of an element. Its box stands with the upper left corner on its place and turns around that or its middle.
pub(crate) fn text(t: &Text, text: &str, scale: Scale) -> Graphic {
    let anchor = match t.align.as_str() {
        "AlignRight" if t.width > 0.0 => Anchor::Right,
        "AlignHCenter" | "AlignCenter" if t.width > 0.0 => Anchor::Center,
        _ => Anchor::Left,
    };
    let (x, y) = match anchor {
        Anchor::Left => (MARGIN, MARGIN + t.size * LINE),
        Anchor::Center => (t.width / 2.0, MARGIN + t.size * LINE),
        Anchor::Right => (t.width - MARGIN, MARGIN + t.size * LINE),
    };
    let width = if t.width > 0.0 { t.width } else { text.lines().next().unwrap_or("").chars().count() as f64 * t.size * 0.6 };
    let (cx, cy) = if t.turns_around_middle { (width / 2.0, y) } else { (0.0, 0.0) };
    let (sin, cos) = t.angle.to_radians().sin_cos();
    let (dx, dy) = (x - cx, y - cy);
    let at = scale.at(t.at.0 + cx + dx * cos - dy * sin, t.at.1 + cy + dx * sin + dy * cos);
    let (size, angle) = (scale.size(t.size, 0.8), scale.angle(t.angle));
    Graphic::Text { at: below(at, size, angle), text: text.into(), size, angle, anchor: Some(anchor), color: color(&t.color).filter(|c| *c != [0, 0, 0]) }
}
