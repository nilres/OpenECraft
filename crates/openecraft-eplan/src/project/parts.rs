//! The parts of a project and where they are used.

use super::{Definition, Project, Props, TEXTS};
use crate::eod::{Prop, Value};
use std::collections::BTreeMap;

/// A function a part offers and the names of its connection points.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Template {
    pub definition: Definition,
    pub pins: Vec<String>,
}

/// A part or list of parts that goes with another one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Accessory {
    pub number: String,
    pub variant: String,
    pub required: bool,
    /// Kind of what is named: a part or a list.
    pub kind: String,
}

/// A part. Sizes in mm, weight in kg.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub number: String,
    pub kind: String,
    pub order_number: String,
    pub manufacturer: String,
    pub descriptions: [String; 3],
    pub erp: String,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub depth: Option<f64>,
    pub weight: Option<f64>,
    /// Parts of an assembly and their count.
    pub contents: Vec<(String, i64)>,
    pub templates: Vec<Template>,
    pub accessories: Vec<Accessory>,
}

/// A part used by a function.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartRef {
    pub id: u32,
    pub readable: bool,
    pub function: Option<u32>,
    pub number: String,
    pub count: Option<i64>,
}

/// Texts of an object by the number of their user property, whatever their index.
type Texts<'a> = BTreeMap<(u16, u16), &'a str>;

fn texts(props: &[Prop]) -> Texts<'_> {
    let lists = props.iter().filter_map(|p| if let Value::List(l) = &p.value { Some(l) } else { None });
    lists.flatten().map(|(id, index, text)| ((*id, *index), text.as_str())).collect()
}

/// The last text of a user property.
fn last(props: &[Prop], id: u16) -> &str {
    let lists = props.iter().filter_map(|p| if let Value::List(l) = &p.value { Some(l) } else { None });
    lists.flatten().rfind(|e| e.0 == id).map(|e| e.2.as_str()).unwrap_or_default()
}

fn pin_names(texts: &Texts) -> Vec<String> {
    texts.iter().filter(|((id, _), _)| *id == 21000).map(|(_, t)| t.to_string()).collect()
}

fn size(text: &str) -> Option<f64> {
    text.trim().replace(',', ".").parse().ok().filter(|x: &f64| *x > 0.0 && x.is_finite())
}

impl Project {
    pub(super) fn read_parts(&mut self) {
        let (mut parts, mut lists): (Vec<Part>, Vec<(String, Vec<Accessory>)>) = (Vec::new(), Vec::new());
        let mut known = std::collections::HashSet::new();
        for p in self.records("Article").filter_map(|r| r.props.as_deref()) {
            let k = p.fields(TEXTS);
            let number = k.text(22001).to_string();
            if number.is_empty() {
                let name = p.iter().find_map(|q| match &q.value {
                    Value::Text(t) if q.id == 0xF259 && !t.trim().is_empty() => Some(t.clone()),
                    _ => None,
                });
                let items: Vec<Accessory> = objects(p, 0xF597)
                    .filter(|o| !last(o, 35512).is_empty())
                    .map(|o| Accessory { number: last(o, 35512).into(), variant: last(o, 35513).into(), ..Default::default() })
                    .collect();
                if let Some(name) = name.filter(|_| !items.is_empty()) {
                    match lists.iter_mut().find(|l| l.0 == name) {
                        Some(l) => l.1 = items,
                        None => lists.push((name, items)),
                    }
                }
                continue;
            }
            if !known.insert(number.clone()) {
                continue;
            }
            parts.push(Part {
                number,
                kind: k.text(22002).into(),
                order_number: k.text(22003).into(),
                manufacturer: k.text(22007).into(),
                descriptions: [22004, 22005, 22006].map(|id| self.text(k.text(id))),
                erp: k.text(22056).into(),
                width: size(k.text(22013)),
                height: size(k.text(22012)),
                depth: size(k.text(22014)),
                weight: size(k.text(22046)),
                contents: contents(p),
                templates: templates(p),
                accessories: accessories(p),
            });
        }
        let refs = self.records("ArticleRef").map(|r| match r.props.as_deref() {
            None => PartRef { id: r.id, ..Default::default() },
            Some(p) => PartRef { id: r.id, readable: true, function: p.named(0xEF57), number: p.text(0xEF59).unwrap_or_default().into(), count: p.int(0xEF5B) },
        });
        self.part_refs = refs.collect();
        (self.parts, self.accessory_lists) = (parts, lists);
    }
}

/// The objects below a property.
fn objects(p: &[Prop], id: u16) -> impl Iterator<Item = &[Prop]> {
    p.iter().filter(move |q| q.id == id).filter_map(|q| if let Value::Object(_, inner) = &q.value { Some(inner.as_slice()) } else { None })
}

/// The parts of an assembly: a number and its count, one after the other in parts of the object.
fn contents(p: &[Prop]) -> Vec<(String, i64)> {
    let (mut out, mut open): (Vec<(String, i64)>, bool) = (Vec::new(), false);
    for q in p {
        match (&q.value, q.id) {
            (Value::Text(number), 0xF0A1) => {
                out.push((number.clone(), 1));
                open = true;
            }
            (Value::Int(count), 0xF0A3) if open && *count != 0 => {
                if let Some(item) = out.last_mut() {
                    item.1 = *count;
                }
            }
            (Value::Object(_, item), 0xF25C) => out.extend(contents(item)),
            (_, 0xFFFF) => open = false,
            _ => {}
        }
    }
    out.retain(|item| !item.0.is_empty());
    out
}

fn accessories(p: &[Prop]) -> Vec<Accessory> {
    let all = objects(p, 0xF261).filter(|o| !last(o, 21009).is_empty());
    let required = |o: &[Prop]| matches!(last(o, 19756).trim(), "1" | "True" | "true");
    all.map(|o| Accessory { number: last(o, 21009).into(), variant: last(o, 21010).into(), required: required(o), kind: last(o, 21011).into() }).collect()
}

/// The functions a part offers, in the order of its definition.
fn templates(p: &[Prop]) -> Vec<Template> {
    let mut out: Vec<(i64, Template)> = Vec::new();
    for q in p {
        if let (0xEA65, Value::Object(99, o)) = (q.id, &q.value) {
            out.push((o.int(0xEA64).unwrap_or_default(), Template { definition: super::definition(o), pins: pin_names(&texts(o)) }));
        }
    }
    if !out.is_empty() {
        out.sort_by_key(|t| t.0);
        return out.into_iter().map(|t| t.1).collect();
    }
    // Older projects have them in parts of the object, each begins with its class.
    let (mut out, mut open): (Vec<Template>, bool) = (Vec::new(), false);
    for q in p {
        match (q.id, &q.value) {
            (0xF25B, Value::Int(99)) => {
                out.push(Template::default());
                open = true;
            }
            (0xEFC5..=0xEFC7, Value::Int(n)) if open => {
                if let Some(t) = out.last_mut() {
                    let d = &mut t.definition;
                    [&mut d.0, &mut d.1, &mut d.2][usize::from(q.id - 0xEFC5)].get_or_insert(*n);
                }
            }
            (TEXTS, Value::List(l)) if open => {
                let by_index: BTreeMap<u16, &String> = l.iter().filter(|e| e.0 == 21000).map(|e| (e.1, &e.2)).collect();
                if let Some(t) = out.last_mut() {
                    t.pins = by_index.into_values().cloned().collect();
                }
                open = false;
            }
            _ => {}
        }
    }
    out.retain(|t| t.definition.0.is_some());
    out
}
