//! The layout of a cabinet: shapes with a role, and views of devices with their size.

use crate::file::{below, number, Attributes, Link};
use crate::records::part_of;
use crate::Reader;
use openecraft_core::xml::Element as Node;
use openecraft_import::model::{Enclosure, LossKind, Mounted};
use serde_json::{json, Value};

/// How far the middle of a part may be beside a surface it is on, in units of the folio.
const BESIDE: f64 = 0.5;
/// From the back of the enclosure to its mounting plate; the source has no depth for it.
const PLATE: f64 = 20.0;

fn r3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0 + 0.0
}

/// A shape with its upper left corner, its size and the millimetres of a unit.
#[derive(Clone, Copy)]
struct Area<'a> {
    face: &'static str,
    panel: &'a Node,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    scale: f64,
}

impl Area<'_> {
    fn holds(&self, x: f64, y: f64) -> bool {
        x >= self.x - BESIDE && x <= self.x + self.width + BESIDE && y >= self.y - BESIDE && y <= self.y + self.height + BESIDE
    }
}

fn area(shape: &Node) -> Option<Area<'_>> {
    let panel = shape.child("panel")?;
    let [x1, y1, x2, y2] = ["x1", "y1", "x2", "y2"].map(|k| shape.number(k));
    Some(Area { face: "Plate", panel, x: x1.min(x2), y: y1.min(y2), width: (x2 - x1).abs(), height: (y2 - y1).abs(), scale: panel.number("mm_per_unit") })
}

fn face(name: &str) -> Option<&'static str> {
    Some(match name.trim().to_lowercase().as_str() {
        "" | "plate" | "mounting" => "Plate",
        "door" => "Door",
        "left" => "Left",
        "right" => "Right",
        "rear" | "back" => "Rear",
        "roof" | "top" => "Roof",
        "bottom" => "Bottom",
        _ => return None,
    })
}

/// `A1@5,80>0,1;…`: the name, the place from the lower left corner of the front and the way out of the wire. The points
/// from the upper left corner, and how many could not be read.
pub(crate) fn connection_points(text: &str, height: f64) -> (Vec<Value>, usize) {
    let pair = |t: &str| t.split_once(',').and_then(|(a, b)| Some((a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok()?))).filter(|p| p.0.is_finite() && p.1.is_finite());
    let mut lost = 0;
    let mut out = Vec::new();
    for item in text.split(';').filter(|i| !i.trim().is_empty()) {
        let (name, place) = item.rsplit_once('@').unwrap_or(("", ""));
        let (at, way) = place.split_once('>').unwrap_or((place, ""));
        let (Some((x, y)), false) = (pair(at), name.trim().is_empty()) else {
            lost += 1;
            continue;
        };
        let (dx, dy) = pair(way).map_or((0.0, 0.0), |(dx, dy)| (dx / dx.hypot(dy).max(1e-9), dy / dx.hypot(dy).max(1e-9)));
        let exit = match () {
            () if dy > 0.5 => "Up",
            () if dy < -0.5 => "Down",
            () if dx < -0.5 => "Left",
            () if dx > 0.5 => "Right",
            () if y < height / 2.0 => "Down",
            () => "Up",
        };
        out.push(json!({ "pin": name.trim(), "pos": [r3(x), r3(height - y), 0.0], "exit": exit }));
    }
    (out, lost)
}

impl Reader<'_> {
    pub(crate) fn enclosure(&mut self) {
        let file = self.file;
        let sheets: Vec<(usize, Vec<Area>, Vec<usize>)> = file.folios.iter().enumerate().map(|(page, f)| {
            (page, below(f.node, &["shapes", "shape"]).into_iter().filter_map(area).collect(), f.elements.iter().copied().filter(|&i| file.elements[i].is(Link::View)).collect())
        }).filter(|(_, areas, views): &(usize, Vec<Area>, Vec<usize>)| !areas.is_empty() || !views.is_empty()).collect();
        if sheets.is_empty() {
            return;
        }
        let role = |a: &Area, role: &str| a.panel.text("role") == role;
        let unit = |a: &Area| if a.scale > 0.0 { a.scale } else { 1.0 };
        let mut boxes = sheets.iter().flat_map(|s| &s.1).filter(|a| role(a, "enclosure"));
        let mut out = Enclosure { name: "QElectroTech".into(), ..Default::default() };
        if let Some(a) = boxes.next() {
            let (name, article, manufacturer) = (a.panel.text("designation").trim(), a.panel.text("article").trim(), a.panel.text("manufacturer").trim());
            if !name.is_empty() {
                out.name = name.into();
            }
            (out.width, out.height, out.depth) = (r3(a.width * unit(a)), r3(a.height * unit(a)), r3(a.panel.number("depth")));
            if let Some(part) = part_of(|k| match k {
                "manufacturer" => manufacturer,
                "manufacturer_reference" => article,
                _ => "",
            }) {
                out.part = part.number;
            }
        } else {
            self.find(LossKind::Different, "layout without an enclosure: one as large as its parts", String::new());
        }
        for _ in boxes {
            self.find(LossKind::Missing, "further enclosure", String::new());
        }
        for (page, areas, views) in &sheets {
            let place = self.folio_names[*page].clone();
            let cabinet = areas.iter().find(|a| role(a, "enclosure"));
            let mut surfaces = Vec::new();
            for a in areas.iter().filter(|a| role(a, "surface")) {
                let face = face(a.panel.text("face"));
                if face.is_none() {
                    self.find(LossKind::Different, "surface of an unknown name: taken as the mounting plate", place.clone());
                }
                surfaces.push(Area { face: face.unwrap_or("Plate"), scale: if a.scale > 0.0 { a.scale } else { cabinet.map_or(1.0, unit) }, ..*a });
            }
            let first = surfaces.iter().position(|a| a.face == "Plate");
            for (n, a) in surfaces.iter().enumerate().filter(|(_, a)| a.face == "Plate") {
                if let (Some(c), None) = (cabinet, out.plate_origin) {
                    out.plate_origin = Some([r3((a.x - c.x) * unit(c)), r3((a.y - c.y) * unit(c)), PLATE]);
                    out.plate_size = Some((r3(a.width * a.scale), r3(a.height * a.scale)));
                } else if first != Some(n) {
                    out.parts.push(Mounted { kind: "MountingPlate".into(), width: r3(a.width * a.scale), height: r3(a.height * a.scale), depth: r3(a.panel.number("thickness")), ..Default::default() });
                    self.find(LossKind::Different, "further mounting plate: a part on the first", place.clone());
                }
            }
            // The surface the middle of a part is on, else the plate, else the enclosure.
            let on = |x: f64, y: f64| {
                let found = surfaces.iter().find(|a| a.holds(x, y)).copied();
                let other = || first.map(|n| surfaces[n]);
                (found.or_else(other).or(cabinet.map(|c| Area { scale: unit(c), ..*c })), found.is_none() && first.is_some())
            };
            for a in areas {
                let kind = match a.panel.text("role") {
                    "duct" => "Duct",
                    "din_rail" | "rail" => "Rail",
                    "enclosure" | "surface" => continue,
                    _ => {
                        self.find(LossKind::Missing, "part of a layout of an unknown kind", place.clone());
                        continue;
                    }
                };
                let (surface, outside) = on(a.x + a.width / 2.0, a.y + a.height / 2.0);
                let (x, y, scale, face) = surface.map_or((0.0, 0.0, 1.0, "Plate"), |s| (s.x, s.y, s.scale, s.face));
                let scale = if a.scale > 0.0 { a.scale } else { scale };
                let tag = a.panel.text("designation").trim().to_owned();
                if outside {
                    self.find(LossKind::Note, "part of a layout beside its surfaces", format!("{place} {kind} {tag}"));
                }
                out.parts.push(Mounted { kind: kind.into(), at: (r3((a.x - x) * scale), r3((a.y - y) * scale)), width: r3(a.width * scale), height: r3(a.height * scale), depth: if kind == "Duct" { r3(a.panel.number("depth")) } else { 0.0 }, tag, face: face.into(), ..Default::default() });
            }
            for &i in views {
                let e = &file.elements[i];
                let size = |name: &str| number(e.info(name)).unwrap_or(0.0);
                let (width, height) = (size("width_mm"), size("height_mm"));
                let hotspot = e.definition.as_ref().map_or((0.0, 0.0), |d| d.hotspot);
                let (left, top) = (e.at.0 - hotspot.0, e.at.1 - hotspot.1);
                let corner = surfaces.iter().find(|a| left >= a.x && left <= a.x + a.width && top >= a.y && top <= a.y + a.height).or(surfaces.first());
                let scale = corner.map_or(cabinet.map_or(1.0, unit), |a| a.scale);
                let (surface, outside) = on(left + width / 2.0 / scale, top + height / 2.0 / scale);
                let (x, y, scale, face) = surface.map_or((0.0, 0.0, 1.0, "Plate"), |s| (s.x, s.y, s.scale, s.face));
                let tag = e.info("panel_of").to_owned();
                if outside {
                    self.find(LossKind::Note, "part of a layout beside its surfaces", format!("{place} {tag}"));
                }
                if width <= 0.0 || height <= 0.0 {
                    self.find(LossKind::Missing, "device of a layout without its size", format!("{place} {tag}"));
                }
                out.parts.push(Mounted { kind: "Device".into(), at: (r3((left - x) * scale), r3((top - y) * scale)), width: r3(width), height: r3(height), depth: r3(size("depth_mm")), tag, face: face.into(), ..Default::default() });
            }
        }
        self.out.enclosures.push(out);
    }
}
