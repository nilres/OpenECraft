//! The folios: elements, texts, shapes, pictures and the frame with its columns and rows.

use crate::file::{below, font_size, number, Attributes, Link, Text as Label};
use crate::names::{color, plain, split_tag};
use crate::symbols::{below as baseline, graphic, r2, text, Scale};
use crate::title_block::{self, decode, pixels};
use crate::{inner_joints, Reader};
use openecraft_core::frame::{TITLE_H, TITLE_W};
use openecraft_core::symbols::{Anchor, FieldKind};
use openecraft_core::xml::Element as Node;
use openecraft_import::model::{Definition, Frame, Function, Graphic, Image, LossKind, Page, Pin, Placement, Point, Shape, Text};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// The upper left corner of the folio on the sheet.
const ORIGIN: f64 = 12.0;
/// The room for the drawing on a sheet.
const ROOM: (f64, f64) = (396.0, 240.0);
/// The heads of the columns and rows, in units of the folio.
const HEAD: f64 = 20.0;

/// The grid of a folio.
struct Grid {
    columns: usize,
    rows: usize,
    width: f64,
    height: f64,
    strips: bool,
}

impl Grid {
    fn read(folio: &Node) -> Grid {
        let count = |name: &str, usual: f64| folio.number_or(name, usual).clamp(0.0, 1000.0) as usize;
        Grid { columns: count("cols", 17.0), rows: count("rows", 8.0), width: folio.number_or("colsize", 60.0), height: folio.number_or("rowsize", 80.0), strips: folio.text("displaycols").trim() != "false" }
    }

    fn size(&self) -> (f64, f64) {
        (HEAD + self.columns as f64 * self.width, HEAD + self.rows as f64 * self.height)
    }

    fn scale(&self) -> f64 {
        let (w, h) = self.size();
        (ROOM.0 / w.max(1.0)).min(ROOM.1 / h.max(1.0))
    }
}

fn on_sheet(scale: f64, x: f64, y: f64) -> Point {
    (r2(ORIGIN + x * scale), r2(ORIGIN + y * scale))
}

impl Reader<'_> {
    pub(crate) fn folio(&mut self, page: usize) {
        let file = self.file;
        let folio = &file.folios[page];
        let node = folio.node;
        let grid = Grid::read(node);
        let scale = grid.scale();
        let mut out = Page { name: self.folio_names[page].clone(), title: node.text("title").into(), kind: "Schematic".into(), function: node.text("plant").into(), location: node.text("locmach").into(), ..Default::default() };
        for (key, name) in [("author", "page.created_by"), ("date", "page.created")] {
            // A folio without a date has it as `null`.
            let value = node.text(key).trim();
            if !value.is_empty() && !value.eq_ignore_ascii_case("null") {
                out.title_block.insert(name.into(), value.into());
            }
        }
        for key in ["filename", "indexrev", "titleblocktemplate"] {
            if !node.text(key).trim().is_empty() {
                out.source.insert(key.into(), node.text(key).trim().into());
            }
        }
        for p in below(node, &["properties", "property"]).into_iter().filter(|p| !p.text.trim().is_empty()) {
            // The variables of a title block have the name of the property alone.
            out.source.insert(p.text("name").to_owned(), p.text.trim().into());
        }
        let views = folio.elements.iter().any(|&i| file.elements[i].is(Link::View));
        if views && folio.conductors.is_empty() && folio.elements.iter().all(|&i| file.elements[i].is(Link::View) || file.elements[i].points() == 0) {
            out.kind = "Graphic".into();
        }
        self.tables(page, &mut out);
        self.frame(page, &grid, scale, &mut out);
        let mut at = BTreeMap::new();
        for &i in &folio.elements {
            let placement = self.element(i, scale);
            for (k, pin) in self.out.definitions[&placement.definition].pins.iter().enumerate() {
                at.insert((i, k), (r2(placement.at.0 + pin.at.0), r2(placement.at.1 + pin.at.1)));
            }
            out.placements.push(placement);
        }
        out.wires = self.wires(page, scale, &at);
        for t in below(node, &["inputs", "input"]) {
            let shown = plain(t.text("text"));
            if shown.trim().is_empty() {
                continue;
            }
            let label = Label { size: font_size(t.text("font")).unwrap_or(t.number_or("size", 9.0)), angle: t.number("rotation"), width: -1.0, color: t.text("color").into(), ..Default::default() };
            if let Graphic::Text { at: (x, y), text, size, angle, anchor, color } = text(&label, &shown, Scale { by: scale, turns: 0 }) {
                let (left, top) = on_sheet(scale, t.number("x"), t.number("y"));
                out.texts.push(Text { at: (left + x, top + y), text, size, angle, anchor, color, ..Default::default() });
            }
        }
        for s in below(node, &["shapes", "shape"]) {
            match shape(s, scale) {
                Some(s) => out.shapes.push(s),
                None => self.find(LossKind::Missing, "shape of an unknown kind", self.folio_names[page].clone()),
            }
        }
        for i in below(node, &["images", "image"]) {
            match image(i, scale) {
                Some(image) => {
                    if i.number("rotation") != 0.0 {
                        self.find(LossKind::Different, "turned picture: placed upright", self.folio_names[page].clone());
                    }
                    out.images.push(image);
                }
                None => self.find(LossKind::Missing, "picture of an unknown format", self.folio_names[page].clone()),
            }
        }
        const KNOWN: [&str; 8] = ["defaultconductor", "elements", "conductors", "inputs", "shapes", "images", "tables", "properties"];
        for other in node.children.iter().filter(|c| !KNOWN.contains(&c.name.as_str()) && !c.name.contains("autonum") && !c.children.is_empty()) {
            self.find(LossKind::Missing, "content of a folio of an unknown kind", format!("{} {}", self.folio_names[page], other.name));
        }
        self.out.pages.push(out);
    }

    /// The columns, the rows and the drawing area as in the source, so that cross references name the same.
    fn frame(&mut self, page: usize, grid: &Grid, scale: f64, out: &mut Page) {
        if grid.columns == 0 || grid.rows == 0 || grid.width <= 0.0 || grid.height <= 0.0 {
            self.find(LossKind::Missing, "folio without columns or rows", self.folio_names[page].clone());
            return;
        }
        let template = self.file.folios[page].node.text("titleblocktemplate").trim();
        let title = self.form(template, grid.size().0);
        let head = r2(HEAD * scale);
        let margin = if grid.strips { ORIGIN } else { r2(ORIGIN + head) };
        let width = r2(ORIGIN + grid.size().0 * scale + margin);
        let (form_width, form_height) = (f64::from(TITLE_W), f64::from(TITLE_H));
        let strip = if grid.strips { head } else { 0.0 };
        let height = r2(2.0 * margin + strip + grid.rows as f64 * grid.height * scale + title.unwrap_or(form_height) * ((width - 2.0 * margin) / form_width).min(1.0));
        let name = format!("{}×{} {}×{}{}{}", grid.columns, grid.rows, grid.width, grid.height, if grid.strips { "" } else { " -" }, title.map_or(String::new(), |t| format!(" {t}")));
        let mut fields = json!({
            "margin": margin, "margin_y": margin, "strip": strip, "strips": grid.strips, "columns": grid.columns, "rows": grid.rows,
            "column_labels": "Numbers", "row_labels": "Letters",
        });
        if let Some(title) = title {
            fields["title_height"] = title.into();
        }
        let fields = fields.as_object().map(|f| f.clone().into_iter().collect()).unwrap_or_default();
        self.out.frames.entry(name.clone()).or_insert_with(|| Frame { name: name.clone(), width, height, fields, ..Default::default() });
        out.frame = name;
        out.form = if title.is_some() { template.into() } else { String::new() };
    }

    /// The height of the title block of a template; the first folio that uses it says how wide it is.
    fn form(&mut self, name: &str, width: f64) -> Option<f64> {
        if name.is_empty() {
            return None;
        }
        if let Some(height) = self.forms.get(name) {
            return *height;
        }
        let template = below(self.file.root, &["titleblocktemplates", "titleblocktemplate"]).into_iter().find(|t| t.text("name") == name);
        let form = template.and_then(|t| title_block::read(t, width));
        if form.is_none() {
            self.find(LossKind::Missing, "title block template that is not in the project: the usual title block", name.into());
        }
        let height = form.map(|f| {
            for _ in 0..f.lost {
                self.find(LossKind::Missing, "logo of a title block that cannot be drawn", name.into());
            }
            self.title_blocks.push(json!({ "name": f.name, "items": f.items }));
            f.height
        });
        self.forms.insert(name.into(), height);
        height
    }

    /// A folio that holds tables only is a report of the program, which writes it itself.
    fn tables(&mut self, page: usize, out: &mut Page) {
        let file = self.file;
        let folio = &file.folios[page];
        let tables = below(folio.node, &["tables", "graphics_table"]);
        if tables.is_empty() {
            return;
        }
        let place = self.folio_names[page].clone();
        if !folio.elements.is_empty() || !folio.conductors.is_empty() {
            self.find(LossKind::Missing, "table on a folio with elements", place);
            return;
        }
        let all: Vec<&Node> = file.folios.iter().flat_map(|f| below(f.node, &["tables", "graphics_table"])).collect();
        let before = |t: &Node| t.child("previous_table").map_or("", |p| p.text("uuid")).to_owned();
        let first = |t: &Node| {
            let (mut head, mut previous) = (t.text("uuid").to_owned(), before(t));
            for _ in 0..all.len() {
                let Some(t) = all.iter().find(|a| !previous.is_empty() && a.text("uuid") == previous) else { break };
                head = previous;
                previous = before(t);
            }
            head
        };
        let head = first(tables[0]);
        let Some(table) = all.iter().find(|t| t.text("uuid") == head) else { return };
        let model = below(table, &["model", "project_data_base_model"]);
        let content = |name: &str| model.first().map_or("", |m| m.content(name).trim());
        let words = |text: &str| text.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == "label");
        let kind = match content("identifier") {
            "summary" => "table_of_contents",
            "nomenclature" if words(content("query")) => "device_list",
            "nomenclature" => "bill_of_materials",
            _ => {
                self.find(LossKind::Missing, "table of an unknown kind", place);
                return;
            }
        };
        if tables.iter().any(|t| first(t) != head) {
            self.find(LossKind::Missing, "several tables on a folio: the first kept", place.clone());
        }
        let block = match self.tables.get(&head) {
            Some(block) => block.clone(),
            None => {
                let base = if table.text("name").trim().is_empty() { kind } else { table.text("name").trim() };
                let mut name = base.to_owned();
                let mut n = 2;
                while self.out.report_blocks.iter().any(|b| b["name"] == name.as_str()) {
                    name = format!("{base} ({n})");
                    n += 1;
                }
                self.out.report_blocks.push(json!({ "name": name, "kind": kind, "function": out.function, "location": out.location, "per_group": false, "auto": true }));
                self.tables.insert(head, name.clone());
                name
            }
        };
        self.find(LossKind::Different, "table as a report of the program, with its columns", place);
        out.kind = json!({ "Report": kind });
        out.report = block;
    }

    /// An element with the definition of its orientation and its texts.
    fn element(&mut self, i: usize, by: f64) -> Placement {
        let file = self.file;
        let e = &file.elements[i];
        let scale = Scale { by, turns: e.turn };
        let function = self.function(i);
        let names = self.point_names(i);
        let mut q = Placement { id: e.key.clone(), at: on_sheet(by, e.at.0, e.at.1), label: self.labels[i].clone(), terminal_pin_names: names.iter().any(|n| !n.is_empty()), pin_names: names, ..Default::default() };
        if !matches!(function, Function::Graphic | Function::Junction | Function::Interruption) {
            q.tag.clone_from(&self.tags[i]);
        }
        let device = !matches!(function, Function::Graphic | Function::Junction | Function::Interruption | Function::Terminal | Function::Plc);
        if device || function == Function::Plc {
            q.function_text = [e.info("function"), e.info("plc_comment")].into_iter().find(|t| !t.is_empty()).unwrap_or("").into();
        }
        if function == Function::Plc {
            self.channel(i, &mut q);
        }
        if !e.shows.is_empty() {
            self.shown(i, &mut q);
        }
        let mut d = self.drawing(i, scale);
        d.function = function;
        d.show_tag = Some(device || function == Function::Plc);
        if function == Function::Plc {
            d.plc_channels = vec![self.channel_kind(i)];
        }
        d.graphics.extend(self.texts(i, scale, &q));
        q.definition = self.definition(d);
        q
    }

    /// The graphics and connection points of an element without its own texts.
    pub(crate) fn drawing(&mut self, i: usize, scale: Scale) -> Definition {
        let e = &self.file.elements[i];
        let Some(from) = &e.definition else {
            let pins: Vec<Pin> = e.terminals.iter().map(|t| Pin { name: t.text("name").into(), at: scale.at(t.number("x"), t.number("y")), port: None }).collect();
            let range = |get: fn(&Pin) -> f64| pins.iter().map(get).fold(None, |r: Option<(f64, f64)>, v| Some(r.map_or((v, v), |(a, b)| (a.min(v), b.max(v))))).unwrap_or_default();
            let ((x0, x1), (y0, y1)) = (range(|p| p.at.0), range(|p| p.at.1));
            let points = vec![(x0 - 2.0, y0 - 2.0), (x1 + 2.0, y0 - 2.0), (x1 + 2.0, y1 + 2.0), (x0 - 2.0, y1 + 2.0)];
            let frame = Graphic::Path { points, closed: true, filled: false, dashed: true, width: 0.25, color: Some([200, 0, 0]) };
            let name = e.kind.clone();
            self.at(LossKind::Missing, "element whose definition is not in the project: a frame drawn", i);
            return Definition { name, graphics: vec![frame], pins, replacement: true, ..Default::default() };
        };
        let pins = from.terminals.iter().map(|t| Pin { name: t.name.clone(), at: scale.at(t.at.0, t.at.1), port: None }).collect();
        let mut graphics: Vec<Graphic> = from.drawing.iter().filter_map(|n| graphic(n, scale)).collect();
        if from.link == Link::Report {
            // The name of the net and where the partner is stand where the element shows that.
            let place = from.drawing.iter().find(|n| n.name == "dynamic_text");
            let (x, y) = place.map_or_else(|| from.terminals.first().map_or((0.0, 0.0), |t| (t.at.0 + 2.0 / scale.by, t.at.1)), |n| n.at());
            let turns = place.map_or(0.0, |n| n.number("rotation")) + 90.0 * scale.turns as f64;
            let angle = if (turns / 90.0).round().rem_euclid(2.0) == 1.0 { 90.0 } else { 0.0 };
            graphics.push(Graphic::Field { kind: FieldKind::Label, at: baseline(scale.at(x, y), 2.0, angle), size: 2.0, angle, anchor: Some(Anchor::Left) });
        }
        let letter: String = split_tag(from.infos.get("label").map_or("", |l| l)).2.trim_start_matches('-').chars().take_while(char::is_ascii_alphabetic).collect();
        let source = [("definition", &from.path), ("definition_uuid", &from.uuid)].into_iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.to_owned(), Value::from(v.as_str()))).collect();
        if from.fluid {
            let text = "data for the fluid simulation of an element";
            self.at(LossKind::Missing, text, i);
        }
        Definition { name: from.name.clone(), graphics, pins, bridges: inner_joints(e), letter, source, ..Default::default() }
    }

    /// The texts of an element that the program does not show itself.
    pub(crate) fn texts(&mut self, i: usize, scale: Scale, q: &Placement) -> Vec<Graphic> {
        let file = self.file;
        let e = &file.elements[i];
        let named = matches!(e.link(), Link::Terminal | Link::Report);
        let mut out = Vec::new();
        let mut numbers = Vec::new();
        for t in &e.texts {
            let stored = plain(&t.text).trim().to_owned();
            let shown = match t.from.as_str() {
                "ElementInfo" => {
                    if t.info == "label" && (named || !q.tag.is_empty()) {
                        continue;
                    }
                    let partner = || e.links.iter().filter_map(|l| file.linked(&l.0)).map(|o| file.elements[o].info(&t.info)).find(|v| !v.is_empty());
                    let own = e.info(&t.info).to_owned();
                    let shown = if !own.is_empty() || e.links.is_empty() { own } else if stored.is_empty() { partner().unwrap_or("").to_owned() } else { stored };
                    if matches!(t.info.as_str(), "function" | "plc_comment") && shown == q.function_text {
                        continue;
                    }
                    shown
                }
                "CompositeText" => composite(if t.composite.is_empty() { &t.text } else { &t.composite }, |name| e.info(name)),
                _ => stored,
            };
            if shown.is_empty() || (named && shown == q.label) {
                continue;
            }
            if t.from == "UserText" && shown.len() < 4 && shown.bytes().all(|b| b.is_ascii_digit()) {
                numbers.push(shown.clone());
            }
            out.push(text(t, &shown, scale));
        }
        if q.pin_names.iter().any(|n| !n.is_empty()) && numbers.iter().any(|n| !q.pin_names.contains(n)) {
            self.at(LossKind::Different, "element that shows other numbers than its connection points have: both kept", i);
        }
        out
    }

    /// A contact drawn once more only shows the other one. With wires of its own it has to be a contact.
    fn shown(&mut self, i: usize, q: &mut Placement) {
        let file = self.file;
        let text = match file.linked(&file.elements[i].shows) {
            _ if self.wired.contains(&i) => "contact drawn once more with wires at it: a contact of its own",
            None => "contact drawn once more whose original is not in the project: a contact of its own",
            Some(of) if !file.elements[of].shows.is_empty() || self.tags[of].is_empty() || self.tags[of] != self.tags[i] => "contact drawn once more whose original is of another device or shows one itself: a contact of its own",
            Some(of) => {
                q.shows.clone_from(&file.elements[of].key);
                return;
            }
        };
        self.at(LossKind::Different, text, i);
    }
}

/// `%{label} %{function}` with the information of an element.
fn composite<'a>(text: &str, info: impl Fn(&str) -> &'a str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("%{") {
        out.push_str(before);
        let Some((name, after)) = after.split_once('}') else { break };
        out.push_str(info(name));
        rest = after;
    }
    (out + rest).trim().to_owned()
}

fn shape(node: &Node, scale: f64) -> Option<Shape> {
    let of = |child: &str, name: &str| node.child(child).map_or("", |c| c.text(name)).to_owned();
    let kind = match node.text("type") {
        "Line" => "Line",
        "Rectangle" => "Rect",
        "Ellipse" => "Ellipse",
        "Polygon" if node.text("closed") == "1" => "Polygon",
        "Polygon" => "Polyline",
        _ => return None,
    };
    let points: Vec<Point> = if kind.starts_with("Poly") {
        below(node, &["points", "point"]).into_iter().map(|p| on_sheet(scale, p.number("x"), p.number("y"))).collect()
    } else {
        vec![on_sheet(scale, node.number("x1"), node.number("y1")), on_sheet(scale, node.number("x2"), node.number("y2"))]
    };
    let ink = color(&of("pen", "color")).filter(|c| *c != [0, 0, 0]);
    Some(Shape {
        kind: kind.into(),
        points,
        filled: !matches!(of("brush", "style").as_str(), "" | "NoBrush"),
        dashed: !matches!(of("pen", "style").as_str(), "" | "SolidLine"),
        width: r2((number(&of("pen", "widthF")).unwrap_or(1.0) * scale * 0.5).max(0.1)),
        color: ink,
        ..Default::default()
    })
}

/// A picture is scaled around its middle, a pixel is a unit.
fn image(node: &Node, scale: f64) -> Option<Image> {
    let data: String = node.text.split_whitespace().collect();
    let (width, height) = pixels(&decode(&data)?).map(|(w, h)| (f64::from(w), f64::from(h)))?;
    let size = Some(node.number_or("size", 1.0)).filter(|s| *s > 0.0).unwrap_or(1.0);
    let (x, y) = node.at();
    let corner = (x + width / 2.0 * (1.0 - size), y + height / 2.0 * (1.0 - size));
    let name = if data.starts_with("iVBOR") { "image.png" } else { "image.jpg" };
    Some(Image { a: on_sheet(scale, corner.0, corner.1), b: on_sheet(scale, corner.0 + width * size, corner.1 + height * size), name: name.into(), data })
}

#[cfg(test)]
mod tests;
