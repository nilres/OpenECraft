//! The sheets with what the source places and draws on them.

use super::path::clean;
use super::{at, has_tag, hundredths, middle, mm, place, At, Writer};
use crate::model::{Definition, Function, Graphic, LineEnd, Page as Sheet, Placement, Shape as Form, Text, Values, Wire as Line};
use crate::symbols;
use openecraft_core::document::Document;
use openecraft_core::model::report_blocks::ReportPart;
use openecraft_core::model::{ConnDef, ImageItem, Junction, Page, PageKind, Shape, ShapeKind, SymbolInst, TextItem, TextPlace, VAnchor, Wire};
use openecraft_core::symbols::{Anchor, FieldKind};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Nets of the connection points by their places.
type Used = HashMap<At, HashSet<usize>>;

/// The value of an enumeration of the project by its name.
pub(super) fn named<T: DeserializeOwned>(name: &str) -> Option<T> {
    serde_json::from_value(Value::String(name.into())).ok()
}

pub(super) fn text(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        v => v.to_string(),
    }
}

/// The values of a placement: those of the source whose name is one of a property, and its own.
pub(super) fn values(source: &Values, own: &Values) -> BTreeMap<String, String> {
    let source = source.iter().filter(|(k, _)| k.contains('.'));
    source.chain(own).map(|(k, v)| (k.clone(), text(v))).filter(|(_, v)| !v.is_empty()).collect()
}

fn size(v: f64) -> f32 {
    symbols::round(v)
}

fn degrees(v: f64) -> f32 {
    symbols::round(v.rem_euclid(360.0))
}

/// Where the program puts connection point `i` of `d` placed at `pos`: both rounded for themselves.
fn point_at(d: &Definition, pos: At, i: usize) -> At {
    let offset = at(d.pins[i].at);
    (pos.0 + offset.0, pos.1 + offset.1)
}

/// Ten thousandths of a millimetre, to find a point of the source again.
fn fine(q: (f64, f64)) -> (i64, i64) {
    ((q.0 * 1e4).round() as i64, (q.1 * 1e4).round() as i64)
}

impl<'a> Writer<'a> {
    pub(super) fn write_sheets(&mut self) {
        let src = self.src;
        let mut shown = Vec::new();
        let mut blocks = Vec::new();
        for (number, sheet) in src.pages.iter().enumerate() {
            let page = self.page(sheet);
            self.pages.push(page);
            let mut used = Used::new();
            // Those that stay where they are come first, for the others to keep away from.
            for q in sheet.placements.iter().filter(|q| !q.movable) {
                let Some(d) = src.definitions.get(&q.definition) else { continue };
                for i in 0..d.pins.len() {
                    let net = self.nets.root((q.id.clone(), i));
                    used.entry(point_at(d, at(q.at), i)).or_default().insert(net);
                }
            }
            let mut points = HashMap::new();
            for q in &sheet.placements {
                let Some(d) = src.definitions.get(&q.definition) else {
                    self.count("placement without definition");
                    continue;
                };
                let pos = self.free_place(d, q, &mut used);
                let s = self.symbol(d, q, at(pos));
                let symbol = (number, self.pages[number].symbols.len());
                self.pages[number].symbols.push(s);
                self.symbol_of.insert(&q.id, symbol);
                if !q.shows.is_empty() {
                    shown.push((symbol, q.shows.as_str()));
                }
                if let Some((level, base)) = &q.block {
                    blocks.push((symbol, *level, base.as_str()));
                }
                for (i, pin) in d.pins.iter().enumerate() {
                    let node = (q.id.clone(), i);
                    let there = point_at(d, at(pos), i);
                    points.insert(fine((pos.0 + pin.at.0, pos.1 + pin.at.1)), there);
                    if self.pin_at.insert(node.clone(), (number, there)).is_none() {
                        self.pins.push(node);
                    }
                }
            }
            for line in &sheet.wires {
                self.drawn_wire(number, line, &points);
            }
            for &q in &sheet.junctions {
                let j = Junction { id: self.id(), pos: place(at(q)), dot: sheet.junction_points, ..Default::default() };
                self.pages[number].junctions.push(j);
            }
            for t in sheet.texts.iter().filter(|t| !t.text.trim().is_empty()) {
                let id = self.id();
                self.pages[number].texts.push(text_item(id, t));
            }
            for i in sheet.images.iter().filter(|i| !i.data.is_empty()) {
                let file = Document { name: i.name.clone(), data: i.data.clone().into() };
                let image = ImageItem { id: self.id(), a: place(at(i.a)), b: place(at(i.b)), file, ..Default::default() };
                self.pages[number].graphics_mut().images_mut().push(image);
            }
            for f in sheet.shapes.iter().filter(|f| f.points.len() > 1) {
                let id = self.id();
                self.pages[number].graphics_mut().shapes_mut().push(shape(id, f));
            }
            self.drawn_lines(number, sheet);
        }
        for (symbol, level, base) in blocks {
            if let Some(base) = self.partner(symbol, base, |s| s.block != 0) {
                let s = &mut self.pages[symbol.0].symbols[symbol.1];
                (s.level, s.block) = (Some(level), base);
            } else {
                self.count("terminal level without its base");
            }
        }
        for (symbol, of) in shown {
            if let Some(of) = self.partner(symbol, of, |s| s.function != 0) {
                self.pages[symbol.0].symbols[symbol.1].function = of;
            } else {
                self.count("representation without its function");
            }
        }
    }

    /// The symbol of `placement` where `symbol` can refer to it: another one of the same device that does not refer to
    /// one itself.
    fn partner(&self, symbol: (usize, usize), placement: &str, refers: fn(&SymbolInst) -> bool) -> Option<u64> {
        let &other = self.symbol_of.get(placement)?;
        let (s, o) = (&self.pages[symbol.0].symbols[symbol.1], &self.pages[other.0].symbols[other.1]);
        (symbol != other && !refers(o) && s.tag == o.tag).then_some(o.id)
    }

    fn page(&mut self, sheet: &Sheet) -> Page {
        let mut values = BTreeMap::from([("page.explicit_wire_junctions".to_owned(), "true".to_owned())]);
        if self.src.drawn_targets {
            values.insert("page.use_drawn_wire_targets".into(), "true".into());
        }
        values.extend(sheet.title_block.iter().filter(|(_, v)| !v.trim().is_empty()).map(|(k, v)| (k.clone(), v.clone())));
        values.extend(sheet.source.iter().map(|(k, v)| (format!("import.{k}"), text(v))));
        let mut page = Page::new(self.id(), &sheet.name, &sheet.title, PageKind::deserialize(&sheet.kind).unwrap_or(PageKind::Schematic));
        page.function = sheet.function.clone();
        page.location = sheet.location.clone();
        page.frame = [&sheet.drawn_frame, &sheet.frame].into_iter().find(|f| !f.is_empty()).cloned().unwrap_or_else(|| sheet.source.get("eplan.normblatt").map(text).unwrap_or_default());
        page.values = values.into_iter().collect();
        page.title_block = sheet.form.clone();
        if !sheet.report.is_empty() {
            page.report = Some(ReportPart { block: sheet.report.clone(), ..Default::default() });
        }
        if !sheet.document.is_empty() {
            page.designation.insert("document".into(), sheet.document.clone());
        }
        page
    }

    /// The place of a placement where none of its points lies on one of another net: its own, or one up to 40 mm above
    /// or below.
    fn free_place(&mut self, d: &Definition, q: &Placement, used: &mut Used) -> (f64, f64) {
        if d.pins.is_empty() {
            return q.at;
        }
        let movable = q.movable && !self.src.connections.is_empty();
        let nets: Vec<usize> = (0..d.pins.len()).map(|i| self.nets.root((q.id.clone(), i))).collect();
        let there = |pos| (0..d.pins.len()).map(move |i| point_at(d, at(pos), i));
        let steps = (0..if movable { 41 } else { 1 }).map(|k| 2.0 * f64::from((k + 1) / 2) * if k % 2 == 1 { 1.0 } else { -1.0 });
        let free = steps.map(|dy| (q.at.0, q.at.1 + dy)).find(|&pos| there(pos).zip(&nets).all(|(w, net)| used.get(&w).is_none_or(|of| of.iter().all(|o| o == net))));
        match free {
            Some(pos) if pos.1 != q.at.1 => self.count("placement moved"),
            None if movable => self.count("points of two nets at one place"),
            _ => {}
        }
        let pos = free.unwrap_or(q.at);
        for (w, net) in there(pos).zip(nets) {
            used.entry(w).or_default().insert(net);
        }
        pos
    }

    fn symbol(&mut self, d: &Definition, q: &Placement, pos: At) -> SymbolInst {
        let mut s = SymbolInst {
            id: self.id(),
            sym: symbols::key(&d.key),
            pos: place(pos),
            tag: if has_tag(d.function) { q.tag.clone() } else { String::new() },
            label: q.label.clone(),
            function_text: q.function_text.clone(),
            values: values(&q.source, &q.values).into_iter().collect(),
            auxiliary: q.auxiliary,
            level: q.level.filter(|&l| l > 0),
            ..Default::default()
        };
        let named = match d.function {
            Function::Terminal => q.terminal_pin_names,
            Function::Interruption | Function::Junction | Function::Potential => false,
            _ => true,
        };
        if named {
            let mut names: Vec<String> = d.pins.iter().enumerate().map(|(i, pin)| q.pin_names.get(i).filter(|n| !n.is_empty()).unwrap_or(&pin.name).clone()).collect();
            let hidden: Vec<usize> = q.replaced_pin_names.iter().copied().filter(|&i| i < names.len()).collect();
            for &i in &hidden {
                names[i].clear();
            }
            if !hidden.is_empty() || names.iter().any(|n| !n.is_empty()) {
                s.pins = names;
            }
        }
        for (what, &(dx, dy, anchor, angle)) in &q.text_places {
            let label = d.graphics.iter().find_map(|g| match g {
                Graphic::Field { kind: FieldKind::Label, size, .. } if what == "label" => Some(*size),
                _ => None,
            });
            let offset = place(at(label.map_or((dx, dy), |size| symbols::above((dx, dy), size, angle))));
            let moved = TextPlace { offset, anchor: anchor.unwrap_or(Anchor::Left), angle: degrees(angle) };
            match what.as_str() {
                "tag" => s.tag_offset = Some(offset),
                "mirror" => s.contact_image_offset = Some(offset),
                "label" => s.label_place = Some(moved),
                "xref" => s.xref_place = Some(moved),
                _ => {}
            }
        }
        s
    }

    fn drawn_wire(&mut self, page: usize, line: &Line, points: &HashMap<(i64, i64), At>) {
        let rest: serde_json::Map<String, Value> = line.source.iter().filter(|(k, v)| !matches!(k.as_str(), "import.plugged" | "hide_labels" | "oec.line_type" | "ader_id") && !text(v).is_empty()).map(|(k, v)| (k.clone(), v.clone())).collect();
        if !rest.is_empty() {
            self.keep("wires", &line.id, rest.into());
        }
        // A point of the source on a connection point goes where the program puts that.
        let mut way = clean(line.points.iter().map(|&q| points.get(&fine(q)).copied().unwrap_or_else(|| at(q))), false);
        if way.len() == 1 && line.points.len() > 1 && line.source.get("import.plugged").is_some_and(truth) {
            way.push(way[0]);
        }
        if way.len() < 2 {
            self.count("wire without length");
            return;
        }
        let mut first = None;
        for q in way.windows(2) {
            let mut w = Wire { id: self.id(), a: place(q[0]), b: place(q[1]), wire_type: line.wire_type.clone(), ..Default::default() };
            dress(&mut w, &line.color, &line.cross_section, &line.cable, &line.core);
            w.medium = line.medium.as_deref().and_then(named);
            w.hide_labels = line.source.get("hide_labels").is_some_and(truth);
            self.wire_source.insert(w.id, if line.connection.is_empty() { &line.id } else { &line.connection }.clone());
            first.get_or_insert(self.pages[page].wires.len());
            self.pages[page].wires.push(w);
        }
        self.number(page, first, &line.number);
        self.count("wire drawn");
    }

    /// The number of a connection on the first of its wires.
    pub(super) fn number(&mut self, page: usize, wire: Option<usize>, number: &str) {
        let (Some(wire), false) = (wire, number.is_empty()) else { return };
        let id = self.id();
        let w = &self.pages[page].wires[wire];
        let def = ConnDef {
            id,
            pos: middle(w.a, w.b),
            line: w.id,
            t: 0.5,
            number: number.into(),
            color: w.color.clone(),
            cross_section: w.cross_section.clone(),
            cable: w.cable.clone(),
            hidden: w.hide_labels,
            ..Default::default()
        };
        self.pages[page].conn_defs.push(def);
    }

    /// Lines of the source that are a drawing only.
    fn drawn_lines(&mut self, page: usize, sheet: &Sheet) {
        let name = sheet.full_name();
        let src = self.src;
        for (_, a, b) in src.drawn_lines.iter().filter(|(on, ..)| *on == name) {
            let end = |e: &LineEnd| match e {
                LineEnd::At(q) => Some(at(*q)),
                LineEnd::Node(n) => self.pin_at.get(n).filter(|(on, _)| *on == page).map(|(_, q)| *q),
            };
            match (end(a), end(b)) {
                (Some(a), Some(b)) if a != b => {
                    let line = Shape { id: self.id(), kind: ShapeKind::Line, a: place(a), b: place(b), width: 0.25, ..Default::default() };
                    self.pages[page].graphics_mut().shapes_mut().push(line);
                }
                _ => self.count("drawn line without a place"),
            }
        }
    }

    /// Keeps `value` of object `id` of the source with the project.
    pub(super) fn keep(&mut self, what: &'static str, id: &str, value: Value) {
        self.kept.entry(what).or_default().insert(id.into(), value);
    }
}

pub(super) fn truth(v: &Value) -> bool {
    !matches!(v, Value::Null | Value::Bool(false)) && v != &Value::String(String::new()) && v.as_f64() != Some(0.0)
}

pub(super) fn dress(w: &mut Wire, color: &str, cross_section: &str, cable: &str, core: &str) {
    w.color = color.trim().into();
    w.cross_section = cross_section.trim().into();
    if !cable.is_empty() {
        w.set_cable(cable);
        w.core = core.into();
    }
}


fn text_item(id: u64, t: &Text) -> TextItem {
    let usual = !(0.1..=10.0).contains(&t.width_factor) || (t.width_factor - 1.0).abs() < 0.005;
    TextItem {
        id,
        pos: place(at(symbols::above(t.at, t.size.max(0.8), t.angle))),
        text: t.text.clone(),
        size: size(t.size.max(0.8)),
        angle: degrees(t.angle),
        align: t.anchor.unwrap_or(Anchor::Left),
        valign: named(&t.vertical).unwrap_or(VAnchor::Top),
        color: t.color,
        bold: t.bold,
        italic: t.italic,
        underline: t.underline,
        width_factor: if usual { 1.0 } else { ((t.width_factor * 1000.0).round() / 1000.0) as f32 },
        link: t.link.clone(),
        layer: t.layer.clone(),
        ..Default::default()
    }
}

fn shape(id: u64, f: &Form) -> Shape {
    let points: Vec<_> = f.points.iter().map(|&q| place(at(q))).collect();
    let kind = named(&f.kind).unwrap_or(ShapeKind::Polyline);
    let (a, b) = (points[0], points[points.len() - 1]);
    Shape {
        id,
        a,
        b,
        width: mm(hundredths(f.width.max(f.least_width))) as f32,
        sweep: if kind == ShapeKind::Arc && f.sweep != 0.0 { size(f.sweep) } else { Shape::default().sweep },
        pts: if matches!(kind, ShapeKind::Polyline | ShapeKind::Polygon) { points } else { Vec::new() },
        kind,
        fill: f.filled,
        dashed: f.dashed,
        color: f.color,
        ..Default::default()
    }
}
