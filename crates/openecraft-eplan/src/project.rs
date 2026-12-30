//! The objects of a project: pages, functions, connections, points, cables and parts. Lengths in mm on paper, y up.

pub mod parts;
#[cfg(test)]
mod tests;

use crate::archive::Files;
use crate::eod::{Prop, Reader, Record, Table, Value};
use crate::settings;
pub use parts::{Accessory, Part, PartRef};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Lists of texts by the number of a user property: the tag of an object and its other ones, and those of a page.
const TAG: u16 = 0xEAF6;
const TEXTS: u16 = 0xEA6B;
const PAGE_NAME: u16 = 0xEA91;
/// Tables objects are in, as references name them.
const FUNCTION: u16 = 17;
const CONDUCTOR: u16 = 59;
const INTERRUPTION: u16 = 70;
const POTENTIAL: u16 = 93;
/// Properties only parts of a 3D layout have.
const ONLY_3D: [u16; 6] = [0xF412, 0xF413, 0xF414, 0xF417, 0xF418, 0xFA19];
/// Parts of a tag: function, plant, installation site, location and one of the user, each with nine levels below it.
const LEVELS: [(u16, &str); 5] = [(1300, "=="), (1100, "="), (1400, "++"), (1200, "+"), (1600, "#")];

/// Objects by their id, in the order of the file.
#[derive(Clone, Debug)]
pub struct Objects<T> {
    all: Vec<(u32, T)>,
    index: HashMap<u32, usize>,
}

impl<T> Default for Objects<T> {
    fn default() -> Self {
        Objects { all: Vec::new(), index: HashMap::new() }
    }
}

impl<T> Objects<T> {
    pub fn get(&self, id: u32) -> Option<&T> {
        self.index.get(&id).map(|&i| &self.all[i].1)
    }

    pub fn iter(&self) -> impl Iterator<Item = (u32, &T)> {
        self.all.iter().map(|(id, o)| (*id, o))
    }

    pub fn len(&self) -> usize {
        self.all.len()
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }
}

impl<T> FromIterator<(u32, T)> for Objects<T> {
    fn from_iter<I: IntoIterator<Item = (u32, T)>>(objects: I) -> Self {
        let all: Vec<(u32, T)> = objects.into_iter().collect();
        let index = all.iter().enumerate().map(|(i, (id, _))| (*id, i)).collect();
        Objects { all, index }
    }
}

/// Texts by the number of their user property.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fields(HashMap<u16, String>);

impl Fields {
    pub fn get(&self, id: u16) -> Option<&str> {
        self.0.get(&id).map(String::as_str)
    }

    /// The text, empty when there is none.
    pub fn text(&self, id: u16) -> &str {
        self.get(id).unwrap_or_default()
    }

    fn trimmed(&self, id: u16) -> String {
        self.text(id).trim().to_string()
    }

    pub fn iter(&self) -> impl Iterator<Item = (u16, &str)> {
        self.0.iter().map(|(id, t)| (*id, t.as_str()))
    }
}

/// Reading properties of an object.
pub trait Props {
    /// The first value of a property.
    fn value(&self, id: u16) -> Option<&Value>;
    fn int(&self, id: u16) -> Option<i64>;
    fn float(&self, id: u16) -> Option<f64>;
    fn text(&self, id: u16) -> Option<&str>;
    /// The id of the object a property names.
    fn named(&self, id: u16) -> Option<u32>;
    /// Texts of a list, those with the index 0.
    fn fields(&self, id: u16) -> Fields;
    /// All texts of a list: number, index and text.
    fn entries(&self, id: u16) -> Vec<(u16, u16, &str)>;
    /// Whether it has this property, also in an object of its own.
    fn has(&self, id: u16) -> bool;
}

impl Props for [Prop] {
    fn value(&self, id: u16) -> Option<&Value> {
        self.iter().find(|p| p.id == id).map(|p| &p.value)
    }

    fn int(&self, id: u16) -> Option<i64> {
        match self.value(id)? {
            Value::Int(i) => Some(*i),
            _ => None,
        }
    }

    fn float(&self, id: u16) -> Option<f64> {
        match self.value(id)? {
            Value::Float(x) => Some(*x),
            _ => None,
        }
    }

    fn text(&self, id: u16) -> Option<&str> {
        match self.value(id)? {
            Value::Text(t) => Some(t),
            _ => None,
        }
    }

    fn named(&self, id: u16) -> Option<u32> {
        match self.value(id)? {
            Value::Ref(_, id) | Value::RefWith(_, id, _) => Some(*id),
            _ => None,
        }
    }

    fn fields(&self, id: u16) -> Fields {
        let mut out = HashMap::new();
        for (id, _, text) in self.entries(id).into_iter().filter(|e| e.1 == 0) {
            out.entry(id).or_insert_with(|| text.to_string());
        }
        Fields(out)
    }

    fn entries(&self, id: u16) -> Vec<(u16, u16, &str)> {
        let lists = self.iter().filter(|p| p.id == id).filter_map(|p| match &p.value {
            Value::List(l) => Some(l),
            _ => None,
        });
        lists.flatten().map(|(id, index, text)| (*id, *index, text.as_str())).collect()
    }

    fn has(&self, id: u16) -> bool {
        self.iter().any(|p| p.id == id || matches!(&p.value, Value::Object(_, inner) if inner.has(id)))
    }
}

/// A page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub plant: String,
    pub location: String,
    /// Kind of document (`&EFS`).
    pub document: String,
    pub number: String,
    /// Plant and location with their second level.
    pub levels: [String; 4],
    pub title: String,
    pub kind: Option<i64>,
    pub scale: f64,
    /// The file has no name, title and scale of the page: only where it belongs.
    pub unnamed: bool,
    /// The scale as in the file when it is no number: 1:1 is taken.
    pub odd_scale: Option<String>,
}

/// A symbol: number of the library, of the symbol in it and of its variant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SymbolRef {
    pub library: Option<i64>,
    pub symbol: Option<i64>,
    pub variant: Option<i64>,
}

/// What a function is: category, group and number.
pub type Definition = (Option<i64>, Option<i64>, Option<i64>);

/// Text of a function about its cable and conductor.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CableData {
    pub kind: String,
    pub conductors: String,
    pub section: String,
    pub voltage: String,
    pub unit: String,
    pub color: String,
    pub conductor_section: String,
}

/// A terminal among those of its strip.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Terminal {
    pub name: String,
    pub position: Option<i64>,
    pub order: Option<i64>,
    pub level: Option<i64>,
    pub additional: Option<bool>,
    pub partial: Option<bool>,
    /// Bridges inside the strip and out of it, from this terminal: `step/level;…`.
    pub bridge: String,
    pub bridge_outside: String,
}

/// A function: a device or a part of it, a terminal, a conductor of a cable.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Function {
    pub class: u16,
    /// `false`: the properties cannot be read, all others are empty.
    pub readable: bool,
    pub tag: String,
    pub page: Option<u32>,
    pub pos: Option<(f64, f64)>,
    pub main: bool,
    pub definition: Definition,
    pub pins: Vec<String>,
    pub symbol: SymbolRef,
    pub terminal: Terminal,
    pub plug: String,
    pub bus: String,
    /// Name of its connection point in texts.
    pub pin_name: String,
    pub text: String,
    pub data: String,
    pub coil_voltage: String,
    pub pin_section: String,
    pub length: String,
    pub length_unit: Option<i64>,
    pub cable: CableData,
    /// The cable a conductor belongs to.
    pub cable_ref: Option<u32>,
    pub part_numbers: Vec<String>,
    /// Parts of the function: number, count and how the count was stored.
    pub parts: Vec<(String, u32, Count)>,
    /// Parts that do not count in the parts list.
    pub parts_hidden: usize,
    /// Two corners, from its place.
    pub frame: Option<[f64; 4]>,
    pub only_3d: bool,
    pub has_place: bool,
    /// The letter of the tag when there is no tag.
    pub letter: Option<String>,
}

/// How the count of a part was stored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Count {
    #[default]
    Missing,
    Whole,
    Zero,
    /// Not whole or no number: 1 is taken.
    Fraction,
    Odd,
}

/// An interruption or a point that defines a potential.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Point {
    pub class: u16,
    pub readable: bool,
    pub name: String,
    pub structure: String,
    pub tag: String,
    pub page: Option<u32>,
    pub pos: Option<(f64, f64)>,
    pub symbol: SymbolRef,
    pub fields: Fields,
    pub order: Option<i64>,
}

/// What the end of a connection is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum EndKind {
    Function,
    Interruption,
    Potential,
    /// An object of another class.
    Other(u16),
    /// The number of the connection point is none.
    Unknown,
}

/// The end of a connection: an object and the number of its connection point, from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct End {
    pub kind: EndKind,
    pub id: u32,
    pub pin: i64,
}

/// A connection between two connection points.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Connection {
    pub readable: bool,
    pub page: Option<u32>,
    pub ends: [Option<End>; 2],
    pub texts: [Option<String>; 2],
    pub color: String,
    pub section: String,
    pub section_unit: String,
    pub potential_kind: String,
    pub potential: String,
    pub length: String,
    pub number: String,
    pub belongs_to: String,
    pub conductor: Option<u32>,
    pub conductors: Vec<u32>,
    /// Points that define it.
    pub points: Vec<u32>,
    pub definition: Definition,
}

/// A cable: all its definitions together.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cable {
    pub tag: String,
    pub functions: Vec<u32>,
    pub conductor_ids: Vec<u32>,
    pub kind: String,
    pub conductors: String,
    pub section: String,
    pub voltage: String,
    pub unit: String,
    pub readable: bool,
}

/// Rank and description of a part of tags.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Structure {
    pub rank: Option<f64>,
    pub description: String,
}

/// How levels of a tag are separated: a setting that is not stored, read from the texts of connections.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Separator {
    /// The sign of the part is repeated (`=B1=LA1`) instead of a point (`=B1.LA1`).
    pub sign: bool,
    pub functions: usize,
    pub texts: usize,
    pub with_point: usize,
    pub with_sign: usize,
}

/// Why a page is left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeftOut {
    Unreadable,
    Unnamed,
}

/// The project.
#[derive(Clone, Debug, Default)]
pub struct Project {
    pub language: Option<String>,
    pub tables: BTreeMap<&'static str, Table>,
    /// Properties of the project by their number.
    pub info: BTreeMap<String, String>,
    pub separator: Separator,
    pub pages: Objects<Page>,
    pub pages_left_out: Vec<(u32, LeftOut)>,
    pub structures: BTreeMap<(i64, String), Structure>,
    pub functions: Objects<Function>,
    pub interruptions: Objects<Point>,
    pub potentials: Objects<Point>,
    pub connections: Objects<Connection>,
    pub parts: Vec<Part>,
    pub accessory_lists: Vec<(String, Vec<Accessory>)>,
    pub part_refs: Vec<PartRef>,
    pub cables: Vec<Cable>,
}

const TABLES: [&str; 9] = ["Page", "Function", "Connection", "IPoint", "Potential", "Article", "ArticleRef", "Plc", "Location"];

impl Project {
    /// Reads the project whose tables are in this folder (empty or with a `/` at its end).
    pub fn read(files: &Files, folder: &str) -> Project {
        let mut reader = Reader::new(files);
        let mut project = Project {
            language: settings::language(&settings::read(files, folder)),
            tables: TABLES.into_iter().map(|t| (t, reader.table(&format!("{folder}{t}.eod")))).collect(),
            info: files.export().map(|e| e.info.clone()).or_else(|| files.get(&format!("{folder}ProjectInfo.xml")).map(info)).unwrap_or_default(),
            ..Default::default()
        };
        project.separator = project.find_separator();
        project.read_pages();
        project.read_structures();
        project.functions = project.records("Function").map(|r| (r.id, project.function(r))).collect();
        project.interruptions = project.records("IPoint").map(|r| (r.id, project.point(r, true))).collect();
        project.potentials = project.records("Potential").map(|r| (r.id, project.point(r, false))).collect();
        project.connections = project.records("Connection").map(|r| (r.id, connection(r))).collect();
        project.read_parts();
        project.read_cables();
        project
    }

    pub fn records(&self, table: &str) -> impl Iterator<Item = &Record> {
        self.tables.get(table).into_iter().flat_map(|t| &t.records)
    }

    /// The text in the language of the project (`de_DE@Text;en_US@…;`), otherwise in German, otherwise the first one.
    pub fn text(&self, text: &str) -> String {
        in_language(text, self.language.as_deref())
    }

    fn read_pages(&mut self) {
        let (mut pages, mut left_out) = (Vec::new(), Vec::new());
        for r in self.records("Page") {
            let Some(p) = r.props.as_deref() else {
                left_out.push((r.id, LeftOut::Unreadable));
                continue;
            };
            let (s, e) = (p.fields(PAGE_NAME), p.fields(TEXTS));
            let kind = p.int(0xEA8F);
            if s == Fields::default() && e == Fields::default() {
                let Some(s) = self.structure_refs(p) else {
                    left_out.push((r.id, LeftOut::Unnamed));
                    continue;
                };
                let page = Page {
                    plant: s.text(1100).into(),
                    location: s.text(1200).into(),
                    document: s.text(1500).into(),
                    number: r.id.to_string(),
                    levels: [1100, 1101, 1200, 1201].map(|n| s.text(n).to_string()),
                    kind,
                    scale: 1.0,
                    unnamed: true,
                    ..Default::default()
                };
                pages.push((r.id, page));
                continue;
            }
            let joined = |a: u16, b: u16| [s.text(a), s.text(b)].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(".");
            let number = if s.text(11013).is_empty() { s.text(11012).to_string() } else { format!("{}.{}", s.text(11012), s.text(11013)) };
            let (scale, odd_scale) = scale(e.text(11048));
            let page = Page {
                plant: joined(1100, 1101),
                location: joined(1200, 1201),
                document: s.text(1500).into(),
                number: if number.is_empty() { r.id.to_string() } else { number },
                levels: [1100, 1101, 1200, 1201].map(|n| s.text(n).to_string()),
                title: self.text(e.text(11011)),
                kind,
                scale,
                unnamed: false,
                odd_scale,
            };
            pages.push((r.id, page));
        }
        self.pages = pages.into_iter().collect();
        self.pages_left_out = left_out;
    }

    /// Where a page belongs, from its references to the parts of tags.
    fn structure_refs(&self, p: &[Prop]) -> Option<Fields> {
        let refs = p.iter().filter(|p| (0xEE35..=0xEE41).contains(&p.id)).filter_map(|p| if let Value::Ref(6, id) = p.value { Some(id) } else { None });
        let mut refs = refs.peekable();
        refs.peek()?;
        let mut out = HashMap::new();
        for id in refs {
            let Some(p) = self.tables.get("Location").and_then(|t| t.get(id)?.props.as_deref()) else { continue };
            if let Some(level) = p.int(0xEAB1).and_then(|n| u16::try_from(n).ok()) {
                out.entry(level).or_insert_with(|| p.text(0xEAB2).unwrap_or_default().to_string());
            }
        }
        Some(Fields(out))
    }

    fn read_structures(&mut self) {
        let mut out = BTreeMap::new();
        for p in self.records("Location").filter_map(|r| r.props.as_deref()) {
            if let Some((level, value)) = p.int(0xEAB1).zip(p.text(0xEAB2)) {
                let description = self.text(p.fields(TEXTS).text(1002));
                out.insert((level, value.to_string()), Structure { rank: p.float(0xEAB3), description });
            }
        }
        self.structures = out;
    }

    /// The texts of connections name the tags of functions with their levels.
    fn find_separator(&self) -> Separator {
        let mut out = Separator::default();
        let mut with_levels = HashMap::new();
        for r in self.records("Function") {
            let fields = r.props.as_deref().map(|p| p.fields(TAG)).unwrap_or_default();
            if LEVELS.iter().any(|(base, _)| (base + 1..base + 10).any(|n| !fields.text(n).is_empty())) {
                with_levels.insert(r.id, fields);
            }
        }
        out.functions = with_levels.len();
        if with_levels.is_empty() {
            return out;
        }
        for r in self.records("Connection").filter(|r| r.props.is_some()) {
            let c = connection(r);
            for (end, text) in c.ends.iter().zip(&c.texts) {
                let (Some(End { kind: EndKind::Function, id, .. }), Some(text)) = (end, text) else { continue };
                let Some(fields) = with_levels.get(id).filter(|_| !text.is_empty()) else { continue };
                out.texts += 1;
                let starts = |sign: bool| text.strip_prefix(&structure(fields, sign)).is_some_and(|t| t.is_empty() || t.starts_with(['-', ':']));
                out.with_point += usize::from(starts(false));
                out.with_sign += usize::from(starts(true));
            }
        }
        out.sign = out.with_sign > 0 && out.with_point == 0;
        out
    }

    /// Place of an object on paper.
    fn place(&self, p: &[Prop], page: Option<u32>) -> Option<(f64, f64)> {
        let point = |p: &[Prop]| match p.value(0xED5A) {
            Some(Value::Point(x, y)) => Some((*x, *y)),
            _ => None,
        };
        let at = match p.value(0xEF11) {
            Some(Value::Object(_, placement)) => point(placement),
            // Older projects have the place in the object itself.
            _ => point(p),
        };
        let scale = self.scale(page);
        at.map(|(x, y)| (x / scale, y / scale))
    }

    fn scale(&self, page: Option<u32>) -> f64 {
        page.and_then(|id| self.pages.get(id)).map_or(1.0, |p| p.scale)
    }

    fn function(&self, r: &Record) -> Function {
        let Some(p) = r.props.as_deref() else { return Function { class: r.class, ..Default::default() } };
        let (k, e) = (p.fields(TAG), p.fields(TEXTS));
        let page = p.named(0xEBF2);
        let either = |id: u16| e.get(id).or_else(|| k.get(id));
        let int = |id: u16| either(id).and_then(whole);
        let text = |id: u16| either(id).unwrap_or_default().trim().to_string();
        let bridge = |id: u16| {
            let stored = either(id).filter(|t| !t.is_empty());
            // One project has it only with another index.
            let any = || {
                let filled = p.iter().filter(|q| [TEXTS, TAG].contains(&q.id)).filter_map(|q| if let Value::List(l) = &q.value { Some(l) } else { None });
                filled.flatten().filter(|e| e.0 == id && !e.2.is_empty()).min_by_key(|e| e.1).map(|e| e.2.as_str())
            };
            stored.or_else(any).unwrap_or_default().trim().to_string()
        };
        let name = p.text(0xEB22).unwrap_or_default();
        let plug = [e.text(20406), name, e.text(20447)].into_iter().map(str::trim).find(|t| !t.is_empty()).unwrap_or_default().to_string();
        let pin_name = [e.text(20406), e.text(20030), name].into_iter().find(|t| !t.is_empty()).unwrap_or_default();
        let data = either_filled(e.text(20027), k.text(20027));
        let entries = p.entries(TEXTS);
        let mut places: BTreeMap<String, [Option<&str>; 3]> = BTreeMap::new();
        for (id, index, text) in &entries {
            if let Some(i) = [20100, 20102, 20105].iter().position(|n| n == id) {
                places.entry(index.to_string()).or_default()[i] = Some(text);
            }
        }
        let with_part = || places.values().filter_map(|[number, count, hidden]| number.filter(|n| !n.is_empty()).map(|n| (n, count, hidden)));
        let hidden = |t: &Option<&str>| !matches!(t.unwrap_or_default().trim(), "" | "0" | "False" | "false");
        Function {
            class: r.class,
            readable: true,
            tag: tag(&k, self.separator.sign),
            page,
            pos: self.place(p, page),
            main: p.value(0xEB16).is_none(),
            definition: definition(p),
            pins: pins(p),
            symbol: symbol(p),
            terminal: Terminal {
                name: e.text(20030).into(),
                position: int(20367),
                order: int(20809),
                level: int(20034),
                additional: int(20228).map(|n| n != 0),
                partial: int(20280).map(|n| n != 0),
                bridge: bridge(20350),
                bridge_outside: bridge(20351),
            },
            plug,
            bus: e.trimmed(20447),
            pin_name: format!("{}{pin_name}", e.text(20447)),
            text: self.text(e.text(20011)),
            data: self.text(data).trim().to_string(),
            coil_voltage: text(20054),
            pin_section: text(20057),
            length: text(20046),
            length_unit: int(20065),
            cable: CableData {
                kind: e.text(20040).into(),
                conductors: e.text(20042).into(),
                section: e.text(20043).into(),
                voltage: e.text(20044).into(),
                unit: e.text(20068).into(),
                color: e.text(31004).into(),
                conductor_section: e.text(31002).into(),
            },
            cable_ref: p.named(0xEE67),
            part_numbers: entries.iter().filter(|e| e.0 == 20100 && !e.2.is_empty()).map(|e| e.2.to_string()).collect(),
            parts: with_part()
                .map(|(number, n, _)| {
                    let (n, kind) = count(n.unwrap_or_default());
                    (number.to_string(), n, kind)
                })
                .collect(),
            parts_hidden: with_part().filter(|(_, _, h)| hidden(h)).count(),
            frame: self.frame(p, page),
            only_3d: p.iter().any(|q| ONLY_3D.contains(&q.id)),
            has_place: p.has(0xED5A),
            letter: (!p.iter().any(|q| q.id == TAG)).then(|| p.text(0xEE2C).unwrap_or_default().to_string()),
        }
    }

    fn frame(&self, p: &[Prop], page: Option<u32>) -> Option<[f64; 4]> {
        let corner = |id: u16| match p.value(id)? {
            Value::Point(x, y) => Some((*x, *y)),
            Value::Floats(l) => l[..].try_into().ok().map(|[x, y]: [f64; 2]| (x, y)),
            _ => None,
        };
        let ((ax, ay), (bx, by)) = (corner(0xEB1E)?, corner(0xEB1F)?);
        let scale = self.scale(page);
        let all = [ax, ay, bx, by];
        all.iter().all(|v| v.abs() < 1e5).then(|| all.map(|v| v / scale))
    }

    fn point(&self, r: &Record, interruption: bool) -> Point {
        let Some(p) = r.props.as_deref() else { return Point { class: r.class, ..Default::default() } };
        let page = p.named(0xEBF2);
        let mut out = Point { class: r.class, readable: true, page, pos: self.place(p, page), symbol: symbol(p), ..Default::default() };
        if interruption {
            let k = p.fields(TAG);
            (out.name, out.structure) = (name(&k), structure(&k, self.separator.sign));
            if !out.name.is_empty() {
                out.tag = format!("{}-{}", out.structure, out.name);
            }
            out.order = p.int(0xEF75);
        } else {
            out.name = p.text(0xF0FB).unwrap_or_default().to_string();
            out.fields = p.fields(TEXTS);
        }
        out
    }

    /// All definitions of a cable with the same tag are one cable; what the main one does not tell comes from the others.
    fn read_cables(&mut self) {
        let mut ids: HashSet<u32> = HashSet::new();
        for (id, f) in self.functions.iter() {
            if !f.cable.kind.is_empty() || !f.cable.conductors.is_empty() {
                ids.insert(id);
            }
            if f.class == CONDUCTOR {
                ids.extend(f.cable_ref.filter(|&c| c != 0));
            }
        }
        let mut ids: Vec<u32> = ids.into_iter().collect();
        ids.sort_by_key(|&id| (!self.functions.get(id).is_some_and(|f| f.main), id));
        let mut cables: Vec<Cable> = Vec::new();
        let (mut by_tag, mut by_function) = (HashMap::new(), HashMap::new());
        for id in ids {
            let missing = Function::default();
            let f = self.functions.get(id).unwrap_or(&missing);
            let key = if f.tag.is_empty() { format!("#{id}") } else { f.tag.clone() };
            let i = *by_tag.entry(key).or_insert_with(|| {
                cables.push(Cable { tag: f.tag.clone(), readable: f.readable, ..Default::default() });
                cables.len() - 1
            });
            by_function.insert(id, i);
            let c = &mut cables[i];
            c.functions.push(id);
            let data = &f.cable;
            for (to, from) in [(&mut c.kind, &data.kind), (&mut c.conductors, &data.conductors), (&mut c.section, &data.section), (&mut c.voltage, &data.voltage), (&mut c.unit, &data.unit)] {
                if to.is_empty() {
                    to.clone_from(from);
                }
            }
        }
        let mut conductors: Vec<(u32, u32)> = self.functions.iter().filter(|(_, f)| f.class == CONDUCTOR).filter_map(|(id, f)| Some((id, f.cable_ref?))).collect();
        conductors.sort_unstable();
        for (id, cable) in conductors {
            if let Some(&i) = by_function.get(&cable) {
                cables[i].conductor_ids.push(id);
            }
        }
        self.cables = cables;
    }
}

/// The texts of the project by the number of their property.
fn info(data: &[u8]) -> BTreeMap<String, String> {
    fn add(e: &openecraft_parts::xml::Element, out: &mut BTreeMap<String, String>) {
        let text = e.text.trim();
        if let Some(id) = e.attribute("id").filter(|id| !id.is_empty() && !text.is_empty() && matches!(e.attribute("index"), None | Some("0" | ""))) {
            out.entry(id.to_string()).or_insert_with(|| text.to_string());
        }
        e.children.iter().for_each(|c| add(c, out));
    }
    let mut out = BTreeMap::new();
    if let Ok(root) = openecraft_parts::xml::parse(&decoded(data)) {
        add(&root, &mut out);
    }
    out
}

/// A text file in UTF-8 or UTF-16.
fn decoded(data: &[u8]) -> String {
    let wide = |of: fn([u8; 2]) -> u16| String::from_utf16_lossy(&data[2..].chunks_exact(2).map(|c| of([c[0], c[1]])).collect::<Vec<_>>());
    match data {
        [0xFF, 0xFE, ..] => wide(u16::from_le_bytes),
        [0xFE, 0xFF, ..] => wide(u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(data).into_owned(),
    }
}

/// The text shown of one in several languages (`de_DE@Text;en_US@…;`, `??_??@…` in any): that of the language, else the
/// German one, that for all or the first. `;;` and `@@` are `;` and `@`, `{{…}}` marks what is not translated.
pub fn in_language(text: &str, language: Option<&str>) -> String {
    // `##_##` stands for any language too.
    let any = text.replace("##_##@", "??_??@");
    let parts = openecraft_parts::written_entries(&any);
    let of = |l: &str| parts.iter().find(|p| p.0 == l).map(|p| p.1.as_str());
    let shown = language.and_then(of).filter(|t| !t.trim().is_empty());
    let shown = shown.or_else(|| of("de_DE")).or_else(|| of("??_??")).or(parts.first().map(|p| p.1.as_str()));
    let text = shown.map_or_else(|| text.to_string(), |t| t.replace(";;", ";").replace("@@", "@"));
    let (mut out, mut rest) = (String::new(), text.as_str());
    while let Some((before, (inner, after))) = rest.split_once("{{").and_then(|(before, behind)| Some((before, behind.split_once("}}")?))) {
        out.push_str(before);
        out.push_str(inner);
        rest = after;
    }
    out + rest
}

/// Where an object belongs: the parts of its tag in front of the device.
pub fn structure(k: &Fields, sign: bool) -> String {
    let mut out = String::new();
    for (base, mark) in LEVELS {
        for n in (base..base + 10).filter(|&n| !k.text(n).is_empty()) {
            out.push_str(if n == base || sign { mark } else { "." });
            out.push_str(k.text(n));
        }
    }
    out
}

/// A device below another one (`-K1-S1`).
fn below(k: &Fields) -> String {
    let name = [20016, 20017, 20018].map(|n| k.text(n)).concat();
    match (name.is_empty(), k.text(20019)) {
        (true, _) => String::new(),
        (_, "") => format!("-{name}"),
        (_, sub) => format!("-{name}.{sub}"),
    }
}

fn counter(k: &Fields) -> String {
    Some(k.text(20015)).filter(|t| !t.is_empty()).map(|t| format!(".{t}")).unwrap_or_default()
}

/// The name of an object without its structure.
fn name(k: &Fields) -> String {
    [20012, 20013, 20014].map(|n| k.text(n)).concat() + &counter(k) + &below(k)
}

/// The whole tag.
pub fn tag(k: &Fields, sign: bool) -> String {
    let mut out = structure(k, sign);
    if !k.text(20013).is_empty() || !k.text(20014).is_empty() {
        out += "-";
        out += &[20012, 20013, 20014].map(|n| k.text(n)).concat();
    }
    out + &counter(k) + &below(k)
}

fn either_filled<'a>(a: &'a str, b: &'a str) -> &'a str {
    if a.is_empty() {
        b
    } else {
        a
    }
}

fn whole(text: &str) -> Option<i64> {
    text.trim().parse().ok().filter(|_| !text.trim().starts_with('+'))
}

/// The scale of a page; a text that is none is returned.
fn scale(text: &str) -> (f64, Option<String>) {
    if text.is_empty() {
        return (1.0, None);
    }
    match text.trim().replace(',', ".").parse::<f64>() {
        Ok(0.0) => (1.0, None),
        Ok(s) if s.is_finite() && s > 0.0 => (s, None),
        _ => (1.0, Some(text.chars().take(40).collect())),
    }
}

/// The count of a part.
pub fn count(text: &str) -> (u32, Count) {
    let text = text.trim();
    if text.is_empty() {
        return (1, Count::Missing);
    }
    match text.replace(',', ".").parse::<f64>() {
        Ok(0.0) => (0, Count::Zero),
        Ok(n) if n < 0.0 || !n.is_finite() || n > f64::from(u32::MAX) => (1, Count::Odd),
        Ok(n) if n.fract() != 0.0 => (1, Count::Fraction),
        Ok(n) => (n as u32, Count::Whole),
        Err(_) => (1, Count::Odd),
    }
}

fn definition(p: &[Prop]) -> Definition {
    (p.int(0xEFC5), p.int(0xEFC6), p.int(0xEFC7))
}

pub(crate) fn symbol(p: &[Prop]) -> SymbolRef {
    SymbolRef { library: p.int(0xEF4D), symbol: p.int(0xEF4E), variant: p.int(0xEF4F) }
}

/// The names of the connection points.
fn pins(p: &[Prop]) -> Vec<String> {
    let single: Vec<String> = p.iter().filter(|q| q.id == 0xEB19).filter_map(|q| if let Value::Text(t) = &q.value { Some(t.clone()) } else { None }).collect();
    if !single.is_empty() {
        return single;
    }
    p.iter().find_map(|q| if let Value::Texts(t) = &q.value { Some(t.clone()) } else { None }).unwrap_or_default()
}

/// The objects a property names, each once.
fn all_named(p: &[Prop], id: u16, class: Option<u16>) -> Vec<u32> {
    let mut out = Vec::new();
    for q in p.iter().filter(|q| q.id == id) {
        if let Value::Ref(c, id) | Value::RefWith(c, id, _) = q.value {
            if class.is_none_or(|k| k == c) && !out.contains(&id) {
                out.push(id);
            }
        }
    }
    out
}

/// The conductors of a connection: one, or a list of several.
fn conductors(p: &[Prop]) -> Vec<u32> {
    let mut out = all_named(p, 0xEB33, None);
    for (class, id) in p.iter().filter_map(|q| if let Value::Refs(all) = &q.value { Some(all) } else { None }).flatten() {
        if *class == CONDUCTOR && !out.contains(id) {
            out.push(*id);
        }
    }
    out
}

fn end(p: &[Prop], object: u16, pin: u16) -> Option<End> {
    let (Value::Ref(class, id) | Value::RefWith(class, id, _)) = *p.value(object)? else { return None };
    let kind = match class {
        POTENTIAL => EndKind::Potential,
        INTERRUPTION => EndKind::Interruption,
        // Both are in the table of functions.
        FUNCTION | CONDUCTOR => EndKind::Function,
        _ => EndKind::Other(class),
    };
    Some(match p.value(pin) {
        None => End { kind, id, pin: 0 },
        Some(Value::Int(pin)) => End { kind, id, pin: *pin },
        Some(_) => End { kind: EndKind::Unknown, id, pin: 0 },
    })
}

fn connection(r: &Record) -> Connection {
    let Some(p) = r.props.as_deref() else { return Connection::default() };
    let e = p.fields(TEXTS);
    Connection {
        readable: true,
        page: p.named(0xEB2A).filter(|&id| id != 0).or_else(|| p.named(0xEBF2)),
        ends: [end(p, 0xEB2B, 0xEB2C), end(p, 0xEB2E, 0xEB2F)],
        texts: [0xFA03, 0xFA04].map(|id| p.text(id).map(String::from)),
        color: e.text(31004).into(),
        section: e.text(31002).into(),
        section_unit: e.text(31059).into(),
        potential_kind: e.text(31006).into(),
        potential: e.trimmed(33000),
        length: e.trimmed(31000),
        number: e.trimmed(31011),
        belongs_to: e.text(31142).into(),
        conductor: p.named(0xEB33),
        conductors: conductors(p),
        points: all_named(p, 0xEB36, Some(POTENTIAL)),
        definition: definition(p),
    }
}
