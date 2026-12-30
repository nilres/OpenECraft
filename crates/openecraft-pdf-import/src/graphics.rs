//! What a page draws as shapes, texts and pictures of a project.

use crate::page::{dist, holds, round_to, Link, Path, Picture, Point, Segment, Text};
use base64::Engine;
use openecraft_core::symbols::Anchor;
use openecraft_core::text::drawn_width;
use openecraft_core::text_height::EM;
use openecraft_import::model::{self, Graphic, Image, Shape};

/// Farthest a line drawn for a curve is from it.
const CURVE: f64 = 0.02;
/// The thinnest line a project holds, for the hairlines of PDF.
const HAIRLINE: f64 = 0.01;
/// The height of a link in heights of its text, and the part of it on the text.
const LINK_HEIGHT: f64 = 2.5;
const LINK_PART: f64 = 0.5;

fn pair(p: Point) -> model::Point {
    (p[0], p[1])
}

/// The points of a curve, as many as it needs.
fn curve(p: &[Point; 4]) -> Vec<Point> {
    let bend = |a: Point, b: Point, c: Point| (a[0] - 2.0 * b[0] + c[0]).hypot(a[1] - 2.0 * b[1] + c[1]);
    let n = (3.0 * bend(p[0], p[1], p[2]).max(bend(p[1], p[2], p[3])) / (4.0 * CURVE)).sqrt().ceil().clamp(4.0, 256.0) as usize;
    (0..=n).map(|i| {
        let t = i as f64 / n as f64;
        let u = 1.0 - t;
        [0, 1].map(|k| round_to(u * u * u * p[0][k] + 3.0 * u * u * t * p[1][k] + 3.0 * u * t * t * p[2][k] + t * t * t * p[3][k], 4))
    }).collect()
}

struct Part {
    kind: &'static str,
    points: Vec<Point>,
    sweep: f64,
}

/// The parts of a path: lines and curves that follow each other are one.
fn parts(p: &Path) -> Vec<Part> {
    let mut out: Vec<Part> = Vec::new();
    let mut open = false;
    for s in &p.segments {
        let chain = match s {
            Segment::Line(a, b) => vec![*a, *b],
            Segment::Bezier(p) => curve(p),
            other => {
                open = false;
                out.push(match other {
                    Segment::Circle { c, r } => Part { kind: "Circle", points: vec![*c, [round_to(c[0] + r, 4), c[1]]], sweep: 0.0 },
                    Segment::Arc { c, b, start, end, .. } => Part { kind: "Arc", points: vec![*c, *b], sweep: round_to(end - start, 4) },
                    s => {
                        let r = s.bounds();
                        Part { kind: "Rect", points: vec![[r[0], r[1]], [r[2], r[3]]], sweep: 0.0 }
                    }
                });
                continue;
            }
        };
        match out.last_mut().filter(|l| open && l.points.last().is_some_and(|e| dist(*e, chain[0]) < 1e-6)) {
            Some(l) => l.points.extend(&chain[1..]),
            None => out.push(Part { kind: "", points: chain, sweep: 0.0 }),
        }
        open = true;
    }
    for p in out.iter_mut().filter(|p| p.kind.is_empty()) {
        p.kind = match p.points.len() {
            2 => "Line",
            n if n > 3 && dist(p.points[0], p.points[n - 1]) < 1e-6 => {
                p.points.pop();
                "Polygon"
            }
            _ => "Polyline",
        };
    }
    out
}

/// Black is the colour a project draws with anyway.
fn color(c: [u8; 3]) -> Option<[u8; 3]> {
    (c != [0, 0, 0]).then_some(c)
}

pub fn shapes(p: &Path) -> Vec<Shape> {
    let shape = |part: &Part, kind: &str, filled, width, c| Shape { kind: kind.to_string(), points: part.points.iter().copied().map(pair).collect(), filled, dashed: false, width, color: color(c), sweep: part.sweep, least_width: HAIRLINE };
    let parts = parts(p);
    let mut out = Vec::new();
    // A line of the same colour is that of the filled shape.
    let same = p.stroke.as_ref().filter(|s| Some(s.color) == p.fill && s.dash.is_empty());
    if let Some(fill) = p.fill {
        for part in &parts {
            match part.kind {
                "Rect" | "Circle" | "Polygon" => out.push(shape(part, part.kind, true, same.map_or(0.0, |s| s.width), fill)),
                "Polyline" => out.push(shape(part, "Polygon", true, 0.0, fill)),
                _ => {}
            }
        }
    }
    if let Some(s) = &p.stroke {
        let drawn = |part: &&Part| same.is_none() || matches!(part.kind, "Line" | "Arc");
        out.extend(parts.iter().filter(drawn).map(|part| Shape { dashed: !s.dash.is_empty(), ..shape(part, part.kind, false, s.width, s.color) }));
    }
    out
}

/// The graphics of a symbol, from its place on.
pub fn symbol(paths: &[&Path], from: Point) -> Vec<Graphic> {
    let on = |p: Point| (round_to(p[0] - from[0], 4), round_to(p[1] - from[1], 4));
    let mut out = Vec::new();
    for p in paths {
        let c = color(p.stroke.as_ref().map(|s| s.color).or(p.fill).unwrap_or_default());
        let width = p.stroke.as_ref().map_or(HAIRLINE, |s| s.width.max(HAIRLINE));
        let dashed = p.stroke.as_ref().is_some_and(|s| !s.dash.is_empty());
        let fill = p.fill.is_some();
        for part in parts(p) {
            let line = |points: Vec<Point>, closed: bool| Graphic::Path { points: points.into_iter().map(on).collect(), closed, filled: fill && closed, dashed, width, color: c };
            let q = &part.points;
            out.push(match part.kind {
                "Circle" => Graphic::Circle { center: on(q[0]), radius: round_to(q[1][0] - q[0][0], 4), filled: fill, color: c },
                "Rect" => line(vec![q[0], [q[1][0], q[0][1]], q[1], [q[0][0], q[1][1]]], true),
                "Arc" => {
                    let (r, from) = (dist(q[0], q[1]), (q[1][1] - q[0][1]).atan2(q[1][0] - q[0][0]));
                    let n = ((part.sweep.abs() / 10.0) as usize).max(4);
                    line((0..=n).map(|k| {
                        let (sin, cos) = (from - (part.sweep * k as f64 / n as f64).to_radians()).sin_cos();
                        [q[0][0] + r * cos, q[0][1] + r * sin]
                    }).collect(), false)
                }
                kind => line(q.clone(), kind == "Polygon"),
            });
        }
    }
    out
}

pub fn text(t: &Text) -> model::Text {
    let size = round_to(t.size / f64::from(EM), 3);
    let own = f64::from(drawn_width(&t.text, size as f32, t.bold));
    let factor = t.width / own;
    let wide = t.text.chars().count() > 1 && (0.1..=10.0).contains(&factor);
    model::Text {
        at: pair(t.at),
        text: t.text.clone(),
        size,
        angle: round_to((-t.angle).rem_euclid(360.0), 3),
        anchor: Some(Anchor::Left),
        color: color(t.color),
        bold: t.bold,
        italic: t.italic,
        width_factor: if wide { round_to(factor, 3) } else { 1.0 },
        ..model::Text::default()
    }
}

/// A picture as it stands on the sheet, and whether it could not be turned so.
pub fn image(p: &Picture, name: String) -> (Image, bool) {
    let turned = p.corners.map(|[a, b, _, d]| {
        let off = 1e-3 * ((b[0] - a[0]).abs() + (d[1] - a[1]).abs()).max(1.0);
        let square = (a[1] - b[1]).abs() <= off && (a[0] - d[0]).abs() <= off && p.format == "png";
        crate::picture::mirrored(&p.data, d[1] < a[1], b[0] < a[0]).filter(|_| square)
    });
    let data = turned.as_ref().and_then(Option::as_ref).unwrap_or(&p.data);
    let r = p.bounds;
    (Image { a: (r[0], r[1]), b: (r[2], r[3]), name: format!("{name}.{}", p.format), data: base64::engine::general_purpose::STANDARD.encode(data) }, turned.is_some_and(|t| t.is_none()))
}

/// Gives the texts the web links on them; the number of links without a text. A link over a whole box is that of all
/// texts in it.
pub fn links(links: &[Link], texts: &mut [(&Text, model::Text)]) -> usize {
    let web = |l: &&Link| ["http://", "https://", "mailto:"].iter().any(|s| l.uri.trim().to_lowercase().starts_with(s));
    let mut left = 0;
    // The nearest link of each text.
    let mut near: Vec<Option<(f64, &str)>> = vec![None; texts.len()];
    let mut boxes = Vec::new();
    for l in links.iter().filter(web) {
        let [a, b, c, d] = l.bounds;
        let m = [(a + c) / 2.0, (b + d) / 2.0];
        let (mut hit, mut large) = (false, false);
        for (k, (t, _)) in texts.iter().enumerate() {
            let r = t.bounds();
            let on = (r[2].min(c) - r[0].max(a)).max(0.0) * (r[3].min(d) - r[1].max(b)).max(0.0);
            if !holds(r, m, 0.5) && on < LINK_PART * ((c - a) * (d - b)).max(1e-9) {
                continue;
            }
            let upright = (45.0..=135.0).contains(&t.angle.rem_euclid(180.0));
            if if upright { c - a } else { d - b } > LINK_HEIGHT * t.size.max(0.5) + 0.5 {
                large = true;
                continue;
            }
            let off = ((r[0] + r[2]) / 2.0 - m[0]).powi(2) + ((r[1] + r[3]) / 2.0 - m[1]).powi(2);
            if near[k].is_none_or(|n| off < n.0) {
                near[k] = Some((off, l.uri.trim()));
            }
            hit = true;
        }
        if !hit {
            if large {
                boxes.push(l);
            } else {
                left += 1;
            }
        }
    }
    for (n, (_, t)) in near.iter().zip(texts.iter_mut()) {
        t.link = n.map(|n| n.1.to_string()).unwrap_or_default();
    }
    // The smallest box counts.
    boxes.sort_by(|a, b| ((a.bounds[2] - a.bounds[0]) * (a.bounds[3] - a.bounds[1])).total_cmp(&((b.bounds[2] - b.bounds[0]) * (b.bounds[3] - b.bounds[1]))));
    for l in boxes {
        for (t, out) in texts.iter_mut().filter(|t| t.1.link.is_empty()) {
            if crate::page::within(t.bounds(), l.bounds, 0.5) {
                out.link = l.uri.trim().to_string();
            }
        }
    }
    left
}
