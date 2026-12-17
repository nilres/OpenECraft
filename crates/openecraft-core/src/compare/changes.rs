//! The changes between two states of a project as records by object id (queries.md,
//! "Comparison"): added, removed, changed and moved objects, one record per changed
//! property. Within one history every object with an id pairs by it, devices by the id of
//! their name, so a renamed device is changed, not removed and added. Objects without an
//! id (parts, potentials, connection classes) pair by their name.

use super::{page_name, Section};
use crate::model::{ByDevice, Project};
use crate::revision::ChangeKind;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// What happened to an object from `a` to `b`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// Only in `b`.
    Added,
    /// Only in `a`.
    Removed,
    Changed,
    /// On another page in `b`.
    Moved,
}

impl Kind {
    /// The name in machine readable answers.
    pub fn key(self) -> &'static str {
        match self {
            Kind::Added => "added",
            Kind::Removed => "removed",
            Kind::Changed => "changed",
            Kind::Moved => "moved",
        }
    }
}

/// A change of one object, or of one property of it.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectChange {
    pub kind: Kind,
    /// Kind of object in English: "Page", "Symbol", "Wire", …, "Device", "Cable", "Settings".
    pub object: &'static str,
    /// The id of the object, the same in `a` and `b`; `None` for an object paired by its name.
    pub id: Option<u64>,
    /// The name of the object in `b` (in `a` when removed).
    pub name: String,
    /// The page the object is on in `b` (in `a` when removed), by id.
    pub page: Option<u64>,
    /// The changed property (English), empty for an added or removed object or a change
    /// whose property is not named.
    pub property: String,
    pub old: String,
    pub new: String,
}

impl ObjectChange {
    fn whole(kind: Kind, object: &'static str, id: Option<u64>, name: String, page: Option<u64>) -> ObjectChange {
        ObjectChange { kind, object, id, name, page, property: String::new(), old: String::new(), new: String::new() }
    }
}

/// The changes that turn `a` into `b`: pages and their items, devices, terminal strips, plugs and
/// PLC cards by id, cables, harnesses and enclosures by id, parts, potentials and connection
/// classes by name, and the settings by section.
pub fn changes(a: &Project, b: &Project) -> Vec<ObjectChange> {
    let mut out = Vec::new();
    pages(a, b, &mut out);
    by_device("Device", a, b, &crate::properties::devices_with_rows(a), &crate::properties::devices_with_rows(b), true, &mut out);
    by_device("Terminal strip", a, b, &a.strips, &b.strips, false, &mut out);
    by_device("Plug", a, b, &a.plugs, &b.plugs, false, &mut out);
    by_device("PLC card", a, b, &a.plc_cards, &b.plc_cards, false, &mut out);
    listed("Cable", &crate::properties::cables_with_rows(a), &crate::properties::cables_with_rows(b), |c| (Some(c.id), c.tag.clone()), &mut out);
    listed("Harness", &a.harnesses, &b.harnesses, |h| (Some(h.id), h.tag.clone()), &mut out);
    listed("Enclosure", &a.layout.enclosures, &b.layout.enclosures, |e| (Some(e.id), e.name.clone()), &mut out);
    listed("Part", &a.parts, &b.parts, |p| (None, p.number.clone()), &mut out);
    listed("Potential", &a.potentials, &b.potentials, |p| (None, p.name.clone()), &mut out);
    listed("Connection class", &a.connection_classes, &b.connection_classes, |c| (None, c.name.clone()), &mut out);
    for s in Section::ALL {
        if !s.same(a, b) {
            out.push(ObjectChange { property: s.title().into(), ..ObjectChange::whole(Kind::Changed, "Settings", None, s.title().into(), None) });
        }
    }
    out
}

/// Pages and their items by id; an item removed from one page and added to another is moved.
fn pages(a: &Project, b: &Project, out: &mut Vec<ObjectChange>) {
    let name_in = |prj: &Project, id: u64| prj.pages.iter().find(|p| p.id == id).map(page_name).unwrap_or_default();
    let mut list = Vec::new();
    for pc in crate::revision::compare(&crate::properties::pages_with_rows(a), &crate::properties::pages_with_rows(b)) {
        for c in pc.changes {
            let kind = match c.kind {
                ChangeKind::Added => Kind::Added,
                ChangeKind::Removed => Kind::Removed,
                ChangeKind::Modified => Kind::Changed,
            };
            let name = if c.what == "Page" { Some(name_in(b, pc.page_id)).filter(|n| !n.is_empty()).unwrap_or_else(|| name_in(a, pc.page_id)) } else { c.label };
            let page = (c.what != "Page").then_some(pc.page_id);
            if c.details.is_empty() || kind != Kind::Changed {
                list.push(ObjectChange::whole(kind, c.what, Some(c.id), name.clone(), page));
            }
            for d in c.details.iter().filter(|_| kind == Kind::Changed) {
                list.push(ObjectChange { kind, object: c.what, id: Some(c.id), name: name.clone(), page, property: d.field.into(), old: d.old.clone(), new: d.new.clone() });
            }
        }
    }
    // An id removed on one page and added on another: one moved object, on the page it is on now.
    let added: BTreeMap<(&str, u64), u64> = list.iter().filter(|c| c.kind == Kind::Added && c.object != "Page").filter_map(|c| Some(((c.object, c.id?), c.page?))).collect();
    let mut moved = BTreeMap::new();
    for c in list.iter().filter(|c| c.kind == Kind::Removed && c.object != "Page") {
        if let (Some(id), Some(from)) = (c.id, c.page) {
            if let Some(&to) = added.get(&(c.object, id)) {
                moved.insert((c.object, id), (from, to));
            }
        }
    }
    for c in list {
        match c.id.and_then(|id| moved.get(&(c.object, id))) {
            Some(_) if c.kind == Kind::Removed => {}
            Some(&(from, to)) => out.push(ObjectChange { kind: Kind::Moved, property: "Page".into(), old: name_in(a, from), new: name_in(b, to), ..c }),
            None => out.push(c),
        }
    }
}

/// The fields of a record that differ, by their names in the file; a record that is no JSON
/// object compares whole.
fn fields<T: Serialize>(old: &T, new: &T) -> Vec<(String, String, String)> {
    let (o, n) = (serde_json::to_value(old).unwrap_or(Value::Null), serde_json::to_value(new).unwrap_or(Value::Null));
    let text = |v: Option<&Value>| match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(v) => v.to_string(),
    };
    match (&o, &n) {
        (Value::Object(om), Value::Object(nm)) => {
            let keys: std::collections::BTreeSet<&String> = om.keys().chain(nm.keys()).filter(|k| *k != "id").collect();
            keys.into_iter().filter(|k| om.get(*k) != nm.get(*k)).map(|k| (k.clone(), text(om.get(k)), text(nm.get(k)))).collect()
        }
        _ if o != n => vec![(String::new(), text(Some(&o)), text(Some(&n)))],
        _ => Vec::new(),
    }
}

fn changed<T: Serialize>(object: &'static str, id: Option<u64>, name: &str, old: &T, new: &T, out: &mut Vec<ObjectChange>) {
    for (property, o, n) in fields(old, new) {
        out.push(ObjectChange { kind: Kind::Changed, object, id, name: name.into(), page: None, property, old: o, new: n });
    }
}

/// The key of a row: its id, or its name where it has none.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Id(u64),
    Name(String),
}

fn key(id: Option<u64>, name: &str) -> Key {
    id.map_or_else(|| Key::Name(name.into()), Key::Id)
}

/// Rows of a table by device, paired by the id of the device's name (the tag where it has none);
/// a renamed device is a changed tag. With `placed`, the devices without a row (only placed
/// symbols) are objects too, with an empty row.
fn by_device<T: Serialize + Default>(object: &'static str, a: &Project, b: &Project, ra: &ByDevice<T>, rb: &ByDevice<T>, placed: bool, out: &mut Vec<ObjectChange>) {
    let rows = |prj: &Project, rows: &ByDevice<T>| -> BTreeMap<Key, (Option<u64>, String)> {
        let tags: BTreeSet<&str> = rows.keys().map(String::as_str).chain(placed.then(|| prj.device_tags()).into_iter().flatten()).collect();
        tags.into_iter().map(|t| {
            let i = prj.device_id(t);
            (key(i, t), (i, t.to_string()))
        }).collect()
    };
    let (ka, kb) = (rows(a, ra), rows(b, rb));
    let empty = T::default();
    for (k, (i, tag)) in &kb {
        match ka.get(k) {
            None => out.push(ObjectChange::whole(Kind::Added, object, *i, tag.clone(), None)),
            Some((_, old)) => {
                if old != tag {
                    out.push(ObjectChange { property: "Device tag".into(), old: old.clone(), new: tag.clone(), ..ObjectChange::whole(Kind::Changed, object, *i, tag.clone(), None) });
                }
                changed(object, *i, tag, ra.get(old.as_str()).unwrap_or(&empty), rb.get(tag.as_str()).unwrap_or(&empty), out);
            }
        }
    }
    for (k, (i, tag)) in &ka {
        if !kb.contains_key(k) {
            out.push(ObjectChange::whole(Kind::Removed, object, *i, tag.clone(), None));
        }
    }
}

/// Rows of a list, paired by id or, without one, by name (a hash join: linear in the rows).
fn listed<T: Serialize + PartialEq>(object: &'static str, a: &[T], b: &[T], id: impl Fn(&T) -> (Option<u64>, String), out: &mut Vec<ObjectChange>) {
    let rows = |list: &[T]| -> BTreeMap<Key, (Option<u64>, String, usize)> {
        list.iter().enumerate().map(|(at, x)| {
            let (id, name) = id(x);
            (key(id, &name), (id, name, at))
        }).collect()
    };
    let (ka, kb) = (rows(a), rows(b));
    for (k, (i, name, at)) in &kb {
        match ka.get(k) {
            None => out.push(ObjectChange::whole(Kind::Added, object, *i, name.clone(), None)),
            Some((_, _, old)) if a[*old] != b[*at] => changed(object, *i, name, &a[*old], &b[*at], out),
            Some(_) => {}
        }
    }
    for (k, (i, name, _)) in &ka {
        if !kb.contains_key(k) {
            out.push(ObjectChange::whole(Kind::Removed, object, *i, name.clone(), None));
        }
    }
}

#[cfg(test)]
mod tests;
