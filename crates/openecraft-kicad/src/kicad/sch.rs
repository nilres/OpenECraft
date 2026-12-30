//! Schematics (`.kicad_sch`, KiCad 6 and later) as the shared model of the importers.
//!
//! A page for each use of a sheet, a device for each reference with its symbol as drawn, its pins as connection points
//! under their numbers. Labels, sheet pins and hidden supply pins are interruptions named as KiCad names their net
//! ([`nets`]), power symbols are potentials.

mod draw;
mod files;
mod nets;
#[cfg(test)]
mod tests;

use openecraft_import::union::Groups;
use crate::sexpr::Sexpr;
use draw::{justified, pin_name, shapes, strokes, Placed, Turn};
use files::{unescape, Files, Library, Sheet};
use nets::{Key, Nets};
use openecraft_import::model::{Definition, Device, Frame, Function, Graphic, Loss, LossKind, Page, Pin, Placement, Point, Shape, Source, Text, Wire};
use openecraft_core::symbols::FieldKind;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Places a report names.
const PLACES: usize = 20;
/// Hidden supply pins are at the net of their name.
const SUPPLY_PIN: &str = "Supply pin";

/// Number `i` of `e`.
fn num(e: &Sexpr, i: usize) -> Option<f64> {
    e.arg(i)?.parse().ok().filter(|v: &f64| v.is_finite())
}

fn point(e: Option<&Sexpr>) -> Option<Point> {
    Some((num(e?, 0)?, num(e?, 1)?))
}

fn points(e: &Sexpr) -> Vec<Point> {
    e.child("pts").map(|p| p.children("xy").filter_map(|q| point(Some(q))).collect()).unwrap_or_default()
}

fn property<'a>(e: &'a Sexpr, name: &str) -> Option<&'a str> {
    e.children("property").find(|p| p.arg(0) == Some(name))?.arg(1)
}

/// A value that says something: KiCad writes `~` for none.
fn given(v: Option<&str>) -> Option<&str> {
    v.filter(|v| !v.is_empty() && *v != "~")
}

/// A label or the pin of a sheet, which may be an interruption.
struct Label {
    page: usize,
    placement: usize,
    key: Key,
    written: String,
    /// The lines drawn together at it.
    drawn: Option<usize>,
}

struct Writer<'a> {
    files: &'a Files,
    nets: Nets,
    out: Source,
    /// Definitions by their content.
    keys: HashMap<String, String>,
    ids: HashSet<String>,
    main: HashSet<String>,
    /// Supply pins at their net: reference and number.
    supplied: HashSet<(String, String)>,
    /// What may be a potential.
    labels: Vec<Label>,
    report: Vec<(LossKind, &'static str, Vec<String>)>,
}

impl Writer<'_> {
    fn find(&mut self, kind: LossKind, text: &'static str, place: String) {
        match self.report.iter_mut().find(|r| r.0 == kind && r.1 == text) {
            Some(r) => r.2.push(place),
            None => self.report.push((kind, text, vec![place])),
        }
    }

    fn definition(&mut self, mut d: Definition) -> String {
        let content = serde_json::to_string(&d).unwrap_or_default();
        if let Some(key) = self.keys.get(&content) {
            return key.clone();
        }
        d.key = format!("kicad_{}", self.keys.len() + 1);
        let key = d.key.clone();
        self.keys.insert(content, key.clone());
        self.out.definitions.insert(key.clone(), d);
        key
    }

    /// The path of the sheet and the UUID of `e`, as KiCad tells the uses of one sheet apart.
    fn id(&mut self, sheet: &Sheet, e: &Sexpr) -> String {
        let uuid = e.value("uuid").unwrap_or("0");
        let id = format!("{}/{uuid}", sheet.uuids);
        let mut unique = id.clone();
        let mut n = 1;
        while !self.ids.insert(unique.clone()) {
            n += 1;
            unique = format!("{id}#{n}");
        }
        unique
    }

    fn page(&mut self, sheet: &Sheet) -> Page {
        let mut name = if sheet.page.is_empty() { (self.out.pages.len() + 1).to_string() } else { sheet.page.clone() };
        while self.out.pages.iter().any(|p| p.name == name) {
            name.push('\'');
        }
        let mut page = Page { name, title: if sheet.path == "/" { String::new() } else { sheet.path.clone() }, kind: "Schematic".into(), ..Default::default() };
        if let Some(frame) = sheet.tree.child("paper").and_then(frame) {
            page.drawn_frame = frame.name.clone();
            self.out.frames.entry(frame.name.clone()).or_insert(frame);
        }
        page
    }

    fn drawing(&mut self, page: &mut Page, sheet: &Sheet) {
        for wire in sheet.tree.children("wire") {
            let points = points(wire);
            if points.len() >= 2 {
                page.wires.push(Wire { id: self.id(sheet, wire), points, ..Default::default() });
            }
        }
        let mut seen = HashSet::new();
        page.junctions = sheet.tree.children("junction").filter_map(|j| point(j.child("at"))).filter(|&p| seen.insert(nets::grid(p))).collect();
        let line = |kind: &str, points: Vec<Point>| Shape { kind: kind.into(), points, ..Default::default() };
        for bus in sheet.tree.children("bus") {
            let points = points(bus);
            if points.len() >= 2 {
                page.shapes.push(Shape { width: 0.5, ..line("Polyline", points) });
            }
        }
        for entry in sheet.tree.children("bus_entry") {
            if let (Some(a), Some(size)) = (point(entry.child("at")), point(entry.child("size"))) {
                page.shapes.push(line("Line", vec![a, (a.0 + size.0, a.1 + size.1)]));
            }
        }
        for (x, y) in sheet.tree.children("no_connect").filter_map(|n| point(n.child("at"))) {
            const ARM: f64 = 0.635;
            page.shapes.push(line("Line", vec![(x - ARM, y - ARM), (x + ARM, y + ARM)]));
            page.shapes.push(line("Line", vec![(x - ARM, y + ARM), (x + ARM, y - ARM)]));
            self.find(LossKind::GraphicOnly, "mark of a pin that stays unconnected, drawn as a cross", format!("{} ({x}, {y})", page.name));
        }
        for e in sheet.tree.args() {
            page.shapes.extend(shapes(e));
            match e.name() {
                "text" | "text_box" => page.texts.extend(self.text(page.name.as_str(), e, &mut page.shapes)),
                "image" => self.find(LossKind::Missing, "image", page.name.clone()),
                "table" => self.find(LossKind::Missing, "table", page.name.clone()),
                "netclass_flag" | "directive_label" => self.find(LossKind::Missing, "net class", page.name.clone()),
                _ => {}
            }
        }
    }

    /// A text of the sheet. That of a box stands in its upper left corner.
    fn text(&mut self, page: &str, e: &Sexpr, shapes: &mut Vec<Shape>) -> Option<Text> {
        let text = e.arg(0).filter(|t| !t.trim().is_empty());
        let at = point(e.child("at"))?;
        let angle = e.child("at").and_then(|a| num(a, 2)).unwrap_or(0.0);
        let mut placed = justified(e, at, angle, Turn::default());
        if e.name() == "text_box" {
            let (w, h) = point(e.child("size"))?;
            let (a, b) = ((at.0.min(at.0 + w), at.1.min(at.1 + h)), (at.0.max(at.0 + w), at.1.max(at.1 + h)));
            let stroke = e.child("stroke");
            if stroke.and_then(|s| s.value("type")) != Some("none") && stroke.and_then(|s| num(s.child("width")?, 0)).is_none_or(|w| w >= 0.0) {
                let (width, dashed, color) = strokes(e);
                shapes.push(Shape { kind: "Polygon".into(), points: vec![a, (b.0, a.1), b, (a.0, b.1), a], width, dashed, color, ..Default::default() });
            }
            let margin = 0.25 * placed.size + 0.6;
            let at = if placed.angle == 0.0 { (a.0 + margin, a.1 + margin + placed.size) } else { (a.0 + margin + placed.size, b.1 - margin) };
            placed = Placed { at, anchor: None, vertical: "Top", ..placed };
            if text.is_some() {
                self.find(LossKind::Different, "text box as a text with a border, not wrapped at its width", page.into());
            }
        }
        let font = e.child("effects").and_then(|x| x.child("font"));
        let is = |flag: &str| font.is_some_and(|f| f.flag(flag));
        let Placed { at, size, angle, anchor, vertical } = placed;
        Some(Text { at, text: text?.into(), size, angle, anchor, vertical: vertical.into(), color: super::sym::color(font), bold: is("bold"), italic: is("italic"), ..Default::default() })
    }

    /// The named end of a wire: a label or the pin of a sheet symbol.
    fn label(&mut self, page: &mut Page, sheet: &Sheet, e: &Sexpr, key: Key) {
        let (Some(text), Some(at)) = (e.arg(0).map(unescape), point(e.child("at"))) else { return };
        let angle = e.child("at").and_then(|a| num(a, 2)).unwrap_or(0.0);
        let placed = justified(e, (0.0, 0.0), angle, Turn::default());
        let placed = if e.name() == "label" { placed.over() } else { placed.beside() };
        let bus = nets::is_bus(&text);
        let graphics = vec![placed.text(text.clone())];
        if bus {
            // A bus joins nets, but is none itself.
            let definition = self.definition(Definition { name: "Bus".into(), function: Function::Graphic, graphics, ..Default::default() });
            let id = self.id(sheet, e);
            page.placements.push(Placement { id, definition, at, ..Default::default() });
            return;
        }
        let definition = self.definition(Definition { name: "Label".into(), function: Function::Interruption, graphics, pins: vec![Pin { name: "1".into(), ..Default::default() }], shows_label: true, ..Default::default() });
        let id = self.id(sheet, e);
        let label = self.nets.name(&key).unwrap_or_else(|| key.text());
        self.labels.push(Label { page: self.out.pages.len(), placement: page.placements.len(), key, written: text, drawn: self.nets.drawn_at(&sheet.path, at) });
        page.placements.push(Placement { id, definition, at, label, ..Default::default() });
    }

    fn symbol(&mut self, page: &mut Page, sheet: &Sheet, library: &Library, e: &Sexpr) {
        let id_of = e.value("lib_id").unwrap_or_default();
        let Some(lib) = library.of(e) else { return self.find(LossKind::Missing, "symbol whose drawing is not in the file", format!("{} ({id_of})", page.name)) };
        let Some(turn) = Turn::of(e) else { return };
        let reference = self.files.reference(e, sheet);
        let (unit, style) = (reference.unit, files::style(e));
        let supply = lib.power || reference.name.starts_with('#');
        let value = reference.value.as_str();

        let mut graphics = Vec::new();
        let mut pins = Vec::new();
        for (part_unit, part) in lib.parts(unit, style) {
            for g in part.args() {
                graphics.extend(draw::symbol(g, turn));
                let Some(pin) = files::Pin::of(g) else { continue };
                if !pin.hidden {
                    graphics.push(Graphic::Path { points: vec![turn.local(pin.at), turn.local(pin.end())], closed: false, filled: false, dashed: false, width: draw::LINE, color: None });
                    graphics.extend(pin_name(lib.tree, g, &pin, turn));
                }
                let at = turn.local(pin.at);
                // A pin of all units is one pad: only the unit with a wire has it as a connection point.
                if (part_unit == 0 || pin.open()) && !supply && !self.nets.carries(&sheet.path, &reference.name, pin.number, turn.sheet(at)) {
                    continue;
                }
                let name = if pin.number.is_empty() { (pins.len() + 1).to_string() } else { pin.number.to_owned() };
                pins.push((Pin { name, at, ..Default::default() }, pin));
            }
        }
        let mut shows_value = false;
        for p in e.children("property") {
            let (Some(kind @ ("Reference" | "Value")), Some(at)) = (p.arg(0), point(p.child("at"))) else { continue };
            if draw::hidden(p) || (supply && kind == "Reference") {
                continue;
            }
            let angle = p.child("at").and_then(|a| num(a, 2)).unwrap_or(0.0);
            let placed = justified(p, turn.to_symbol(at), angle, turn);
            graphics.push(if supply { placed.text(value.into()) } else { placed.field(if kind == "Reference" { FieldKind::Tag } else { FieldKind::FunctionText }) });
            shows_value |= supply;
        }

        let id = self.id(sheet, e);
        let mut definition = Definition { name: id_of.into(), graphics, shows_label: shows_value, source: [("kicad".to_owned(), json!({ "lib_id": id_of }))].into(), ..Default::default() };
        if supply {
            // Without the mark of a power symbol it is one by the name of its hidden supply pin.
            let named = |p: &files::Pin| if lib.power { p.kind == "power_in" } else { p.supply() && given(Some(p.name)).is_some() };
            let net = pins.iter().find(|p| named(&p.1)).and_then(|p| if lib.power { lib.power_net(&p.1, value, sheet) } else { Some(p.1.name) });
            let names: BTreeSet<&str> = pins.iter().filter(|p| named(&p.1)).map(|p| p.1.name).collect();
            if !lib.power && names.len() > 1 {
                self.find(LossKind::Different, "power symbol with several supply pins, of which only the first has its net", format!("{} ({id_of})", page.name));
            }
            let mut label = String::new();
            definition.function = Function::Graphic;
            if let Some(net) = net {
                label = self.nets.name(&Key::Global(net.into())).unwrap_or_else(|| net.to_owned());
                if label != net {
                    self.find(LossKind::Different, "power symbol at a net KiCad gives another name", format!("{}: {net}, {label}", page.name));
                }
                definition.function = Function::Potential;
                definition.pins = pins.iter().filter(|p| named(&p.1)).take(1).map(|p| p.0.clone()).collect();
            }
            let definition = self.definition(definition);
            page.placements.push(Placement { id, definition, at: turn.at, label, ..Default::default() });
            return;
        }

        let tag = format!("-{}", reference.name);
        if reference.missing {
            self.find(LossKind::Ambiguous, "symbol without a reference for its use of the sheet, a device of its own", format!("{}: {}", page.name, property(e, "Reference").unwrap_or_default()));
        } else if reference.name.contains('?') {
            self.find(LossKind::Ambiguous, "symbol that was not annotated, a device of its own", format!("{}: {}", page.name, property(e, "Reference").unwrap_or_default()));
        }
        let main = self.main.insert(reference.name.clone());
        definition.show_tag = Some(false);
        definition.function = if main { Function::Main } else { Function::Auxiliary };
        definition.pins = pins.iter().map(|p| p.0.clone()).collect();
        for group in lib.joined_pins() {
            let of: Vec<usize> = (0..pins.len()).filter(|&i| group.contains(&pins[i].1.number)).collect();
            definition.bridges.extend(of.windows(2).map(|w| (w[0], w[1])));
        }
        let mut placement = Placement { id: id.clone(), definition: self.definition(definition), at: turn.at, tag: tag.clone(), main: Some(main), function_text: value.into(), ..Default::default() };
        placement.pin_names = pins.iter().map(|p| p.1.number.to_owned()).collect();
        for p in e.children("property") {
            if let (Some(name), Some(value)) = (p.arg(0).filter(|n| !["Reference", "Value"].contains(n)), given(p.arg(1))) {
                placement.source.insert(format!("kicad.{name}"), value.into());
            }
        }
        if e.value("dnp") == Some("yes") {
            placement.source.insert("kicad.dnp".into(), "yes".into());
        }
        let descriptions = descriptions(e, &pins.iter().map(|p| &p.1).collect::<Vec<_>>());
        if !descriptions.is_empty() {
            placement.values.insert("function.pin_descriptions".into(), descriptions.into());
        }
        page.placements.push(placement);
        for pin in lib.pins(unit, style).filter(|p| p.supply()) {
            self.supply_pin(page, sheet, &reference.name, &pin, turn, &id);
        }
        self.device(tag, e, lib);
    }

    /// KiCad joins a hidden supply pin to the net of its name.
    fn supply_pin(&mut self, page: &mut Page, sheet: &Sheet, reference: &str, pin: &files::Pin, turn: Turn, id: &str) {
        let at = turn.sheet(turn.local(pin.at));
        if pin.unit == 0 && !self.nets.carries(&sheet.path, reference, pin.number, at) {
            return;
        }
        let Some(name) = given(Some(pin.name)) else {
            return self.find(LossKind::Different, "hidden supply pin without a name, at no net", format!("-{reference}:{}", pin.number));
        };
        if !self.supplied.insert((reference.into(), pin.number.into())) {
            return;
        }
        let definition = self.definition(Definition { name: SUPPLY_PIN.into(), function: Function::Interruption, pins: vec![Pin { name: "1".into(), ..Default::default() }], shows_label: true, ..Default::default() });
        let key = Key::Global(name.into());
        let label = self.nets.name(&key).unwrap_or_else(|| name.to_owned());
        self.labels.push(Label { page: self.out.pages.len(), placement: page.placements.len(), key, written: name.into(), drawn: self.nets.drawn_at(&sheet.path, at) });
        page.placements.push(Placement { id: format!("{id}/{}", pin.number), definition, at, label, ..Default::default() });
        self.find(LossKind::Note, "hidden supply pin at the net of its name, as in KiCad", format!("-{reference}:{}", pin.number));
    }

    fn device(&mut self, tag: String, e: &Sexpr, lib: &files::Symbol) {
        let described = |e| given(property(e, "Description")).or(given(property(e, "ki_description")));
        let mut device = Device { description: described(e).or(described(lib.tree)).unwrap_or_default().into(), ..Default::default() };
        if let Some(sheet) = given(property(e, "Datasheet")) {
            device.values.insert("device.datasheet".into(), sheet.into());
        }
        if e.value("in_bom") == Some("no") {
            device.values.insert("device.exclude_from_bom".into(), "true".into());
        }
        if device == Device::default() {
            return;
        }
        let known = self.out.devices.entry(tag).or_default();
        if known.description.is_empty() {
            known.description = device.description;
        }
        for (k, v) in device.values {
            known.values.entry(k).or_insert(v);
        }
    }

    /// In KiCad a wire joins the pins it passes, in the project those at its ends: it is divided there. A wire that ends
    /// on another one joins it, with a dot or without: the project needs a junction.
    fn divide(&mut self, page: &mut Page) {
        let mut known: HashSet<nets::Grid> = page.junctions.iter().map(|&p| nets::grid(p)).collect();
        for end in page.wires.iter().flat_map(|w| [w.points[0], w.points[w.points.len() - 1]]) {
            let p = nets::grid(end);
            let passes = |w: &[Point]| nets::on(p, nets::grid(w[0]), nets::grid(w[1])) && !w.iter().any(|&q| nets::grid(q) == p);
            if page.wires.iter().any(|w| w.points.windows(2).any(passes)) && known.insert(p) {
                page.junctions.push(end);
            }
        }
        let pins: Vec<Point> = page.placements.iter().filter(|p| !p.tag.is_empty()).flat_map(|p| self.out.definitions[&p.definition].pins.iter().map(|q| (p.at.0 + q.at.0, p.at.1 + q.at.1))).collect();
        for wire in std::mem::take(&mut page.wires) {
            let mut parts = vec![vec![wire.points[0]]];
            for w in wire.points.windows(2) {
                let (a, b) = (nets::grid(w[0]), nets::grid(w[1]));
                let mut on: Vec<Point> = pins.iter().copied().filter(|&p| ![a, b].contains(&nets::grid(p)) && nets::on(nets::grid(p), a, b)).collect();
                let from = |p: &Point| (p.0 - w[0].0).hypot(p.1 - w[0].1);
                on.sort_by(|p, q| from(p).total_cmp(&from(q)));
                on.dedup_by_key(|p| nets::grid(*p));
                for p in on {
                    parts.last_mut().unwrap().push(p);
                    parts.push(vec![p]);
                }
                parts.last_mut().unwrap().push(w[1]);
            }
            page.wires.extend(parts.into_iter().enumerate().map(|(i, points)| Wire { id: if i == 0 { wire.id.clone() } else { format!("{}/{i}", wire.id) }, points, ..Default::default() }));
        }
    }

    /// A box for each sheet used here, with its name and its pins.
    fn sheet_symbols(&mut self, page: &mut Page, sheet: &Sheet) {
        for e in sheet.tree.children("sheet") {
            let (Some(a), Some(size)) = (point(e.child("at")), point(e.child("size"))) else { continue };
            let b = (a.0 + size.0, a.1 + size.1);
            page.shapes.push(Shape { kind: "Polygon".into(), points: vec![a, (b.0, a.1), b, (a.0, b.1), a], ..Default::default() });
            page.texts.push(Text { at: (a.0, a.1 - 1.0), text: files::sheet_name(e).unwrap_or_default().into(), size: 1.27, ..Default::default() });
            let path = sheet.below(e);
            for pin in e.children("pin") {
                let key = Key::Sheet(path.clone(), unescape(pin.arg(0).unwrap_or_default()));
                self.label(page, sheet, pin, key);
            }
        }
    }

    /// The project joins what has one name only among interruptions and among potentials: what KiCad has at the net of
    /// a power symbol is a potential too.
    fn potentials(&mut self) {
        let names: HashSet<String> = self.out.pages.iter().flat_map(|p| &p.placements).filter(|p| self.out.definitions[&p.definition].function == Function::Potential).map(|p| p.label.clone()).collect();
        let mut others: BTreeMap<String, Vec<Label>> = BTreeMap::new();
        for label in std::mem::take(&mut self.labels) {
            let placement = &self.out.pages[label.page].placements[label.placement];
            if names.contains(&placement.label) && self.nets.joined(&label.key, &Key::Global(placement.label.clone())) {
                let mut definition = self.out.definitions[&placement.definition].clone();
                (definition.key, definition.function) = (String::new(), Function::Potential);
                self.out.pages[label.page].placements[label.placement].definition = self.definition(definition);
            } else {
                others.entry(placement.label.clone()).or_default().push(label);
            }
        }
        for (net, labels) in others {
            self.interruptions(&net, labels);
        }
        let used: HashSet<&String> = self.out.pages.iter().flat_map(|p| &p.placements).map(|p| &p.definition).collect();
        self.out.definitions.retain(|k, _| used.contains(k));
    }

    /// The project draws the name of an interruption itself: the one written there, with the net as its scope. Where the
    /// names as written do not hold the net together, as at a bus, it is the name of the net.
    fn interruptions(&mut self, net: &str, labels: Vec<Label>) {
        let mut joined = Groups::default();
        let mut by_name: HashMap<&str, usize> = HashMap::new();
        let mut by_line: HashMap<usize, usize> = HashMap::new();
        for label in &labels {
            let name = *by_name.entry(&label.written).or_insert_with(|| joined.add());
            if let Some(line) = label.drawn {
                let line = *by_line.entry(line).or_insert_with(|| joined.add());
                joined.join(name, line);
            }
        }
        let whole = by_name.values().map(|&n| joined.find(n)).collect::<HashSet<_>>().len() == 1;
        let scoped = whole && labels.iter().any(|l| l.written != net);
        if !whole {
            self.find(LossKind::Different, "labels of one net shown with its name, as the names written do not join it", net.into());
        }
        for label in &labels {
            let mut definition = self.out.definitions[&self.out.pages[label.page].placements[label.placement].definition].clone();
            let written = definition.graphics.iter().find_map(|g| match g {
                Graphic::Text { at, size, angle, anchor, .. } => Some((*at, *size, *angle, *anchor)),
                _ => None,
            });
            let size = written.as_ref().map_or(draw::FONT, |w| w.1);
            definition.key = String::new();
            definition.graphics = vec![Graphic::Field { kind: FieldKind::Label, at: (0.0, 0.0), size, angle: 0.0, anchor: None }];
            let definition = self.definition(definition);
            let placement = &mut self.out.pages[label.page].placements[label.placement];
            placement.definition = definition;
            if let Some((at, _, angle, anchor)) = written {
                placement.text_places.insert("label".into(), (at.0, at.1, anchor, angle));
            }
            // The labels show no other places in KiCad.
            placement.values.insert("function.xref_display".into(), "Never".into());
            if scoped {
                placement.label = label.written.clone();
                placement.values.insert("function.connection_scope".into(), net.into());
            }
        }
    }

    fn losses(&mut self, sheets: &files::Sheets) {
        for (file, reason) in &self.files.unreadable {
            self.out.losses.push(Loss { kind: LossKind::Missing, text: "sheet file that is not readable, with all sheets in it".into(), count: 1, place: format!("{file}: {reason}") });
        }
        for (path, file) in sheets.missing.iter().filter(|m| self.files.unreadable.iter().all(|u| u.0 != m.1)) {
            self.find(LossKind::Missing, "sheet whose file was not given: open the folder of the project as a ZIP file", format!("{path} ({file})"));
        }
        for path in &sheets.recursive {
            self.find(LossKind::Missing, "sheet that contains itself", path.clone());
        }
        for path in &sheets.too_many {
            self.find(LossKind::Missing, "sheets beyond the most a schematic is read with", path.clone());
        }
        for pin in std::mem::take(&mut self.nets.open) {
            self.find(LossKind::Different, "pin without a connection inside, passed by a line, at no net", pin);
        }
        for pin in std::mem::take(&mut self.nets.torn) {
            self.find(LossKind::Ambiguous, "pin of all units that is wired to several nets", pin);
        }
        for (kind, text, places) in std::mem::take(&mut self.report) {
            let count = places.len();
            let mut place = places.into_iter().take(PLACES).collect::<Vec<_>>().join("; ");
            if count > PLACES {
                place.push_str("; …");
            }
            self.out.losses.push(Loss { kind, text: text.into(), count, place });
        }
    }
}

/// The names of the pins beside their numbers, with the function chosen for a pin that has several.
fn descriptions(e: &Sexpr, pins: &[&files::Pin]) -> String {
    let mut all: Vec<(&str, Vec<&str>)> = Vec::new();
    for pin in pins {
        let chosen = e.children("pin").find(|p| p.arg(0) == Some(pin.number)).and_then(|p| p.value("alternate"));
        let Some(name) = given(chosen.or(Some(pin.name))).filter(|n| *n != pin.number) else { continue };
        match all.iter_mut().find(|p| p.0 == pin.number) {
            Some(p) if p.1.contains(&name) => {}
            Some(p) => p.1.push(name),
            None => all.push((pin.number, vec![name])),
        }
    }
    all.iter().map(|(number, names)| format!("{number}: {}", names.join("/"))).collect::<Vec<_>>().join("; ")
}

/// The sheet of a `paper` with the border KiCad draws.
fn frame(paper: &Sexpr) -> Option<Frame> {
    const SIZES: [(&str, f64, f64); 14] = [
        ("A5", 210.0, 148.0), ("A4", 297.0, 210.0), ("A3", 420.0, 297.0), ("A2", 594.0, 420.0), ("A1", 841.0, 594.0), ("A0", 1189.0, 841.0),
        ("A", 279.4, 215.9), ("B", 431.8, 279.4), ("C", 558.8, 431.8), ("D", 863.6, 558.8), ("E", 1117.6, 863.6),
        ("USLetter", 279.4, 215.9), ("USLegal", 355.6, 215.9), ("USLedger", 431.8, 279.4),
    ];
    const BORDER: f64 = 10.0;
    let kind = paper.arg(0)?;
    let (w, h) = match kind {
        "User" => (num(paper, 1)?, num(paper, 2)?),
        _ => SIZES.iter().find(|s| s.0 == kind).map(|s| if paper.flag("portrait") { (s.2, s.1) } else { (s.1, s.2) })?,
    };
    let (a, b) = ((BORDER, BORDER), (w - BORDER, h - BORDER));
    let border = Shape { kind: "Polygon".into(), points: vec![a, (b.0, a.1), b, (a.0, b.1), a], ..Default::default() };
    let kind = if kind == "User" { format!("{w} × {h} mm") } else if h > w { format!("{kind} portrait") } else { kind.to_owned() };
    Some(Frame { name: format!("KiCad {kind}"), width: w, height: h, shapes: vec![border], ..Default::default() })
}

/// The schematic in `files` (name and text of each `.kicad_sch`, names relative to the folder of the project) from the
/// sheet `root` on; without one the first that no other uses.
pub fn source(files: &[(String, String)], root: Option<&str>, name: &str) -> Result<Source, String> {
    let files = Files::read(files, root)?;
    let sheets = files.sheets();
    let nets = Nets::of(&files, &sheets.all);
    let mut w = Writer { files: &files, nets, out: Source { name: name.into(), format: "kicad".into(), ..Default::default() }, keys: HashMap::new(), ids: HashSet::new(), main: HashSet::new(), supplied: HashSet::new(), labels: Vec::new(), report: Vec::new() };
    if let Some(block) = sheets.all[0].tree.child("title_block") {
        for (of, to) in [("title", "title"), ("rev", "revision"), ("date", "date"), ("company", "company")] {
            if let Some(v) = block.value(of) {
                w.out.info.insert(format!("project.{to}"), v.into());
            }
        }
    }
    for sheet in &sheets.all {
        let library = files.library(sheet);
        let mut page = w.page(sheet);
        w.drawing(&mut page, sheet);
        for kind in ["global_label", "label", "hierarchical_label"] {
            for e in sheet.tree.children(kind) {
                let name = unescape(e.arg(0).unwrap_or_default());
                w.label(&mut page, sheet, e, Key::of_label(kind, &sheet.path, name));
            }
        }
        for e in sheet.tree.children("symbol") {
            w.symbol(&mut page, sheet, &library, e);
        }
        w.sheet_symbols(&mut page, sheet);
        w.divide(&mut page);
        w.out.pages.push(page);
    }
    w.potentials();
    w.losses(&sheets);
    Ok(w.out)
}
