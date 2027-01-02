//! The panel pages: enclosures and what is mounted in them, and the wires laid there.

use super::functions::property;
use super::*;
use crate::graphics::{kind, number};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum ItemKind {
    Cabinet,
    Door,
    Plate,
    Duct,
    Rail,
    Accessory,
    /// A way for wires without a duct.
    Way,
    Terminal,
    Device,
}

/// Something on a panel page, from its upper left corner.
#[derive(Clone, Debug, Serialize)]
pub struct Item {
    pub id: i64,
    pub page: i64,
    pub kind: ItemKind,
    pub tag: String,
    pub at: Point,
    pub width: f64,
    pub height: f64,
    pub depth: f64,
    pub part: String,
    pub name: String,
    /// Places of a way on the page with the height over the mounting surface.
    pub points: Vec<[f64; 3]>,
    pub diameter: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct WireEnd {
    pub tag: String,
    pub pin: String,
    pub name: String,
    pub on_door: bool,
}

/// A wire laid in the panel.
#[derive(Clone, Debug, Serialize)]
pub struct LaidWire {
    pub page: i64,
    pub id: String,
    pub ends: [Option<WireEnd>; 2],
    pub points: Vec<[f64; 3]>,
    pub length: f64,
    pub cross_section: String,
    pub color: String,
    pub kind: String,
    pub number: String,
}

fn item_kind(shown: i64, stored: i64) -> ItemKind {
    match (shown, stored) {
        (201, _) => ItemKind::Cabinet,
        (202, _) => ItemKind::Door,
        (204, _) => ItemKind::Plate,
        // 207 has no name of its own; it is of the same category as the ducts, with a cross section and a filling.
        (206 | 207, _) => ItemKind::Duct,
        (208, _) => ItemKind::Rail,
        (210, _) => ItemKind::Accessory,
        (221, _) => ItemKind::Way,
        (_, 161 | 170) => ItemKind::Duct,
        (_, 162) => ItemKind::Plate,
        (_, 163) => ItemKind::Rail,
        (_, 165) => ItemKind::Cabinet,
        (_, 167) => ItemKind::Door,
        (_, 164..=174) => ItemKind::Accessory,
        (4, _) => ItemKind::Terminal,
        _ => ItemKind::Device,
    }
}

impl Reader<'_> {
    pub(super) fn panel(&mut self) {
        let pages: Vec<i64> = self.p.pages.iter().filter(|p| p.kind == PageKind::Panel).map(|p| p.id).collect();
        for id in pages {
            if let Some(e) = self.xml.remove(&id) {
                self.items(id, &e);
                self.laid_wires(id, &e);
            }
        }
    }

    fn items(&mut self, page: i64, e: &Element) {
        for sl in e.descendants("SL") {
            let of = |k: &str| number(sl.attr(k), 0.0);
            let id = of("hid") as i64;
            let Some(f) = self.p.functions.get(id).filter(|f| f.page == page) else { continue };
            let kind = item_kind(kind(sl).0, f.kind);
            let mut item = Item { id, page, kind, tag: f.tag.clone(), at: (of("x"), of("y")), width: of("wd"), height: of("hg"), depth: of("sizeZ"), part: f.part.clone(), name: f.name.clone(), points: Vec::new(), diameter: 0.0 };
            if let Some(way) = sl.child("polyline3D").filter(|_| kind == ItemKind::Way) {
                // `x|y|False:0|x|y|False:0…`
                let v: Vec<&str> = way.attr("point3Ds").unwrap_or("").split('|').collect();
                item.points = v.chunks(3).filter(|p| p.len() > 1).map(|p| [number(Some(p[0]), 0.0), number(Some(p[1]), 0.0), of("z")]).collect();
                let area = property(sl, "Querschnitt").and_then(|p| p.attr("val")).and_then(|v| v.rsplit(':').next()?.trim().parse::<f64>().ok());
                item.diameter = area.map_or(0.0, |a| (2.0 * (a / std::f64::consts::PI).sqrt() * 10.0).round() / 10.0);
            }
            self.p.panel.push(item);
        }
    }

    /// An end names the symbol by the identifier of its element: `id-…␀number␀pin#name#on the door#…`, where the
    /// separator does not survive the unpacking.
    fn laid_wires(&mut self, page: i64, e: &Element) {
        let mut elements: HashMap<String, i64> = HashMap::new();
        for sl in e.descendants("SL") {
            let ids = sl.children("P").filter(|p| p.attr("id") == Some("ElementGuid")).filter_map(|p| p.attr("val")).filter(|v| !v.is_empty());
            elements.extend(ids.map(|v| (v.trim().to_uppercase(), number(sl.attr("hid"), 0.0) as i64)));
        }
        let wires = e.descendants("Wire3D");
        for w in &wires {
            let ends = ["pinbindS", "pinbindE"].map(|k| {
                let t: Vec<&str> = w.attr(k).unwrap_or("").split(['\u{fffd}', '\u{1}']).collect();
                let f = elements.get(&t[0].trim().to_uppercase()).and_then(|&id| self.p.functions.get(id)).filter(|f| t.len() > 2 && !f.tag.is_empty())?;
                let mut v = t[2].split('#').map(|v| v.trim().to_owned());
                let mut next = || v.next().unwrap_or_default();
                let end = WireEnd { tag: f.tag.clone(), pin: next(), name: next(), on_door: next() == "True" };
                if f.kind == TERMINAL && !end.pin.is_empty() {
                    self.terminal_ends.push((f.id, end.pin.clone()));
                }
                Some(end)
            });
            if ends.contains(&None) {
                self.find("wire of the panel with an unknown end", w.attr("bez").unwrap_or("").to_owned());
            }
            let v: Vec<&str> = w.attr("point3Ds").unwrap_or("").split('|').collect();
            let coordinate = |t: &str| number(Some(t), 0.0);
            self.p.laid_wires.push(LaidWire {
                page,
                id: w.attr("wsid").unwrap_or("").into(),
                ends,
                points: v.chunks_exact(3).map(|p| [coordinate(p[0]), coordinate(p[1]), p[2].split(':').nth(1).map_or(0.0, coordinate)]).collect(),
                length: property(w, "ElementLength").map_or(0.0, |p| number(p.attr("val"), 0.0)),
                cross_section: w.attr("crossSection").unwrap_or("").rsplit(':').next().unwrap_or("").into(),
                color: color(w.attr("colorCode").unwrap_or("").trim_start_matches('#')),
                kind: w.attr("tstr").unwrap_or("").into(),
                number: w.attr("bez").unwrap_or("").into(),
            });
        }
        if let Some(p) = self.p.pages.iter_mut().find(|p| p.id == page) {
            p.left_out.remove("Wire3D");
        }
    }
}
