//! The export of a project (`.epj`): the objects of its tables as XML.
//!
//! An element `O17` with `A1="17/3"` is the object 3 of class 17. Its attribute `A762` is the property 60762, `R7` a
//! reference; the elements in it are lists of texts by user property (`P11`), objects of their own (`S40x1201`: class
//! 40 at the property 61201) and the objects that belong to it. Other than the tables the export writes values that
//! are the usual ones.

#[cfg(test)]
mod tests;

use openecraft_i18n::{tr, tr_fmt};
use crate::eod::{self, Kind, Kinds, Prop, Record, Table, Value};
use crate::graphics;
use crate::symbols;
use openecraft_core::xml::unescape;
use std::collections::{BTreeMap, HashMap};

/// The number of the attribute `A0`.
const BASE: u16 = 60000;
/// Whom an object belongs to, and its page.
const OWNER: u16 = 0xEBF1;
const PAGE: u16 = 0xEBF2;
const PAGE_CLASS: u16 = 4;
const PROJECT_CLASS: u16 = 14;
const TEXTS: u16 = 0xEA6B;
/// Names and descriptions of connection points: one text for each, `;` in between.
const PINS: [u16; 2] = [0xEB19, 0xEB1A];
/// A size: its bits are stored as an integer.
const SIZE: u16 = 0xEBFF;
/// Values that stand for one that is not given: a table has none there.
const NOT_GIVEN: [(u16, &str); 6] = [(0xEFF4, "0"), (0xEB16, "1"), (0xEBF4, "1"), (0xEB20, "-1"), (0xEF4D, "-1"), (0xEF4E, "-1")];
/// The format of texts on a layer: its properties are those of the layer.
const LAYER_FORMAT: u16 = 0xEFF8;
const BY_LAYER: &str = "L";
/// The dongle number and the users who made and changed a page.
const PERSONAL: [u16; 3] = [10185, 11020, 11022];
/// Elements in each other, at most.
const DEPTH: usize = 200;

/// The tables, settings and libraries of an export.
#[derive(Clone, Debug, Default)]
pub struct Export {
    /// By their lower-case names.
    pub tables: BTreeMap<&'static str, Table>,
    pub settings: BTreeMap<String, String>,
    /// Properties of the project by their number.
    pub info: BTreeMap<String, String>,
    /// Names of the symbol libraries by the numbers in functions.
    pub libraries: BTreeMap<i64, String>,
}

/// The table the objects of a class are in.
fn table(class: u16) -> &'static str {
    match class {
        4 => "page.eod",
        5 | 161 | 229 => "block.eod",
        6 => "location.eod",
        11 => "relation.eod",
        14 | 219 | 257 => "project.eod",
        17 | 59 | 88 | 170 | 180 | 183 => "function.eod",
        18 => "connection.eod",
        19 | 211 => "user.eod",
        21 | 51 => "form.eod",
        52 => "placeholdertext.eod",
        68 => "articleref.eod",
        70 => "ipoint.eod",
        76 => "layer.eod",
        93 | 192 => "potential.eod",
        117 | 135 | 156 | 157 | 213 => "article.eod",
        155 => "propertyview.eod",
        243 => "plc.eod",
        _ => "instance.eod",
    }
}

/// A tag of the file.
struct Tag<'a> {
    name: &'a str,
    /// What is between the name and the end.
    attributes: &'a str,
    closing: bool,
    empty: bool,
    /// The text behind it up to the next tag.
    text: &'a str,
}

/// The tags, without comments and declarations.
fn tags(text: &str) -> impl Iterator<Item = Tag<'_>> {
    let mut rest = text;
    std::iter::from_fn(move || loop {
        let start = rest.find('<')?;
        let inner = &rest[start + 1..];
        if let Some(comment) = inner.strip_prefix("!--") {
            rest = &comment[comment.find("-->")? + 3..];
            continue;
        }
        let end = end_of_tag(inner)?;
        let tag = &inner[..end];
        rest = &inner[end + 1..];
        if tag.starts_with(['?', '!']) {
            continue;
        }
        let behind = &rest[..rest.find('<').unwrap_or(rest.len())];
        let (closing, tag) = tag.strip_prefix('/').map_or((false, tag), |t| (true, t));
        let (empty, tag) = tag.strip_suffix('/').map_or((false, tag), |t| (true, t));
        let name = tag.split(char::is_whitespace).next().unwrap_or_default();
        return Some(Tag { name, attributes: &tag[name.len()..], closing, empty, text: behind });
    })
}

/// Where a tag ends: a `>` in a value does not end it.
fn end_of_tag(text: &str) -> Option<usize> {
    let mut quote = None;
    text.bytes().enumerate().find_map(|(i, b)| {
        match (quote, b) {
            (None, b'>') => return Some(i),
            (None, b'"' | b'\'') => quote = Some(b),
            (Some(q), _) if q == b => quote = None,
            _ => {}
        }
        None
    })
}

/// Names and values of the attributes.
fn attributes(mut text: &str) -> impl Iterator<Item = (&str, String)> {
    std::iter::from_fn(move || {
        let (name, rest) = text.split_once('=')?;
        let rest = rest.trim_start();
        let quote = rest.chars().next().filter(|c| ['"', '\''].contains(c))?;
        let (value, behind) = rest[1..].split_once(quote)?;
        text = behind;
        Some((name.trim(), unescape(value)))
    })
}

/// An element that is not closed yet.
enum Open<'a> {
    Record(Record),
    Object { property: u16, class: u16, props: Vec<Prop> },
    /// A part of the name of a setting.
    Name(String),
    Other(&'a str),
}

/// Reads an export.
pub fn read(bytes: &[u8]) -> Result<Export, String> {
    let text = std::str::from_utf8(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes)).map_err(|_| tr("the project export is not text in UTF-8"))?;
    let mut kinds = eod::usual_kinds();
    kinds.extend(symbols::drawing_kinds().into_iter().chain(graphics::kinds()).chain(graphics::LAYER_KINDS));
    let mut out = Export::default();
    let (mut open, mut is_export) = (Vec::<Open>::new(), false);
    for tag in tags(text) {
        if tag.closing {
            if let Some(element) = open.pop() {
                out.close(element, &mut open);
            }
            continue;
        }
        let element = match tag.name {
            "EplanPxfRoot" => {
                is_export = true;
                Open::Other(tag.name)
            }
            "ESymLib" => {
                let a: HashMap<&str, String> = attributes(tag.attributes).collect();
                if let Some((id, name)) = a.get("ID").and_then(|i| i.parse().ok()).zip(a.get("Name")) {
                    out.libraries.insert(id, name.clone());
                }
                Open::Other(tag.name)
            }
            "Val" => {
                let name: Vec<&str> = open.iter().filter_map(|o| if let Open::Name(n) = o { Some(n.as_str()) } else { None }).collect();
                if !name.is_empty() {
                    out.settings.entry(name.join(".")).or_insert_with(|| unescape(tag.text));
                }
                Open::Other(tag.name)
            }
            "MOD" | "Setting" => named(&tag),
            name if name.starts_with("LEV") => named(&tag),
            name => {
                if let Some(entries) = numbered(name, 'P').filter(|_| !open.is_empty()) {
                    let list = attributes(tag.attributes).filter_map(|(n, v)| entry(n, v)).collect();
                    if let Some(props) = open.last_mut().and_then(Open::props) {
                        props.push(Prop { id: entries, kind: Kind::List, value: Value::List(list) });
                    }
                    Open::Other(name)
                } else if let Some((class, property)) = name.strip_prefix('S').and_then(|n| n.split_once('x')).and_then(|(c, p)| Some((c.parse().ok()?, property(p)?))) {
                    Open::Object { property, class, props: properties(tag.attributes, &kinds) }
                } else if let Some(class) = name.strip_prefix('O').and_then(|n| n.parse::<u16>().ok()) {
                    let id = attributes(tag.attributes).find(|a| a.0 == "A1").and_then(|a| Some(reference(&a.1)?.1));
                    match id {
                        Some(id) => Open::Record(Record { id, class, props: Some(belonging(properties(tag.attributes, &kinds), &open)) }),
                        None => Open::Other(name),
                    }
                } else {
                    Open::Other(name)
                }
            }
        };
        if tag.empty {
            out.close(element, &mut open);
        } else if open.len() >= DEPTH {
            return Err(tr("the project export is not readable: too many elements in each other").into());
        } else {
            open.push(element);
        }
    }
    if !is_export {
        return Err(tr("the file is no EPLAN project export").into());
    }
    match open.iter().rev().find_map(|o| if let Open::Other(name) = o { Some(name) } else { None }) {
        Some(name) => Err(tr_fmt!("the project export is not complete: {} has no end", name)),
        None => Ok(out),
    }
}

fn named<'a>(tag: &Tag<'a>) -> Open<'a> {
    attributes(tag.attributes).find(|a| a.0 == "name").map_or(Open::Other(tag.name), |a| Open::Name(a.1))
}

impl Open<'_> {
    fn props(&mut self) -> Option<&mut Vec<Prop>> {
        match self {
            Open::Record(r) => r.props.as_mut(),
            Open::Object { props, .. } => Some(props),
            _ => None,
        }
    }
}

impl Export {
    fn close(&mut self, element: Open, open: &mut [Open]) {
        match element {
            Open::Record(r) => {
                if r.class == PROJECT_CLASS {
                    let texts = r.props.iter().flatten().filter(|p| p.id == TEXTS).filter_map(|p| if let Value::List(l) = &p.value { Some(l) } else { None });
                    self.info.extend(texts.flatten().filter(|e| e.1 == 0 && !e.2.trim().is_empty()).map(|(id, _, text)| (id.to_string(), text.trim().to_string())));
                }
                self.tables.entry(table(r.class)).or_default().add(r);
            }
            Open::Object { property, class, props } => {
                let Some(of) = open.last_mut().and_then(Open::props) else { return };
                if property == LAYER_FORMAT {
                    of.extend(props);
                } else {
                    of.push(Prop { id: property, kind: Kind::Object, value: Value::Object(class, props) });
                }
            }
            Open::Name(_) | Open::Other(_) => {}
        }
    }
}

/// Adds whom an object belongs to: that is where it is in the file.
fn belonging(mut props: Vec<Prop>, open: &[Open]) -> Vec<Prop> {
    let above = |class: Option<u16>| open.iter().rev().find_map(|o| if let Open::Record(r) = o { Some((r.class, r.id)).filter(|r| class.is_none_or(|c| c == r.0)) } else { None });
    for (id, of) in [(OWNER, above(None)), (PAGE, above(Some(PAGE_CLASS)))] {
        if let Some((class, object)) = of.filter(|_| props.iter().all(|p| p.id != id)) {
            props.push(Prop { id, kind: Kind::Ref, value: Value::Ref(class, object) });
        }
    }
    props
}

fn property(number: &str) -> Option<u16> {
    number.parse::<u16>().ok()?.checked_add(BASE)
}

fn numbered(name: &str, letter: char) -> Option<u16> {
    property(name.strip_prefix(letter)?)
}

/// A text of a list: `P20100_1` is the user property 20100 with the index 1.
fn entry(name: &str, text: String) -> Option<(u16, u16, String)> {
    let number = name.strip_prefix('P')?;
    let (id, index) = number.split_once('_').unwrap_or((number, "0"));
    Some((id.parse().ok().filter(|id| !PERSONAL.contains(id))?, index.parse().ok()?, text))
}

fn reference(text: &str) -> Option<(u16, u32)> {
    let (class, id) = text.split_once('/')?;
    Some((class.parse().ok()?, id.parse().ok()?))
}

fn properties(text: &str, kinds: &Kinds) -> Vec<Prop> {
    let mut out = Vec::new();
    for (name, text) in attributes(text) {
        let Some(id) = numbered(name, 'A').or_else(|| numbered(name, 'R')) else { continue };
        let kind = kinds.get(&id).copied().unwrap_or(Kind::Text);
        if text.is_empty() || (text == BY_LAYER && kind != Kind::Text) || NOT_GIVEN.contains(&(id, text.as_str())) {
            continue;
        }
        if PINS.contains(&id) {
            out.extend(text.split(';').map(|t| Prop { id, kind: Kind::Text, value: Value::Text(t.to_string()) }));
            continue;
        }
        let several = matches!(kind, Kind::Point | Kind::Ref | Kind::RefWith) && text.contains(';');
        for text in if several { text.split(';').collect() } else { vec![text.as_str()] } {
            out.push(Prop { id, kind, value: value(id, kind, text) });
        }
    }
    out
}

/// A value as the table has it; one that does not fit its kind is a text.
fn value(id: u16, kind: Kind, text: &str) -> Value {
    let numbers = || text.split('/').map(|n| n.parse::<f64>().ok()).collect::<Option<Vec<f64>>>();
    let whole = || text.parse::<i64>().ok();
    let value = match kind {
        // Numbers without a sign in the tables.
        Kind::U8 => whole().map(|n| if n < 0 { n & 0xFF } else { n }).map(Value::Int),
        Kind::U16 => whole().map(|n| if n < 0 { n & 0xFFFF } else { n }).map(Value::Int),
        Kind::I32 if id == SIZE => text.parse::<f32>().ok().map(|n| Value::Int(i64::from(n.to_bits() as i32))),
        Kind::I32 | Kind::I64 => whole().map(Value::Int),
        Kind::F64 => text.parse().ok().map(Value::Float),
        Kind::Point => match numbers().as_deref() {
            Some(&[x, y]) => Some(Value::Point(x, y)),
            _ => None,
        },
        Kind::Point3 | Kind::Four | Kind::Row | Kind::Floats => numbers().map(Value::Floats),
        Kind::RefWith => text.rsplit_once('/').and_then(|(object, with)| {
            let (class, id) = reference(object)?;
            Some(Value::RefWith(class, id, with.parse().ok()?))
        }),
        Kind::Ref => reference(text).map(|(class, id)| Value::Ref(class, id)),
        _ => None,
    };
    value.unwrap_or_else(|| Value::Text(text.to_string()))
}
