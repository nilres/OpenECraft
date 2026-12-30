//! The symbol libraries of a project (`*.sdb`): symbols, their variants with connection points, and their drawing.

#[cfg(test)]
mod tests;

use crate::archive::Files;
use crate::eod::{Kind, Kinds, Prop, Reader, Record, Stored, Table, Value};
use crate::project::{Definition, Props, SymbolRef};
use std::collections::{HashMap, HashSet};
use std::f64::consts::{PI, TAU};

/// Properties of drawings: their kinds are known.
const KINDS: [(u16, Kind); 35] = [
    (0xEC73, Kind::Point),
    (0xEC74, Kind::Point),
    (0xEC89, Kind::F64),
    (0xEC8A, Kind::F64),
    (0xEC8B, Kind::Point),
    (0xEC8C, Kind::Point),
    (0xEC8D, Kind::F64),
    (0xEC8E, Kind::U8),
    (0xEC00, Kind::U8),
    (0xECCD, Kind::Point),
    (0xF0D3, Kind::Point),
    (0xF0D4, Kind::Point),
    (0xF0D5, Kind::F64),
    (0xEC5F, Kind::Text),
    (0xEC5A, Kind::U16),
    (0xEBFE, Kind::F64),
    (0xEBFF, Kind::I32),
    (0xEE21, Kind::F64),
    (0xEE22, Kind::F64),
    (0xEE25, Kind::U16),
    (0xEE26, Kind::U8),
    (0xEE27, Kind::F64),
    (0xEE28, Kind::F64),
    (0xED95, Kind::Ref),
    (0xED96, Kind::U8),
    (0xED97, Kind::U16),
    (0xEDBE, Kind::Point),
    (0xEDBF, Kind::U8),
    (0xEDBD, Kind::Object),
    (0xEB51, Kind::Text),
    (0xEB52, Kind::U16),
    (0xEF4D, Kind::U16),
    (0xEF4E, Kind::U16),
    (0xEF4F, Kind::U8),
    (0xECCF, Kind::U8),
];
/// Libraries every project has come first.
const FIRST: [&str; 4] = ["special.sdb", "iec_symbol.sdb", "iec_single_symbol.sdb", "graphics.sdb"];
/// Classes of the objects a drawing belongs to.
const SYMBOL: u16 = 20;
const VARIANT: u16 = 45;
const POINT: u16 = 48;
/// Direction of a connection point without one: down.
const DOWN: i64 = 4;

/// The kinds of the properties of drawings.
pub fn drawing_kinds() -> Kinds {
    KINDS.into_iter().chain([(0xECD0, Kind::U8)]).collect()
}

/// A line, arc or outline of a drawing, y up. Angles against the clock, a whole circle from 0 to 0.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Line([(f64, f64); 2]),
    Path(Vec<(f64, f64)>, bool),
    Arc { center: (f64, f64), radius: f64, from: f64, to: f64 },
}

/// A connection point of a variant: its place from the insertion point and its direction (1 up, 2 right, 4 down, 8 left).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pin {
    pub pos: (f64, f64),
    pub direction: i64,
}

/// A variant of a symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Variant {
    /// Index in [`Libraries::all`].
    pub library: usize,
    pub symbol: u32,
    pub id: u32,
}

/// A symbol library.
pub struct Library<'a> {
    /// Name with its ending, lower case.
    pub name: String,
    symbols: Table,
    by_number: HashMap<i64, u32>,
    variants: HashMap<u32, Stored<'a>>,
    /// The variant with a number of a symbol.
    of_symbol: HashMap<(u32, i64), u32>,
    /// The objects of the drawing of each variant.
    drawing: HashMap<u32, Vec<Stored<'a>>>,
    /// Variants that cannot be read.
    pub damaged: usize,
}

/// The libraries of a project.
pub struct Libraries<'a> {
    pub all: Vec<Library<'a>>,
    reader: Reader<'a>,
    /// Which library a number in functions means.
    assigned: HashMap<i64, usize>,
}

impl<'a> Libraries<'a> {
    pub fn read(files: &'a Files, folder: &str) -> Libraries<'a> {
        let folder = folder.to_lowercase();
        let mut reader = Reader::new(files).with_kinds(&drawing_kinds());
        let mut names: Vec<String> = files.paths().filter_map(|p| Some(p.strip_prefix(&folder)?.split_once('/')?.0.to_string())).filter(|n| n.ends_with(".sdb")).collect();
        names.dedup();
        names.sort_by_key(|n| (FIRST.iter().position(|f| f == n).unwrap_or(FIRST.len()), n.clone()));
        let all = names.into_iter().map(|name| library(&mut reader, &folder, name)).collect();
        Libraries { all, reader, assigned: HashMap::new() }
    }

    /// Finds out which library a number in functions means: it is not stored. The one whose symbols with the numbers
    /// of the functions have the same definitions.
    pub fn assign(&mut self, functions: impl Iterator<Item = (SymbolRef, Definition)>) {
        let mut hits: HashMap<i64, Vec<(usize, usize)>> = HashMap::new();
        for (symbol, definition) in functions {
            let Some(number) = symbol.symbol else { continue };
            let hits = hits.entry(symbol.library.unwrap_or_default()).or_default();
            for (i, l) in self.all.iter().enumerate() {
                let Some(p) = l.by_number.get(&number).and_then(|&id| l.symbols.get(id)?.props.as_deref()) else { continue };
                let points = if (p.int(0xEFC5), p.int(0xEFC6)) == (definition.0, definition.1) { 6 } else { 1 };
                match hits.iter_mut().find(|h| h.0 == i) {
                    Some(h) => h.1 += points,
                    None => hits.push((i, points)),
                }
            }
        }
        // Of those with as many hits the first one found.
        self.assigned = hits.into_iter().filter_map(|(n, h)| Some((n, h.iter().rev().max_by_key(|h| h.1)?.0))).collect();
    }

    /// Takes the libraries with these names for the numbers.
    pub(crate) fn assign_names(&mut self, names: &std::collections::BTreeMap<i64, String>) {
        let place = |name: &str| self.all.iter().position(|l| l.name == format!("{}.sdb", name.to_lowercase()));
        self.assigned = names.iter().filter_map(|(&n, name)| Some((n, place(name)?))).collect();
    }

    pub fn assigned(&self, library: i64) -> Option<usize> {
        self.assigned.get(&library).copied()
    }

    /// The variant an object is drawn with.
    pub fn variant(&self, symbol: SymbolRef) -> Option<Variant> {
        let library = self.assigned(symbol.library.unwrap_or_default())?;
        let l = &self.all[library];
        let id = *l.by_number.get(&symbol.symbol?)?;
        let number = symbol.variant.unwrap_or_default();
        let variant = Variant { library, symbol: id, id: *l.of_symbol.get(&(id, number))? };
        // The index comes from the bytes; where the properties can be read they have to say the same.
        let p = self.props(variant);
        let same = p.named(0xED95).is_none_or(|s| s == id && p.int(0xED96).unwrap_or_default() == number);
        same.then_some(variant)
    }

    /// Whether a variant shows an image of the contacts of its device.
    pub(crate) fn has_contact_image(&self, v: Variant) -> bool {
        has_contact_image(&self.props(v))
    }

    fn props(&self, v: Variant) -> Vec<Prop> {
        self.all[v.library].variants.get(&v.id).and_then(|s| self.reader.props("Variant.eod", s)).unwrap_or_default()
    }

    fn symbol(&self, v: Variant) -> Option<&[Prop]> {
        self.all[v.library].symbols.get(v.symbol)?.props.as_deref()
    }

    /// The name of the symbol.
    pub fn name(&self, v: Variant) -> String {
        self.symbol(v).and_then(|p| p.text(0xEB51)).filter(|n| !n.is_empty()).map_or(v.symbol.to_string(), String::from)
    }

    /// The connection points in their order; a symbol without one has one at its insertion point.
    pub fn pins(&self, v: Variant) -> Vec<Pin> {
        let mut out = own_points(&self.props(v));
        if out.is_empty() {
            out.push(Pin { pos: (0.0, 0.0), direction: DOWN });
        }
        out
    }

    /// The connection points as the bytes of the variant say, those without a direction (0) too: also of variants whose
    /// properties cannot be read as a whole, as those of corners and T-pieces.
    pub fn points(&self, v: Variant) -> Option<Vec<Pin>> {
        let stored = self.all[v.library].variants.get(&v.id)?;
        let bytes = stored.bytes()?;
        let mark = [stored.number(0xED97), POINT.to_le_bytes()].concat();
        let starts: Vec<usize> = bytes.windows(4).enumerate().filter(|(_, w)| *w == mark).map(|(i, _)| i + 4).collect();
        let ends = starts.iter().skip(1).copied().chain([bytes.len()]);
        let find = |part: &[u8], property: u16| part.windows(2).position(|w| w == stored.number(property)).map(|i| i + 2);
        let float = |b: &[u8]| b.try_into().map(f64::from_le_bytes).unwrap_or_default();
        Some(starts.iter().zip(ends).map(|(&from, to)| {
            let part = &bytes[from..to];
            let pos = find(part, 0xEDBE).and_then(|i| part.get(i..i + 16)).map_or((0.0, 0.0), |b| (float(&b[..8]), float(&b[8..])));
            Pin { pos, direction: find(part, 0xEDBF).and_then(|i| part.get(i)).copied().unwrap_or_default().into() }
        }).collect())
    }

    /// The objects of the drawing of a variant and how many cannot be read.
    pub fn drawing(&self, v: Variant) -> (Vec<Record>, usize) {
        let (mut out, mut unreadable) = (Vec::new(), 0);
        for s in self.all[v.library].drawing.get(&v.id).into_iter().flatten() {
            match self.reader.props("Instance.eod", s) {
                None => unreadable += 1,
                Some(p) if matches!(p.value(0xEBF1), Some(Value::Ref(VARIANT, id)) if *id == v.id) => out.push(Record { id: s.id, class: s.class, props: Some(p) }),
                Some(_) => {}
            }
        }
        (out, unreadable)
    }

    /// The lines of the drawing of a variant.
    pub fn shapes(&self, v: Variant) -> Vec<Shape> {
        self.drawing(v).0.iter().filter_map(|r| shape(r.class, r.props.as_deref()?)).collect()
    }
}

fn library<'a>(reader: &mut Reader<'a>, folder: &str, name: String) -> Library<'a> {
    let path = |table: &str| format!("{folder}{name}/{table}.eod");
    let symbols = reader.table(&path("symbol"));
    let by_number = symbols.records.iter().filter_map(|r| Some((r.props.as_deref()?.int(0xEB52).unwrap_or_default(), r.id))).collect();
    let (mut variants, mut of_symbol, mut damaged) = (HashMap::new(), HashMap::new(), 0);
    for s in reader.stored(&path("variant")) {
        let index = s.bytes().and_then(|b| index(&s, b));
        damaged += usize::from(index.is_none());
        if let Some(key) = index {
            of_symbol.entry(key).or_insert(s.id);
        }
        if s.bytes().is_some() {
            variants.insert(s.id, s);
        }
    }
    let mut drawing: HashMap<u32, Vec<Stored>> = HashMap::new();
    for s in reader.stored(&path("instance")) {
        if let Some(owner) = s.bytes().and_then(|b| reference(&s, b, 0xEBF1, VARIANT)).map(|(_, id)| id) {
            drawing.entry(owner).or_default().push(s);
        }
    }
    Library { name, symbols, by_number, variants, of_symbol, drawing, damaged }
}

/// Whether the object of a function or variant has the place of an image of contacts.
pub(crate) fn has_contact_image(p: &[Prop]) -> bool {
    p.iter().any(|q| q.id == 0xEA65 && matches!(q.value, Value::Object(100, _)))
}

/// Where in the bytes of an object a property names one of this class, and which.
fn reference(s: &Stored, bytes: &[u8], property: u16, class: u16) -> Option<(usize, u32)> {
    let (n, c) = (s.number(property), class.to_le_bytes());
    let at = bytes.windows(4).position(|w| w == [n[0], n[1], c[0], c[1]])?;
    let id = bytes.get(at + 4..at + 10)?;
    Some((at, u32::from_le_bytes([id[0], id[1], id[2], id[3]])))
}

/// The symbol and the number of a variant from its bytes: that of some cannot be read as a whole.
fn index(s: &Stored, bytes: &[u8]) -> Option<(u32, i64)> {
    let (at, symbol) = reference(s, bytes, 0xED95, SYMBOL)?;
    let number = (bytes[at + 8..at + 10] == s.number(0xED96)).then(|| bytes.get(at + 10)).flatten();
    Some((symbol, number.copied().unwrap_or_default().into()))
}

/// The connection points an object has itself: a variant, or a line drawn between two places.
pub(crate) fn own_points(p: &[Prop]) -> Vec<Pin> {
    let objects = p.iter().filter(|q| q.id == 0xEDBD).filter_map(|q| if let Value::Object(_, o) = &q.value { Some(o.as_slice()) } else { None });
    std::iter::once(p).chain(objects).filter_map(pin).collect()
}

fn pin(p: &[Prop]) -> Option<Pin> {
    let direction = p.int(0xEDBF).filter(|&d| d != 0);
    match p.value(0xEDBE) {
        Some(Value::Point(x, y)) => Some(Pin { pos: (*x, *y), direction: direction.unwrap_or(DOWN) }),
        _ => direction.map(|direction| Pin { pos: (0.0, 0.0), direction }),
    }
}

fn point(p: &[Prop], id: u16) -> Option<(f64, f64)> {
    match p.value(id)? {
        Value::Point(x, y) => Some((*x, *y)),
        _ => None,
    }
}

/// The line, arc or outline an object of a drawing is.
pub fn shape(class: u16, p: &[Prop]) -> Option<Shape> {
    match class {
        31 => Some(Shape::Line([point(p, 0xEC73)?, point(p, 0xEC74)?])),
        32 => arc(p),
        34 | 44 => {
            let points = p.iter().filter(|q| q.id == 0xECCD).filter_map(|q| if let Value::Point(x, y) = q.value { Some((x, y)) } else { None });
            path(points.collect(), class == 44)
        }
        89 | 128 => {
            let (a, b) = (point(p, 0xF0D3)?, point(p, 0xF0D4)?);
            let (sin, cos) = p.float(0xF0D5).unwrap_or_default().sin_cos();
            let turned = |x: f64, y: f64| (a.0 + (x - a.0) * cos - (y - a.1) * sin, a.1 + (x - a.0) * sin + (y - a.1) * cos);
            Some(Shape::Path(vec![a, turned(b.0, a.1), turned(b.0, b.1), turned(a.0, b.1)], true))
        }
        _ => None,
    }
}

/// A line through points, or the curve with these as end and control points.
pub(crate) fn path(mut points: Vec<(f64, f64)>, curved: bool) -> Option<Shape> {
    if let (true, &[a, b, c, d]) = (curved, &points[..]) {
        points = (0..=12).map(|k| f64::from(k) / 12.0).map(|t| curve([a, b, c, d], t)).collect();
    }
    let (first, last) = (points.first()?, points.last()?);
    let closed = points.len() > 2 && (first.0 - last.0).hypot(first.1 - last.1) < 1e-6;
    (points.len() > 1).then_some(Shape::Path(points, closed))
}

/// A point of a curve with two control points.
fn curve([a, b, c, d]: [(f64, f64); 4], t: f64) -> (f64, f64) {
    let u = 1.0 - t;
    let at = |a: f64, b: f64, c: f64, d: f64| u.powi(3) * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t.powi(3) * d;
    (at(a.0, b.0, c.0, d.0), at(a.1, b.1, c.1, d.1))
}

/// An arc, circle or ellipse: its center, the first half-axis from there, the angles from this axis (both 0: all of it)
/// and the second half-axis for the first one.
fn arc(p: &[Prop]) -> Option<Shape> {
    let center = match p.value(0xEC8B) {
        None => (0.0, 0.0),
        Some(_) => point(p, 0xEC8B)?,
    };
    let axis = point(p, 0xEC8C)?;
    let radius = axis.0.hypot(axis.1);
    if !(radius > 1e-9 && radius < 1e6) {
        return None;
    }
    let mut from = p.float(0xEC89).unwrap_or_default();
    let mut span = (p.float(0xEC8A).unwrap_or_default() - from).rem_euclid(TAU);
    let whole = span < 1e-6 || TAU - span < 1e-6;
    let ratio = p.float(0xEC8D).filter(|q| *q > 0.0 && (q - 1.0).abs() > 1e-6);
    if let Some(ratio) = ratio {
        if whole {
            (from, span) = (0.0, TAU);
        }
        let steps = ((span / (PI / 16.0)) as u32).max(6);
        let at = |k: u32| {
            let (sin, cos) = (from + span * f64::from(k) / f64::from(steps)).sin_cos();
            (center.0 + axis.0 * cos - axis.1 * ratio * sin, center.1 + axis.1 * cos + axis.0 * ratio * sin)
        };
        return Some(Shape::Path((0..=steps).map(at).collect(), whole));
    }
    if whole {
        return Some(Shape::Arc { center, radius, from: 0.0, to: 0.0 });
    }
    let from = (axis.1.atan2(axis.0) + from).rem_euclid(TAU);
    Some(Shape::Arc { center, radius, from, to: from + span })
}

/// All variants functions and points of a project are drawn with.
pub fn used(libraries: &Libraries, symbols: impl Iterator<Item = SymbolRef>) -> HashMap<SymbolRef, Variant> {
    let all: HashSet<SymbolRef> = symbols.collect();
    all.into_iter().filter_map(|s| Some((s, libraries.variant(s)?))).collect()
}
