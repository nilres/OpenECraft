//! The drawing of a page (`Content.DrawingObject`): a stream of objects as the archives of MFC write them.
//!
//! The tags of such an archive are documented: `0xffff` brings a new class with its schema and name, `0x8000 | n` an
//! object of class `n`, a smaller number an object read before, `0x7fff` a longer one. What the objects of each class
//! hold was found in example files: an unknown class, or bytes that are left, is an error, never half a page.

use openecraft_i18n::{tr, tr_fmt};
use std::rc::Rc;

#[cfg(test)]
mod tests;

/// Bytes before the first object.
const HEADER: usize = 0x28;
const MOST_NESTED: usize = 64;
/// Schemas from which on objects have more fields.
const MORE: u16 = 0x18;
const COUNTERS: u16 = 0x1a;
const DOUBLES: u16 = 0x20;

/// A value of a setting or property.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Value {
    #[default]
    None,
    Number(f64),
    Text(String),
}

impl Value {
    pub fn number(&self) -> Option<f64> {
        if let Value::Number(n) = self { Some(*n) } else { None }
    }
}

/// How a line is drawn: width in thousandths of a millimetre, style (0 solid, 1 dashed, 2 dotted, 3 and 4 with dots
/// between dashes, 5 none) and colour (`0x00BBGGRR`), as Windows has them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pen {
    pub width: u16,
    pub style: u16,
    pub colour: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Text {
    pub text: String,
    pub at: [f64; 2],
    pub height: f64,
    pub angle: f64,
    /// Width of the letters (1: as the font has them), a second factor, and how it is aligned, as the file has it.
    pub stretch: f64,
    pub slant: f64,
    pub flags: u16,
    pub colour: i32,
    /// In the languages of the project.
    pub translations: Vec<String>,
}

/// What a wire carries where it is not in the tables: number of its connection and target, and texts
/// (cross-section, colour, wire number, type, signal, potential).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WireData {
    pub connection: u32,
    pub target: u32,
    pub texts: Vec<String>,
    pub colour: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Kind {
    #[default]
    Group,
    Symbol { name: String, at: [f64; 2] },
    Line { pen: Pen, points: [[f64; 2]; 2] },
    Text(Box<Text>),
    /// A connection point: the number of its `Connection`, 0 where it has none.
    Connection { at: [f64; 2], counter: u32, name: String },
    Contact { at: [f64; 2] },
    Point { at: [f64; 2] },
    Wire(WireData),
    /// Values: angle, centre, half axes, first and last angle, two more.
    Ellipse { pen: Pen, filled: Option<u32>, values: [f64; 8] },
    /// The brush: 0 fills, 1 is hollow, others hatch.
    Area { shape: Area, pen: Pen, brush: u32, fill: u32, points: Vec<[f64; 2]>, apart: f64 },
    Image { rect: [f64; 4], path: String, format: u32, data: Vec<u8> },
    Property(Value),
    Strings(Vec<String>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Area {
    Polygon,
    Polyline,
    Background,
    Hatch,
    Spline,
    Bezier,
    DoublePolyline,
}

/// An object of a drawing with what belongs to it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Object {
    /// What it is for: the kind of a component, the number of a text.
    pub key: Option<u32>,
    pub layer: u16,
    pub scale: f64,
    /// The number of its `Component`, where it is one (the style of the pen of a line).
    pub component: u16,
    pub kind: Kind,
    pub children: Vec<Rc<Object>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    pub rect: [f64; 4],
    pub name: String,
    pub columns: Vec<String>,
    pub rows: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Drawing {
    pub schema: u16,
    pub objects: Vec<Rc<Object>>,
    /// Settings by their number: 20002 and 20003 are the width and height of the sheet, 20005 its scale.
    pub settings: Vec<(u32, Value)>,
    pub sections: Vec<Section>,
}

impl Drawing {
    pub fn setting(&self, key: u32) -> Option<f64> {
        self.settings.iter().rfind(|s| s.0 == key)?.1.number()
    }
}

/// What the field of a page holds that is no drawing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Other {
    Empty,
    /// An embedded document of another program.
    Document,
    Packed,
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// No drawing at all.
    Other(Other),
    /// Not as drawings are known to be, with the class and place where.
    Broken(String),
}

impl From<String> for Error {
    fn from(why: String) -> Error {
        Error::Broken(why)
    }
}

type Res<T> = Result<T, String>;

/// Everything an archive may hold.
enum Node {
    None,
    Class(String),
    /// Being read: nothing may refer to it yet.
    Open,
    Object(Rc<Object>),
    /// What a key belongs to.
    Keyed(Vec<Rc<Object>>),
    List(Rc<Vec<Rc<Node>>>),
    Setting(u32, Value),
    Section(Section),
    /// The head of a column or row, by its name.
    Cell(String),
    Strings(Vec<String>),
    Passed,
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
    known: Vec<Rc<Node>>,
    depth: usize,
    schema: u16,
}

macro_rules! numbers {
    ($($name:ident: $t:ty),*) => { $(fn $name(&mut self) -> Res<$t> {
        self.array().map(<$t>::from_le_bytes)
    })* };
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Res<&'a [u8]> {
        let taken = self.at.checked_add(n).and_then(|end| self.data.get(self.at..end)).ok_or(tr("the data ends too early"))?;
        self.at += n;
        Ok(taken)
    }

    fn array<const N: usize>(&mut self) -> Res<[u8; N]> {
        self.take(N)?.try_into().map_err(|_| tr("the data ends too early").into())
    }

    numbers!(u8: u8, u16: u16, i16: i16, u32: u32, i32: i32, f32: f32, f64: f64);

    fn single(&mut self) -> Res<f64> {
        self.f32().map(f64::from)
    }

    /// A number that newer files write longer.
    fn real(&mut self) -> Res<f64> {
        if self.schema >= DOUBLES { self.f64() } else { self.single() }
    }

    fn point(&mut self) -> Res<[f64; 2]> {
        Ok([self.f64()?, self.f64()?])
    }

    fn count(&mut self) -> Res<usize> {
        let n = self.u16()?;
        Ok(if n == u16::MAX { self.u32()? as usize } else { n.into() })
    }

    fn text(&mut self) -> Res<String> {
        let mut wide = false;
        let n = loop {
            match self.u8()? {
                0xff => match self.u16()? {
                    0xfffe => wide = true,
                    0xffff => break self.u32()? as usize,
                    n => break n.into(),
                },
                n => break n.into(),
            }
        };
        if wide {
            return Ok(utf16(self.take(n.checked_mul(2).ok_or(tr("a text that is too long"))?)?));
        }
        Ok(self.take(n)?.iter().map(|&b| western(b)).collect())
    }

    fn texts(&mut self, n: usize) -> Res<Vec<String>> {
        (0..n).map(|_| self.text()).collect()
    }

    fn variant(&mut self) -> Res<Value> {
        Ok(Value::Number(match self.u16()? {
            0 | 1 => return Ok(Value::None),
            2 | 0x0b => self.i16()?.into(),
            3 | 0x16 => self.i32()?.into(),
            4 => self.single()?,
            5 | 7 => self.f64()?,
            8 => {
                let n = self.u32()? as usize;
                return Ok(Value::Text(utf16(self.take(n)?)));
            }
            0x11 => self.u8()?.into(),
            0x12 => self.u16()?.into(),
            0x13 | 0x17 => self.u32()?.into(),
            t => return Err(tr_fmt!("a value of type {}", t)),
        }))
    }

    /// The next object, or the one it refers to.
    fn node(&mut self) -> Res<Rc<Node>> {
        let start = self.at;
        let (class, number) = match self.u16()? {
            0x7fff => {
                let n = self.u32()?;
                (n >> 31 != 0, Some((n & 0x7fff_ffff) as usize))
            }
            0xffff => (true, None),
            n => (n & 0x8000 != 0, Some(usize::from(n & 0x7fff))),
        };
        if !class {
            return match self.known.get(number.unwrap_or_default()) {
                Some(n) if !matches!(**n, Node::Class(_) | Node::Open) => Ok(n.clone()),
                _ => Err(tr_fmt!("a reference to no object at {}", format!("{start:#x}"))),
            };
        }
        let name = match number.map(|n| self.known.get(n).map(|k| &**k)) {
            Some(Some(Node::Class(name))) => name.clone(),
            Some(_) => return Err(tr_fmt!("a reference to no class at {}", format!("{start:#x}"))),
            None => {
                let schema = self.u16()?;
                // The first class says how old the file is.
                if self.schema == 0 {
                    self.schema = schema;
                }
                let n = self.u16()?.into();
                let name = String::from_utf8_lossy(self.take(n)?).into_owned();
                self.known.push(Rc::new(Node::Class(name.clone())));
                name
            }
        };
        let place = self.known.len();
        self.known.push(Rc::new(Node::Open));
        self.depth += 1;
        if self.depth > MOST_NESTED {
            return Err(tr_fmt!("objects nested too deep at {}", format!("{start:#x}")));
        }
        // The innermost object says where it is.
        let node = self.object(&name).map_err(|e| if e.contains(" (in ") { e } else { format!("{e} (in {name} from {start:#x}, at {:#x}, schema {:#x})", self.at, self.schema) })?;
        self.depth -= 1;
        let node = Rc::new(node);
        self.known[place] = node.clone();
        Ok(node)
    }

    fn list(&mut self, n: usize) -> Res<Vec<Rc<Node>>> {
        (0..n).map(|_| self.node()).collect()
    }

    /// Layer and scale.
    fn head(&mut self) -> Res<Object> {
        let out = Object { layer: self.u16()?, scale: self.real()?, ..Default::default() };
        if self.schema >= MORE {
            self.u8()?;
        }
        Ok(out)
    }

    fn drawn(&mut self) -> Res<(Object, u16)> {
        let mut out = self.head()?;
        out.component = self.u16()?;
        Ok((out, self.u16()?))
    }

    fn finish(&mut self, mut out: Object, kind: Kind) -> Res<Node> {
        out.kind = kind;
        let inner = self.node()?;
        self.u32()?;
        children(&inner, None, &mut out.children);
        Ok(Node::Object(Rc::new(out)))
    }

    fn area(&mut self, shape: Area) -> Res<Node> {
        let (o, width) = self.drawn()?;
        let [colour, brush, fill, _] = [self.u32()?, self.u32()?, self.u32()?, self.u32()?];
        let pen = Pen { width, style: o.component, colour };
        let points = (0..self.u16()?).map(|_| self.point()).collect::<Res<_>>()?;
        let apart = if shape == Area::DoublePolyline { self.f64()? } else { 0.0 };
        self.finish(o, Kind::Area { shape, pen, brush, fill, points, apart })
    }

    fn letters(&mut self) -> Res<Node> {
        let (o, _) = self.drawn()?;
        self.u32()?;
        let mut t = Text { text: self.text()?, ..Default::default() };
        t.at = self.point()?;
        if self.schema >= DOUBLES {
            [t.height, t.stretch, t.slant, t.angle] = [self.f64()?, self.f64()?, self.f64()?, self.f64()?];
        } else {
            t.height = self.single()?;
            // (In hundredths and tenths of a degree.)
            [t.stretch, t.slant, t.angle] = [f64::from(self.u16()?) / 100.0, f64::from(self.u16()?) / 100.0, f64::from(self.u16()?) / 10.0];
        }
        t.flags = self.u16()?;
        self.real()?;
        if matches!(*self.node()?, Node::None) {
            self.u32()?;
        }
        if self.schema >= MORE {
            if let Node::Strings(texts) = &*self.node()? {
                t.translations.clone_from(texts);
            }
            t.colour = self.i32()?;
            self.u32()?;
        } else {
            self.u16()?;
        }
        if self.schema >= DOUBLES {
            self.u32()?;
        }
        self.finish(o, Kind::Text(t.into()))
    }

    fn connection(&mut self) -> Res<Node> {
        if self.schema < COUNTERS {
            let o = Object { layer: self.u16()?, scale: self.single()?, ..Default::default() };
            let at = self.point()?;
            self.take(4 + 2 + 2 + 5 * 4)?;
            return self.finish(o, Kind::Connection { at, counter: 0, name: String::new() });
        }
        let (o, _) = self.drawn()?;
        self.take(4 * 4)?;
        let at = self.point()?;
        self.real()?;
        let kind = Kind::Connection { at, counter: self.u32()?, name: self.text()? };
        self.finish(o, kind)
    }

    fn wire(&mut self) -> Res<Node> {
        let o = self.head()?;
        let mut w = WireData { connection: self.u32()?, target: self.u32()?, ..Default::default() };
        self.take(4 + 4 + 2)?;
        w.texts = self.texts(6)?;
        self.u16()?;
        w.colour = self.i32()?;
        self.take(3 * 4)?;
        if self.schema >= COUNTERS {
            self.take(3 * 4)?;
            self.text()?;
        }
        self.finish(o, Kind::Wire(w))
    }

    fn ellipse(&mut self) -> Res<Node> {
        let (o, width) = self.drawn()?;
        let pen = Pen { width, style: o.component, colour: self.u32()? };
        let filled = if self.schema >= MORE { Some(self.u32()?) } else { None };
        let mut values = [0.0; 8];
        // Older files have no angle, and shorter numbers behind the centre.
        for (i, v) in values.iter_mut().enumerate().skip(usize::from(self.schema < MORE)) {
            *v = if i < 3 { self.f64()? } else { self.real()? };
        }
        self.finish(o, Kind::Ellipse { pen, filled, values })
    }

    fn image(&mut self) -> Res<Node> {
        let o = self.head()?;
        let rect = [self.f64()?, self.f64()?, self.f64()?, self.f64()?];
        let path = self.text()?;
        let (mut format, mut data) = (0, Vec::new());
        if path.is_empty() {
            let n = self.u32()? as usize;
            format = self.u32()?;
            data = self.take(n)?.to_vec();
        }
        self.finish(o, Kind::Image { rect, path, format, data })
    }

    fn setting(&mut self, value: impl FnOnce(&mut Self) -> Res<Value>) -> Res<Node> {
        self.take(8)?;
        Ok(Node::Setting(self.u32()?, value(self)?))
    }

    /// Names of the columns or rows.
    fn cells(&mut self) -> Res<Vec<String>> {
        self.texts(3)?;
        self.f64()?;
        let n = self.u16()?.into();
        Ok(self.list(n)?.iter().filter_map(|n| if let Node::Cell(name) = &**n { Some(name.clone()) } else { None }).collect())
    }

    fn object(&mut self, class: &str) -> Res<Node> {
        match class {
            "CDataCollection" | "CPropertyList" | "CSectionList" | "CPrintRegionList" => {
                let n = self.count()?;
                Ok(Node::List(Rc::new(self.list(n)?)))
            }
            "CData" | "CDataWireProperties" | "CDataWireProperty" => {
                let key = self.u32()?;
                let mut inner = self.node()?;
                if matches!(*inner, Node::None) {
                    inner = self.node()?;
                    self.u32()?;
                }
                let mut of = Vec::new();
                children(&inner, Some(key), &mut of);
                Ok(Node::Keyed(of))
            }
            "CDrawObj" => {
                let o = self.head()?;
                self.finish(o, Kind::Group)
            }
            "CDrawObjSymbol" => {
                let (o, _) = self.drawn()?;
                let kind = Kind::Symbol { name: self.text()?, at: self.point()? };
                self.finish(o, kind)
            }
            "CDrawObjLine" => {
                let (o, width) = self.drawn()?;
                let kind = Kind::Line { pen: Pen { width, style: o.component, colour: self.u32()? }, points: [self.point()?, self.point()?] };
                self.finish(o, kind)
            }
            "CDrawObjVectorText" => self.letters(),
            "CWindowsText" => {
                self.take(4 + 2)?;
                self.text()?;
                self.take(14 + 4 + 8)?;
                Ok(Node::Passed)
            }
            "CDrawObjProperty" => {
                let o = self.head()?;
                let value = self.variant()?;
                self.finish(o, Kind::Property(value))
            }
            "CDrawObjPropertyStringArray" => {
                let o = self.head()?;
                let n = self.u16()?.into();
                let texts = self.texts(n)?;
                self.finish(o, Kind::Strings(texts))
            }
            "CDrawObjConnection" => self.connection(),
            "CDrawObjContactPoint" => {
                let (o, _) = self.drawn()?;
                self.take(4 * 4)?;
                let at = self.point()?;
                self.real()?;
                self.finish(o, Kind::Contact { at })
            }
            "CDrawObjPoint" => {
                let (o, _) = self.drawn()?;
                self.u32()?;
                let at = self.point()?;
                self.finish(o, Kind::Point { at })
            }
            "CDrawObjWireProperty" => self.wire(),
            "CDrawObjEllipse" => self.ellipse(),
            "CDrawObjPolygon" => self.area(Area::Polygon),
            "CDrawObjPolyline" => self.area(Area::Polyline),
            "CDrawObjBackground" => self.area(Area::Background),
            "CDrawObjHatch" => self.area(Area::Hatch),
            "CDrawObjSpline" => self.area(Area::Spline),
            "CDrawObjBezier" => self.area(Area::Bezier),
            "CDrawObjDoublePolyline" => self.area(Area::DoublePolyline),
            "CDrawObjCXBitmapObject" => self.image(),
            "CStringArray" => {
                let n = self.count()?;
                Ok(Node::Strings(self.texts(n)?))
            }
            // (Their least and greatest value follow.)
            "CPropertyDouble" => self.setting(|r| Ok((Value::Number(r.single()?), r.take(8)?).0)),
            "CPropertyLong" => self.setting(|r| Ok((Value::Number(r.i32()?.into()), r.take(8)?).0)),
            "CPropertyBOOL" => self.setting(|r| Ok(Value::Number(r.u32()?.into()))),
            "CPropertyString" => self.setting(|r| Ok((Value::Text(r.text()?), r.take(4)?).0)),
            "CSection" => {
                let rect = [self.f64()?, self.f64()?, self.f64()?, self.f64()?];
                self.take(8)?;
                Ok(Node::Section(Section { rect, name: self.text()?, columns: self.cells()?, rows: self.cells()? }))
            }
            "CCellHeader" => {
                let name = self.text()?;
                self.text()?;
                let n = self.u16()?.into();
                self.list(n)?;
                Ok(Node::Cell(name))
            }
            "CCellSection" => {
                self.u32()?;
                self.texts(2)?;
                Ok(Node::Passed)
            }
            _ => Err(tr("a class that is not known").into()),
        }
    }
}

/// The drawn objects of a node, those without a key of their own with `key`.
fn children(node: &Node, key: Option<u32>, out: &mut Vec<Rc<Object>>) {
    match node {
        Node::Object(o) => out.push(match key {
            Some(_) => Rc::new(Object { key, ..(**o).clone() }),
            None => o.clone(),
        }),
        Node::Keyed(of) => out.extend(of.iter().cloned()),
        Node::List(of) => of.iter().for_each(|n| children(n, key, out)),
        _ => {}
    }
}

fn utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes.as_chunks().0.iter().map(|&c| u16::from_le_bytes(c)).collect();
    String::from_utf16_lossy(&units)
}

/// A letter of Windows code page 1252.
fn western(b: u8) -> char {
    const HIGH: [char; 32] = ['€', '\u{fffd}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{fffd}', 'Ž', '\u{fffd}', '\u{fffd}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{fffd}', 'ž', 'Ÿ'];
    if (0x80..0xa0).contains(&b) { HIGH[usize::from(b) - 0x80] } else { b.into() }
}

fn packed(data: &[u8]) -> Result<Vec<u8>, Error> {
    let files = openecraft_core::zip::read_zip(data).map_err(|e| Error::Broken(e.to_string()))?;
    match <[_; 1]>::try_from(files) {
        Ok([(name, data)]) if name == "file.dat" => Ok(data),
        _ => Err(Error::Other(Other::Packed)),
    }
}

/// Reads the field of a page.
pub fn read(data: &[u8]) -> Result<Drawing, Error> {
    if data.starts_with(b"PK\x03\x04") {
        return archive(&packed(data)?);
    }
    archive(data)
}

fn archive(data: &[u8]) -> Result<Drawing, Error> {
    if data.get(HEADER..HEADER + 2) != Some(&[0xff, 0xff]) || data.len() == HEADER + 2 {
        return Err(Error::Other(match data {
            [] => Other::Empty,
            [0xd0, 0xcf, 0x11, 0xe0, ..] => Other::Document,
            [0x1f, 0x8b, ..] => Other::Packed,
            _ => Other::Unknown,
        }));
    }
    let mut r = Reader { data, at: HEADER, known: vec![Rc::new(Node::None)], depth: 0, schema: 0 };
    let mut out = Drawing::default();
    let mut drawn = false;
    while r.at < data.len() {
        let Node::List(of) = &*r.node()? else { continue };
        for n in of.iter() {
            match &**n {
                Node::Setting(key, value) => out.settings.push((*key, value.clone())),
                Node::Section(s) => out.sections.push(s.clone()),
                other if !drawn => children(other, None, &mut out.objects),
                _ => {}
            }
        }
        drawn |= !out.objects.is_empty();
    }
    out.schema = r.schema;
    Ok(out)
}
