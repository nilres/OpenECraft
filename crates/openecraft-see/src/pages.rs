//! The pages as the shared model of the importers has them: symbols with their connection points, wires, frames and
//! the panel layout.

use crate::drawing::{self, Drawing, Kind, Object, Text};
use crate::graphics::{self, round2, round3, stand, Free, Place, HIDDEN, MIRROR, REFERENCE};
use crate::tables::{number, text, Tables};
use openecraft_core::symbols::{Anchor, ContactKind, FieldKind, PinKind};
use openecraft_import::jet::Row;
use openecraft_import::model::{Definition, Enclosure, Frame, Function, Graphic, Grid, LossKind, Mounted, Node, Page, Pin, Placement, Point, Source, Text as PageText, Wire};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use tests::{page_of, pin, row, symbol, tables, wire};

/// Kinds of drawings that are lists the program makes: 3000 to 3999. And the one of a mounting plate.
pub const LISTS: std::ops::Range<i64> = 3000..4000;
pub const LAYOUT: i64 = 1100;

/// Keys of the objects of a page: its frame, wires, cable, cable duct, groups, and what only repeats the tables.
const FRAME: u32 = 11_000;
const WIRES: [u32; 2] = [21_100, 21_101];
pub const CABLE: u32 = 19_500;
const DUCT: u32 = 19_102;
const GROUPS: [u32; 5] = [6, 20_000, 20_010, 20_020, 21_372_137];
const REPEATED: [u32; 2] = [40_000, 40_001];
/// Keys of texts: tag, description, number of a terminal, name of a connection point.
const TAG: u32 = 160_010;
pub const DESCRIPTION: u32 = 160_030;
const TERMINAL: u32 = 160_400;
const PIN: u32 = 175_000;
/// Numbers of texts of a page: its title and the name of its frame.
const TITLE: i64 = 120_100;
const FRAME_NAME: i64 = 30_020;
const SETTING_WIDTH: u32 = 20_002;
const SETTING_HEIGHT: u32 = 20_003;
const SETTING_SCALE: u32 = 20_005;
/// Connection points and ends of wires this close are one place.
pub const NEAR: f64 = 0.05;
/// Size of the line of a cross reference to its place.
const REFERENCE_LINE: f64 = 1.35;

/// What an object of this kind is in a schematic.
pub fn function(key: u32) -> Option<Function> {
    Some(match key {
        11_100 | 11_200 | 11_300 | 11_400 => Function::Coil,
        11_399 | 11_500 | 11_510 | 18_000 | 18_010 | 18_011 | 19_000 | 19_480..=19_483 | 19_485..=19_490 => Function::Main,
        11_600 | 11_610 | 11_620 | 11_630 | 11_900 => Function::Contact(ContactKind::No),
        11_700 | 11_710 | 11_720 | 11_730 | 11_905 => Function::Contact(ContactKind::Nc),
        11_800 | 11_810 | 11_820 | 11_910 => Function::Contact(ContactKind::Changeover),
        11_850 => Function::Auxiliary,
        12_000 => Function::Plc,
        13_000 | 13_001 | 14_001 => Function::Interruption,
        16_000 => Function::Terminal,
        16_500 => Function::Plug(PinKind::Pair),
        19_005 => Function::BlackBox,
        _ => return None,
    })
}

fn mounted(key: u32) -> Option<&'static str> {
    match key {
        19_100 => Some("MountingPlate"),
        19_101 => Some("Rail"),
        DUCT => Some("Duct"),
        _ => None,
    }
}

/// What a page has for its nets. Its wires are pieces of two points, in the order the source draws them.
#[derive(Default)]
pub struct Drawn {
    pub kind: i64,
    pub pins: Vec<(Node, Point)>,
    /// Boxes round the graphic of each placement.
    pub boxes: HashMap<String, [f64; 4]>,
}

/// An interruption: its placement, kind and the cross reference the source shows at it.
pub struct Reference {
    pub page: usize,
    pub id: String,
    pub text: String,
}

/// A core as the symbol of its cable draws it.
pub struct CableSymbol {
    pub component: i64,
    pub tag: String,
    /// Core and the numbers of its connection points.
    pub cores: BTreeMap<String, Vec<i64>>,
}

#[derive(Default)]
pub struct Pages {
    pub out: Source,
    pub drawn: Vec<Drawn>,
    /// The connection points drawn, by the number of their `Connection`, and where they are.
    pub nodes: BTreeMap<i64, Node>,
    pub places: HashMap<Node, (usize, Point)>,
    pub references: Vec<Reference>,
    pub cables: Vec<CableSymbol>,
    pub cores: HashMap<Node, (String, String)>,
    /// Values of a core (tag, core and value) whose two ends say different things.
    pub open_cores: HashSet<(String, String, &'static str)>,
    /// What to report, in the order it was found.
    pub report: Vec<(LossKind, &'static str, Vec<String>)>,
    /// Definitions by their content.
    keys: HashMap<String, String>,
    images: usize,
}

impl Pages {
    pub fn find(&mut self, kind: LossKind, text: &'static str, place: String) {
        match self.report.iter_mut().find(|r| r.0 == kind && r.1 == text) {
            Some(r) => r.2.push(place),
            None => self.report.push((kind, text, vec![place])),
        }
    }
}

struct Sheet<'a> {
    all: &'a mut Pages,
    tables: &'a Tables,
    page: Page,
    drawn: Drawn,
    drawing: &'a Drawing,
    index: usize,
    counter: i64,
    width: f64,
    place: Place,
    /// Where the contact image of each coil is drawn.
    mirrors: HashMap<i64, Point>,
    symbols: usize,
}

/// A connection point while its symbol is read.
struct PinObject<'o> {
    key: u32,
    object: &'o Object,
    at: [f64; 2],
    counter: i64,
}

/// The path of a file without its folder, which names the computer and often its user; any other text as it is.
fn without_folder(text: &str) -> &str {
    let drive = text.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) && text.get(1..3) == Some(":\\");
    if drive || text.starts_with("\\\\") { text.rsplit('\\').next().unwrap_or_default() } else { text }
}

pub fn read(tables: &Tables, name: &str) -> Pages {
    let mut all = Pages { out: Source { name: tables.project_texts.get(&100_200).cloned().unwrap_or_else(|| name.to_owned()), format: "see".into(), tees_from_connections: true, large_junction_points: true, ..Default::default() }, ..Default::default() };
    all.out.info.extend(tables.project_texts.iter().map(|(k, v)| (k.to_string(), without_folder(v).to_owned())));
    let order = |r: &Row| tables.drawing_types.get(&number(r, "DrawingType")).map_or(0, |t| number(t, "ListOrder"));
    let mut contents: Vec<&(Row, Vec<u8>)> = tables.contents.iter().collect();
    contents.sort_by_key(|(r, _)| (order(r), number(r, "DrawingType"), number(r, "Page"), number(r, "Counter")));
    for (row, data) in contents {
        let kind = number(row, "DrawingType");
        if LISTS.contains(&kind) {
            continue;
        }
        let page = page_name(row);
        match drawing::read(data) {
            Ok(drawing) => Sheet::read(&mut all, tables, row, &drawing),
            Err(drawing::Error::Other(what)) => all.find(LossKind::Missing, "page that holds no drawing of the program", format!("{page} ({what:?})")),
            Err(drawing::Error::Broken(why)) => all.find(LossKind::Missing, "page whose drawing could not be read", format!("{page}: {why}")),
        }
    }
    all
}

pub fn page_name(row: &Row) -> String {
    let name = text(row, "Page");
    if name.is_empty() { number(row, "Counter").to_string() } else { name }
}

fn visible_text(o: &Object) -> Option<&Text> {
    match &o.kind {
        Kind::Text(t) if o.layer < HIDDEN && !t.text.trim().is_empty() => Some(t),
        _ => None,
    }
}

fn is_symbol(o: &Object) -> bool {
    matches!(o.kind, Kind::Symbol { .. })
}

fn is_group(o: &Object) -> bool {
    matches!(o.kind, Kind::Symbol { .. } | Kind::Group)
}

fn is_pin(o: &Object) -> bool {
    matches!(o.kind, Kind::Connection { .. })
}

fn has_pin(o: &Object) -> bool {
    o.children.iter().any(|c| is_pin(c))
}

/// A contact in a symbol without a device, a connection or a name: part of its graphic only.
fn is_empty_contact(o: &Object) -> bool {
    let named = |c: &Object| matches!(c.kind, Kind::Connection { counter, .. } if counter != 0) || c.children.iter().any(|t| t.key == Some(PIN) && matches!(&t.kind, Kind::Text(t) if !t.text.trim().is_empty()));
    has_pin(o) && o.component == 0 && !o.children.iter().any(|c| is_pin(c) && named(c))
}

/// The middle of the first contact of a drawn contact image.
fn mirror_middle(o: &Object, place: Place) -> Option<Point> {
    let contact = o.children.iter().find(|c| is_symbol(c))?;
    let mut at = contact.children.iter().filter_map(|c| if let Kind::Connection { at, .. } = c.kind { Some(at) } else { None });
    let (a, b) = (at.next()?, at.next()?);
    Some(place.at([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]))
}

/// The box round what is drawn, in the coordinates of the source.
fn bounds(o: &Object, out: &mut Option<[f64; 4]>) {
    let mut add = |x: f64, y: f64| {
        let b = out.get_or_insert([x, y, x, y]);
        *b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    };
    for c in o.children.iter().filter(|c| c.layer < HIDDEN) {
        match &c.kind {
            Kind::Line { points, .. } => points.iter().for_each(|p| add(p[0], p[1])),
            Kind::Area { shape: drawing::Area::Polyline | drawing::Area::Polygon | drawing::Area::Background | drawing::Area::Hatch, points, .. } => points.iter().for_each(|p| add(p[0], p[1])),
            Kind::Ellipse { values: v, .. } => {
                add(v[1] - v[3].abs(), v[2] - v[4].abs());
                add(v[1] + v[3].abs(), v[2] + v[4].abs());
            }
            _ => {}
        }
    }
    o.children.iter().filter(|c| c.layer < HIDDEN && is_group(c)).for_each(|c| bounds(c, out));
}

impl Sheet<'_> {
    fn read(all: &mut Pages, tables: &Tables, row: &Row, drawing: &Drawing) {
        let (kind, counter) = (number(row, "DrawingType"), number(row, "Counter"));
        let texts = tables.page_texts.get(&counter).cloned().unwrap_or_default();
        let location = tables.locations.get(&number(row, "DeviceLocationCounter"));
        let of = |column: &str, sign: char| location.map(|l| text(l, column).trim_start_matches(sign).to_owned()).unwrap_or_default();
        let document = tables.drawing_types.get(&kind).map(|t| text(t, "DrawingTypeDescription")).filter(|d| !d.is_empty()).unwrap_or_else(|| kind.to_string());
        let mut page = Page { name: page_name(row), title: texts.get(&TITLE).cloned().unwrap_or_default(), kind: "Schematic".into(), function: of("Device", '='), location: of("Location", '+'), document, junction_points: true, ..Default::default() };
        page.source.extend(texts.into_iter().map(|(k, v)| (k.to_string(), v.into())));
        page.source.insert("DrawingType".into(), kind.to_string().into());
        let size = [SETTING_WIDTH, SETTING_HEIGHT].map(|s| drawing.setting(s).filter(|v| *v > 0.0));
        if size.contains(&None) {
            all.find(LossKind::Note, "page without a size: taken as A3", page.full_name());
        }
        let place = Place { height: size[1].unwrap_or(297.0), ..Default::default() };
        let index = all.out.pages.len();
        let mut sheet = Sheet { all, tables, page, drawn: Drawn { kind, ..Default::default() }, drawing, index, counter, width: size[0].unwrap_or(420.0), place, mirrors: HashMap::new(), symbols: 0 };
        if kind == LAYOUT {
            sheet.layout();
            for o in &drawing.objects {
                match o.key {
                    Some(FRAME) if is_symbol(o) => sheet.frame(o),
                    Some(k) if REPEATED.contains(&k) => {}
                    _ => sheet.free(o),
                }
            }
        } else {
            drawing.objects.iter().for_each(|o| sheet.object(o));
        }
        for p in &mut sheet.page.placements {
            let component = p.source.get("see.component").and_then(serde_json::Value::as_i64);
            if let Some(m) = component.and_then(|c| sheet.mirrors.get(&c)).filter(|_| sheet.all.out.definitions[&p.definition].function == Function::Coil) {
                p.text_places.entry("mirror".into()).or_insert((round3(m.0 - p.at.0), round3(m.1 - p.at.1), Some(Anchor::Left), 0.0));
            }
        }
        let Sheet { all, page, drawn, .. } = sheet;
        all.out.pages.push(page);
        all.drawn.push(drawn);
    }

    /// An object on a page of a schematic.
    fn object(&mut self, o: &Object) {
        let key = o.key.unwrap_or(0);
        match &o.kind {
            _ if REPEATED.contains(&key) => {}
            _ if key == MIRROR => {
                if let Some(m) = mirror_middle(o, self.place).filter(|_| o.component != 0) {
                    self.mirrors.entry(o.component.into()).or_insert(m);
                }
            }
            Kind::Symbol { .. } if key == FRAME => self.frame(o),
            Kind::Symbol { .. } if key == CABLE => self.cable(o),
            Kind::Line { pen, points: [a, b] } if WIRES.contains(&key) => {
                if o.layer < HIDDEN {
                    if pen.style != 0 {
                        self.all.find(LossKind::Different, "wire drawn dashed or dotted: drawn solid", self.page.full_name());
                    }
                    self.wire(self.place.at(*a), self.place.at(*b));
                }
            }
            Kind::Contact { at } => self.page.junctions.push(self.place.at(*at)),
            // (A cable duct on an installation plan: its two points lie on one place, and join nothing.)
            Kind::Symbol { .. } if key == DUCT => o.children.iter().filter(|c| !is_pin(c)).for_each(|c| self.free(c)),
            Kind::Symbol { .. } if function(key).is_some() || has_pin(o) || mounted(key).is_some() => self.symbol(o, None),
            Kind::Symbol { .. } | Kind::Group => o.children.iter().for_each(|c| self.object(c)),
            _ => self.free(o),
        }
    }

    fn wire(&mut self, a: Point, b: Point) -> &mut Wire {
        let id = format!("W{}_{}", self.counter, self.page.wires.len());
        self.page.wires.push(Wire { id, points: vec![a, b], ..Default::default() });
        self.page.wires.last_mut().expect("just added")
    }

    fn free(&mut self, o: &Object) {
        let mut f = Free::default();
        f.add(o.key, o, self.place);
        let f = self.told(f);
        self.page.shapes.extend(f.shapes);
        self.page.texts.extend(f.texts);
        self.page.images.extend(f.images);
    }

    /// Names the images and reports what is drawn otherwise.
    fn told(&mut self, mut f: Free) -> Free {
        let page = self.page.full_name();
        for name in std::mem::take(&mut f.missing) {
            self.all.find(LossKind::Missing, "image that lies in a file beside the project", format!("{page}: {name}"));
        }
        for (n, what) in [(f.curves, "curve drawn as straight lines"), (f.hatched, "hatched area drawn as a filled one")] {
            (0..n).for_each(|_| self.all.find(LossKind::Different, what, page.clone()));
        }
        for i in &mut f.images {
            self.all.images += 1;
            i.name = i.name.replacen("image", &format!("image{}", self.all.images), 1);
        }
        f
    }

    /// The symbol of a cable: each of its cores is a piece of wire between its two connection points.
    fn cable(&mut self, o: &Object) {
        let mut pins = Vec::new();
        fn collect(o: &Object, out: &mut Vec<([f64; 2], i64)>) {
            for c in &o.children {
                match c.kind {
                    Kind::Connection { at, counter, .. } => out.push((at, counter.into())),
                    _ if is_group(c) => collect(c, out),
                    _ => {}
                }
            }
        }
        collect(o, &mut pins);
        let component = self.device_of(pins.iter().map(|p| p.1)).unwrap_or(o.component.into());
        let tag = self.tables.tag(component);
        o.children.iter().filter(|c| !is_pin(c)).for_each(|c| self.free(c));
        if tag.is_empty() {
            self.all.find(LossKind::GraphicOnly, "cable without a tag", self.page.full_name());
            return;
        }
        let mut cores: BTreeMap<String, Vec<i64>> = BTreeMap::new();
        let mut ends: BTreeMap<String, BTreeMap<i64, Point>> = BTreeMap::new();
        for (at, counter) in pins {
            let Some(row) = self.tables.connections.get(&counter) else {
                self.all.find(LossKind::Missing, "connection point of a cable without a connection", format!("{}: {tag}", self.page.full_name()));
                continue;
            };
            let core = self.tables.pin_name(row).unwrap_or_else(|n| n);
            let (node, at) = ((format!("K{component}"), counter as usize), self.place.at(at));
            self.all.nodes.insert(counter, node.clone());
            self.all.places.insert(node.clone(), (self.index, at));
            self.all.cores.insert(node.clone(), (tag.clone(), core.clone()));
            self.drawn.pins.push((node, at));
            ends.entry(core.clone()).or_default().insert(number(row, "ConnectionNumber"), at);
            cores.entry(core).or_default().push(counter);
        }
        let mut names: Vec<&String> = ends.keys().collect();
        names.sort_by_key(|n| natural(n));
        for core in names {
            let mut at = ends[core].values().copied();
            if let (Some(a), Some(b)) = (at.next(), at.next()) {
                let w = self.wire(a, b);
                (w.cable, w.core) = (tag.clone(), core.clone());
            }
        }
        self.all.cables.push(CableSymbol { component, tag, cores });
    }

    /// The device most of these connection points are of.
    fn device_of(&self, counters: impl Iterator<Item = i64>) -> Option<i64> {
        let mut count: Vec<(i64, usize)> = Vec::new();
        for c in counters.filter_map(|c| self.tables.connections.get(&c)) {
            let of = number(c, "CompCounter");
            match count.iter_mut().find(|n| n.0 == of) {
                Some(n) => n.1 += 1,
                None => count.push((of, 1)),
            }
        }
        let most = count.iter().map(|n| n.1).max()?;
        count.into_iter().find(|n| n.1 == most).map(|n| n.0).filter(|c| self.tables.components.contains_key(c))
    }

    /// The connection of a point drawn without one: the only one of its device at its place, whose places are whole
    /// millimetres.
    fn connection_at(&self, component: i64, at: [f64; 2]) -> Option<i64> {
        let near = |r: &Row, column: &str, v: f64| (r.get(column).and_then(serde_json::Value::as_f64).unwrap_or(f64::MAX) - v).abs() <= 0.6;
        let mut found = self.tables.connections.iter().filter(|(c, r)| number(r, "PageCounter") == self.counter && number(r, "CompCounter") == component && !self.all.nodes.contains_key(c) && near(r, "X", at[0]) && near(r, "Y", at[1]));
        found.next().map(|f| *f.0).filter(|_| found.next().is_none())
    }

    fn symbol(&mut self, o: &Object, parent: Option<i64>) {
        #[derive(Default)]
        struct Parts<'o> {
            pins: Vec<PinObject<'o>>,
            graphics: Vec<&'o Rc<Object>>,
            inner: Vec<&'o Object>,
            mirrors: Vec<&'o Object>,
        }
        fn collect<'o>(o: &'o Object, out: &mut Parts<'o>) {
            for c in &o.children {
                let key = c.key.unwrap_or(0);
                let group = GROUPS.contains(&key);
                match c.kind {
                    Kind::Connection { at, counter, .. } => out.pins.push(PinObject { key, object: c, at, counter: counter.into() }),
                    _ if key == MIRROR => out.mirrors.push(c),
                    Kind::Symbol { .. } if is_empty_contact(c) => out.graphics.extend(c.children.iter().filter(|c| !is_pin(c) && c.key != Some(REFERENCE))),
                    Kind::Symbol { .. } if function(key).is_some() || (!group && has_pin(c)) => out.inner.push(c),
                    _ if group && is_group(c) => collect(c, out),
                    _ => out.graphics.push(c),
                }
            }
        }
        let mut parts = Parts::default();
        collect(o, &mut parts);
        let Parts { mut pins, graphics, inner, mirrors } = parts;
        let own = Some(i64::from(o.component)).filter(|c| self.tables.components.contains_key(c));
        if let Some(own) = own {
            for i in 0..pins.len() {
                if pins[i].counter == 0 {
                    let taken: HashSet<i64> = pins.iter().map(|p| p.counter).collect();
                    pins[i].counter = self.connection_at(own, pins[i].at).filter(|c| !taken.contains(c)).unwrap_or(0);
                }
            }
        }
        // The device its points are of goes first: that of a PLC card is its rack.
        let component = self.device_of(pins.iter().map(|p| p.counter)).or(own).or(parent);
        pins.sort_by_key(|p| p.key);
        let key = o.key.unwrap_or(0);
        let Kind::Symbol { name, at } = &o.kind else { return };
        // (On the hundredths of the project, so that points and ends of wires are rounded alike.)
        let origin = self.place.at(pins.first().map_or(*at, |p| p.at));
        let origin = (round2(origin.0), round2(origin.1));
        let place = Place { origin, ..self.place };
        let what = function(key).unwrap_or(if pins.is_empty() { Function::Graphic } else { Function::Main });
        self.symbols += 1;
        let id = format!("S{}_{}", self.counter, self.symbols);
        let mut p = Placement { id: id.clone(), at: origin, ..Default::default() };

        let mut free = Free::default();
        let (mut tag_field, mut fields, mut reference) = (None, Vec::new(), None);
        let field = |kind: FieldKind, t: &Text| {
            let s = stand(t, place);
            Graphic::Field { kind, at: s.base, size: s.size, angle: s.angle, anchor: s.anchor }
        };
        for g in graphics {
            let k = g.key.unwrap_or(0);
            let shown = if let Kind::Text(t) = &g.kind { (g.layer < HIDDEN).then_some(t) } else { None };
            if let (Function::Interruption, Kind::Text(t), REFERENCE) = (what, &g.kind, k) {
                reference.get_or_insert_with(|| t.text.trim().to_owned());
            }
            match shown {
                Some(t) if what == Function::Interruption && (k == TAG || k == REFERENCE) => {
                    let s = stand(t, place);
                    if k == TAG {
                        p.text_places.insert("label".into(), (s.base.0, s.base.1, s.anchor, s.angle));
                        fields.push(field(FieldKind::Label, t));
                    } else {
                        p.text_places.insert("xref".into(), (s.middle.0, s.middle.1, s.anchor, s.angle));
                    }
                }
                Some(t) if k == TAG => tag_field = Some(field(FieldKind::Tag, t)),
                Some(t) if k == DESCRIPTION && !t.text.trim().is_empty() => fields.push(field(FieldKind::FunctionText, t)),
                Some(t) if k == TERMINAL && what == Function::Terminal && !t.text.trim().is_empty() => fields.push(field(FieldKind::Label, t)),
                Some(t) if k == REFERENCE && !t.text.trim().is_empty() => {
                    reference.get_or_insert_with(String::new);
                    let s = stand(t, place);
                    if !p.text_places.contains_key("tag") && s.anchor == Some(Anchor::Left) && s.angle == 0.0 {
                        p.text_places.insert("tag".into(), (s.middle.0, round3(s.middle.1 - REFERENCE_LINE), Some(Anchor::Left), 0.0));
                    }
                }
                _ => free.add(g.key, g, place),
            }
        }
        let shows_function_text = fields.iter().any(|f| matches!(f, Graphic::Field { kind: FieldKind::FunctionText, .. }));
        let mut definition = Definition { function: what, ..Default::default() };
        for (i, pin) in pins.iter().enumerate() {
            let (x, y) = self.place.at(pin.at);
            let name = match self.tables.connections.get(&pin.counter).map(|r| self.tables.pin_name(r)) {
                Some(Ok(name)) => name,
                Some(Err(name)) => {
                    p.replaced_pin_names.push(i);
                    name
                }
                None => {
                    let of = component.map(|c| self.tables.tag(c)).unwrap_or_default();
                    self.all.find(LossKind::Note, "connection point drawn without one in the tables", format!("{}: {of}", self.page.full_name()));
                    pin.object.children.iter().filter(|t| t.key == Some(PIN)).find_map(|t| if let Kind::Text(t) = &t.kind { Some(t.text.trim().to_owned()).filter(|t| !t.is_empty()) } else { None }).unwrap_or_default()
                }
            };
            definition.pins.push(Pin { name: name.clone(), at: (round3(x - origin.0), round3(y - origin.1)), port: None });
            p.pin_names.push(name);
            free.texts.extend(pin.object.children.iter().filter(|t| t.key != Some(REFERENCE)).filter_map(|t| graphics::text(visible_text(t)?, place)));
        }
        if !p.replaced_pin_names.is_empty() {
            let of = component.map(|c| self.tables.tag(c)).unwrap_or_default();
            p.replaced_pin_names.iter().for_each(|_| self.all.find(LossKind::Note, "connection point without a name: named by its number in the symbol only", format!("{}: {of}", self.page.full_name())));
        }
        definition.graphics = self.told(free).into_graphics();
        let drawn = definition.graphics.iter().filter_map(|g| if let Graphic::Path { points, .. } = g { Some(points) } else { None }).flatten();
        if let Some(b) = drawn.fold(None, |b: Option<[f64; 4]>, q| Some(b.map_or([q.0, q.1, q.0, q.1], |b| [b[0].min(q.0), b[1].min(q.1), b[2].max(q.0), b[3].max(q.1)]))) {
            self.drawn.boxes.insert(id.clone(), [origin.0 + b[0], origin.1 + b[1], origin.0 + b[2], origin.1 + b[3]]);
        }
        definition.show_tag = Some(tag_field.is_some() && what != Function::Interruption);
        definition.graphics.extend(tag_field);
        definition.graphics.extend(fields);
        if what == Function::Terminal {
            definition.bridges = (1..pins.len()).map(|i| (0, i)).collect();
        }
        definition.name = [name.clone(), self.tables.object_names.get(&key.into()).cloned().unwrap_or_default(), key.to_string()].into_iter().find(|n| !n.is_empty()).unwrap_or_default();
        p.definition = self.definition(key, definition);

        if let Some(c) = component {
            let row = &self.tables.components[&c];
            p.source.insert("see.component".into(), c.into());
            match what {
                Function::Terminal => {
                    let higher = if text(row, "HigherName").is_empty() { "Name" } else { "HigherName" };
                    (p.tag, p.label) = (self.tables.tag_by(c, higher), text(row, "LowerName"));
                }
                Function::Interruption => p.label = text(row, "Name"),
                _ => p.tag = self.tables.tag(c),
            }
            let description = self.tables.component_text(c, DESCRIPTION.into());
            if what != Function::Interruption && !description.is_empty() {
                if shows_function_text {
                    p.function_text = description.to_owned();
                } else {
                    p.source.insert("import.description".into(), description.into());
                }
            }
        }
        p.main = match what {
            Function::Main | Function::Coil => Some(true),
            Function::Auxiliary | Function::Contact(_) => Some(false),
            _ => None,
        };
        if !matches!(what, Function::Interruption | Function::Coil | Function::Graphic) && reference.is_none() {
            // The source shows no cross reference at this symbol.
            p.values.insert("function.xref_display".into(), "Never".into());
        }
        if matches!(what, Function::Coil | Function::Graphic) {
            p.text_places.remove("tag");
        }
        if let Some(m) = mirrors.first().and_then(|m| mirror_middle(m, place)) {
            p.text_places.insert("mirror".into(), (m.0, m.1, Some(Anchor::Left), 0.0));
        }
        if what == Function::Interruption {
            self.all.references.push(Reference { page: self.index, id: id.clone(), text: reference.unwrap_or_default() });
        }
        self.page.placements.push(p);
        for (i, pin) in pins.iter().enumerate() {
            let (node, at) = ((id.clone(), i), self.place.at(pin.at));
            if pin.counter != 0 {
                self.all.nodes.insert(pin.counter, node.clone());
            }
            self.all.places.insert(node.clone(), (self.index, at));
            self.drawn.pins.push((node, at));
        }
        inner.into_iter().for_each(|c| self.symbol(c, component));
    }

    /// The key of a definition, one for all that draw the same.
    fn definition(&mut self, kind: u32, mut d: Definition) -> String {
        let content = format!("{kind} {}", serde_json::to_string(&d).unwrap_or_default());
        let next = format!("see_{kind}_{}", self.all.keys.len() + 1);
        let key = self.all.keys.entry(content).or_insert_with(|| next).clone();
        self.all.out.definitions.entry(key.clone()).or_insert_with(|| {
            d.key.clone_from(&key);
            d.source.insert("see.object_type".into(), kind.into());
            d
        });
        key
    }

    /// The frame of a sheet. The texts of the page and project in it become placeholders; their value is the text the
    /// program last wrote there. One that occurs several times (the names of columns) stays as it is.
    fn frame(&mut self, o: &Object) {
        let mut values: BTreeMap<u32, Vec<String>> = BTreeMap::new();
        self.frame_values(o, &mut values);
        values.retain(|_, v| v.len() == 1);
        for (k, v) in &values {
            if !v[0].trim().is_empty() {
                self.page.source.entry(k.to_string()).or_insert_with(|| v[0].as_str().into());
            }
        }
        let grid = self.grid();
        let name = self.page.source.get(&FRAME_NAME.to_string()).and_then(|v| v.as_str()).map_or_else(|| format!("SEE {}", self.drawn.kind), str::to_owned);
        let mut key = name.clone();
        for n in 2.. {
            match self.all.out.frames.get(&key) {
                Some(f) if f.grid != grid => key = format!("{name} ({n})"),
                _ => break,
            }
        }
        if !self.all.out.frames.contains_key(&key) {
            let (mut texts, mut free) = (Vec::new(), Free::default());
            self.frame_parts(o, &values, &mut texts, &mut free);
            let mut f = self.told(free);
            f.texts.extend(texts);
            self.all.out.frames.insert(key.clone(), Frame { name: key.clone(), width: self.width, height: self.place.height, shapes: f.shapes, texts: f.texts, images: f.images, grid, ..Default::default() });
            if self.all.out.default_frame.is_empty() {
                self.all.out.default_frame.clone_from(&key);
            }
        }
        self.page.drawn_frame = key;
    }

    /// Whether a text of a frame is one of the page or project.
    fn is_value(&self, key: Option<u32>) -> Option<u32> {
        key.filter(|k| ![1, 4, 7].contains(k) && self.tables.text_ids.contains(&i64::from(*k)))
    }

    fn frame_values(&self, o: &Object, out: &mut BTreeMap<u32, Vec<String>>) {
        for c in &o.children {
            match (&c.kind, self.is_value(c.key)) {
                (Kind::Text(t), Some(k)) => out.entry(k).or_default().push(t.text.clone()),
                _ if is_group(c) => self.frame_values(c, out),
                _ => {}
            }
        }
    }

    fn frame_parts(&self, o: &Object, values: &BTreeMap<u32, Vec<String>>, texts: &mut Vec<PageText>, free: &mut Free) {
        for c in &o.children {
            match &c.kind {
                Kind::Text(_) if c.layer >= HIDDEN => {}
                Kind::Text(t) => match self.is_value(c.key).filter(|k| values.contains_key(k)) {
                    Some(k) => {
                        let s = stand(t, self.place);
                        texts.push(PageText { at: s.base, text: format!("{{prop:import.{k}}}"), size: s.size, angle: s.angle, anchor: s.anchor, ..Default::default() });
                    }
                    None => texts.extend(graphics::text(t, self.place)),
                },
                _ if is_group(c) => self.frame_parts(c, values, texts, free),
                _ => free.add(c.key, c, self.place),
            }
        }
    }

    /// The drawing area with the names of its columns and rows: the first section of the page.
    fn grid(&self) -> Option<Grid> {
        let s = self.drawing.sections.first()?;
        let (a, b) = (self.place.at([s.rect[0], s.rect[1]]), self.place.at([s.rect[2], s.rect[3]]));
        Some(Grid { a: (a.0.min(b.0), a.1.min(b.1)), b: (a.0.max(b.0), a.1.max(b.1)), columns: s.columns.clone(), rows: s.rows.clone() })
    }

    /// The mounting plates of the page with the rails, cable ducts and devices on them, in their real size.
    fn layout(&mut self) {
        type Placed<'o> = (&'static str, &'o Object, [f64; 4]);
        fn collect<'o>(o: &'o Object, out: &mut Vec<Placed<'o>>) {
            if !is_group(o) {
                return;
            }
            let (key, mut b) = (o.key.unwrap_or(0), None);
            bounds(o, &mut b);
            let device = function(key).is_some_and(|f| f != Function::Interruption);
            if let (Some(kind), Some(b)) = (mounted(key).or(device.then_some("Device")), b) {
                out.push((kind, o, b));
                if device {
                    return;
                }
            }
            o.children.iter().for_each(|c| collect(c, out));
        }
        let mut found = Vec::new();
        self.drawing.objects.iter().for_each(|o| collect(o, &mut found));
        let scale = self.drawing.setting(SETTING_SCALE).filter(|s| *s != 0.0).unwrap_or(1.0);
        let named = |o: &Object| if let Kind::Symbol { name, .. } = &o.kind { name.clone() } else { String::new() };
        for (_, o, plate) in found.iter().filter(|f| f.0 == "MountingPlate") {
            let component = i64::from(o.component);
            let name = [self.tables.components.get(&component).map(|c| text(c, "Name")).unwrap_or_default(), named(o), "Mounting plate".into()].into_iter().find(|n| !n.is_empty()).unwrap_or_default();
            let mut e = Enclosure { name, width: round2((plate[2] - plate[0]) * scale), height: round2((plate[3] - plate[1]) * scale), kind: "Assembly".into(), tag: self.tables.tag(component), ..Default::default() };
            e.source.insert("see.page".into(), self.page.full_name().into());
            e.source.insert("see.scale".into(), scale.into());
            e.source.insert("see.symbol".into(), named(o).into());
            for (kind, t, b) in found.iter().filter(|f| f.0 != "MountingPlate") {
                let middle = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
                if (0..2).any(|i| middle[i] < plate[i] - NEAR || middle[i] > plate[i + 2] + NEAR) {
                    continue;
                }
                let (mut width, mut height) = ((b[2] - b[0]) * scale, (b[3] - b[1]) * scale);
                let upright = *kind != "Device" && height > width;
                if upright {
                    (width, height) = (height, width);
                }
                let tag = if *kind == "Device" { self.tables.tag(t.component.into()) } else { String::new() };
                let mut m = Mounted { kind: (*kind).into(), at: (round2((b[0] - plate[0]) * scale), round2((plate[3] - b[3]) * scale)), width: round2(width), height: round2(height), rotation: if upright { 90 } else { 0 }, tag, ..Default::default() };
                m.source.insert("see.symbol".into(), named(t).into());
                e.parts.push(m);
            }
            self.all.out.enclosures.push(e);
        }
    }
}

/// A key to sort names with numbers in them: 2 before 10.
pub fn natural(name: &str) -> Vec<(bool, u64, String)> {
    let mut out: Vec<(bool, u64, String)> = Vec::new();
    let mut digits: Option<bool> = None;
    for c in name.chars() {
        let digit = c.is_ascii_digit();
        if digits != Some(digit) {
            out.push((!digit, 0, String::new()));
            digits = Some(digit);
        }
        if let Some(last) = out.last_mut() {
            last.2.push(c);
        }
    }
    for part in out.iter_mut().filter(|p| !p.0) {
        if let Ok(n) = part.2.parse() {
            (part.1, part.2) = (n, String::new());
        }
    }
    out
}
