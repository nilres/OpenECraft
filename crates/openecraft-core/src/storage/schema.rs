//! A JSON Schema (draft 2020-12) per kind of file of a project folder or split project (roadmap
//! 3.21, PR 2), so that an editor checks and completes a file edited by hand and an agent knows
//! its form. A schema is the frame of its file, written here (the one key of a map file, the
//! `client.counter` keys of a group file, the envelope of a library item, the list of an order
//! file), around the record inside it, read from the files of sample projects: the types each
//! key held there and, for an object whose keys are no field names (device tags, IDs, texts), one
//! schema for all its values. A key or a type no sample has is allowed: the schemas say what a
//! file may hold, never that it lacks something.
//! shortcut: the records are learnt from sample files, not derived from the model types (no
//! `schemars`: no new dependency, no derives in the model crates); a field the samples never
//! write is not described, PR 3 adds the properties from the schema registry.

use super::{graphics, library, Files, Rule, INDEX, ORDER, PAGES, RULES};
use crate::model::Project;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// The dialect of the schemas.
pub const DIALECT: &str = "https://json-schema.org/draft/2020-12/schema";
/// The name of the index in a project folder.
const FOLDER_INDEX: &str = "project.json";

/// The kinds of file: `manifest` (`<name>.oecproj`), `index` (`project.json`, `project.oecp`),
/// `page`, `graphics`, `order` (the order files of the records and the library), `data.<field>`
/// for each field the project keeps in files of its own (`storage::RULES`), `library.<kind>` for
/// each kind of library item.
pub fn kinds() -> Vec<String> {
    let mut kinds: Vec<String> = ["manifest", "index", "page", "graphics", "order"].map(String::from).to_vec();
    kinds.extend(RULES.iter().map(|(field, _)| format!("data.{field}")));
    kinds.extend(library::kinds().into_iter().map(|kind| format!("library.{kind}")));
    kinds
}

/// The kind of a file by its path (`/` separated, relative to the project folder; the index as
/// [`Files`] or a project folder names it); none for a file that has no schema (embedded files,
/// documents, the lists of the snapshots).
pub fn kind_of(name: &str) -> Option<String> {
    if name == INDEX || name == FOLDER_INDEX {
        return Some("index".into());
    }
    if name.ends_with(".oecproj") && !name.contains('/') {
        return Some("manifest".into());
    }
    if !name.ends_with(".json") {
        return None;
    }
    if let Some(rest) = name.strip_prefix(&format!("{PAGES}/")) {
        if rest.matches('/').count() > 1 {
            return None;
        }
        return Some(if name.ends_with(graphics::EXT) { "graphics" } else { "page" }.into());
    }
    if library::is_file(name) {
        let rest = name.strip_prefix(&format!("{}/{}/", library::DIR, library::STANDARD))?;
        return Some(match rest.split_once('/') {
            Some((kind, _)) => format!("library.{kind}"),
            None => "order".into(),
        });
    }
    let rest = name.strip_prefix("data/")?;
    let (field, _) = RULES.iter().find(|(field, _)| rest == format!("{field}.json") || rest.strip_prefix(field).is_some_and(|end| end.starts_with('/')))?;
    if rest == format!("{field}/{ORDER}.json") {
        return Some("order".into());
    }
    Some(format!("data.{field}"))
}

/// The files the sample project `prj` writes, as a split project and as a project folder (whose
/// library items are files of their own and no longer in their records): a path may come twice,
/// with the content of each.
pub fn files_of(prj: &Project) -> Result<Vec<(String, Vec<u8>)>, String> {
    let split = super::split(prj)?;
    let mut folder: Files = split.clone();
    library::extract(&mut folder)?;
    Ok(split.into_iter().chain(folder).collect())
}

/// The schema of every kind of [`kinds`], learnt from the files `files` (path and content, as
/// [`files_of`] gives them; files without a kind are skipped), as the text of its file.
pub fn schemas<'a>(files: impl IntoIterator<Item = (&'a str, &'a [u8])>) -> Result<BTreeMap<String, String>, String> {
    let mut shapes: BTreeMap<String, Shape> = kinds().into_iter().map(|kind| (kind, Shape::default())).collect();
    for (name, content) in files {
        let Some(kind) = kind_of(name) else { continue };
        let value: Value = serde_json::from_slice(content).map_err(|e| format!("{name}: {e}"))?;
        let shape = shapes.entry(kind.clone()).or_default();
        match (frame_of(&kind), &value) {
            // The whole list in `data/<field>.json`: its records.
            (Frame::List | Frame::Group, Value::Array(list)) => list.iter().for_each(|record| shape.add(record)),
            (Frame::Whole | Frame::Order | Frame::List, _) => shape.add(&value),
            (Frame::Map | Frame::Group, _) => value.as_object().into_iter().flatten().for_each(|(_, record)| shape.add(record)),
            (Frame::Envelope(_), _) => shape.add(value.get("item").unwrap_or(&Value::Null)),
        }
    }
    shapes.into_iter().map(|(kind, shape)| Ok((kind.clone(), serde_json::to_string_pretty(&schema(&kind, shape)).map_err(|e| e.to_string())? + "\n"))).collect()
}

/// How a file of a kind holds its record.
enum Frame {
    /// The file is the record.
    Whole,
    /// A list of the names of the records.
    Order,
    /// The file of one record of a list (`Rule::List`, `Rule::Numbered`, the parts).
    List,
    /// An object with the one key of its record.
    Map,
    /// An object of records keyed by their IDs (`client.counter`).
    Group,
    /// The envelope of a library item of this kind.
    Envelope(String),
}

fn frame_of(kind: &str) -> Frame {
    if kind == "order" {
        return Frame::Order;
    }
    if let Some(kind) = kind.strip_prefix("library.") {
        return Frame::Envelope(kind.to_string());
    }
    let rule = kind.strip_prefix("data.").and_then(|field| RULES.iter().find(|(f, _)| *f == field)).map(|(_, rule)| rule);
    match rule {
        Some(Rule::Map) => Frame::Map,
        Some(Rule::Group) => Frame::Group,
        Some(Rule::List(_) | Rule::Numbered(_) | Rule::Part) => Frame::List,
        _ => Frame::Whole,
    }
}

/// The schema of a kind: its frame around the record learnt. A field of files of its own may also
/// be whole in `data/<field>.json`: `split` writes it so when its records do not split (a key or
/// an ID twice, a record without an ID), and a map file then holds every key.
fn schema(kind: &str, shape: Shape) -> Value {
    let record = shape.schema();
    let list = json!({ "type": "array", "items": record });
    let mut out = match frame_of(kind) {
        Frame::Whole => match record {
            Value::Object(map) => map,
            _ => Map::new(),
        },
        Frame::Order => json!({ "type": "array", "items": { "type": "string" } }).as_object().cloned().unwrap_or_default(),
        Frame::List => json!({ "anyOf": [record, list] }).as_object().cloned().unwrap_or_default(),
        Frame::Map => json!({ "type": "object", "minProperties": 1, "additionalProperties": record }).as_object().cloned().unwrap_or_default(),
        Frame::Group => {
            // The record file of layout 4 and before: the record alone (`data/cables/<x>/<stem>.json`).
            let mut alone = record.as_object().cloned().unwrap_or_default();
            alone.insert("type".into(), "object".into());
            alone.insert("required".into(), json!(["id"]));
            json!({ "anyOf": [{ "type": "object", "propertyNames": { "pattern": "^[0-9]+\\.[0-9]+$" }, "additionalProperties": record }, alone, list] }).as_object().cloned().unwrap_or_default()
        }
        Frame::Envelope(name) => json!({
            "type": "object",
            "required": ["format", "id", "kind", "standard", "key", "name", "item"],
            "properties": {
                "format": { "type": "integer", "minimum": 1 },
                "id": { "type": "string" },
                "kind": { "const": name },
                "standard": { "type": "string" },
                "key": { "type": "string" },
                "name": { "type": "string" },
                "item": record,
            },
        })
        .as_object()
        .cloned()
        .unwrap_or_default(),
    };
    out.insert("$schema".into(), DIALECT.into());
    out.insert("title".into(), kind.into());
    Value::Object(out)
}

/// The values one place of the sample files held.
#[derive(Default)]
struct Shape {
    /// `null`, `boolean`, `number`, `string`.
    types: BTreeSet<&'static str>,
    /// The values of the arrays there (an array was there).
    items: Option<Box<Shape>>,
    /// The values of the objects there by key (an object was there).
    members: Option<BTreeMap<String, Shape>>,
}

impl Shape {
    fn add(&mut self, value: &Value) {
        match value {
            Value::Null => {
                self.types.insert("null");
            }
            Value::Bool(_) => {
                self.types.insert("boolean");
            }
            // Every number is a number: the files write a whole float as an integer (`60.0` as `60`).
            Value::Number(_) => {
                self.types.insert("number");
            }
            Value::String(_) => {
                self.types.insert("string");
            }
            Value::Array(list) => {
                let items = self.items.get_or_insert_default();
                list.iter().for_each(|value| items.add(value));
            }
            Value::Object(map) => {
                let members = self.members.get_or_insert_default();
                map.iter().for_each(|(key, value)| members.entry(key.clone()).or_default().add(value));
            }
        }
    }

    fn merge(&mut self, other: Shape) {
        self.types.extend(other.types);
        if let Some(items) = other.items {
            self.items.get_or_insert_default().merge(*items);
        }
        if let Some(members) = other.members {
            let mine = self.members.get_or_insert_default();
            for (key, shape) in members {
                mine.entry(key).or_default().merge(shape);
            }
        }
    }

    /// The schema of the values: an object whose keys are all field names has `properties`, one
    /// keyed by names, IDs or texts one schema for all its values (`additionalProperties`).
    fn schema(self) -> Value {
        let mut types: BTreeSet<&str> = self.types;
        let mut out = Map::new();
        if let Some(items) = self.items {
            types.insert("array");
            let items = items.schema();
            if items.as_object().is_some_and(|m| !m.is_empty()) {
                out.insert("items".into(), items);
            }
        }
        if let Some(members) = self.members {
            types.insert("object");
            if members.keys().all(|key| field_name(key)) {
                if !members.is_empty() {
                    // The variants of an enum (upper case first, fields are snake_case): its variants
                    // without data are strings, which the samples may not have held there.
                    if members.keys().all(|key| key.starts_with(|c: char| c.is_ascii_uppercase())) {
                        types.insert("string");
                    }
                    out.insert("properties".into(), Value::Object(members.into_iter().map(|(key, shape)| (key, shape.schema())).collect()));
                }
            } else {
                let mut all = Shape::default();
                members.into_values().for_each(|shape| all.merge(shape));
                out.insert("additionalProperties".into(), all.schema());
            }
        }
        let types: Vec<&str> = types.into_iter().collect();
        match types[..] {
            [] => {}
            [one] => {
                out.insert("type".into(), one.into());
            }
            _ => {
                out.insert("type".into(), types.into());
            }
        }
        Value::Object(out)
    }
}

/// Whether a key is the name of a field (or of a variant of an enum) as serde writes it.
fn field_name(key: &str) -> bool {
    let mut chars = key.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests;
