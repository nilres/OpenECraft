//! The sheets: that of the circuit and one for each LOGO program, which has a window of its own.

use super::Report;
use crate::file::{corner, far, number, value, value_at, Circuit, Object, Point};
use crate::ratings::plain;
use openecraft_import::model::{LossKind, Page, Source};
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// The drawing area of the standard frame (A3): its corner and its size.
const START: Point = (12.0, 12.0);
const AREA: Point = (396.0, 240.0);
/// ISO A4 to A0, lying.
const PAPER: [Point; 5] = [(297.0, 210.0), (420.0, 297.0), (594.0, 420.0), (841.0, 594.0), (1189.0, 841.0)];
/// Millimetres of a unit where the file does not say it.
const UNIT: f64 = 0.25;

#[derive(Clone, Copy)]
pub(super) struct Sheet {
    pub page: usize,
    /// The place of the file's origin.
    start: Point,
    pub scale: f64,
}

impl Sheet {
    pub fn at(&self, p: Point) -> Point {
        (self.start.0 + p.0 * self.scale, self.start.1 + p.1 * self.scale)
    }

    /// The size of a text in a box of this height.
    pub fn text(&self, height: f64) -> f64 {
        crate::file::r2((height * self.scale * 0.6).max(1.5))
    }
}

pub(super) struct Sheets<'a>(Vec<(Option<&'a str>, Sheet)>);

impl<'a> Sheets<'a> {
    pub fn of(&self, o: Object<'a>) -> Sheet {
        self.0.iter().find(|s| s.0 == o.group).unwrap_or(&self.0[0]).1
    }

    pub fn new(c: &Circuit<'a>, name: &str, out: &mut Source, report: &mut Report) -> Sheets<'a> {
        let drawn: Vec<Object> = c.objects.iter().copied().filter(|o| matches!(o.e.name.as_str(), "component" | "terminal") && o.e.attr("symbol-ref").is_some()).collect();
        let groups: BTreeSet<&str> = c.objects.iter().filter_map(|o| o.group).collect();
        let unit = unit(c).unwrap_or(UNIT);
        let extent = |all: &mut dyn Iterator<Item = Object>| {
            let points: Vec<Point> = all.flat_map(|o| [corner(o.e), far(o.e)]).collect();
            crate::file::bounds(&points)
        };
        let on_sheet = extent(&mut drawn.iter().copied().filter(|o| o.group.is_none() && !o.reference().is_empty()));
        let frame = frame(c, unit, on_sheet);
        let (start, area) = match &frame {
            Some(f) => ((f.margin.0 + 7.0, f.margin.1 + 7.0), (f.paper.0 - 2.0 * f.margin.0 - 10.0, f.paper.1 - 2.0 * f.margin.1 - 35.0)),
            None => (START, AREA),
        };
        let modules: Vec<Object> = c.named("component").filter(|o| o.reference().ends_with("Logobox")).collect();
        let mut all = Vec::new();
        for (page, group) in std::iter::once(None).chain(groups.iter().copied().map(Some)).enumerate() {
            let sheet = if let (None, Some(f)) = (group, &frame) {
                Sheet { page, start: f.margin, scale: unit }
            } else {
                let (a, b) = extent(&mut drawn.iter().copied().filter(|o| o.group == group)).unwrap_or(((0.0, 0.0), (1.0, 1.0)));
                let a = (a.0.min(0.0), a.1.min(0.0));
                let fit = (area.0 / ((b.0 - a.0) * unit).max(1e-6)).min(area.1 / ((b.1 - a.1) * unit).max(1e-6)).min(1.0);
                if fit < 1.0 {
                    report.find(LossKind::Different, "circuit larger than its sheet, reduced", format!("{}: {}", page + 1, plain(fit)));
                }
                let scale = unit * fit;
                Sheet { page, start: (start.0 - a.0 * scale, start.1 - a.1 * scale), scale }
            };
            all.push((group, sheet));
            let mut title = name.to_string();
            if let Some(group) = group {
                let module = modules.iter().find(|m| m.id().trim_start_matches('O') == group).map_or("", |m| value_at(m.e, "dki-data/designation"));
                title = if !module.is_empty() && !module.starts_with('?') { format!("LOGO {module}") } else if groups.len() > 1 || modules.len() > 1 { format!("LOGO {page}") } else { "LOGO".into() };
            }
            out.pages.push(Page { name: (page + 1).to_string(), title, frame: frame.as_ref().filter(|_| page == 0).map_or(String::new(), |f| f.name.clone()), ..Default::default() });
        }
        if let Some(f) = frame {
            out.forms = json!({ "frames": [f.json()], "default_frame": f.name });
        }
        Sheets(all)
    }
}

/// Millimetres of a unit: the width of the sheet to its last column mark.
fn unit(c: &Circuit) -> Option<f64> {
    let (size, division) = (c.properties?.child("drawing-size")?, c.properties?.child("page-division")?);
    let last: f64 = division.attr("col-tab-stops")?.split_whitespace().last()?.parse().ok()?;
    let width = if size.attr("landscape") == Some("true") { value(size, "width").max(value(size, "height")) } else { value(size, "width") };
    (last > 0.0 && width > 0.0).then_some(width / last)
}

/// The sheet of the circuit as a frame of the project: the smallest paper around it, with its columns and rows.
struct Frame {
    name: String,
    paper: Point,
    margin: Point,
    columns: usize,
    rows: usize,
}

impl Frame {
    fn json(&self) -> Value {
        json!({
            "name": self.name, "visible": true, "paper": "Custom", "landscape": self.paper.0 >= self.paper.1, "custom": [self.paper.0, self.paper.1],
            "margin": self.margin.0, "margin_y": self.margin.1, "strip": 5.0, "columns": self.columns.max(1), "rows": self.rows.max(1),
            "column_labels": "Numbers", "row_labels": "Letters", "strips": self.columns > 0,
        })
    }
}

/// `None` if parts lie outside of the sheet.
fn frame(c: &Circuit, unit: f64, extent: Option<(Point, Point)>) -> Option<Frame> {
    let (size, division) = (c.properties?.child("drawing-size")?, c.properties?.child("page-division")?);
    let (mut w, mut h) = (number(size, "width").filter(|v| *v > 0.0)?, number(size, "height").filter(|v| *v > 0.0)?);
    if size.attr("landscape") == Some("true") {
        (w, h) = (w.max(h), w.min(h));
    }
    if extent.is_some_and(|(a, b)| a.0 < -1.0 || a.1 < -1.0 || b.0 * unit > w + 1.0 || b.1 * unit > h + 1.0) {
        return None;
    }
    let paper = PAPER.into_iter().map(|(a, b)| if h > w { (b, a) } else { (a, b) }).find(|p| p.0 >= w + 10.0 && p.1 >= h + 10.0).unwrap_or((w + 20.0, h + 20.0));
    let marks = |name: &str| division.attr(name).unwrap_or("").split_whitespace().count().saturating_sub(1);
    let margin = |paper: f64, sheet: f64| ((paper - sheet) / 2.0 * 1000.0).round() / 1000.0;
    Some(Frame { name: format!("FluidSIM {}×{}", w.round(), h.round()), paper, margin: (margin(paper.0, w), margin(paper.1, h)), columns: marks("col-tab-stops"), rows: marks("row-tab-stops") })
}
