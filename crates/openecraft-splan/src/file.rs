//! The objects of an sPlan 8 file.
//!
//! An uncompressed stream, little endian: numbers of 32 bits, texts as their length and UTF-16, names of fonts as
//! Pascal strings. Tenths of a millimetre, the origin at the top left, y downwards.

use openecraft_i18n::{tr, tr_fmt};
use std::io::Read;

pub type Point = (f64, f64);

pub const MAGIC: &[u8] = b"\x07SPLAN80";
/// The end of the settings that follow each sheet.
const END_OF_SHEET: [u8; 16] = [10, 0, 0, 0, 8, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0];
/// The longest settings of a sheet known.
const LONGEST_SETTINGS: usize = 120;
/// An error this close to the end of the file is its end: the head of an object has 24 bytes.
const NEAR_END: usize = 64;
/// Groups in groups; a file with more is broken.
const DEEPEST: usize = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    Ellipse,
    Rectangle,
    #[default]
    Text,
    Line,
    Polygon,
    Group,
    Component,
    /// A solder point.
    Dot,
    Image,
    TextBlock,
    /// The named connection of a component.
    Contact,
    Bezier,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Object {
    pub kind: Kind,
    pub points: Vec<Point>,
    pub width: u8,
    pub fill: [u8; 4],
    pub arrow_start: bool,
    pub arrow_end: bool,
    /// Variables are replaced by their values.
    pub text: String,
    pub height: f64,
    /// Degrees.
    pub angle: f64,
    /// A Windows bitmap.
    pub bitmap: Vec<u8>,
    pub children: Vec<Object>,
    pub component: Option<Box<Component>>,
}

/// The data of a component beside its drawing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Component {
    pub designation: String,
    pub designation_at: Vec<Point>,
    pub value: String,
    /// Its name in the library.
    pub symbol: String,
    pub extra: Vec<String>,
    pub id: u32,
    pub parent: u32,
}

impl Object {
    /// The object and all in it, in their order.
    pub fn walk(&self) -> Vec<&Object> {
        let mut all = vec![self];
        for c in &self.children {
            all.extend(c.walk());
        }
        all
    }

    pub fn is_text(&self) -> bool {
        matches!(self.kind, Kind::Text | Kind::TextBlock)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub name: String,
    /// Millimetres.
    pub width: f64,
    pub height: f64,
    pub objects: Vec<Object>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct File {
    pub sheets: Vec<Sheet>,
    /// Sheets the file has but that were not found.
    pub sheets_left: usize,
    /// Bytes behind the last sheet that were not read.
    pub bytes_left: usize,
    /// Objects missing on the last sheet, in the middle of which the file ends.
    pub cut_off: usize,
}

/// The most the images of a file may unpack to together.
const MAX_IMAGES: usize = 256 << 20;

struct Stream<'a> {
    bytes: &'a [u8],
    at: usize,
    /// Bytes of the images unpacked so far.
    images: usize,
}

impl<'a> Stream<'a> {
    fn raw(&mut self, n: usize) -> Result<&'a [u8], String> {
        let found = self.at.checked_add(n).and_then(|end| self.bytes.get(self.at..end)).ok_or_else(|| tr_fmt!("the file ends at byte {}", self.at))?;
        self.at += n;
        Ok(found)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], String> {
        let mut a = [0; N];
        a.copy_from_slice(self.raw(N)?);
        Ok(a)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.array::<1>()?[0])
    }

    fn i32(&mut self) -> Result<i32, String> {
        Ok(i32::from_le_bytes(self.array()?))
    }

    fn f32(&mut self) -> Result<f64, String> {
        Ok(f64::from(f32::from_le_bytes(self.array()?)))
    }

    fn count(&mut self, most: i32) -> Result<usize, String> {
        let at = self.at;
        let n = self.i32()?;
        usize::try_from(n).ok().filter(|_| n <= most).ok_or_else(|| tr_fmt!("no count at byte {}", at))
    }

    fn text(&mut self) -> Result<String, String> {
        let n = self.count(200_000)?;
        Ok(utf16(self.raw(2 * n)?))
    }

    fn points(&mut self, n: usize) -> Result<Vec<Point>, String> {
        (0..n).map(|_| Ok((self.f32()?, self.f32()?))).collect()
    }

    /// The points of a line: the count is that of its segments.
    fn polyline(&mut self) -> Result<Vec<Point>, String> {
        let n = self.count(1_000_000)?;
        self.points(n + 1)
    }

    fn head(&mut self, kind: Kind) -> Result<Object, String> {
        let line = self.array::<3>()?;
        self.raw(11)?;
        let fill = self.array()?;
        self.raw(5)?;
        Ok(Object { kind, width: line[2], fill, ..Default::default() })
    }

    /// The name of a font and the settings of a text; its size in tenths of a millimetre.
    fn font(&mut self, settings: usize) -> Result<u8, String> {
        self.i32()?;
        let n = self.u8()?;
        self.raw(n.into())?;
        Ok(self.raw(settings)?[5])
    }

    fn text_body(&mut self, kind: Kind) -> Result<Object, String> {
        let mut o = self.head(kind)?;
        o.points = self.points(4)?;
        o.text = self.text()?;
        self.font(14)?;
        self.text()?;
        self.raw(38)?;
        (o.angle, o.height) = lie(&o.points);
        Ok(o)
    }

    /// The text, or its value where it holds a variable (`<PAGENO>`).
    fn valued(&mut self, text: String) -> Result<String, String> {
        if text.contains('<') { self.text() } else { Ok(text) }
    }

    fn object(&mut self, depth: usize) -> Result<Object, String> {
        let at = self.at;
        let kind = match self.u8()? {
            1 => Kind::Ellipse,
            2 => Kind::Rectangle,
            3 => Kind::Text,
            4 => Kind::Line,
            5 => Kind::Polygon,
            6 => Kind::Group,
            7 => Kind::Component,
            8 => Kind::Dot,
            9 => Kind::Image,
            10 => Kind::TextBlock,
            11 => Kind::Contact,
            12 => Kind::Bezier,
            t => return Err(tr_fmt!("unknown kind {} of object at byte {}", t, at)),
        };
        Ok(match kind {
            Kind::Line | Kind::Bezier => {
                let mut o = self.head(kind)?;
                o.points = self.polyline()?;
                let end = self.raw(21)?;
                (o.arrow_start, o.arrow_end) = (end[5] != 0, end[6] != 0);
                o
            }
            Kind::Polygon | Kind::Ellipse => {
                let mut o = self.head(kind)?;
                o.points = self.polyline()?;
                self.raw(if kind == Kind::Polygon { 27 } else { 47 })?;
                o
            }
            Kind::Rectangle => {
                let mut o = self.head(kind)?;
                o.points = self.points(5)?;
                self.raw(31)?;
                o
            }
            Kind::Text => {
                let mut o = self.text_body(kind)?;
                o.text = self.valued(o.text)?;
                o
            }
            Kind::Contact => {
                let o = self.text_body(kind)?;
                self.text()?;
                o
            }
            Kind::Dot => {
                let mut o = self.head(kind)?;
                o.points = self.points(1)?;
                o
            }
            Kind::Image => {
                let mut o = self.head(kind)?;
                o.points = self.points(4)?;
                let mut packed = flate2::bufread::ZlibDecoder::new(&self.bytes[self.at..]);
                let most = MAX_IMAGES - self.images;
                std::io::Read::by_ref(&mut packed).take(most as u64 + 1).read_to_end(&mut o.bitmap).map_err(|e| tr_fmt!("image at byte {}: {}", at, e))?;
                if o.bitmap.len() > most {
                    return Err(tr_fmt!("image at byte {}: the images of the file unpack to more than {} MB", at, MAX_IMAGES >> 20));
                }
                self.images += o.bitmap.len();
                self.raw(packed.total_in() as usize + 4)?;
                o.bitmap.drain(..4.min(o.bitmap.len()));
                o
            }
            Kind::TextBlock => {
                let mut o = self.head(kind)?;
                o.points = self.points(4)?;
                self.u8()?;
                let size = self.font(9)?;
                let n = self.count(200_000)?;
                let lines = (0..n).map(|_| self.text()).collect::<Result<Vec<_>, _>>()?;
                self.raw(7)?;
                (o.angle, o.height) = lie(&o.points);
                // The program wraps the text in its box itself: the box says nothing of the height of a line.
                o.height = if size != 0 { size.into() } else { o.height / lines.len().max(1) as f64 };
                o.text = lines.join("\n");
                o
            }
            Kind::Group | Kind::Component => {
                if depth > DEEPEST {
                    return Err(tr_fmt!("groups in groups at byte {}", at));
                }
                let n = self.count(1_000_000)?;
                let children = (0..=n).map(|_| self.object(depth + 1)).collect::<Result<_, _>>()?;
                let component = if kind == Kind::Component { Some(Box::new(self.component()?)) } else { None };
                Object { kind, children, component, ..Default::default() }
            }
        })
    }

    fn component(&mut self) -> Result<Component, String> {
        let designation_at = self.text_body(Kind::Text)?.points;
        let designation = self.text()?;
        let value = self.text_body(Kind::Text)?.text;
        let value = self.valued(value)?;
        self.raw(4)?;
        let symbol = self.text()?;
        self.text()?;
        self.raw(17)?;
        let extra = (0..4).map(|_| self.text()).collect::<Result<_, _>>()?;
        self.u8()?;
        let (id, parent) = (self.i32()? as u32, self.i32()? as u32);
        self.u8()?;
        Ok(Component { designation, designation_at, value, symbol, extra, id, parent })
    }
}

fn utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&units)
}

/// Angle and height of a text by the corners of its box.
fn lie(p: &[Point]) -> (f64, f64) {
    ((p[1].1 - p[0].1).atan2(p[1].0 - p[0].0).to_degrees().round() + 0.0, (p[3].0 - p[0].0).hypot(p[3].1 - p[0].1))
}

/// The next sheet from byte `from`: the settings behind a sheet differ in length from version to version. Its head
/// has the name, the size in millimetres, grid, scroll position, zoom and the count of objects.
fn next_sheet(b: &[u8], from: usize) -> Option<usize> {
    let int = |at: usize| Some(i32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?));
    (from..b.len().saturating_sub(12)).find(|&at| {
        let Some(n) = int(at).filter(|n| (1..=120).contains(n)) else { return false };
        let end = at + 4 + 2 * n as usize;
        let Some(name) = b.get(at + 4..end) else { return false };
        let units: Vec<u16> = name.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let printable = |c: char| !c.is_control() && (c == ' ' || !c.is_whitespace()) && !matches!(c, '\u{e000}'..='\u{f8ff}' | '\u{200b}'..='\u{200f}' | '\u{feff}');
        String::from_utf16(&units).is_ok_and(|n| n.chars().all(printable))
            && b.len() >= end + 28
            && int(end).is_some_and(|w| (50..=3000).contains(&w))
            && int(end + 4).is_some_and(|h| (50..=3000).contains(&h))
            && int(end + 24).is_some_and(|n| (0..=1_000_000).contains(&n))
    })
}

pub fn read(bytes: &[u8]) -> Result<File, String> {
    if !bytes.starts_with(MAGIC) {
        return Err(tr("not an sPlan 8 file").into());
    }
    let mut s = Stream { bytes, at: 17, images: 0 };
    s.text()?;
    s.text()?;
    s.raw(8)?;
    let mut file = File::default();
    let ends = bytes.windows(END_OF_SHEET.len()).filter(|w| *w == END_OF_SHEET).count();
    loop {
        let mut sheet = Sheet { name: s.text()?, width: s.i32()?.into(), height: s.i32()?.into(), objects: Vec::new() };
        s.raw(16)?;
        let n = s.count(1_000_000)? + 1;
        for i in 0..n {
            match s.object(0) {
                Ok(o) => sheet.objects.push(o),
                // Saving was broken off: what is there stays.
                Err(_) if s.at + NEAR_END >= bytes.len() => {
                    file.cut_off = n - i;
                    break;
                }
                Err(e) => return Err(e),
            }
        }
        file.sheets.push(sheet);
        if file.cut_off > 0 {
            break;
        }
        match next_sheet(bytes, s.at) {
            Some(at) => s.at = at,
            None => {
                let end = bytes[s.at..].windows(END_OF_SHEET.len()).position(|w| w == END_OF_SHEET);
                file.bytes_left = match end {
                    Some(e) => bytes.len().saturating_sub(s.at + e + END_OF_SHEET.len() + 1),
                    None => Some(bytes.len() - s.at).filter(|&n| n > LONGEST_SETTINGS).unwrap_or(0),
                };
                break;
            }
        }
    }
    file.sheets_left = ends.saturating_sub(file.sheets.len());
    Ok(file)
}

#[cfg(test)]
mod tests;
