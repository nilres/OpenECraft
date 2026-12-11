//! Imports into the open project (roadmap 3.22, `docs/architecture/storage.md`,
//! "Interchange"): an importer reads a file into [`Incoming`] records and never writes;
//! [`propose`] matches each record to an object of the project, first by the foreign key
//! of the system, then by its key (the device tag), else it is new, and lists what an
//! import would change ([`Proposal`]); [`apply`] makes the change, which the caller
//! records as one step. A record that matches more than one object, or whose tag or
//! foreign ID another record of the file names already, is listed as ambiguous, never
//! guessed. Nothing is
//! deleted: an object the file does not name stays.

use crate::model::{DeviceData, PartRef, Project};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The fields of a device record an import sets.
pub const DEVICE_FIELDS: [&str; 2] = ["description", "part"];

/// What an importer read: the records of one system.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Incoming {
    /// The system the foreign IDs belong to, e.g. `erp` or `eplan`.
    pub system: String,
    pub records: Vec<Record>,
    /// What the file holds and the import does not take, one sentence each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<String>,
}

/// One object of the file. Only devices for now: `key` is the device tag.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Record {
    #[serde(default)]
    pub kind: Kind,
    /// The ID of the object in the other system; empty when the file has none.
    #[serde(default)]
    pub foreign: String,
    pub key: String,
    /// Field values by name ([`DEVICE_FIELDS`]); other names are listed as ignored.
    #[serde(default)]
    pub fields: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Device,
}

/// What an import would do with one record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Add,
    Change,
    Unchanged,
    /// The record matches no object in one way: listed, not imported.
    Ambiguous,
}

/// How a record found its object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Matched {
    ForeignKey,
    Key,
}

/// A field whose value an import changes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FieldChange {
    pub field: String,
    pub old: String,
    pub new: String,
}

/// One row of a proposal: a record of the file and what happens to it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub kind: Kind,
    pub key: String,
    pub foreign: String,
    pub action: Action,
    /// The object the record matched (hidden id); `None` for a new or ambiguous one.
    pub object: Option<u64>,
    pub matched: Option<Matched>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<FieldChange>,
    /// Why the row is ambiguous, for the user.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub reason: String,
    /// The record gives its foreign key to the object (new, or found by key).
    pub records_key: bool,
}

/// What an import would change, row by row; [`apply`] makes it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    pub system: String,
    pub rows: Vec<Row>,
    /// Field names of the file the import does not set.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub ignored: BTreeSet<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<String>,
}

impl Proposal {
    pub fn count(&self, action: Action) -> usize {
        self.rows.iter().filter(|r| r.action == action).count()
    }

    /// Whether applying it changes the project.
    pub fn changes_anything(&self) -> bool {
        self.rows.iter().any(|r| matches!(r.action, Action::Add | Action::Change) || r.records_key)
    }

    /// The proposal with only the rows of the given device tags, the user's choice in a
    /// preview; ambiguous rows are left out, they change nothing anyway.
    pub fn only(&self, keys: &BTreeSet<String>) -> Proposal {
        let rows = self.rows.iter().filter(|r| r.action != Action::Ambiguous && keys.contains(&r.key)).cloned().collect();
        Proposal { rows, ..self.clone() }
    }
}

/// Reads a device list (CSV, separated by `;` or `,`, the first line naming the columns):
/// `tag` (or `BMK`), `id` (the foreign ID, may be missing), the [`DEVICE_FIELDS`] and other
/// columns, which [`propose`] lists as ignored. Column names are matched without case.
pub fn device_csv(text: &str, system: &str) -> Result<Incoming, String> {
    let mut rows = openecraft_parts::parse_csv(text.trim_start_matches('\u{feff}')).into_iter();
    let header: Vec<String> = rows.next().unwrap_or_default().iter().map(|h| h.trim().to_lowercase()).collect();
    let column = |names: &[&str]| header.iter().position(|h| names.contains(&h.as_str()));
    let tag = column(&["tag", "bmk"]).ok_or_else(|| openecraft_i18n::tr_fmt!("The file has no column {}", "tag"))?;
    let id = column(&["id"]);
    let records = rows
        .map(|row| {
            let cell = |i: usize| row.get(i).map_or("", |c| c.trim()).to_string();
            let fields = header.iter().enumerate().filter(|(i, h)| *i != tag && Some(*i) != id && !h.is_empty()).map(|(i, h)| (h.clone(), cell(i))).collect();
            Record { kind: Kind::Device, foreign: id.map(cell).unwrap_or_default(), key: cell(tag), fields }
        })
        .collect();
    Ok(Incoming { system: system.to_string(), records, left_out: Vec::new() })
}

/// The value of a field of a device row.
fn device_field(d: Option<&DeviceData>, field: &str) -> String {
    let Some(d) = d else { return String::new() };
    match field {
        "description" => d.description.clone(),
        "part" => d.parts.first().map(|p| p.number.clone()).unwrap_or_else(|| d.part.clone()),
        _ => String::new(),
    }
}

/// What importing `incoming` into `prj` would do.
pub fn propose(prj: &Project, incoming: &Incoming) -> Result<Proposal, String> {
    let system = incoming.system.trim();
    if system.is_empty() {
        return Err(openecraft_i18n::tr_fmt!("Missing parameter: {}", "system"));
    }
    let keys = &prj.foreign_keys;
    let mut out = Proposal { system: system.to_string(), left_out: incoming.left_out.clone(), ..Default::default() };
    let mut tags: BTreeSet<&str> = BTreeSet::new();
    let mut foreigns: BTreeSet<&str> = BTreeSet::new();
    let tag_of: std::collections::HashMap<u64, &str> = prj.names.iter().map(|(t, id)| (*id, t.as_str())).collect();
    for r in &incoming.records {
        let (key, foreign) = (r.key.trim(), r.foreign.trim());
        out.ignored.extend(r.fields.keys().filter(|f| !DEVICE_FIELDS.contains(&f.as_str())).cloned());
        let mut row = Row { kind: r.kind, key: key.to_string(), foreign: foreign.to_string(), action: Action::Ambiguous, object: None, matched: None, changes: Vec::new(), reason: String::new(), records_key: false };
        let by_foreign = if foreign.is_empty() { None } else { keys.object(system, foreign) };
        let by_key = if key.is_empty() { None } else { prj.device_id(key) };
        let ambiguous = |row: &mut Row, reason: String| {
            row.reason = reason;
            row.object = None;
            row.action = Action::Ambiguous;
        };
        if key.is_empty() {
            ambiguous(&mut row, openecraft_i18n::tr("The record names no device tag").to_string());
        } else if !tags.insert(key) {
            ambiguous(&mut row, openecraft_i18n::tr_fmt!("The file names the device {} more than once", key));
        } else if !foreign.is_empty() && !foreigns.insert(foreign) {
            // One ID on two tags: the second would take the key of the first.
            ambiguous(&mut row, openecraft_i18n::tr_fmt!("The file names the ID {} more than once", foreign));
        } else {
            match (by_foreign, by_key) {
                // The foreign key names a device that now has another tag: a rename is not guessed.
                (Some(a), b) if b != Some(a) && tag_of.contains_key(&a) => {
                    ambiguous(&mut row, openecraft_i18n::tr_fmt!("The ID {} belongs to the device {} in the project", foreign, tag_of[&a]));
                }
                (Some(a), _) if tag_of.contains_key(&a) => {
                    row.object = Some(a);
                    row.matched = Some(Matched::ForeignKey);
                }
                // A key of a deleted object: the object was deleted here.
                (Some(_), _) => ambiguous(&mut row, openecraft_i18n::tr_fmt!("The device with the ID {} was deleted in the project", foreign)),
                (None, Some(b)) => match keys.foreign(system, b) {
                    Some(other) if !foreign.is_empty() => ambiguous(&mut row, openecraft_i18n::tr_fmt!("The device {} has the ID {} of this system already", key, other)),
                    _ => {
                        row.object = Some(b);
                        row.matched = Some(Matched::Key);
                        row.records_key = !foreign.is_empty();
                    }
                },
                (None, None) => {
                    row.action = Action::Add;
                    row.records_key = !foreign.is_empty();
                }
            }
        }
        if row.object.is_some() {
            row.action = Action::Unchanged;
        }
        if row.action != Action::Ambiguous {
            let now = row.object.map(|_| key).and_then(|t| prj.devices.get(t));
            for f in DEVICE_FIELDS {
                if let Some(new) = r.fields.get(f).map(|v| v.trim()) {
                    let old = device_field(now, f);
                    // An empty value keeps the filled one.
                    if !new.is_empty() && new != old {
                        row.changes.push(FieldChange { field: f.to_string(), old, new: new.to_string() });
                    }
                }
            }
            if row.object.is_some() {
                row.action = if row.changes.is_empty() { Action::Unchanged } else { Action::Change };
            }
        }
        out.rows.push(row);
    }
    Ok(out)
}

/// Makes the change of `proposal` (from [`propose`] on this project): new devices, changed
/// fields and the foreign keys of the rows that record one. Ambiguous rows change nothing.
pub fn apply(prj: &mut Project, proposal: &Proposal) {
    for row in proposal.rows.iter().filter(|r| r.action != Action::Ambiguous) {
        let d = prj.devices.entry(row.key.clone()).or_default();
        for c in &row.changes {
            match c.field.as_str() {
                "description" => d.description = c.new.clone(),
                "part" => match d.parts.first_mut() {
                    Some(p) => p.number = c.new.clone(),
                    None => d.parts.push(PartRef { number: c.new.clone(), count: 1, total: false }),
                },
                _ => {}
            }
        }
    }
    prj.sync_device_ids();
    for row in proposal.rows.iter().filter(|r| r.records_key && r.action != Action::Ambiguous) {
        if let Some(id) = prj.device_id(&row.key) {
            prj.foreign_keys.put(&proposal.system, &row.foreign, Some(id));
        }
    }
}

#[cfg(test)]
mod tests;
