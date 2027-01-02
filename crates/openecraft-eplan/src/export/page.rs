//! The sheets: symbols with their connection points, frames and what is only drawn.

use super::{device, key, terminal, Broken, Export, Key, FUNCTION, INTERRUPTION, NEAR};
use crate::import::r2;
use crate::import::symbols::{to_baseline, CAPITALS};
use openecraft_import::union::Union;
use crate::manifest;
use crate::svg::{self, Drawing, Group, Line, Point, Sheet, Text};
use base64::Engine;
use openecraft_core::symbols::{Anchor, ContactKind, PlcPoint};
use openecraft_import::model::{self, Definition, Frame, Function, Graphic, Image, LossKind, Page, Pin, Placement, Shape};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Where an interruption is, for the cross references of others.
const PLACE: i64 = 19007;
/// How far beside an interruption its wire may end.
const BESIDE: f64 = 0.3;
/// Categories: shield; connection point of a device.
const SHIELD: u32 = 401;
const DEVICE_POINT: u32 = 1302;

/// A connection point of a symbol: the end of a wire on the graphic of a group.
#[derive(Clone, Copy)]
pub(super) struct Contact {
    pub at: Point,
    pub group: usize,
}

/// A sheet while its symbols get their connection points.
pub(super) struct Draft<'s> {
    pub svg: &'s Sheet,
    /// What the wires join.
    pub nets: Union<Key>,
    /// The groups that are symbols, by their index, and those inside each, itself among them.
    pub heads: Vec<usize>,
    pub parts: HashMap<usize, Vec<usize>>,
    pub points: BTreeMap<usize, Vec<Contact>>,
    /// Names of the connection points by symbol and index.
    pub names: BTreeMap<(usize, usize), String>,
}

/// `p` is on the line from `a` to `b`, but at none of its ends.
pub(super) fn on(p: Point, a: Point, b: Point) -> bool {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let square = dx * dx + dy * dy;
    if square < NEAR * NEAR {
        return false;
    }
    let t = ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / square;
    t > 1e-6 && t < 1.0 - 1e-6 && (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy) <= NEAR
}

pub(super) fn ends(l: &Line) -> [Point; 2] {
    [l.points[0], l.points[l.points.len() - 1]]
}

fn touches(d: &Drawing, p: Point) -> bool {
    let at = |q: &Point| (q[0] - p[0]).abs() <= NEAR && (q[1] - p[1]).abs() <= NEAR;
    d.lines.iter().any(|l| l.points.iter().any(at) || l.points.windows(2).any(|s| on(p, s[0], s[1]))) || d.circles.iter().any(|c| ((p[0] - c.centre[0]).hypot(p[1] - c.centre[1]) - c.radius).abs() <= NEAR)
}

/// The box around points, larger by `more`.
fn around(points: impl Iterator<Item = Point>, more: f64) -> Option<[Point; 2]> {
    points.fold(None, |b: Option<[Point; 2]>, p| {
        let [low, high] = b.unwrap_or([p, p]);
        Some([[low[0].min(p[0]), low[1].min(p[1])], [high[0].max(p[0]), high[1].max(p[1])]])
    }).map(|[low, high]| [low.map(|v| v - more), high.map(|v| v + more)])
}

fn inside([low, high]: [Point; 2], p: Point) -> bool {
    (0..2).all(|i| low[i] <= p[i] && p[i] <= high[i])
}

impl Draft<'_> {
    pub fn net(&mut self, p: Point) -> usize {
        self.nets.root(key(p))
    }

    /// A group and those it stands in.
    pub fn chain(&self, group: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(Some(group), |&g| self.svg.groups[g].parent)
    }
}

/// The middle of the height of a text.
pub(super) fn middle(t: &Text) -> Point {
    let up = t.height * match t.v_anchor {
        "Top" => -0.5,
        "Middle" => 0.0,
        _ => 0.45,
    };
    let (sin, cos) = t.angle.to_radians().sin_cos();
    [t.at[0] - sin * up, t.at[1] + cos * up]
}

/// Where the baseline of a text begins.
fn baseline(t: &Text) -> Point {
    let up = t.height * to_baseline(t.v_anchor);
    let (sin, cos) = t.angle.to_radians().sin_cos();
    [t.at[0] - sin * up, t.at[1] + cos * up]
}

fn anchor(t: &Text) -> Option<Anchor> {
    Some(match t.h_anchor {
        "Center" => Anchor::Center,
        "Right" => Anchor::Right,
        _ => Anchor::Left,
    })
}

fn colour(c: Option<[u8; 3]>) -> Option<[u8; 3]> {
    c.filter(|c| *c != [0, 0, 0])
}

/// The points of a line, those of a closed one without its first point again; `None` for less than two.
fn points(l: &Line, place: impl Fn(Point) -> model::Point) -> Option<Vec<model::Point>> {
    let end = if l.closed && l.points.len() > 2 && l.points.first() == l.points.last() { l.points.len() - 1 } else { l.points.len() };
    Some(l.points[..end].iter().map(|&p| place(p)).collect::<Vec<_>>()).filter(|p| p.len() > 1)
}

fn shape(l: &Line, height: f64) -> Option<Shape> {
    let points = points(l, |p| on_sheet(p, height))?;
    let kind = match points.len() {
        _ if l.closed && points.len() > 2 => "Polygon",
        2 => "Line",
        _ => "Polyline",
    };
    Some(Shape { kind: kind.into(), points, filled: l.closed && l.style.filled, dashed: l.style.dash.is_some(), width: l.style.width, color: colour(l.style.colour), ..Default::default() })
}

/// A place on the page as one on the sheet, y down.
pub(super) fn on_sheet(p: Point, height: f64) -> model::Point {
    (r2(p[0]), r2(height - p[1]))
}

/// The symbol a group belongs to: the outermost function or interruption around it.
fn outermost(sheet: &Sheet, group: usize) -> usize {
    let mut g = group;
    while let Some(p) = sheet.groups[g].parent.filter(|&p| matches!(sheet.groups[p].id.0, FUNCTION | INTERRUPTION)) {
        g = p;
    }
    g
}

/// The cross reference an interruption shows: the text behind one that is `/`, else the last one if it is a page and a
/// column.
fn cross_reference(texts: &[Text], label: &str) -> String {
    let text = |t: &Text| t.text.trim().to_string();
    if let Some(shown) = texts.windows(2).find(|t| t[0].text.trim() == "/").map(|t| text(&t[1])).filter(|t| !t.is_empty()) {
        return shown;
    }
    let last = texts.last().map(text).unwrap_or_default();
    let word = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '_');
    let is_place = last.split_once('.').is_some_and(|(page, column)| word(page) && !column.is_empty() && column.bytes().all(|b| b.is_ascii_digit()));
    if is_place && !label.contains(&last) { last } else { String::new() }
}

/// What a connection point of a controller is, by the number of its definition; `None`: the source says "general".
fn plc_point(number: u32) -> Option<PlcPoint> {
    match number {
        2 | 6 => Some(PlcPoint::DigitalInput),
        3 => Some(PlcPoint::DigitalOutput),
        4 => Some(PlcPoint::AnalogInput),
        5 => Some(PlcPoint::AnalogOutput),
        _ => None,
    }
}

fn role(f: Option<&manifest::Function>) -> (Function, Option<PlcPoint>) {
    let Some(f) = f else { return (Function::Auxiliary, None) };
    let role = match f.definition {
        _ if terminal(f).is_some() => Function::Terminal,
        // 300/2 and up are supply, bus and inner points of a card.
        [300, 1, n] => return (Function::Plc, plc_point(n)),
        _ if f.main => Function::Main,
        [201, ..] => Function::Contact(ContactKind::No),
        [202, ..] => Function::Contact(ContactKind::Nc),
        [203 | 204, ..] => Function::Contact(ContactKind::Changeover),
        _ => Function::Auxiliary,
    };
    (role, None)
}

/// The parts of a function with their pieces: a number at several places is as many pieces. Those of a terminal stay as
/// they are, the first one is the terminal itself.
fn parts(f: &manifest::Function) -> Vec<(String, Value)> {
    let mut out: Vec<(String, u32)> = Vec::new();
    for p in f.parts.iter().filter(|p| !p.number.is_empty()) {
        match out.iter_mut().find(|o| o.0 == p.number && terminal(f).is_none()) {
            Some(o) => o.1 += 1,
            None => out.push((p.number.clone(), 1)),
        }
    }
    out.into_iter().map(|(number, n)| (number, n.into())).collect()
}

struct New<'s> {
    name: String,
    groups: Vec<&'s Group>,
    pins: Vec<Point>,
    origin: Point,
    function: Function,
    bridges: Vec<(usize, usize)>,
    plc_point: Option<PlcPoint>,
}

impl<'a> Export<'a> {
    pub(super) fn pages(&mut self) {
        let m = self.m;
        for p in &m.pages {
            let name = if p.full_name.is_empty() { &p.name } else { &p.full_name };
            let Some(path) = p.drawing.as_deref().filter(|d| self.files.get(d).is_some()) else {
                self.report.find(LossKind::Missing, "sheet without a drawing", name);
                continue;
            };
            let svg = match svg::read(self.files.get(path).unwrap_or_default()) {
                Ok(svg) => svg,
                Err(e) => {
                    self.report.find(LossKind::Missing, "sheet whose drawing is not readable", format!("{name}: {e}"));
                    continue;
                }
            };
            self.report.find_some(LossKind::Missing, "element of a drawing that is not readable", svg.unreadable, name);
            let title = p.title.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
            let mut sheet = Page { name: p.number.clone(), title, kind: json!("Schematic"), function: p.function.clone(), location: p.location.clone(), document: p.document.clone(), ..Default::default() };
            let first = sheet.full_name();
            while self.out.pages.iter().any(|o| o.full_name() == sheet.full_name()) {
                sheet.name.push('\'');
            }
            if sheet.full_name() != first {
                self.report.find(LossKind::Different, "sheet with the name of another one, renamed", format!("{first} -> {}", sheet.full_name()));
            }
            self.out.pages.push(sheet);
            self.frame(&svg, path);
            self.content(&svg, path);
        }
    }

    /// The sheet that is being read.
    fn sheet(&mut self) -> &mut Page {
        self.out.pages.last_mut().expect("a sheet")
    }

    fn draw(&mut self, d: &Drawing, height: f64, path: &str) {
        self.draw_lines(d.lines.iter(), height);
        let circles = d.circles.iter().map(|c| {
            let edge = [c.centre[0] + c.radius, c.centre[1]];
            Shape { kind: "Circle".into(), points: vec![on_sheet(c.centre, height), on_sheet(edge, height)], filled: c.style.filled, dashed: c.style.dash.is_some(), width: c.style.width, color: colour(c.style.colour), ..Default::default() }
        });
        self.sheet().shapes.extend(circles);
        self.draw_texts(&d.texts, height);
        for p in &d.pictures {
            self.picture(p, height, path);
        }
    }

    fn draw_lines<'l>(&mut self, lines: impl Iterator<Item = &'l Line>, height: f64) {
        self.sheet().shapes.extend(lines.filter_map(|l| shape(l, height)));
    }

    fn draw_texts(&mut self, texts: &[Text], height: f64) {
        let texts = texts.iter().filter(|t| !t.text.trim().is_empty()).map(|t| model::Text {
            at: on_sheet(baseline(t), height),
            text: t.text.clone(),
            size: r2(t.height * CAPITALS),
            angle: t.angle,
            anchor: anchor(t),
            vertical: t.v_anchor.into(),
            color: colour(t.colour),
            bold: t.bold,
            italic: t.italic,
            underline: t.underlined,
            ..Default::default()
        });
        self.sheet().texts.extend(texts);
    }

    /// A picture in the drawing itself or a file beside it.
    fn picture(&mut self, p: &svg::Picture, height: f64, path: &str) {
        let place = self.sheet().full_name();
        if p.turned {
            self.report.find(LossKind::Missing, "picture that is turned", place);
            return;
        }
        let image = if let Some((kind, data)) = p.link.strip_prefix("data:image/").and_then(|l| l.split_once(";base64,")) {
            Some((format!("picture.{}", kind.to_lowercase().replace("jpeg", "jpg")), data.split_whitespace().collect::<String>()))
        } else {
            let mut folders: Vec<&str> = path.split('/').collect();
            folders.pop();
            let link = p.link.replace('\\', "/");
            for part in link.split('/') {
                match part {
                    ".." => drop(folders.pop()),
                    "." | "" => {}
                    part => folders.push(part),
                }
            }
            self.files.get(&folders.join("/")).map(|data| (folders.last().copied().unwrap_or_default().to_string(), base64::engine::general_purpose::STANDARD.encode(data)))
        };
        let Some((name, data)) = image.filter(|i| !i.1.is_empty()) else {
            self.report.find(LossKind::Missing, "picture that is not in the archive", place);
            return;
        };
        let (a, b) = (on_sheet([p.min[0], p.max[1]], height), on_sheet([p.max[0], p.min[1]], height));
        self.sheet().images.push(Image { a, b, name, data });
    }

    /// The lines and pictures of the frame are one of the project; its texts have the values of this sheet and stay on it.
    fn frame(&mut self, svg: &Sheet, path: &str) {
        let height = svg.height;
        self.draw(&svg.frame, height, path);
        let sheet = self.sheet();
        if sheet.shapes.is_empty() {
            return;
        }
        let (shapes, images) = (std::mem::take(&mut sheet.shapes), std::mem::take(&mut sheet.images));
        let made_of = json!([shapes, images, svg.width, height]).to_string();
        let next = format!("EPLAN {}", self.frames.len() + 1);
        let name = self.frames.entry(made_of).or_insert(next).clone();
        self.sheet().frame = name.clone();
        // The export does not name the columns: those a frame has by default.
        let fields = [("margin", json!(10.0)), ("strip", json!(5.0)), ("columns", json!(10)), ("rows", json!(6)), ("column_labels", json!("Numbers")), ("row_labels", json!("Letters")), ("strips", json!(true))];
        self.out.frames.entry(name.clone()).or_insert_with(|| Frame { name, width: svg.width, height, shapes, images, fields: fields.map(|(k, v)| (k.to_string(), v)).into(), ..Default::default() });
    }

    /// The symbol made of these graphics around its origin.
    fn define(&mut self, new: New) -> String {
        let (ox, oy) = on_sheet(new.origin, 0.0);
        let place = |p: Point| {
            let (x, y) = on_sheet(p, 0.0);
            (r2(x - ox), r2(y - oy))
        };
        let mut graphics = Vec::new();
        for d in new.groups.iter().map(|g| &g.drawing) {
            graphics.extend(d.lines.iter().filter_map(|l| Some(Graphic::Path { points: points(l, place)?, closed: l.closed, filled: l.closed && l.style.filled, dashed: l.style.dash.is_some(), width: l.style.width, color: colour(l.style.colour) })));
            graphics.extend(d.circles.iter().map(|c| Graphic::Circle { center: place(c.centre), radius: r2(c.radius), filled: c.style.filled, color: colour(c.style.colour) }));
            graphics.extend(d.texts.iter().filter(|t| !t.text.trim().is_empty()).map(|t| Graphic::Text { at: place(baseline(t)), text: t.text.clone(), size: r2(t.height * CAPITALS), angle: t.angle, anchor: anchor(t), color: colour(t.colour) }));
        }
        let pins: Vec<Pin> = new.pins.iter().enumerate().map(|(i, &p)| Pin { name: (i + 1).to_string(), at: place(p), port: None }).collect();
        let made_of = json!([graphics, pins, new.function, new.bridges, new.plc_point]).to_string();
        let next = format!("eplan_{}", self.definitions.len() + 1);
        let key = self.definitions.entry(made_of).or_insert(next).clone();
        self.out.definitions.entry(key.clone()).or_insert_with(|| Definition {
            key: key.clone(),
            name: new.name,
            function: new.function,
            graphics,
            pins,
            bridges: new.bridges,
            // Tag and names are texts of the graphic already.
            show_tag: Some(false),
            shows_label: true,
            plc_point: new.plc_point,
            ..Default::default()
        });
        key
    }

    fn content(&mut self, svg: &Sheet, path: &str) {
        let (page, height) = (self.out.pages.len() - 1, svg.height);
        let (wires, closed): (Vec<&Line>, Vec<&Line>) = svg.free.lines.iter().filter(|l| !l.points.is_empty()).partition(|l| !l.closed);
        let mut draft = draft(svg, &wires);
        for (i, g) in svg.groups.iter().enumerate() {
            if !draft.parts.contains_key(&outermost(svg, i)) {
                self.draw(&g.drawing, height, path);
            }
        }
        self.connection_points(&mut draft, &wires);
        // Of a net with one point only the lines are a drawing.
        let mut count: HashMap<usize, usize> = HashMap::new();
        for p in draft.points.values().flatten() {
            *count.entry(draft.nets.root(key(p.at))).or_default() += 1;
        }
        let mut wired: HashSet<usize> = count.into_iter().filter(|c| c.1 > 1).map(|c| c.0).collect();
        for list in draft.points.values_mut() {
            list.retain(|p| wired.contains(&draft.nets.root(key(p.at))));
        }
        self.name_points(&mut draft);
        self.order_terminals(&mut draft);

        let mut placed = Vec::new();
        for h in draft.heads.clone() {
            self.place(&mut draft, h, height, &mut placed);
        }
        let mixed = self.mixed_nets(&mut draft, &placed);
        let mut nets: BTreeMap<usize, Vec<&model::Node>> = BTreeMap::new();
        for p in &placed {
            nets.entry(draft.net(p.at)).or_default().push(&p.node);
        }
        for (_, nodes) in nets.iter().filter(|(net, _)| !mixed.contains(net)) {
            nodes[1..].iter().for_each(|n| self.joined.join(nodes[0], *n));
        }
        wired.retain(|net| !mixed.contains(net));
        let (wires, loose): (Vec<&Line>, Vec<&Line>) = wires.into_iter().partition(|l| wired.contains(&draft.nets.root(key(l.points[0]))));
        self.draw_lines(closed.into_iter().chain(loose), height);
        self.draw(&Drawing { lines: Vec::new(), circles: svg.free.circles.clone(), texts: svg.free.texts.clone(), pictures: svg.free.pictures.clone() }, height, path);
        placed.retain(|p| !mixed.contains(&draft.nets.root(key(p.at))));
        self.wires(page, height, &wires, &placed, &mut draft.nets);
    }

    /// The ends of the wires on the graphics of the symbols: first on those of groups with names of connection points,
    /// then on the innermost.
    fn connection_points(&self, draft: &mut Draft, wires: &[&Line]) {
        let mut taken = HashSet::new();
        let ends: Vec<Point> = wires.iter().flat_map(|l| ends(l)).collect();
        let svg = draft.svg;
        for &h in draft.heads.iter().filter(|&&h| svg.groups[h].id.0 == FUNCTION) {
            let mut groups = draft.parts[&h].clone();
            let named = |g: &usize| self.function(svg.groups[*g].id).is_some_and(|f| !f.points.is_empty() || !f.terminal.is_empty());
            groups.sort_by_cached_key(|g| (!named(g), usize::MAX - draft.chain(*g).count()));
            let Some(near) = around(groups.iter().flat_map(|&g| svg.groups[g].points()), NEAR) else { continue };
            for &at in ends.iter().filter(|&&p| inside(near, p)) {
                if let Some(&group) = groups.iter().find(|&&g| !taken.contains(&key(at)) && touches(&svg.groups[g].drawing, at)) {
                    draft.points.entry(h).or_default().push(Contact { at, group });
                    taken.insert(key(at));
                }
            }
        }
        for &h in draft.heads.iter().filter(|&&h| svg.groups[h].id.0 == INTERRUPTION) {
            let Some(near) = around(svg.groups[h].points(), BESIDE) else { continue };
            if let Some(&at) = ends.iter().find(|&&p| !taken.contains(&key(p)) && inside(near, p)) {
                draft.points.entry(h).or_default().push(Contact { at, group: h });
                taken.insert(key(at));
            }
        }
    }

    fn place(&mut self, draft: &mut Draft, h: usize, height: f64, placed: &mut Vec<Placed>) {
        let svg = draft.svg;
        let head = &svg.groups[h];
        let page = self.out.pages.len() - 1;
        let f = self.function(head.id);
        let mut points = draft.points.get(&h).cloned().unwrap_or_default();
        if !points.is_empty() && f.is_some_and(|f| f.definition[0] == SHIELD && self.is_core(f)) {
            // The shield is a core of a connection and no end of one: it lies on the wire.
            points.clear();
        }
        let mut id = format!("{page}:{}_{}", head.id.0, head.id.1);
        if self.sheet().placements.iter().any(|q| q.id == id) {
            id += &format!(":{h}");
        }
        let groups: Vec<&Group> = draft.parts[&h].iter().map(|&g| &svg.groups[g]).collect();
        if head.id.0 == INTERRUPTION {
            let Some(point) = points.first() else {
                groups.iter().for_each(|g| self.draw(&g.drawing, height, ""));
                return;
            };
            let definition = self.define(New { name: "Interruption".into(), groups, pins: vec![point.at], origin: point.at, function: Function::Interruption, bridges: Vec::new(), plc_point: None });
            let label = f.map(|f| f.tag.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| head.title.clone());
            let node = (id.clone(), 0);
            if !label.is_empty() {
                self.labels.entry(label.clone()).or_default().push(node.clone());
            }
            if let Some(f) = f {
                let shows = cross_reference(&head.drawing.texts, &label);
                self.broken.push(Broken { page, at: key(point.at), label: label.clone(), place: f.properties.trimmed(PLACE), shows });
            }
            self.sheet().placements.push(Placement { id, definition, at: on_sheet(point.at, height), label, ..Default::default() });
            placed.push(Placed { node, name: None, at: point.at });
            return;
        }
        let parts = f.map(parts).unwrap_or_default();
        if points.is_empty() && parts.is_empty() {
            groups.iter().for_each(|g| self.draw(&g.drawing, height, ""));
            return;
        }
        let origin = points.first().map(|p| p.at).or_else(|| around(groups.iter().flat_map(|g| g.points()), 0.0).map(|b| b[0])).unwrap_or_default();
        let (function, plc_point) = role(f);
        let is_terminal = function == Function::Terminal;
        // A connection point of a device drawn with both sides is one point.
        let through = !is_terminal && points.len() == 2 && f.is_some_and(|f| f.definition[..2] == [DEVICE_POINT, 2]);
        if through {
            if let Some(name) = (0..2).find_map(|i| draft.names.get(&(h, i)).cloned()) {
                (0..2).for_each(|i| drop(draft.names.insert((h, i), name.clone())));
            }
        }
        let bridges: Vec<_> = if is_terminal || through { (1..points.len()).map(|i| (0, i)).collect() } else { Vec::new() };
        for &(a, b) in &bridges {
            self.joined.join(&(id.clone(), a), &(id.clone(), b));
            self.bridges.entry(page).or_default().push((key(points[a].at), key(points[b].at)));
        }
        let name = f.map(|f| f.definition_name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| head.title.clone());
        let definition = self.define(New { name, groups, pins: points.iter().map(|p| p.at).collect(), origin, function, bridges, plc_point });
        let mut q = Placement { id: id.clone(), definition, at: on_sheet(origin, height), parts, ..Default::default() };
        if let Some(f) = f {
            q.function = format!("F{}", f.row);
            q.main = Some(f.main);
        }
        let mut names: Vec<Option<super::Named>> = vec![None; points.len()];
        if let Some((strip, number)) = f.and_then(terminal) {
            names.fill(Some((strip.clone(), number.clone())));
            (q.tag, q.label) = (strip, number);
        } else {
            q.tag = f.map(device).filter(|t| !t.is_empty()).unwrap_or(&head.title).to_string();
            for (i, name) in names.iter_mut().enumerate() {
                let own = draft.names.get(&(h, i)).filter(|n| !n.is_empty());
                *name = own.map(|n| (q.tag.clone(), n.clone()));
                q.pin_names.push(own.cloned().unwrap_or_else(|| format!("?{}", i + 1)));
            }
            q.function_text = f.map(|f| f.text.clone()).unwrap_or_default();
        }
        self.sheet().placements.push(q);
        for (i, (point, name)) in points.iter().zip(names).enumerate() {
            let node = (id.clone(), i);
            self.point_at.insert(node.clone(), (page, key(point.at)));
            if let Some(name) = &name {
                self.places.entry(name.clone()).or_default().push(node.clone());
            }
            placed.push(Placed { node, name, at: point.at });
        }
    }

    /// Whether a shield is no end of a connection, but a core of one in its cable.
    fn is_core(&self, f: &manifest::Function) -> bool {
        let tag = device(f);
        let is_core = |n: &String| self.m.connections.iter().any(|c| c.cable == tag && c.core == *n);
        !f.points.is_empty() && f.points.iter().all(|n| !self.listed.get(tag).is_some_and(|l| l.contains(n)) && is_core(n))
    }

    /// Drawn nets with points of several nets of the source, such as the cores of a cable drawn as one line: what is
    /// joined says the list of connections, the lines are a drawing.
    fn mixed_nets(&mut self, draft: &mut Draft, placed: &[Placed]) -> HashSet<usize> {
        let mut nets: BTreeMap<usize, (BTreeSet<usize>, BTreeSet<String>)> = BTreeMap::new();
        for p in placed {
            let Some(name) = &p.name else { continue };
            let of = nets.entry(draft.net(p.at)).or_default();
            of.0.extend(self.net_of.get(name).copied());
            of.1.insert(format!("{}:{}", name.0, name.1));
        }
        nets.retain(|_, (sources, _)| sources.len() > 1);
        let sheet = self.out.pages.last().map(Page::full_name).unwrap_or_default();
        for (_, points) in nets.values() {
            self.report.find(LossKind::GraphicOnly, "wires of several nets drawn as one: their connections are those of the list", format!("{sheet}: {}", points.iter().cloned().collect::<Vec<_>>().join(", ")));
        }
        nets.into_keys().collect()
    }
}

/// A connection point that is on the sheet.
pub(super) struct Placed {
    pub node: model::Node,
    pub name: Option<super::Named>,
    pub at: Point,
}

fn draft<'s>(svg: &'s Sheet, wires: &[&Line]) -> Draft<'s> {
    let mut nets = Union::default();
    for l in wires {
        nets.root(key(l.points[0]));
        l.points.windows(2).for_each(|s| nets.join(key(s[0]), key(s[1])));
    }
    for p in wires.iter().flat_map(|l| ends(l)) {
        for s in wires.iter().flat_map(|l| l.points.windows(2)) {
            if on(p, s[0], s[1]) {
                nets.join(key(p), key(s[0]));
            }
        }
    }
    let heads: Vec<usize> = (0..svg.groups.len()).filter(|&i| matches!(svg.groups[i].id.0, FUNCTION | INTERRUPTION) && !svg.groups[i].in_frame && outermost(svg, i) == i).collect();
    let mut parts: HashMap<usize, Vec<usize>> = heads.iter().map(|&h| (h, Vec::new())).collect();
    for i in 0..svg.groups.len() {
        if let Some(of) = parts.get_mut(&outermost(svg, i)) {
            of.push(i);
        }
    }
    Draft { svg, nets, heads, parts, points: BTreeMap::new(), names: BTreeMap::new() }
}
