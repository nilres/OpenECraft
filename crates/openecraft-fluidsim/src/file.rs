//! A `.circ` file: XML, packed with gzip. Older versions write the points of lines as hexadecimal doubles.

use openecraft_i18n::{tr, tr_fmt};
use flate2::read::GzDecoder;
use openecraft_base::xml::{self, Element};
use std::collections::HashMap;
use std::io::Read;

pub(crate) type Point = (f64, f64);

/// The most a file may unpack to.
const MAX_UNPACKED: u64 = 1 << 30;

pub(crate) fn number(e: &Element, name: &str) -> Option<f64> {
    e.attr(name)?.trim().parse().ok().filter(|v: &f64| v.is_finite())
}

pub(crate) fn value(e: &Element, name: &str) -> f64 {
    number(e, name).unwrap_or(0.0)
}

pub(crate) fn corner(e: &Element) -> Point {
    (value(e, "x1"), value(e, "y1"))
}

/// The corner opposite to [`corner`].
pub(crate) fn far(e: &Element) -> Point {
    (value(e, "x1") + value(e, "width"), value(e, "y1") + value(e, "height"))
}

pub(crate) fn center(e: &Element) -> Point {
    (value(e, "x1") + value(e, "width") / 2.0, value(e, "y1") + value(e, "height") / 2.0)
}

/// `x,y x,y …`; nothing if one of them cannot be read.
pub(crate) fn points(text: &str) -> Option<Vec<Point>> {
    text.split_whitespace().map(|p| p.split_once(',').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)))).collect()
}

/// The value of the element at `path`, such as `dki-data/designation`.
pub(crate) fn value_at<'a>(e: &'a Element, path: &str) -> &'a str {
    path.split('/').try_fold(e, |e, name| e.child(name)).and_then(|e| e.attr("value")).unwrap_or("").trim()
}

/// Reads a file. An error says that it is none or damaged.
pub(crate) fn read(bytes: &[u8]) -> Result<Element, String> {
    let mut plain = Vec::new();
    if bytes.starts_with(&[0x1f, 0x8b]) {
        GzDecoder::new(bytes).take(MAX_UNPACKED).read_to_end(&mut plain).map_err(|_| "The FluidSIM file is damaged or cut off")?;
    } else {
        plain = bytes.to_vec();
    }
    let text = String::from_utf8(plain).map_err(|_| tr("Not a FluidSIM file"))?;
    let mut root = xml::parse(text.trim_start_matches('\u{feff}')).map_err(|e| tr_fmt!("The FluidSIM file is damaged: {}", e))?;
    if !root.name.starts_with("fluidtools") {
        return Err(tr("Not a FluidSIM file").into());
    }
    unpack(&mut root);
    if section(&root, "circuit-objects").is_none() {
        // A collection holds its circuit one level deeper.
        if let Some(file) = section(&root, "circuits").and_then(|s| s.child("file")) {
            return Ok(file.clone());
        }
    }
    Ok(root)
}

fn unpack(e: &mut Element) {
    let line = e.name == "line";
    if line || e.name == "polyline" {
        let text = e.text.trim();
        if !text.is_empty() && text.len().is_multiple_of(16) && text.bytes().all(|b| b.is_ascii_hexdigit()) {
            let bytes: Vec<u8> = (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap_or(0)).collect();
            let all: Vec<f64> = bytes.chunks_exact(8).map(|b| f64::from_le_bytes(b.try_into().unwrap_or_default())).collect();
            // All x, then all y.
            let (xs, ys) = all.split_at(all.len() / 2);
            if !line {
                e.attrs.push(("points".into(), xs.iter().zip(ys).map(|(x, y)| format!("{x},{y}")).collect::<Vec<_>>().join(" ")));
            } else if let ([x1, x2], [y1, y2]) = (xs, ys) {
                e.attrs.extend([("x1", x1), ("y1", y1), ("x2", x2), ("y2", y2)].map(|(k, v)| (k.to_string(), v.to_string())));
            }
        }
    }
    e.children.iter_mut().for_each(unpack);
}

pub(crate) fn section<'a>(root: &'a Element, kind: &str) -> Option<&'a Element> {
    root.children("section").find(|s| s.attr("type") == Some(kind))
}

/// An object of the circuit. `group` is the LOGO module whose program it is part of: that has a window of its own.
#[derive(Clone, Copy)]
pub(crate) struct Object<'a> {
    pub e: &'a Element,
    pub group: Option<&'a str>,
}

impl<'a> Object<'a> {
    pub fn id(self) -> &'a str {
        self.e.attr("ident").unwrap_or("")
    }

    /// Its class, such as `ET.Source.Pot24V`.
    pub fn reference(self) -> &'a str {
        self.e.attr("object-ref").unwrap_or("")
    }

    /// Constants, parameters and states by their name.
    pub fn values(self) -> impl Iterator<Item = &'a Element> {
        self.e.children.iter().filter(|c| matches!(c.name.as_str(), "const" | "parameter" | "state") && c.attr("ident").is_some_and(|i| !i.is_empty()))
    }

    pub fn value(self, name: &str) -> &'a str {
        self.values().filter(|c| c.attr("ident") == Some(name)).last().and_then(|c| c.attr("value")).unwrap_or("").trim()
    }

    /// The layer and the name of a connection point at the symbol.
    pub fn key(self, name: &'a str) -> Key<'a> {
        let name = self.e.children("connector").find(|c| c.attr("ident") == Some(name)).and_then(|c| c.attr("con-ref")).unwrap_or(name);
        name.rsplit_once('.').unwrap_or(("", name))
    }

    /// The attributes of the user, wherever they are.
    pub fn attributes(self) -> Vec<&'a Element> {
        self.e.descendants("attribute")
    }
}

pub(crate) type Key<'a> = (&'a str, &'a str);

pub(crate) struct Circuit<'a> {
    pub symbols: HashMap<&'a str, &'a Element>,
    /// All elements of the circuit in the order of the file.
    pub objects: Vec<Object<'a>>,
    pub properties: Option<&'a Element>,
    /// The layer of the frame and the title block.
    pub frame_layer: Option<&'a str>,
}

impl<'a> Circuit<'a> {
    pub fn new(root: &'a Element) -> Result<Circuit<'a>, String> {
        fn walk<'a>(e: &'a Element, group: Option<&'a str>, out: &mut Vec<Object<'a>>) {
            out.push(Object { e, group });
            e.children.iter().for_each(|c| walk(c, group, out));
        }
        let all = section(root, "circuit-objects").ok_or(tr("The FluidSIM file has no circuit"))?;
        let mut objects = Vec::new();
        for e in &all.children {
            walk(e, e.attr("logo-box-ref").filter(|r| !r.is_empty()), &mut objects);
        }
        let symbols = section(root, "symbol-graphics").into_iter().flat_map(|s| &s.children).filter_map(|s| Some((s.attr("ident")?, s))).collect();
        let frame = section(root, "drawing-layers").and_then(|s| s.children.iter().find(|l| l.attr("name") == Some("~LabelDrawingFrame")));
        Ok(Circuit { symbols, objects, properties: section(root, "properties"), frame_layer: frame.and_then(|l| l.attr("ident")) })
    }

    pub fn named(&self, name: &'a str) -> impl Iterator<Item = Object<'a>> + '_ {
        self.objects.iter().copied().filter(move |o| o.e.name == name)
    }

    pub fn symbol(&self, o: Object<'a>) -> Option<Symbol<'a>> {
        self.symbols.get(o.e.attr("symbol-ref")?).map(|e| Symbol::new(e))
    }
}

/// A layer of a symbol: its elements lie relative to `at`, stretched by `scale`.
pub(crate) struct Layer<'a> {
    pub e: &'a Element,
    pub name: &'a str,
    pub shown: bool,
    pub at: Point,
    scale: Point,
}

impl<'a> Layer<'a> {
    pub fn place(&self, p: Point) -> Point {
        (self.at.0 + self.scale.0 * p.0, self.at.1 + self.scale.1 * p.1)
    }

    /// A box of a directional valve, `B<n>_<number>`.
    pub fn is_position(&self) -> bool {
        self.name.strip_prefix('B').and_then(|n| n.split_once('_')).is_some_and(|(a, b)| digits(a) && digits(b))
    }

    /// The connection points of a directional valve.
    pub fn is_ports(&self) -> bool {
        self.name.strip_prefix("CON").is_some_and(digits)
    }
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// A connection point of a symbol in the units of the file.
#[derive(Clone, Copy)]
pub(crate) struct Connector<'a> {
    pub e: &'a Element,
    pub layer: usize,
    pub at: Point,
}

impl<'a> Connector<'a> {
    pub fn kind(&self) -> &'a str {
        self.e.attr("type").unwrap_or("")
    }

    pub fn id(&self) -> &'a str {
        self.e.attr("ident").unwrap_or("")
    }

    pub fn designation(&self) -> &'a str {
        self.e.attr("designation").unwrap_or("")
    }

    pub fn is_fluid(&self) -> bool {
        matches!(self.kind(), "pneumatic" | "hydraulic")
    }

    pub fn is_electric(&self) -> bool {
        self.kind() == "electric"
    }
}

pub(crate) struct Symbol<'a> {
    pub layers: Vec<Layer<'a>>,
}

impl<'a> Symbol<'a> {
    fn new(e: &'a Element) -> Symbol<'a> {
        let layer = |e: &'a Element| Layer {
            e,
            name: e.attr("ident").unwrap_or(""),
            shown: e.attr("visible") != Some("false"),
            at: (value(e, "ref-x"), value(e, "ref-y")),
            scale: (number(e, "scale-x").unwrap_or(1.0), number(e, "scale-y").unwrap_or(1.0)),
        };
        Symbol { layers: e.children("symbol-layer").map(layer).collect() }
    }

    /// The connectors of the layers shown.
    pub fn connectors(&self) -> Vec<Connector<'a>> {
        let shown = self.layers.iter().enumerate().filter(|l| l.1.shown);
        shown.flat_map(|(i, l)| l.e.descendants("connector").into_iter().map(move |e| Connector { e, layer: i, at: l.place((value(e, "cx"), value(e, "cy"))) })).collect()
    }

    /// The boxes of a directional valve from left to right, and its connection points.
    pub fn valve(&self) -> Option<(Vec<&Layer<'a>>, &Layer<'a>)> {
        let mut boxes: Vec<&Layer> = self.layers.iter().filter(|l| l.is_position()).collect();
        boxes.sort_by(|a, b| a.at.0.total_cmp(&b.at.0));
        let ports = self.layers.iter().find(|l| l.is_ports())?;
        (!boxes.is_empty()).then_some((boxes, ports))
    }

    /// The extent of what the file draws.
    pub fn extent(&self) -> (Point, Point) {
        let mut all: Vec<Point> = Vec::new();
        for l in self.layers.iter().filter(|l| l.shown) {
            for e in &l.e.children {
                let (x1, y1) = corner(e);
                match e.name.as_str() {
                    "line" => all.extend([(x1, y1), (number(e, "x2").unwrap_or(x1), number(e, "y2").unwrap_or(y1))].map(|p| l.place(p))),
                    "rect" => all.extend([(x1, y1), far(e)].map(|p| l.place(p))),
                    "circle" => {
                        let (x, y, r) = (value(e, "cx"), value(e, "cy"), value(e, "r"));
                        all.extend([(x - r, y - r), (x + r, y + r)].map(|p| l.place(p)));
                    }
                    "polyline" => all.extend(points(e.attr("points").unwrap_or("")).unwrap_or_default().into_iter().map(|p| l.place(p))),
                    "connector" => all.push(l.place((value(e, "cx"), value(e, "cy")))),
                    _ => {}
                }
            }
        }
        bounds(&all).unwrap_or(((-12.0, -12.0), (12.0, 12.0)))
    }
}

pub(crate) fn bounds(all: &[Point]) -> Option<(Point, Point)> {
    let first = *all.first()?;
    Some(all.iter().fold((first, first), |(a, b), p| ((a.0.min(p.0), a.1.min(p.1)), (b.0.max(p.0), b.1.max(p.1)))))
}

pub(crate) fn r2(v: f64) -> f64 {
    format!("{v:.2}").parse::<f64>().unwrap_or(v) + 0.0
}

pub(crate) fn round(p: Point) -> Point {
    (r2(p.0), r2(p.1))
}

/// A place on a sheet in hundredths of a millimetre.
pub(crate) fn fine(p: Point) -> (i64, i64) {
    ((p.0 * 100.0).round() as i64, (p.1 * 100.0).round() as i64)
}
