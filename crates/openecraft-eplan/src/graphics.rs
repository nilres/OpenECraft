//! What is drawn on a page besides functions: free graphics, texts, dimensions, pictures, blocks, symbols without a
//! function, the texts of evaluated pages, and the forms and frames of pages.

#[cfg(test)]
mod tests;

use crate::archive::Files;
use crate::eod::{Kind, Kinds, Prop, Reader, Record, Table, Value};
use crate::project::{Props, SymbolRef};
use crate::symbols::{self, drawing_kinds, Libraries, Shape};
use std::f64::consts::FRAC_PI_2;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Kinds of properties of drawings that symbols do not have.
const KINDS: [(u16, Kind); 8] = [
    (0xF0E7, Kind::Text),
    (0xF141, Kind::Point),
    (0xF144, Kind::Point),
    (0xF147, Kind::Point),
    (0xF148, Kind::Point),
    (0xF149, Kind::Point),
    (0xF14A, Kind::Text),
    (0xEBFC, Kind::U16),
];
pub(crate) const LAYER_KINDS: [(u16, Kind); 11] = [
    (0xEA61, Kind::Ref),
    (0xEFED, Kind::Ref),
    (0xEFF0, Kind::Text),
    (0xEFF1, Kind::Text),
    (0xEFF2, Kind::U16),
    (0xEFF3, Kind::U16),
    (0xEFF4, Kind::U16),
    (0xEFF5, Kind::F64),
    (0xEFEE, Kind::U8),
    (0xEFEF, Kind::U8),
    (0xEFF9, Kind::U8),
];
const FORM_KINDS: [(u16, Kind); 3] = [(0xEB65, Kind::F64), (0xEB69, Kind::U8), (0xEDE6, Kind::Text)];

/// Classes of what drawings belong to.
const PAGE: u16 = 4;
const FRAME: u16 = 21;
const FORM: u16 = 51;
/// Classes of drawings.
const MACRO: u16 = 26;
pub(crate) const TEXTS: [u16; 2] = [30, 83];
const SYMBOL: u16 = 42;
const EVALUATED: u16 = 52;
const PLACEHOLDER: u16 = 53;
const RECTANGLES: [u16; 2] = [89, 128];
const PICTURE: u16 = 91;
const DIMENSION: u16 = 97;
const LINK: u16 = 122;
const BLOCK: u16 = 144;
/// The color of the layer.
const COLOR_OF_LAYER: i64 = 49534;
/// Height and anchor of a text whose layer has none.
const TEXT: (f64, i64) = (2.5, 7);
/// Blocks in blocks and macros in macros.
const DEEPEST: usize = 8;
const MOST_GROUPS: usize = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dash {
    #[default]
    None,
    Dashed,
    DashDotted,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Style {
    pub dash: Dash,
    /// Printed in black and white: only the color of the background and one close to it are others.
    pub color: Option<[u8; 3]>,
    pub width: Option<f64>,
    pub filled: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub pos: (f64, f64),
    pub text: String,
    pub height: f64,
    /// The height is one on paper, whatever the scale of the page: that of a dimension, and of a text on one of the layers
    /// 490 to 493, where a panel layout has the names of what is mounted.
    pub on_paper: bool,
    /// Against the clock, in radians.
    pub angle: f64,
    /// The anchor, 1 to 15.
    pub anchor: i64,
    pub color: Option<[u8; 3]>,
    pub bold: bool,
    pub italic: bool,
    /// The object an evaluated text shows a property of: class and id.
    pub of: Option<(u16, u32)>,
}

/// Something drawn, in mm, y up.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Shape(Shape, Style),
    Text(Text),
    /// Two corners and the file in the archive.
    Picture([(f64, f64); 2], String),
}

/// What is not drawn, and why.
#[derive(Clone, Debug, PartialEq)]
pub enum LeftOut {
    HiddenLayer,
    Class(u16),
    SymbolWithoutVariant,
    /// The id of the block and where it is placed.
    UnreadableBlock(u32, Option<(f64, f64)>),
    /// The path the project has for it.
    MissingPicture(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    pub items: Vec<Item>,
    pub left_out: Vec<LeftOut>,
}

/// A place for the value of a property in a form or frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Placeholder {
    pub property: Option<i64>,
    pub index: i64,
    /// What has the property: 4 the page, 14 the project, 21 the frame, 53 a column.
    pub source: Option<i64>,
    pub pos: (f64, f64),
    pub height: f64,
    pub angle: f64,
    pub anchor: i64,
    /// Width and height of its box, if it has one.
    pub frame: Option<(f64, f64)>,
}

/// The form of an evaluated page or the frame of a page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Form {
    pub name: String,
    pub drawing: Drawing,
    pub placeholders: Vec<Placeholder>,
    /// Properties: number, index and text.
    pub fields: Vec<(u16, u16, String)>,
    /// Size of the sheet of a frame.
    pub size: Option<(f64, f64)>,
    /// Where the first column of a frame begins, and the widths of the columns.
    pub columns: (f64, Vec<f64>),
}

#[derive(Clone, Debug, Default)]
struct Layer {
    hidden: bool,
    text: Option<(f64, i64)>,
    color: Option<i64>,
    width: Option<f64>,
}

pub struct Graphics<'a> {
    files: &'a Files,
    folder: String,
    language: Option<String>,
    libraries: Option<&'a Libraries<'a>>,
    layers: HashMap<Option<i64>, Layer>,
    pub instances: Table,
    pub blocks: Table,
    evaluated: Table,
    forms: Table,
    /// Records that cannot be read, by table.
    pub unreadable: BTreeMap<&'static str, usize>,
    /// Records of `instances` and `evaluated` by class and id of what they belong to.
    drawn_on: HashMap<(u16, u32), Vec<usize>>,
    evaluated_on: HashMap<u32, Vec<usize>>,
    pictures: Pictures,
    /// Up to version 2.2 bold and italic were not printed.
    plain_texts: bool,
}

/// The kinds of the properties of drawings on pages.
pub(crate) fn kinds() -> Kinds {
    drawing_kinds().into_iter().chain(KINDS).collect()
}

/// The angle of a text along a line, in radians: read from below or, if the line is upright, from the right.
fn along(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (x, y) = (b.0 - a.0, b.1 - a.1);
    if x.abs() < 1e-6 { if y.abs() < 1e-6 { 0.0 } else { FRAC_PI_2 } } else { (y / x).atan() }
}

impl<'a> Graphics<'a> {
    /// The drawings of the project in this folder; texts are in this language if they have it, `version` is the version of the program that wrote it.
    pub fn read(files: &'a Files, folder: &str, libraries: Option<&'a Libraries<'a>>, language: Option<&str>, version: &str) -> Graphics<'a> {
        let folder = folder.to_lowercase();
        let mut reader = Reader::new(files);
        let kinds = kinds();
        let mut unreadable = BTreeMap::new();
        let mut table = |name: &'static str, more: &[(u16, Kind)]| {
            let kinds = kinds.iter().map(|(&id, &kind)| (id, kind)).chain(more.iter().copied()).collect();
            let t = reader.drawings(&format!("{folder}{name}.eod"), &kinds);
            unreadable.insert(name, t.unknown);
            t
        };
        let layers = layers(&table("layer", &LAYER_KINDS));
        let (instances, blocks, evaluated) = (table("instance", &[]), table("block", &[]), table("placeholdertext", &[]));
        let forms = table("form", &FORM_KINDS);
        let owners = |t: &Table| -> Vec<(usize, (u16, u32))> { t.records.iter().enumerate().filter_map(|(i, r)| Some((i, reference(r.props.as_deref()?, 0xEBF2)?))).collect() };
        let (mut drawn_on, mut evaluated_on): (HashMap<_, Vec<_>>, HashMap<_, Vec<_>>) = Default::default();
        owners(&instances).into_iter().for_each(|(i, owner)| drawn_on.entry(owner).or_default().push(i));
        owners(&evaluated).into_iter().filter(|o| o.1 .0 == PAGE).for_each(|(i, owner)| evaluated_on.entry(owner.1).or_default().push(i));
        let used = instances.records.iter().chain(&blocks.records).filter(|r| r.class == PICTURE).filter_map(|r| r.props.as_deref()?.text(0xF0E7));
        let pictures = Pictures::find(files, &folder, used);
        let mut version = version.split('.').map(|n| n.trim().parse::<u32>());
        let plain_texts = matches!((version.next(), version.next()), (Some(Ok(a)), Some(Ok(b))) if (a, b) <= (2, 2));
        Graphics { files, folder, language: language.map(String::from), libraries, layers, instances, blocks, evaluated, forms, unreadable, drawn_on, evaluated_on, pictures, plain_texts }
    }

    /// Whether what is on a layer is not printed.
    pub fn is_hidden(&self, layer: Option<i64>) -> bool {
        self.layers.get(&layer).is_some_and(|l| l.hidden)
    }

    /// The objects drawn on a page.
    pub fn on_page(&self, page: u32) -> impl Iterator<Item = &Record> {
        self.belonging_to((PAGE, page))
    }

    /// The file of a picture.
    pub fn picture_file(&self, path: &str) -> Option<&'a [u8]> {
        self.files.get(path)
    }

    /// Pages something is drawn on.
    pub fn pages(&self) -> BTreeSet<u32> {
        self.drawn_on.keys().filter(|o| o.0 == PAGE).map(|o| o.1).chain(self.evaluated_on.keys().copied()).collect()
    }

    fn belonging_to(&self, owner: (u16, u32)) -> impl Iterator<Item = &Record> {
        self.drawn_on.get(&owner).into_iter().flatten().map(|&i| &self.instances.records[i])
    }

    /// The drawing of a page, without that of these macros.
    pub fn page(&self, page: u32, without: &HashSet<u32>) -> Drawing {
        let mut out = Drawing::default();
        for r in self.on_page(page) {
            let Some(p) = r.props.as_deref() else { continue };
            if !without.is_empty() && self.macros(p).iter().any(|m| without.contains(m)) {
                continue;
            }
            if self.is_hidden(p.int(0xEBFB)) {
                out.left_out.push(LeftOut::HiddenLayer);
                continue;
            }
            match r.class {
                BLOCK => self.block(p, 0, &mut out),
                DIMENSION => self.dimension(p, &mut out),
                PICTURE => self.picture(p, &mut out),
                SYMBOL => self.symbol(p, &mut out),
                30 | 31 | 32 | 34 | 44 | 83 | 89 | LINK | 128 => out.items.extend(self.item(r.class, p)),
                class => out.left_out.push(LeftOut::Class(class)),
            }
        }
        out
    }

    /// The macros an object belongs to, from the inside.
    pub(crate) fn macros(&self, p: &[Prop]) -> Vec<u32> {
        let (mut out, mut at) = (Vec::new(), reference(p, 0xEBF1));
        while let Some((MACRO, id)) = at.filter(|a| !out.contains(&a.1) && out.len() < MOST_GROUPS) {
            out.push(id);
            at = self.instances.get(id).filter(|r| r.class == MACRO).and_then(|r| reference(r.props.as_deref()?, 0xEBF1));
        }
        out
    }

    fn color(&self, color: Option<i64>, layer: Option<i64>) -> Option<[u8; 3]> {
        let of_layer = || self.layers.get(&layer).and_then(|l| l.color);
        match color.filter(|&c| c != COLOR_OF_LAYER).or_else(of_layer)? {
            65533 => Some([255; 3]),
            65532 => Some([225; 3]),
            _ => None,
        }
    }

    fn style(&self, p: &[Prop]) -> Style {
        let layer = p.int(0xEBFB);
        let dash = match p.int(0xEBFC) {
            None | Some(0) => Dash::None,
            Some(3) => Dash::DashDotted,
            Some(_) => Dash::Dashed,
        };
        let width = p.float(0xEBFE).filter(|w| *w > 0.0).or_else(|| self.layers.get(&layer)?.width).filter(|w| *w > 0.0);
        Style { dash, color: self.color(p.int(0xEBFD), layer), width, filled: false }
    }

    /// A line, an outline or a text.
    pub(crate) fn item(&self, class: u16, p: &[Prop]) -> Option<Item> {
        if self.is_hidden(p.int(0xEBFB)) {
            return None;
        }
        if TEXTS.contains(&class) || [EVALUATED, LINK].contains(&class) {
            return self.text(class, p).map(Item::Text);
        }
        let shape = match class {
            31 => {
                let end = |id| if p.value(id).is_none() { Some((0.0, 0.0)) } else { point(p, id) };
                Shape::Line([end(0xEC73)?, end(0xEC74)?])
            }
            34 | 44 if p.value(0xECCD).is_none() => {
                // Newer projects have the points in one list, and may have a second one with something else.
                let points = p.iter().filter(|q| q.id == 0x0382).find_map(|q| if let Value::Points(l) = &q.value { Some(l.clone()).filter(|l| !l.is_empty()) } else { None })?;
                symbols::path(points, class == 44)?
            }
            _ => symbols::shape(class, p)?,
        };
        let filled = matches!(shape, Shape::Path(_, true)) && p.int(0xEBF4).unwrap_or_default() & 64 != 0;
        Some(Item::Shape(shape, Style { filled: filled && class != 32, ..self.style(p) }))
    }

    fn text(&self, class: u16, p: &[Prop]) -> Option<Text> {
        if TEXTS.contains(&class) && p.int(0xEBF6) == Some(1) {
            return None;
        }
        let mut text = shown(p.text(if class == LINK { 0xF281 } else { 0xEC5F })?, self.language.as_deref());
        if text.trim().is_empty() {
            return None;
        }
        let format = object(p, 0xEC59).unwrap_or_default();
        let f = self.format(p);
        let flags = format.int(0xEE25).unwrap_or_default();
        if let Some(width) = format.float(0xEE27).filter(|w| *w != 0.0 && flags & 0x10 != 0 && (class == EVALUATED || p.int(0xEBF4).unwrap_or_default() & 1 != 0)) {
            text = wrapped(&text, width, f.0);
        }
        let flags = if self.plain_texts { 0 } else { flags };
        Some(Text {
            pos: point(p, 0xEC55).unwrap_or_default(),
            text,
            height: f.0,
            on_paper: matches!(p.int(0xEBFB), Some(490..=493)),
            angle: f.1,
            anchor: f.2,
            color: self.color(format.int(0xEE24), p.int(0xEBFB)),
            bold: flags & 1 != 0,
            italic: flags & 2 != 0,
            of: reference(p, 0xEE14).filter(|_| class == EVALUATED),
        })
    }

    /// Height, angle and anchor of a text or placeholder; what is not given is that of its layer.
    fn format(&self, p: &[Prop]) -> (f64, f64, i64) {
        let format = object(p, 0xEC59).unwrap_or_default();
        let layer = self.layers.get(&p.int(0xEBFB)).and_then(|l| l.text).unwrap_or(TEXT);
        let height = format.float(0xEE21).filter(|h| *h != 0.0).unwrap_or(layer.0);
        (height, format.float(0xEE22).unwrap_or_default(), format.int(0xEE26).filter(|a| *a != 0).unwrap_or(layer.1))
    }

    pub(crate) fn block(&self, p: &[Prop], depth: usize, out: &mut Drawing) {
        let Some((_, id)) = reference(p, 0xEA69) else { return };
        // At the origin of the block it is in, the place is not stored.
        let place = place(p).or_else(|| (depth > 0 && object(p, 0xEF11).is_some()).then_some((0.0, 0.0)));
        let Some(block) = self.blocks.get(id) else { return };
        let Some(parts) = block.props.as_deref() else {
            out.left_out.push(LeftOut::UnreadableBlock(id, place));
            return;
        };
        let Some(place) = place else { return };
        let mut inner = Drawing::default();
        for part in parts.iter().filter(|q| q.id == 0xEA65) {
            let Value::Object(class, part) = &part.value else { continue };
            if !matches!(part.value(0xEBFB), None | Some(Value::Int(_))) {
                continue;
            }
            if *class != BLOCK {
                inner.items.extend(self.item(*class, part));
            } else if depth < DEEPEST {
                self.block(part, depth + 1, &mut inner);
            }
        }
        out.items.extend(inner.items.into_iter().map(|i| i.moved(place, 1.0)));
        out.left_out.extend(inner.left_out);
    }

    /// The points measured, the line between them and the distance, which is written along that line.
    fn dimension(&self, p: &[Prop], out: &mut Drawing) {
        let [Some(a), Some(b), Some(c), Some(d), Some(pos)] = [0xF141, 0xF144, 0xF147, 0xF148, 0xF149].map(|id| point(p, id)) else { return };
        let text = p.text(0xF14A).filter(|t| !t.is_empty()).map(String::from).unwrap_or_else(|| {
            let (x, y) = ((a.0 - b.0).abs(), (a.1 - b.1).abs());
            let distance = if x > 1e-6 && y > 1e-6 { x.hypot(y) } else { x + y };
            format!("{distance:.1}").trim_end_matches('0').trim_end_matches('.').to_string()
        });
        let style = self.style(p);
        out.items.extend([[a, c], [b, d], [c, d]].map(|l| Item::Shape(Shape::Line(l), style)));
        let anchor = object(p, 0xF112).and_then(|f| f.int(0xEE26)).filter(|a| *a != 0).unwrap_or(8);
        out.items.push(Item::Text(Text { pos, text: text.replace('.', ","), height: self.format(p).0, on_paper: true, angle: along(c, d), anchor, color: style.color, bold: false, italic: false, of: None }));
    }

    fn picture(&self, p: &[Prop], out: &mut Drawing) {
        let (Some(a), Some(b)) = (point(p, 0xF0D3), point(p, 0xF0D4)) else { return };
        if p.int(0xEBF6) == Some(1) {
            return;
        }
        let path = p.text(0xF0E7).unwrap_or_default();
        match self.pictures.file(self.files, &self.folder, path) {
            Some(file) => out.items.push(Item::Picture([a, b], file)),
            None => out.left_out.push(LeftOut::MissingPicture(path.to_string())),
        }
    }

    /// A symbol without a function: an angle, a junction, a sign.
    fn symbol(&self, p: &[Prop], out: &mut Drawing) {
        let (Some(place), Some(libraries)) = (place(p), self.libraries) else { return };
        let Some(v) = libraries.variant(SymbolRef { library: p.int(0xEF4D), symbol: p.int(0xEF4E), variant: p.int(0xEF4F) }) else {
            out.left_out.push(LeftOut::SymbolWithoutVariant);
            return;
        };
        out.items.extend(libraries.shapes(v).into_iter().map(|s| Item::Shape(s, Style::default()).moved(place, 1.0)));
    }

    /// The texts the program wrote on an evaluated page: terminal diagrams, cable diagrams, parts lists, title pages.
    pub fn evaluated(&self, page: u32) -> Vec<Text> {
        let on_page = self.evaluated_on.get(&page).into_iter().flatten().map(|&i| &self.evaluated.records[i]);
        on_page
            .filter_map(|r| {
                let p = r.props.as_deref()?;
                // Those of a form that is no longer there are not shown.
                let gone = |(class, id)| class == 3 && self.instances.get(id).is_none_or(|r| r.class != 3);
                if reference(p, 0xEBF1).is_some_and(gone) || self.is_hidden(p.int(0xEBFB)) {
                    return None;
                }
                self.text(r.class, p)
            })
            .collect()
    }

    /// The form with this name, without what is below `from`: the title block belongs to the frame.
    pub fn form(&self, name: &str, kind: Option<i64>, from: f64) -> Option<Form> {
        let named = || self.named_forms().filter(|(_, p)| p.text(0xEDE6) == Some(name));
        let (id, p) = named().find(|(_, p)| p.int(0xEDE5) == kind).or_else(|| named().next())?;
        let mut form = Form { name: name.to_string(), fields: fields(p), ..Default::default() };
        for r in self.belonging_to((FORM, id)) {
            let Some(p) = r.props.as_deref().filter(|p| self.is_drawn(p)) else { continue };
            if r.class == PLACEHOLDER {
                form.placeholders.extend(Some(self.placeholder(p)).filter(|h| h.pos.1 >= from));
                continue;
            }
            let mut drawn = Drawing::default();
            if r.class == PICTURE {
                self.picture(p, &mut drawn);
            } else {
                drawn.items.extend(self.item(r.class, p));
            }
            form.drawing.items.extend(drawn.items.into_iter().filter(|i| i.lowest() >= from));
            form.drawing.left_out.extend(drawn.left_out);
        }
        Some(form)
    }

    /// The frame with this name.
    pub fn frame(&self, name: &str) -> Option<Form> {
        let (id, p) = self.named_forms().filter(|(id, p)| p.text(0xEDE6) == Some(name) && self.forms.get(*id).is_some_and(|r| r.class == FRAME)).last()?;
        let mut form = Form { name: name.to_string(), fields: fields(p), ..Default::default() };
        let mut edges = Vec::new();
        for r in self.belonging_to((FRAME, id)) {
            let Some(p) = r.props.as_deref().filter(|p| self.is_drawn(p)) else { continue };
            match (r.class, point(p, 0xF0D4)) {
                // The edge of the sheet: a rectangle from (0, 0), which is not stored. It is not printed.
                (class, Some(corner)) if RECTANGLES.contains(&class) && p.value(0xF0D3).is_none() => edges.push(corner),
                (PLACEHOLDER, _) => form.placeholders.push(self.placeholder(p)),
                (PICTURE, _) => self.picture(p, &mut form.drawing),
                (class, _) => form.drawing.items.extend(self.item(class, p)),
            }
        }
        let stated = object(p, 0xEA65).and_then(|o| point(o, 0xF0D4)).filter(|s| s.0 > 0.0 && s.1 > 0.0);
        let largest = edges.into_iter().filter(|e| e.0 > 50.0 && e.1 > 50.0).fold(None, |best: Option<(f64, f64)>, e| best.filter(|b| b.0 * b.1 >= e.0 * e.1).or(Some(e)));
        form.size = stated.or(largest);
        let widths = p.iter().find_map(|q| if let Value::Numbers(21509, l) = &q.value { Some(l.clone()) } else { None }).filter(|l| !l.is_empty());
        let single = || p.iter().filter(|q| q.id == 0xEB65).filter_map(|q| if let Value::Float(w) = q.value { Some(w) } else { None }).collect();
        form.columns = (point(p, 0xEB67).map_or(0.0, |o| o.0), widths.unwrap_or_else(single));
        Some(form)
    }

    fn named_forms(&self) -> impl Iterator<Item = (u32, &[Prop])> {
        self.forms.records.iter().filter_map(|r| Some((r.id, r.props.as_deref()?)))
    }

    fn is_drawn(&self, p: &[Prop]) -> bool {
        p.int(0xEBF6) != Some(1) && !self.is_hidden(p.int(0xEBFB))
    }

    pub(crate) fn placeholder(&self, p: &[Prop]) -> Placeholder {
        let (height, angle, anchor) = self.format(p);
        let format = object(p, 0xEC59).unwrap_or_default();
        Placeholder {
            property: p.int(0xED63),
            index: p.int(0xED64).unwrap_or_default(),
            source: p.int(0xEE17),
            pos: point(p, 0xEC55).unwrap_or_default(),
            height,
            angle,
            anchor,
            frame: format.float(0xEE28).filter(|h| *h > 0.0).map(|h| (format.float(0xEE27).unwrap_or_default(), h)),
        }
    }
}

impl Item {
    /// Moved by `d`, before that made smaller by `scale`.
    pub fn moved(self, d: (f64, f64), scale: f64) -> Item {
        let to = |p: (f64, f64)| (p.0 / scale + d.0, p.1 / scale + d.1);
        match self {
            Item::Shape(Shape::Line(l), s) => Item::Shape(Shape::Line(l.map(to)), s),
            Item::Shape(Shape::Path(l, closed), s) => Item::Shape(Shape::Path(l.into_iter().map(to).collect(), closed), s),
            Item::Shape(Shape::Arc { center, radius, from, to: end }, s) => Item::Shape(Shape::Arc { center: to(center), radius: radius / scale, from, to: end }, s),
            Item::Text(t) => Item::Text(Text { pos: to(t.pos), height: if t.on_paper { t.height } else { t.height / scale }, ..t }),
            Item::Picture(corners, file) => Item::Picture(corners.map(to), file),
        }
    }

    /// Its lowest point; of arcs the center and of texts the anchor.
    fn lowest(&self) -> f64 {
        let lowest = |l: &[(f64, f64)]| l.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        match self {
            Item::Shape(Shape::Line(l), _) | Item::Picture(l, _) => lowest(l),
            Item::Shape(Shape::Path(l, _), _) => lowest(l),
            Item::Shape(Shape::Arc { center, .. }, _) => center.1,
            Item::Text(t) => t.pos.1,
        }
    }
}

fn layers(table: &Table) -> HashMap<Option<i64>, Layer> {
    let mut out: HashMap<Option<i64>, Layer> = HashMap::new();
    for p in table.records.iter().filter_map(|r| r.props.as_deref()).filter(|p| !p.is_empty()) {
        let layer = out.entry(p.int(0xEFF2)).or_default();
        let named_hidden = p.text(0xEFF0).is_some_and(|n| ["HIDDEN", "VIS"].contains(&n.to_uppercase().as_str()));
        layer.hidden |= named_hidden || p.int(0xEFEF) == Some(0);
        let format = object(p, 0xEFF8).unwrap_or(p);
        layer.text = Some((format.float(0xEE21).filter(|h| *h != 0.0).unwrap_or(TEXT.0), format.int(0xEE26).filter(|a| *a != 0).unwrap_or(TEXT.1)));
        layer.color = p.int(0xEFF4);
        layer.width = p.float(0xEFF5).or(layer.width);
    }
    out
}

fn fields(p: &[Prop]) -> Vec<(u16, u16, String)> {
    p.entries(0xEA6B).into_iter().map(|(id, index, text)| (id, index, text.to_string())).collect()
}

fn point(p: &[Prop], id: u16) -> Option<(f64, f64)> {
    match p.value(id)? {
        Value::Point(x, y) => Some((*x, *y)),
        _ => None,
    }
}

fn object(p: &[Prop], id: u16) -> Option<&[Prop]> {
    p.iter().filter(|q| q.id == id).find_map(|q| if let Value::Object(_, o) = &q.value { Some(o.as_slice()) } else { None })
}

pub(crate) fn reference(p: &[Prop], id: u16) -> Option<(u16, u32)> {
    match p.value(id)? {
        Value::Ref(class, id) => Some((*class, *id)),
        _ => None,
    }
}

/// Where something is placed: in an object of its own, in older projects in the object itself.
pub(crate) fn place(p: &[Prop]) -> Option<(f64, f64)> {
    let objects = p.iter().filter(|q| q.id == 0xEF11).filter_map(|q| if let Value::Object(_, o) = &q.value { Some(o.as_slice()) } else { None });
    if objects.clone().next().is_none() {
        return point(p, 0xED5A);
    }
    objects.rev().find_map(|o| point(o, 0xED5A))
}

/// The text shown of one in several languages (`de_DE@Text;en_US@…;`, `??_??@…` in any); `;;` and `@@` are `;` and `@`.
fn shown(text: &str, language: Option<&str>) -> String {
    let until_end = |from: usize| {
        let (mut out, mut rest) = (String::new(), text[from..].chars().peekable());
        while let Some(c) = rest.next() {
            if c == ';' && rest.next_if_eq(&';').is_none() {
                break;
            }
            out.push(c);
        }
        out.replace("@@", "@")
    };
    let of_project = language.and_then(|l| {
        let mark = format!("{l}@");
        let at = text.match_indices(&mark).map(|m| m.0).find(|&at| at == 0 || text.as_bytes()[at - 1] == b';')?;
        Some(until_end(at + mark.len())).filter(|t| !t.trim().is_empty())
    });
    let marked = || ["de_DE@", "??_??@", "##_##@"].into_iter().find_map(|m| Some(until_end(text.find(m)? + m.len())));
    let first = || match text.as_bytes() {
        [a, b, b'_', c, d, b'@', ..] if [a, b].iter().all(|x| x.is_ascii_lowercase()) && [c, d].iter().all(|x| x.is_ascii_uppercase()) => Some(until_end(6)),
        _ => None,
    };
    let text = of_project.or_else(marked).or_else(first).unwrap_or_else(|| text.to_string());
    // `{{…}}` marks what is not translated.
    let (mut out, mut rest) = (String::new(), text.as_str());
    while let Some((before, (inner, after))) = rest.split_once("{{").and_then(|(before, behind)| Some((before, behind.split_once("}}")?))) {
        out.push_str(before);
        out.push_str(inner);
        rest = after;
    }
    out + rest
}

/// Breaks lines at spaces and behind `;` so that they fit; letters are taken to be 0.6 of their height wide.
fn wrapped(text: &str, width: f64, height: f64) -> String {
    let most = width / (0.6 * height);
    let wrap = |line: &str| {
        let (mut out, mut rest) = (String::new(), line.chars().collect::<Vec<_>>());
        while rest.len() as f64 > most {
            let breaks = || rest.iter().enumerate().filter(|(_, &c)| c == ';' || c.is_whitespace() && c != '\u{a0}').map(|(i, &c)| (i, i + usize::from(c == ';')));
            let Some((at, end)) = breaks().rfind(|b| b.1 as f64 <= most).or_else(|| breaks().next()) else { break };
            out.extend(&rest[..end]);
            out.push('\n');
            rest = rest[at + 1..].iter().copied().skip_while(|&c| c == ' ').collect();
        }
        out.extend(rest);
        out
    };
    text.split('\n').map(wrap).collect::<Vec<_>>().join("\n")
}

/// Which folder of the archive has the pictures of a folder of the program: it is not stated. The only one with all of
/// those the project uses.
#[derive(Default)]
struct Pictures(HashMap<(String, String), String>);

/// The variable, the folder behind it and the name of the file of a path like `$(IMG)\folder\name.png`, lower case.
fn picture_path(path: &str) -> Option<(String, String, String)> {
    let path = path.to_lowercase().replace('/', "\\");
    let rest = path.strip_prefix('$')?;
    let (variable, rest) = rest.split_once('\\')?;
    let variable = variable.strip_prefix('(').unwrap_or(variable);
    let variable = variable.strip_suffix(')').unwrap_or(variable);
    let named = variable.ends_with("img") && variable.chars().all(|c| c.is_ascii_lowercase() || c == '_');
    let (folder, name) = rest.rsplit_once('\\').unwrap_or(("", rest));
    // A name must not lead out of the folder.
    let safe = !name.is_empty() && !name.contains(':') && name != "." && name != "..";
    (named && safe).then(|| (variable.to_string(), folder.to_string(), name.to_string()))
}

impl Pictures {
    fn find<'p>(files: &Files, folder: &str, used: impl Iterator<Item = &'p str>) -> Pictures {
        let images = format!("{folder}images/");
        let folders: BTreeSet<&str> = files.paths().filter_map(|p| Some(p.strip_prefix(&images)?.split_once('/')?.0)).map(|f| f.strip_prefix('m').unwrap_or(f)).collect();
        let mut names: BTreeMap<(String, String), BTreeSet<String>> = BTreeMap::new();
        for (variable, folder, name) in used.filter_map(picture_path) {
            names.entry((variable, folder)).or_default().insert(name);
        }
        let mut out = HashMap::new();
        for (from, names) in names {
            let with_all: Vec<&str> = folders.iter().copied().filter(|f| names.iter().all(|n| in_folder(files, &images, f, n).is_some())).collect();
            let content = |f: &str, n: &str| files.get(&in_folder(files, &images, f, n)?);
            // With the same pictures in several folders it does not matter which one.
            if let Some(&first) = with_all.first().filter(|first| with_all.iter().all(|f| names.iter().all(|n| content(f, n) == content(first, n)))) {
                out.insert(from, first.to_string());
            }
        }
        Pictures(out)
    }

    fn file(&self, files: &Files, folder: &str, path: &str) -> Option<String> {
        let images = format!("{folder}images/");
        let (variable, from, name) = picture_path(path)?;
        let direct = Some(format!("{images}{name}")).filter(|p| variable == "img" && from.is_empty() && files.get(p).is_some());
        direct.or_else(|| in_folder(files, &images, self.0.get(&(variable, from))?, &name))
    }
}

fn in_folder(files: &Files, images: &str, folder: &str, name: &str) -> Option<String> {
    ["m", ""].map(|mark| format!("{images}{mark}{folder}/{name}")).into_iter().find(|p| files.get(p).is_some())
}
