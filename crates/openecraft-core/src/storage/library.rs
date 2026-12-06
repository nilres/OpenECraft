//! Library items as files of the project folder: `library/<standard>/<kind>/<stem>.json`,
//! one item (a part, a symbol, a title block, a plot frame, a macro, a report scheme, a
//! property arrangement, a function definition, a property definition, a replacement
//! table, a page template, a layer) in a minimal envelope (format version, ID, kind,
//! standard, key, name, the item). The
//! file is written by `storage::canonical`, as the split files are: one property per
//! line, the keys of the item in its own order, so that it is the same bytes under
//! every save and merges as text. The order of the items
//! of a kind is `library/<standard>/<kind>.order.json`.
//!
//! The project keeps its items in the same fields as before: [`extract`] takes them
//! out of the files of the split format (`storage::split`) and [`restore`] puts them
//! back, so that `Project` and its callers do not change. An item has the stem of its
//! record file in `data/`, so a folder written before has the same items under
//! `data/`: both are read (the library file wins) and the next save moves them.
//! The ID is the item's hidden UUIDv7 (`Project::library_ids`, kept by kind and key
//! and following a rename): the split files hold the IDs in the index, [`extract`]
//! moves them into the envelopes and [`restore`] back. An item the project has no ID
//! for (a project not edited since it was read or built) is written with the ID derived
//! from standard, kind and key, which is all files of version 1 named: such an ID is not
//! kept in the project, so the first edit that adds, removes or renames an item
//! (`Project::follow_library_ids`) gives every item of the project a UUIDv7, which then
//! stays.
//! The standard is `general` until the standards of a project are used (3.4).

use crate::storage::{canonical, edit_index, file_stem as stem_of, record_path, Files, INDEX};
use openecraft_i18n::tr_fmt;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The folder of the library files in a project folder.
pub const DIR: &str = "library";
/// The standard folder of all items.
pub const STANDARD: &str = "general";
/// Version of the envelope.
pub const VERSION: u32 = 1;

/// The field of the index that holds the IDs of the items (`Project::library_ids`).
const IDS: &str = "library_ids";

/// Where the project keeps the items of a kind.
enum Source {
    /// A list stored as one record file per item (`data/<folder>/`), named by this field.
    List { folder: &'static str, key: &'static str },
    /// A list field of a whole-file record (`data/forms.json`, `data/layout.json`) or of
    /// the index ([`INDEX`]), or the whole record when `field` is empty
    /// (`data/page_templates.json`); its items named by their field `key`.
    Whole { file: &'static str, field: &'static str, key: &'static str },
}

struct Kind {
    name: &'static str,
    source: Source,
}

const FORMS: &str = "data/forms.json";
const PROPERTY_DB: &str = "data/property_db.json";

/// The kinds, with the names of `Project::library_keys`.
const KINDS: [Kind; 12] = [
    Kind { name: "part", source: Source::List { folder: "parts", key: "number" } },
    Kind { name: "symbol", source: Source::List { folder: "symbols", key: "key" } },
    Kind { name: "title_block", source: Source::Whole { file: FORMS, field: "title_blocks", key: "name" } },
    Kind { name: "plot_frame", source: Source::Whole { file: FORMS, field: "frames", key: "name" } },
    Kind { name: "macro", source: Source::Whole { file: "data/layout.json", field: "macros", key: "name" } },
    Kind { name: "report_scheme", source: Source::Whole { file: FORMS, field: "schemes", key: "name" } },
    Kind { name: "property_scheme", source: Source::Whole { file: PROPERTY_DB, field: "schemes", key: "name" } },
    Kind { name: "function_definition", source: Source::Whole { file: PROPERTY_DB, field: "functions", key: "key" } },
    Kind { name: "property", source: Source::Whole { file: PROPERTY_DB, field: "properties", key: "key" } },
    Kind { name: "table", source: Source::Whole { file: PROPERTY_DB, field: "replacements", key: "name" } },
    Kind { name: "page_template", source: Source::Whole { file: "data/page_templates.json", field: "", key: "name" } },
    Kind { name: "layer", source: Source::Whole { file: INDEX, field: "layers", key: "name" } },
];

/// The IDs of the items by kind and key.
type Ids = BTreeMap<String, BTreeMap<String, String>>;

#[derive(Serialize, Deserialize)]
struct Envelope {
    format: u32,
    id: String,
    kind: String,
    standard: String,
    key: String,
    name: String,
    /// The item as its record file holds it, keys in their order.
    item: Box<RawValue>,
}

fn item_dir(kind: &Kind) -> String {
    format!("{DIR}/{STANDARD}/{}/", kind.name)
}

fn order_path(kind: &Kind) -> String {
    format!("{DIR}/{STANDARD}/{}.order.json", kind.name)
}

/// The path is a library file this version reads and writes (other standards and
/// other files stay as they are).
pub fn is_file(rel: &str) -> bool {
    let Some(rest) = rel.strip_prefix(DIR).and_then(|r| r.strip_prefix('/')).and_then(|r| r.strip_prefix(STANDARD)).and_then(|r| r.strip_prefix('/')) else { return false };
    match rest.split('/').collect::<Vec<_>>()[..] {
        [kind, file] => KINDS.iter().any(|k| k.name == kind) && file.ends_with(".json") && file != ".json",
        [file] => file.strip_suffix(".order.json").is_some_and(|kind| KINDS.iter().any(|k| k.name == kind)),
        _ => false,
    }
}

/// The ID files of version 1 gave an item: derived from standard, kind and key. Still
/// that of an item the project has no ID for (a project not read through
/// `Project::normalize`), so that its file stays the same.
fn derived_id(kind: &Kind, key: &str) -> String {
    crate::storage::sha256(format!("{STANDARD}/{}/{key}", kind.name).as_bytes())[..32].to_string()
}

/// The file of an item with its name (none: the key).
fn wrap(kind: &Kind, key: &str, name: Option<String>, item: Box<RawValue>, ids: &Ids) -> Result<Vec<u8>, String> {
    let name = name.unwrap_or_else(|| key.to_string());
    let id = ids.get(kind.name).and_then(|ids| ids.get(key)).cloned().unwrap_or_else(|| derived_id(kind, key));
    let envelope = Envelope { format: VERSION, id, kind: kind.name.into(), standard: STANDARD.into(), key: key.into(), name, item };
    canonical(&envelope)
}

fn order_file(stems: &[String]) -> Result<Vec<u8>, String> {
    canonical(stems)
}

/// The fields of an item that name it, read without the rest.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Head {
    name: Option<Value>,
    number: Option<Value>,
    key: Option<Value>,
}

impl Head {
    fn of(item: &RawValue) -> Head {
        serde_json::from_str(item.get()).unwrap_or_default()
    }

    /// The text of the field `key`, if it is one.
    fn text(&self, key: &str) -> Option<String> {
        let value = match key {
            "name" => &self.name,
            "number" => &self.number,
            _ => &self.key,
        };
        value.as_ref()?.as_str().map(String::from)
    }
}

fn stem_of_path(path: &str) -> &str {
    path.rsplit('/').next().and_then(|f| f.strip_suffix(".json")).unwrap_or_default()
}

/// The fields of the object `file` of `files` (the project's fields for the index);
/// empty when there is no such file.
fn fields_of(files: &Files, file: &str) -> Result<BTreeMap<String, Box<RawValue>>, String> {
    let Some(content) = files.get(file) else { return Ok(BTreeMap::new()) };
    if file == INDEX {
        return edit_index(content, |fields| Ok(std::mem::take(fields))).map(|(_, fields)| fields);
    }
    serde_json::from_slice(content).map_err(|e| e.to_string())
}

/// Writes the fields of the object `file` (those of the project in the index).
fn put_fields(files: &mut Files, file: &str, mut fields: BTreeMap<String, Box<RawValue>>) -> Result<(), String> {
    let content = match files.get(file).filter(|_| file == INDEX) {
        Some(index) => {
            edit_index(index, |own| {
                std::mem::swap(own, &mut fields);
                Ok(())
            })?
            .0
        }
        None => canonical(&fields)?,
    };
    files.insert(file.into(), content);
    Ok(())
}

/// The list of the items of a whole-file record, if it has them.
fn list_of(files: &Files, file: &str, field: &str) -> Result<Option<Vec<Box<RawValue>>>, String> {
    if field.is_empty() {
        return Ok(files.get(file).and_then(|content| serde_json::from_slice::<Vec<Box<RawValue>>>(content).ok()));
    }
    Ok(fields_of(files, file)?.get(field).and_then(|raw| serde_json::from_str::<Vec<Box<RawValue>>>(raw.get()).ok()))
}

/// Takes the IDs of the items out of the index of `files`.
fn take_ids(files: &mut Files) -> Result<Ids, String> {
    let Some(index) = files.get(INDEX) else { return Ok(Ids::new()) };
    let (content, raw) = edit_index(index, |fields| Ok(fields.remove(IDS)))?;
    let Some(raw) = raw else { return Ok(Ids::new()) };
    files.insert(INDEX.into(), content);
    serde_json::from_str(raw.get()).map_err(|e| e.to_string())
}

/// Takes the items out of the files of the split format and puts them into library
/// files (in place, the content of every file as the project writes it). Returns the
/// paths in `data/` the items came from. An item without a usable key stays where it
/// was.
pub fn extract(files: &mut Files) -> Result<Vec<String>, String> {
    let mut moved = Vec::new();
    let ids = take_ids(files)?;
    for kind in &KINDS {
        match kind.source {
            Source::List { folder, key } => {
                let prefix = format!("data/{folder}/");
                let paths: Vec<String> = files.keys().filter(|p| p.starts_with(&prefix) && p.ends_with(".json")).cloned().collect();
                for path in paths {
                    if path == format!("{prefix}order.json") {
                        let stems: Vec<String> = serde_json::from_slice(&files[&path]).map_err(|e| e.to_string())?;
                        files.remove(&path);
                        files.insert(order_path(kind), order_file(&stems)?);
                        moved.push(path);
                        continue;
                    }
                    let item: Box<RawValue> = serde_json::from_slice(&files[&path]).map_err(|e| e.to_string())?;
                    let head = Head::of(&item);
                    let Some(text) = head.text(key) else { continue };
                    let file = format!("{}{}.json", item_dir(kind), stem_of_path(&path));
                    let content = wrap(kind, &text, head.text("name"), item, &ids)?;
                    files.remove(&path);
                    files.insert(file, content);
                    moved.push(path);
                }
            }
            Source::Whole { file, field, key } => {
                let Some(list) = list_of(files, file, field)? else { continue };
                let heads: Vec<Head> = list.iter().map(|item| Head::of(item)).collect();
                let keys: Vec<Option<String>> = heads.iter().map(|head| head.text(key).filter(|n| !n.is_empty())).collect();
                let stems: Vec<String> = keys.iter().flatten().map(|n| stem_of(n)).collect();
                // Items without a unique key stay in their record.
                if list.is_empty() || stems.len() != list.len() || stems.iter().collect::<BTreeSet<_>>().len() != list.len() {
                    continue;
                }
                for (((item, head), key), stem) in list.into_iter().zip(&heads).zip(&keys).zip(&stems) {
                    files.insert(format!("{}{stem}.json", item_dir(kind)), wrap(kind, key.as_deref().unwrap_or_default(), head.text("name"), item, &ids)?);
                }
                files.insert(order_path(kind), order_file(&stems)?);
                if field.is_empty() {
                    files.remove(file);
                    moved.push(file.to_string());
                } else {
                    let mut fields = fields_of(files, file)?;
                    fields.remove(field);
                    put_fields(files, file, fields)?;
                }
            }
        }
    }
    Ok(moved)
}

/// The fields of the project whose items have other ids in `a` than in `b`: their
/// records are written again, so that the library files name the new ids.
pub(crate) fn fields_with_other_ids(a: &Ids, b: &Ids) -> Vec<&'static str> {
    KINDS
        .iter()
        .filter(|k| a.get(k.name) != b.get(k.name))
        .filter_map(|k| match k.source {
            Source::List { folder, .. } => Some(folder),
            Source::Whole { file, .. } => file.strip_prefix("data/").and_then(|f| f.strip_suffix(".json")),
        })
        .collect()
}

/// The library files that replace removed record files of `data/`.
pub fn removals(removed: &BTreeSet<String>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for kind in &KINDS {
        if let Source::List { folder, .. } = kind.source {
            let prefix = format!("data/{folder}/");
            for path in removed.iter().filter(|p| p.starts_with(&prefix) && p.ends_with(".json")) {
                out.insert(if *path == format!("{prefix}order.json") { order_path(kind) } else { format!("{}{}.json", item_dir(kind), stem_of_path(path)) });
            }
        }
    }
    out
}

/// Of the library files that the folder knows, those of items of a whole-file record
/// that `changed` holds (before [`extract`]) or `removed` names (a record without items
/// is not written at all) which the new `files` (after it) no
/// longer hold.
pub fn stale<'a>(files: &Files, changed: &Files, removed: &BTreeSet<String>, known: impl Iterator<Item = &'a String>) -> BTreeSet<String> {
    let forms: Vec<&Kind> = KINDS.iter().filter(|k| matches!(k.source, Source::Whole { file, .. } if changed.contains_key(file) || removed.contains(file))).collect();
    known.filter(|rel| !files.contains_key(*rel) && forms.iter().any(|k| rel.starts_with(&item_dir(k)) || **rel == order_path(k))).cloned().collect()
}

/// Puts the items of library files (by their path in the folder) into the files of
/// the split format, which `storage::join` reads. Items of the same stem replace
/// those of `data/`; the order of a kind replaces its order.
pub fn restore(files: &mut Files, library: &Files) -> Result<(), String> {
    let mut ids = Ids::new();
    for kind in &KINDS {
        let dir = item_dir(kind);
        let mut items: Vec<(String, Envelope)> = Vec::new();
        for (path, content) in library.range(dir.clone()..).take_while(|(p, _)| p.starts_with(&dir)) {
            let invalid = |why: String| tr_fmt!("Not a valid project file: {}", format!("{path}: {why}"));
            let envelope: Envelope = serde_json::from_slice(content).map_err(|e| invalid(e.to_string()))?;
            if envelope.format > VERSION {
                return Err(invalid(format!("format {}", envelope.format)));
            }
            items.push((stem_of_path(path).to_string(), envelope));
        }
        let (Source::List { key: field_key, .. } | Source::Whole { key: field_key, .. }) = kind.source;
        for (_, envelope) in &items {
            let key = Head::of(&envelope.item).text(field_key).unwrap_or_else(|| envelope.key.clone());
            let key = key.as_str();
            // The derived id is that of an item without one: the project keeps none for it.
            if !envelope.id.is_empty() && !key.is_empty() && envelope.id != derived_id(kind, key) {
                ids.entry(kind.name.to_string()).or_default().insert(key.to_string(), envelope.id.clone());
            }
        }
        let order: Option<Vec<String>> = match library.get(&order_path(kind)) {
            Some(content) => Some(serde_json::from_slice(content).map_err(|e| tr_fmt!("Not a valid project file: {}", format!("{}: {e}", order_path(kind))))?),
            None => None,
        };
        match kind.source {
            Source::List { folder, .. } => {
                let folder = format!("data/{folder}");
                for (stem, envelope) in items {
                    files.insert(record_path(&folder, &stem, true), canonical(&envelope.item)?);
                }
                if let Some(mut stems) = order {
                    stems.retain(|stem| files.contains_key(&record_path(&folder, stem, true)));
                    files.insert(format!("{folder}/order.json"), canonical(&stems)?);
                }
            }
            Source::Whole { file, field, .. } => {
                if items.is_empty() {
                    continue;
                }
                let order = order.unwrap_or_default();
                let rank = |stem: &str| order.iter().position(|s| s == stem).unwrap_or(usize::MAX);
                items.sort_by_key(|(stem, _)| rank(stem));
                let list: Vec<&RawValue> = items.iter().map(|(_, envelope)| &*envelope.item).collect();
                if field.is_empty() {
                    files.insert(file.into(), canonical(&list)?);
                    continue;
                }
                let mut fields = fields_of(files, file)?;
                fields.insert(field.into(), serde_json::value::to_raw_value(&list).map_err(|e| e.to_string())?);
                put_fields(files, file, fields)?;
            }
        }
    }
    if !ids.is_empty() && files.contains_key(INDEX) {
        let mut fields = fields_of(files, INDEX)?;
        fields.insert(IDS.into(), serde_json::value::to_raw_value(&ids).map_err(|e| e.to_string())?);
        put_fields(files, INDEX, fields)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
