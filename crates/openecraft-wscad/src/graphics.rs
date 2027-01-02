//! The graphics of a page or symbol: shapes, texts with their placeholders, connection points.
//!
//! Millimetres, y downwards. An angle of an arc counts clockwise in the file, as on a canvas with y downwards; here
//! arcs run counter-clockwise from `from` to `to`.

use base64::prelude::{Engine as _, BASE64_STANDARD};
use openecraft_base::xml::Element;
use serde::Serialize;
use std::collections::BTreeMap;
use std::io::Cursor;

pub type Point = (f64, f64);
/// What was left out or drawn another way, with how often.
pub type Counts = BTreeMap<String, usize>;

/// Text size and line spacing where a style names none, and between the rows of a data block, in text sizes.
const SIZE: f64 = 2.5;
const BLOCK_SPACING: f64 = 1.2;
/// Advance of the characters and height of the text of the program's font, in text sizes.
const ADVANCE: f64 = 0.6 * 0.933;
const CURVE_STEPS: u32 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Side {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Height {
    Top,
    Middle,
    Bottom,
    Baseline,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Role {
    Free,
    Tag,
    Pin,
    CrossReference,
    Field(String),
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Text {
    pub at: Point,
    pub text: String,
    pub size: f64,
    pub angle: f64,
    pub side: Side,
    pub height: Height,
    pub role: Role,
    /// A text of the sheet frame: its bottom is the lower edge of the text box, not the baseline.
    pub framed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub enum Shape {
    Line { a: Point, b: Point, dashed: bool, width: Option<f64> },
    Path { points: Vec<Point>, closed: bool, filled: bool, dashed: bool, width: Option<f64> },
    Circle { center: Point, radius: f64, filled: bool },
    Arc { center: Point, radius: f64, from: f64, to: f64 },
    Text(Text),
    /// `data` is base64 of a file of kind `extension`.
    Image { a: Point, b: Point, data: String, extension: &'static str },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Pin {
    pub at: Point,
    /// 1 up, 2 right, 4 down, 8 left, 0 not said.
    pub direction: u8,
    pub number: String,
    pub name: String,
}

/// A number of an attribute, `default` where there is none.
pub fn number(v: Option<&str>, default: f64) -> f64 {
    v.and_then(|v| v.trim().parse().ok()).unwrap_or(default)
}

fn of(e: &Element, name: &str) -> f64 {
    number(e.attr(name), 0.0)
}

fn place(e: &Element) -> Point {
    (of(e, "x"), of(e, "y"))
}

pub fn points(v: Option<&str>) -> Vec<Point> {
    let z: Vec<f64> = v.unwrap_or("").split(|c: char| c == ',' || c.is_whitespace()).filter(|s| !s.is_empty()).map(|s| number(Some(s), 0.0)).collect();
    z.chunks_exact(2).map(|q| (q[0], q[1])).collect()
}

fn first_point(v: Option<&str>) -> Point {
    points(v).first().copied().unwrap_or_default()
}

/// A style `size:2.5;align:20`.
pub struct Style<'a>(Vec<(&'a str, &'a str)>);

impl<'a> Style<'a> {
    pub fn read(v: Option<&'a str>) -> Self {
        Style(v.unwrap_or("").split(';').filter_map(|kv| kv.split_once(':')).collect())
    }

    pub fn get(&self, key: &str) -> Option<&'a str> {
        self.0.iter().rev().find(|(k, _)| *k == key).map(|(_, v)| *v)
    }

    fn size(&self) -> f64 {
        number(self.get("size"), SIZE)
    }

    fn anchor(&self) -> (Side, Height) {
        let Some(align) = self.get("align") else { return (Side::Left, Height::Baseline) };
        anchor(number(Some(align), 0.0) as i64)
    }
}

fn anchor(bits: i64) -> (Side, Height) {
    let side = if bits & 4 != 0 { Side::Middle } else if bits & 2 != 0 { Side::Right } else { Side::Left };
    let height = if bits & 8 != 0 { Height::Bottom } else if bits & 16 != 0 { Height::Middle } else { Height::Top };
    (side, height)
}

/// The kind of a symbol: `14.3` is (14, 3).
pub fn kind(symbol: &Element) -> (i64, i64) {
    let (a, b) = symbol.attr("type").unwrap_or("0").split_once('.').unwrap_or((symbol.attr("type").unwrap_or("0"), ""));
    (number(Some(a), 0.0) as i64, number(Some(b), 0.0) as i64)
}

/// The text a colour code shows: `|` starts a colour, `|&` a printed text, `/` separates two parts. With a colour the
/// code stays as it is.
pub fn printed(t: &str) -> String {
    if !t.starts_with('|') || t.split('/').flat_map(|part| part.split('|').skip(1)).any(|code| !code.is_empty() && !code.starts_with('&')) {
        return t.to_owned();
    }
    let parts = t.split('/').map(|part| {
        let mut codes = part.split('|');
        let plain = codes.next().unwrap_or("");
        codes.filter_map(|code| code.strip_prefix('&')).fold(plain.to_owned(), |all, code| all + code)
    });
    parts.filter(|p| !p.is_empty()).collect::<Vec<_>>().join("/")
}

/// The lines of a text, without the empty ones; `\n` is written out in the file.
pub fn lines(t: &str) -> String {
    let t = t.replace("\\n", "\n").replace("\r\n", "\n").replace('\r', "\n");
    t.split('\n').filter(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("\n")
}

/// The text of a property in several languages: German, the language the program always writes, else the first.
pub fn text_of(p: Option<&Element>) -> String {
    let Some(p) = p else { return String::new() };
    let german = p.children.iter().rev().find(|t| t.name == "T" && t.attr("id") == Some("DE")).filter(|t| !t.text.is_empty());
    match german.or_else(|| p.children("T").find(|t| !t.text.is_empty())) {
        Some(t) => t.text.clone(),
        None if p.child("T").is_some() => String::new(),
        None => p.attr("val").unwrap_or("").to_owned(),
    }
}

/// The address of a PLC channel as it is shown. Fields separated by `#|#`: 1 by bits, 3 prefix by language
/// (`language|T|prefix`), 5 byte, 6 bit, 8 separator.
pub fn plc_address(v: &str) -> String {
    let f: Vec<&str> = v.split("#|#").collect();
    if f.len() < 9 {
        return v.to_owned();
    }
    let prefixes: Vec<(&str, &str)> = f[3].split("|L|").filter_map(|q| {
        let mut parts = q.split('|');
        Some((parts.next()?, parts.nth(1)?))
    }).collect();
    let german = prefixes.iter().rev().find(|q| q.0 == "DE" && !q.1.is_empty());
    let prefix = german.or(prefixes.first()).map_or("", |q| q.1);
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    match f[6] {
        bit if f[1] == "True" && digits(bit) => format!("{prefix}{}{}{bit}", f[5], f[8]),
        _ => format!("{prefix}{}", f[5]),
    }
}

/// The shown value of a property. `own` is the structure of the page: a cross reference in it leaves it out.
pub fn value(p: Option<&Element>, own: &str) -> String {
    let Some(p) = p else { return String::new() };
    if let Some(shown) = p.attr("prd") {
        return shown.to_owned();
    }
    if p.attr("type") == Some("WSPlcChannelAddress") {
        return plc_address(p.attr("val").unwrap_or(""));
    }
    let v = lines(&text_of(Some(p)));
    if p.attr("id") == Some("QV") && !own.is_empty() {
        if let Some(rest) = v.strip_prefix(own).filter(|rest| rest.starts_with('/')) {
            return rest.to_owned();
        }
    }
    v
}

fn property<'a>(e: &'a Element, id: &'a str) -> impl Iterator<Item = &'a Element> {
    e.children("P").filter(move |p| p.attr("id") == Some(id))
}

/// The values of the properties of this name, one below the other.
pub fn values(e: &Element, id: &str, own: &str) -> String {
    property(e, id).map(|p| value(Some(p), own)).filter(|v| !v.is_empty()).collect::<Vec<_>>().join("\n")
}

/// Descendants of this name, not those of symbols inside.
pub fn below<'a>(e: &'a Element, name: &str, out: &mut Vec<&'a Element>) {
    for c in &e.children {
        if c.name == name {
            out.push(c);
        }
        if c.name != "SL" {
            below(c, name, out);
        }
    }
}

fn all_below<'a>(e: &'a Element, name: &str) -> Vec<&'a Element> {
    let mut out = Vec::new();
    below(e, name, &mut out);
    out
}

fn stroke(e: &Element) -> (bool, Option<f64>) {
    (!matches!(e.attr("lt"), None | Some("" | "0" | "1")), Some(of(e, "dk")).filter(|&w| w != 0.0))
}

fn count(counts: &mut Counts, what: impl Into<String>) {
    *counts.entry(what.into()).or_default() += 1;
}

/// An ellipse in the box `wd` × `hg`, all of it or from angle `as` over `ag` degrees; `rot` turns it against the clock
/// around the middle. The angles are those at the point of the ellipse.
fn ellipse(e: &Element, (ox, oy): Point, counts: &mut Counts) -> Shape {
    let (w, h) = (of(e, "wd"), of(e, "hg"));
    let (rx, ry) = (w.abs() / 2.0, h.abs() / 2.0);
    let (cx, cy) = (ox + of(e, "x") + w / 2.0, oy + of(e, "y") + h / 2.0);
    let (whole, filled) = (e.attr("ag").is_none(), e.attr("fill") == Some("1"));
    if whole && (rx - ry).abs() < 1e-9 {
        return Shape::Circle { center: (cx, cy), radius: rx, filled };
    }
    let (start, span) = if whole { (0.0, 360.0) } else { (of(e, "as"), of(e, "ag").clamp(-360.0, 360.0)) };
    if !whole && filled {
        count(counts, "filled arc of an ellipse, drawn without its filling");
    }
    if !whole && !matches!(e.attr("st"), None | Some("" | "1")) {
        count(counts, "closed arc of an ellipse, drawn open");
    }
    let steps = if whole { 36 } else { ((span.abs() / 10.0).ceil() as u32).max(8) };
    let (sin, cos) = (-(of(e, "rot").rem_euclid(360.0)).to_radians()).sin_cos();
    let points = (0..steps + u32::from(!whole)).map(|i| {
        let t = (start + span * f64::from(i) / f64::from(steps)).to_radians();
        let r = if rx != 0.0 && ry != 0.0 { rx * ry / (ry * t.cos()).hypot(rx * t.sin()) } else { rx.max(ry) };
        let (x, y) = (r * t.cos(), r * t.sin());
        (cx + x * cos - y * sin, cy + x * sin + y * cos)
    });
    Shape::Path { points: points.collect(), closed: whole, filled: whole && filled, dashed: false, width: None }
}

/// Cubic Bézier curves, each from the end of the one before.
fn curve(e: &Element, (ox, oy): Point) -> Option<Shape> {
    let q: Vec<Point> = points(e.attr("points")).into_iter().map(|(x, y)| (ox + x, oy + y)).collect();
    if q.len() < 4 || !(q.len() - 1).is_multiple_of(3) {
        return None;
    }
    let mut points = vec![q[0]];
    for k in (0..q.len() - 1).step_by(3) {
        points.extend((1..=CURVE_STEPS).map(|i| {
            let t = f64::from(i) / f64::from(CURVE_STEPS);
            let u = 1.0 - t;
            let at = |of: fn(&Point) -> f64| u * u * u * of(&q[k]) + 3.0 * u * u * t * of(&q[k + 1]) + 3.0 * u * t * t * of(&q[k + 2]) + t * t * t * of(&q[k + 3]);
            (at(|q| q.0), at(|q| q.1))
        }));
    }
    Some(Shape::Path { points, closed: false, filled: false, dashed: false, width: None })
}

const ON_SYMBOL: &[&str] = &["P", "PHL", "PH", "Pin", "PinGP", "DataBlock", "QV", "Ader", "Wire", "DockPoint", "SL", "polyline3D"];
const ON_PIN_GROUP: &[&str] = &["PinGP", "P", "Pin", "QV", "PHL", "VPin", "PH"];
const ON_TEMPLATE: &[&str] = &["PH", "logo", "P"];
/// What other parts of the reader take from a page; `image@link`: they place the linked images.
pub const ON_PAGE: &[&str] = &["Header", "Template", "SL", "CN", "dwg", "Cableline", "image@link", "PHL", "QV", "PH", "P", "DM"];

/// The shapes that are children of `e`, moved by `o`. Other children than those of `known` are counted.
pub fn shapes(e: &Element, o: Point, known: &[&str], counts: &mut Counts) -> Vec<Shape> {
    let mut out = Vec::new();
    for c in &e.children {
        let moved = |(x, y): Point| (o.0 + x, o.1 + y);
        let (dashed, width) = stroke(c);
        let filled = c.attr("fill") == Some("1");
        match c.name.as_str() {
            "image" if c.attr("link").is_some_and(|l| !l.is_empty()) && c.text.trim().is_empty() => {
                if !known.contains(&"image@link") {
                    count(counts, "linked image");
                }
            }
            "line" => out.push(Shape::Line { a: moved((of(c, "x1"), of(c, "y1"))), b: moved((of(c, "x2"), of(c, "y2"))), dashed, width }),
            "polyline" | "polygon" => {
                let points: Vec<Point> = points(c.attr("points")).into_iter().map(moved).collect();
                let closed = c.name == "polygon";
                if points.len() > 1 {
                    out.push(Shape::Path { points, closed, filled: closed && filled, dashed, width });
                }
            }
            "rect" => {
                let ((x, y), w, h) = (moved(place(c)), of(c, "wd"), of(c, "hg"));
                out.push(Shape::Path { points: vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)], closed: true, filled, dashed, width });
            }
            "kreis" => {
                let (center, radius) = (moved((of(c, "cx"), of(c, "cy"))), of(c, "r"));
                out.push(if c.attr("as").is_some() {
                    let (start, span) = (of(c, "as"), of(c, "ag"));
                    Shape::Arc { center, radius, from: -(start + span), to: -start }
                } else if c.attr("type") == Some("KreisH") {
                    // The half the exported PDF shows: 3 the upper, 6 the left, 9 the right, 12 the lower one.
                    let start = match number(c.attr("qd"), 3.0) as i64 {
                        6 => 90.0,
                        12 => 0.0,
                        9 => 270.0,
                        _ => 180.0,
                    };
                    Shape::Arc { center, radius, from: -(start + 180.0), to: -start }
                } else {
                    Shape::Circle { center, radius, filled }
                });
            }
            "ellipse" => out.push(ellipse(c, o, counts)),
            "curve" => match curve(c, o) {
                Some(s) => out.push(s),
                None => count(counts, "curve with a wrong number of points"),
            },
            "GP" if ["x", "y", "rot"].iter().any(|k| !matches!(c.attr(k), None | Some("" | "0"))) => count(counts, "group with a place of its own"),
            "GP" => out.extend(shapes(c, o, known, counts)),
            "Pfadtext" | "text" => out.extend(texts(&text_of(c.child("P")), moved(place(c)), &Style::read(c.attr("style")), &Role::Free, None)),
            "image" => match image(c, o, &BASE64_STANDARD.decode(c.text.split_whitespace().collect::<String>()).unwrap_or_default(), counts) {
                Some(s) => out.push(s),
                None => count(counts, "image without readable data"),
            },
            name if !known.contains(&name) => count(counts, name),
            _ => {}
        }
    }
    out
}

/// A text at its anchor, one shape for each line; `frame` is the box of a placeholder.
fn texts(t: &str, (mut x, mut y): Point, style: &Style, role: &Role, frame: Option<Point>) -> Vec<Shape> {
    let t = lines(t);
    if t.is_empty() {
        return Vec::new();
    }
    let ((side, height), size, angle) = (style.anchor(), style.size(), number(style.get("winkel"), 0.0));
    if let (Some((w, h)), Some(_)) = (frame, style.get("align")) {
        x += match side {
            Side::Left => 0.0,
            Side::Middle => w / 2.0,
            Side::Right => w,
        };
        y += match height {
            Height::Top => 0.0,
            Height::Middle => h / 2.0,
            Height::Bottom | Height::Baseline => h,
        };
    }
    let (sin, cos) = angle.to_radians().sin_cos();
    let above = if height == Height::Middle { (t.split('\n').count() - 1) as f64 / 2.0 } else { 0.0 };
    t.split('\n').enumerate().map(|(k, line)| {
        let d = (k as f64 - above) * size;
        Shape::Text(Text { at: (x + d * sin, y + d * cos), text: line.into(), size, angle, side, height, role: role.clone(), framed: false })
    }).collect()
}

fn text_width(t: &str, size: f64) -> f64 {
    t.chars().count() as f64 * ADVANCE * size
}

/// The text as its placeholder shows it, broken or cut at the width of the box, and the box.
fn boxed(t: &str, placeholder: &Element, style: &Style) -> (String, Option<Point>) {
    if matches!(placeholder.attr("wd"), None | Some("")) {
        return (t.to_owned(), None);
    }
    let (w, size) = (of(placeholder, "wd"), style.size());
    let shown = match style.get("tc") {
        Some("6") => {
            let mut out: Vec<String> = Vec::new();
            for paragraph in lines(t).split('\n') {
                let mut line = String::new();
                for word in paragraph.split_whitespace() {
                    let longer = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
                    if !line.is_empty() && text_width(&longer, size) > w {
                        out.push(std::mem::replace(&mut line, word.to_owned()));
                    } else {
                        line = longer;
                    }
                }
                out.extend(Some(line).filter(|l| !l.is_empty()));
            }
            out.join("\n")
        }
        tc if tc == Some("5") || style.get("pl") == Some("1") => {
            let mut line = lines(t).split('\n').next().unwrap_or("").to_owned();
            while !line.is_empty() && text_width(&line, size) > w {
                line.pop();
            }
            line
        }
        _ => t.to_owned(),
    };
    (shown, Some((w, of(placeholder, "hg"))))
}

/// The name in `../P[@id='name']`.
fn path_name(path: Option<&str>) -> Option<&str> {
    path?.strip_prefix("../P[@id='")?.split_once("']").map(|(name, _)| name).filter(|n| !n.is_empty())
}

fn placeholders(e: &Element, own: &str, out: &mut Vec<Shape>) {
    for ph in e.children("PHL").filter(|ph| ph.attr("hide").is_none()) {
        let Some(name) = path_name(ph.attr("xpath")) else { continue };
        let v = values(e, name, own);
        if v.is_empty() {
            continue;
        }
        let style = Style::read(ph.attr("style"));
        let (shown, frame) = boxed(&v, ph, &style);
        let role = match style.get("wstype") {
            Some("BMKZ") => Role::Tag,
            Some("QV") => Role::CrossReference,
            _ => Role::Field(name.into()),
        };
        out.extend(texts(&shown, place(ph), &style, &role, frame));
    }
}

/// The rows of a data block `params="QV,False;Funktionstext,True"`: the properties not hidden (`True`).
fn data_block(symbol: &Element, block: &Element, own: &str, out: &mut Vec<Shape>) {
    let mut rows = Vec::new();
    for part in block.attr("params").unwrap_or("").split(';') {
        let (name, hidden) = part.split_once(',').unwrap_or((part, ""));
        if hidden.trim() == "True" || name.is_empty() {
            continue;
        }
        let (v, role) = if name == "QV" {
            (value(symbol.children("QV").find_map(|q| property(q, "QV").next()), own), Role::CrossReference)
        } else {
            (values(symbol, name, own), Role::Field(name.into()))
        };
        rows.extend(lines(&v).split('\n').filter(|l| !l.is_empty()).map(|l| (l.to_owned(), role.clone())));
    }
    let style = Style::read(block.attr("style"));
    let ((x, y), size) = (place(block), style.size());
    let bits = (number(style.get("align"), 0.0) as i64 & !24).to_string();
    let mut style = style;
    style.0.push(("align", &bits));
    for (k, (row, role)) in rows.iter().enumerate() {
        out.extend(texts(row, (x, y + k as f64 * BLOCK_SPACING * size), &style, role, None));
    }
}

/// The connection points of a symbol, in the order of the file, by which the database counts them.
pub fn pins(symbol: &Element) -> Vec<Pin> {
    all_below(symbol, "Pin").into_iter().map(|p| {
        let direction = p.attr("connDir").filter(|d| !d.is_empty()).or(p.attr("dir"));
        let direction = number(direction, 0.0) as i64;
        Pin {
            at: first_point(p.attr("pos")),
            direction: if matches!(direction, 1 | 2 | 4 | 8) { direction as u8 } else { 0 },
            number: printed(&lines(p.attr("nr").unwrap_or(""))),
            name: lines(p.attr("nm").unwrap_or("")),
        }
    }).collect()
}

/// The texts of a symbol relative to its origin.
pub fn symbol_texts(symbol: &Element, own: &str) -> Vec<Shape> {
    let mut out = Vec::new();
    placeholders(symbol, own, &mut out);
    let in_block = symbol.children("DataBlock").any(|b| b.attr("params").unwrap_or("").split(';').any(|p| p.starts_with("QV,False")));
    if !in_block {
        symbol.children("QV").for_each(|q| placeholders(q, own, &mut out));
    }
    for block in symbol.children("DataBlock") {
        data_block(symbol, block, own, &mut out);
    }
    for group in all_below(symbol, "PinGP") {
        placeholders(group, own, &mut out);
        group.children("QV").for_each(|q| placeholders(q, own, &mut out));
        for ph in group.children("PH").filter(|ph| ph.attr("hide").is_none()) {
            let Some(p) = ph.child("P") else { continue };
            let style = Style::read(ph.attr("style"));
            let (shown, frame) = boxed(&value(Some(p), own), ph, &style);
            out.extend(texts(&shown, place(ph), &style, &Role::Field(p.attr("id").unwrap_or("").into()), frame));
        }
    }
    for p in all_below(symbol, "Pin").into_iter().chain(all_below(symbol, "VPin")) {
        let (x, y) = first_point(p.attr("pos"));
        for [text, place, style, hide] in [["nr", "posNR", "styleNR", "hideNR"], ["nm", "posNM", "styleNM", "hideNM"]] {
            let shown = printed(p.attr(text).unwrap_or(""));
            let Some(&(dx, dy)) = points(p.attr(place)).first() else { continue };
            if !shown.is_empty() && p.attr(hide).is_none() {
                out.extend(texts(&shown, (x + dx, y + dy), &Style::read(p.attr(style)), &Role::Pin, None));
            }
        }
    }
    out
}

/// The graphics of a symbol relative to its origin, without its texts.
pub fn symbol_shapes(symbol: &Element, counts: &mut Counts) -> Vec<Shape> {
    let mut out = shapes(symbol, (0.0, 0.0), ON_SYMBOL, counts);
    for group in all_below(symbol, "PinGP") {
        out.extend(shapes(group, (0.0, 0.0), ON_PIN_GROUP, counts));
    }
    out
}

/// An image as the program shows it: PNG and JPEG as they are, the first picture of a GIF as PNG.
pub fn image(e: &Element, (ox, oy): Point, data: &[u8], counts: &mut Counts) -> Option<Shape> {
    let (data, extension) = if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        (BASE64_STANDARD.encode(data), "png")
    } else if data.starts_with(b"\xff\xd8") && data.len() >= 8 {
        (BASE64_STANDARD.encode(data), "jpg")
    } else if data.starts_with(b"GIF8") {
        let mut reader = image::ImageReader::with_format(Cursor::new(data), image::ImageFormat::Gif);
        let mut limits = image::Limits::default();
        (limits.max_image_width, limits.max_image_height) = (Some(8192), Some(8192));
        reader.limits(limits);
        let mut png = Cursor::new(Vec::new());
        reader.decode().ok()?.into_rgba8().write_to(&mut png, image::ImageFormat::Png).ok()?;
        count(counts, "GIF image kept as PNG");
        (BASE64_STANDARD.encode(png.into_inner()), "png")
    } else {
        return None;
    };
    let ((x, y), w, h) = (place(e), of(e, "wd"), of(e, "hg"));
    let scale = Some(number(e.attr("faktor"), 1.0)).filter(|&f| f != 0.0).unwrap_or(1.0);
    Some(Shape::Image { a: (ox + x, oy + y), b: (ox + x + w * scale, oy + y + h * scale), data, extension })
}

/// The sheet frame with its title block, and the values of its fields.
pub fn template(e: Option<&Element>, own: &str, counts: &mut Counts) -> (Vec<Shape>, BTreeMap<String, String>) {
    let mut fields = BTreeMap::new();
    let Some(e) = e else { return (Vec::new(), fields) };
    let mut out = shapes(e, (0.0, 0.0), ON_TEMPLATE, counts);
    for ph in e.children("PH") {
        let Some(p) = ph.child("P") else { continue };
        let (id, v) = (p.attr("id").unwrap_or(""), value(Some(p), own));
        fields.insert(id.to_owned(), v.clone());
        if ph.attr("hide").is_some() {
            continue;
        }
        let style = Style::read(ph.attr("style"));
        let (shown, frame) = boxed(&v, ph, &style);
        let (mut x, mut y) = place(ph);
        // Without an anchor in the box, the baseline is at its lower edge.
        if let (Some((_, h)), None) = (frame, style.get("align")) {
            let (sin, cos) = number(style.get("winkel"), 0.0).to_radians().sin_cos();
            (x, y) = (x + h * sin, y + h * cos);
        }
        out.extend(texts(&shown, (x, y), &style, &Role::Field(id.into()), frame));
    }
    for logo in e.children("logo") {
        for im in logo.descendants("image") {
            // Older projects: an image without a size has that of its logo.
            let mut im = im.clone();
            if of(&im, "wd") == 0.0 {
                im.attrs.retain(|(k, _)| !matches!(k.as_str(), "x" | "y" | "wd" | "hg"));
                im.attrs.extend(["x", "y", "wd", "hg"].map(|k| (k.to_owned(), logo.attr(k).unwrap_or("0").to_owned())));
            }
            let data = BASE64_STANDARD.decode(im.text.split_whitespace().collect::<String>()).unwrap_or_default();
            out.extend(image(&im, (0.0, 0.0), &data, counts));
        }
    }
    for s in &mut out {
        if let Shape::Text(t) = s {
            t.framed = true;
        }
    }
    (out, fields)
}

/// Shapes of a page that are no plain shapes: pipes (`mVL`), placeholders and dimensions, and how many pipes.
pub fn page_shapes(page: &Element, counts: &mut Counts) -> (Vec<Shape>, usize) {
    let (mut out, mut pipes) = (Vec::new(), 0);
    for line in page.children("CN") {
        match line.attr("type") {
            Some("mVL") => {
                for pl in line.children("polyline") {
                    let points = points(pl.attr("points"));
                    if points.len() > 1 {
                        out.push(Shape::Path { points, closed: false, filled: false, dashed: false, width: Some(of(pl, "dk")).filter(|&w| w != 0.0) });
                    }
                }
                pipes += 1;
            }
            None | Some("" | "BrL") => {}
            Some(t) => count(counts, format!("CN {t}")),
        }
    }
    for ph in page.children("PHL").filter(|ph| ph.attr("hide").is_none()) {
        let v = path_name(ph.attr("xpath")).map(|name| values(page, name, "")).unwrap_or_default();
        if !placeholder(&v, ph, (0.0, 0.0), &Role::Free, &mut out) {
            count(counts, "empty PHL");
        }
    }
    for q in page.children("QV") {
        let before = out.len();
        placeholders(q, "", &mut out);
        if out.len() == before {
            count(counts, "empty QV");
        }
    }
    for ph in page.children("PH") {
        let p = ph.child("P");
        let role = Role::Field(p.and_then(|p| p.attr("id")).unwrap_or("").into());
        if ph.attr("hide").is_some() || !placeholder(&value(p, ""), ph, (0.0, 0.0), &role, &mut out) {
            count(counts, "empty PH");
        }
    }
    for dimension in page.children("DM") {
        out.extend(shapes(dimension, place(dimension), &["PH"], counts));
        for ph in dimension.children("PH").filter(|ph| ph.attr("hide").is_none()) {
            placeholder(&value(ph.child("P"), ""), ph, place(dimension), &Role::Free, &mut out);
        }
        for _ in ["sle", "ele"].iter().filter(|k| dimension.attr(k) == Some("1")) {
            count(counts, "arrow of a dimension, whose shape is not in the file");
        }
    }
    (out, pipes)
}

fn placeholder(v: &str, ph: &Element, (ox, oy): Point, role: &Role, out: &mut Vec<Shape>) -> bool {
    if v.trim().is_empty() {
        return false;
    }
    let style = Style::read(ph.attr("style"));
    let (shown, frame) = boxed(v, ph, &style);
    let (x, y) = place(ph);
    out.extend(texts(&shown, (ox + x, oy + y), &style, role, frame));
    true
}

/// The shape at another place.
pub fn moved(mut s: Shape, dx: f64, dy: f64) -> Shape {
    let shift = |p: &mut Point| *p = (p.0 + dx, p.1 + dy);
    match &mut s {
        Shape::Line { a, b, .. } | Shape::Image { a, b, .. } => [a, b].into_iter().for_each(shift),
        Shape::Path { points, .. } => points.iter_mut().for_each(shift),
        Shape::Circle { center, .. } | Shape::Arc { center, .. } => shift(center),
        Shape::Text(t) => shift(&mut t.at),
    }
    s
}

#[cfg(test)]
mod tests;
