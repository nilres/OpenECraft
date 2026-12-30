//! The drawn frames of the sheets.

use super::pages::text;
use super::{at, hundredths, mm, place, Writer};
use crate::model::{Frame, Graphic, Point, Shape};
use crate::symbols::{prim, round};
use openecraft_core::frame::PlotFrame;
use openecraft_core::symbols::{Dash, Paint, Prim};
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// Paper sizes, upright.
pub(super) const PAPERS: [(f64, f64); 5] = [(210.0, 297.0), (297.0, 420.0), (420.0, 594.0), (594.0, 841.0), (841.0, 1189.0)];

impl Writer<'_> {
    pub(super) fn frames(&mut self) -> Result<Vec<PlotFrame>, String> {
        let src = self.src;
        src.frames.iter().map(|(name, f)| {
            let (width, height) = if f.width > 0.0 && f.height > 0.0 {
                (f.width, f.height)
            } else {
                self.count("frame without a size");
                paper(f)
            };
            let mut artwork: Vec<Prim> = f.shapes.iter().filter_map(drawn).collect();
            artwork.extend(f.texts.iter().filter_map(|t| prim(&Graphic::Text { at: t.at, text: t.text.clone(), size: t.size, angle: t.angle.rem_euclid(360.0), anchor: t.anchor, color: t.color })));
            artwork.extend(f.images.iter().filter_map(|i| {
                let ((x0, y0), (x1, y1)) = (i.a, i.b);
                prim(&Graphic::Image { name: i.name.clone(), data: i.data.clone(), corners: [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] })
            }));
            let mut frame = json!({
                "name": if f.name.is_empty() { name } else { &f.name },
                "visible": true, "paper": "Custom", "landscape": width >= height, "custom": [round(width), round(height)],
                "strip": 0.0, "rows": 1, "row_labels": "Letters", "strips": false,
            });
            let fields = if f.fields.is_empty() { grid(f, width, height).unwrap_or_else(|| columns(f, width)) } else { json!(f.fields) };
            for (k, v) in fields.as_object().into_iter().flatten() {
                frame[k] = v.clone();
            }
            let mut frame: PlotFrame = serde_json::from_value(frame).map_err(|e| format!("{name}: {e}"))?;
            frame.artwork = artwork;
            Ok(frame)
        }).collect()
    }

    /// The values of a page that a text of a frame shows are properties of the page, not of the project.
    pub(super) fn shown_properties(&self) -> Vec<Value> {
        let mut keys = BTreeSet::new();
        for t in self.src.frames.values().flat_map(|f| &f.texts) {
            keys.extend(t.text.split("{prop:").skip(1).filter_map(|rest| rest.split_once('}')).map(|(key, _)| key).filter(|key| key.starts_with("import.")));
        }
        let valid = |key: &&str| !key.contains("..") && key.chars().all(|c| c.is_alphanumeric() || "_.-".contains(c));
        keys.into_iter().filter(valid).map(|key| json!({ "key": key, "name": key["import.".len()..], "class": "Page", "type": "Text" })).collect()
    }
}

/// The smallest paper that holds the lines and images of the frame; its texts only where it has none, their anchor is
/// often beside the edge.
fn paper(f: &Frame) -> Point {
    let mut points: Vec<Point> = f.shapes.iter().flat_map(|s| s.points.iter().copied()).chain(f.images.iter().flat_map(|i| [i.a, i.b])).collect();
    if points.is_empty() {
        points.extend(f.texts.iter().map(|t| t.at));
    }
    let (w, h) = points.iter().fold((0.0_f64, 0.0_f64), |(w, h), q| (w.max(q.0), h.max(q.1)));
    PAPERS.into_iter().flat_map(|(short, long)| [(long, short), (short, long)]).find(|p| w <= p.0 + 1.0 && h <= p.1 + 1.0).unwrap_or((w, h))
}

/// A shape as the graphic of a frame.
fn drawn(f: &Shape) -> Option<Prim> {
    let (&first, &last) = (f.points.first()?, f.points.get(1).and(f.points.last())?);
    if f.kind == "Circle" {
        let edge = f.points[1];
        return prim(&Graphic::Circle { center: first, radius: (edge.0 - first.0).hypot(edge.1 - first.1), filled: f.filled, color: f.color });
    }
    let ((x0, y0), (x1, y1)) = (first, last);
    let points = match f.kind.as_str() {
        "Rect" => vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)],
        "Ellipse" => {
            let (x, y, rx, ry) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0, (x1 - x0).abs() / 2.0, (y1 - y0).abs() / 2.0);
            (0..36).map(|t| (f64::from(t) * std::f64::consts::PI / 18.0).sin_cos()).map(|(sin, cos)| (x + rx * cos, y + ry * sin)).collect()
        }
        _ => f.points.clone(),
    };
    let closed = matches!(f.kind.as_str(), "Rect" | "Polygon" | "Ellipse");
    let width = if f.least_width < 0.1 { f.least_width.max(f.width) } else if f.width == 0.0 { 0.25 } else { f.width.max(0.05) };
    let pts = points.into_iter().map(|q| place(at(q))).collect();
    Some(Prim::Path { pts, closed, fill: f.filled && closed, color: f.color, width: round(width), dashed: if f.dashed { Dash::Dashed } else { Dash::Solid }, paint: Paint::default() })
}

/// How the program names columns or rows of these names.
fn labels(names: &[String]) -> Option<&'static str> {
    let numbers = |from: usize| names.iter().enumerate().all(|(i, n)| n.parse() == Ok(from + i));
    let letters = names.len() <= 26 && names.iter().zip('A'..='Z').all(|(n, c)| n.len() == 1 && n.starts_with(c));
    match names {
        [] => None,
        _ if numbers(0) => Some("ZeroBasedNumbers"),
        _ if numbers(1) => Some("Numbers"),
        _ => letters.then_some("Letters"),
    }
}

/// Margins, strips and title block that leave the drawing area of the source.
fn grid(f: &Frame, width: f64, height: f64) -> Option<Value> {
    let g = f.grid.as_ref()?;
    let ((x0, y0), (x1, y1)) = (g.a, g.b);
    let margin = width - x1;
    let strip = x0 - margin;
    let margin_y = y0 - strip.max(0.0);
    let rows = if g.rows.len() > 1 { labels(&g.rows)? } else { "Letters" };
    let columns = labels(&g.columns)?;
    // The height of a title block is that on a sheet 400 mm wide.
    let title = (height - margin_y - y1) / ((width - 2.0 * margin) / 400.0).min(1.0);
    if strip < -0.05 || margin < 0.0 || margin_y < 0.0 || y1 <= y0 || x1 <= x0 || title < 0.0 {
        return None;
    }
    Some(json!({
        "margin": round(margin), "margin_y": round(margin_y), "strip": round(strip.max(0.0)), "strips": true,
        "columns": g.columns.len(), "rows": g.rows.len().max(1), "column_labels": columns, "row_labels": rows, "title_height": round(title),
    }))
}

/// The columns, so that cross references name those of the source: only of one width, as the program divides a sheet.
fn columns(f: &Frame, width: f64) -> Value {
    let one = json!({ "margin": 0.0, "columns": 1, "column_labels": "Numbers" });
    let Some((left, widths, first)) = &f.columns else { return one };
    let right = width - left - widths.iter().sum::<f64>();
    let (least, most) = widths.iter().fold((f64::MAX, 0.0_f64), |(a, b), &w| (a.min(w), b.max(w)));
    if widths.is_empty() || least <= 0.0 || most - least > 0.05 || *left < 0.0 || right < -0.05 {
        return one;
    }
    json!({ "margin": mm(hundredths(((left + right) / 2.0).max(0.0))) as f32, "columns": widths.len(), "column_labels": if *first == 0 { "ZeroBasedNumbers" } else { "Numbers" } })
}

/// The property a value of the source is kept as with the project.
pub(super) fn property(key: &str, value: &str) -> (String, String) {
    (if key.starts_with("project.") { key.to_owned() } else { format!("import.{key}") }, text(&value.into()))
}
