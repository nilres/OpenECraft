//! Library items as files of the project folder: `library/<standard>/<kind>/<stem>.json`,
//! one item (a part, a symbol, a title block, a plot frame, a report scheme, a
//! property arrangement) in a
//! minimal envelope (format version, ID, kind, standard, key, name, the item). The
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
//! The standard is `general` until the standards of a project are used (3.4).
//! shortcut: the ID derives from standard, kind and key (not unique across renames), the object IDs and revisions of 3.13 replace it

use crate::storage::{canonical, file_stem as stem_of, record_path, Files};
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

/// Where the project keeps the items of a kind.
enum Source {
    /// A list stored as one record file per item (`data/<folder>/`), named by this field.
    List { folder: &'static str, key: &'static str },
    /// A list field of a whole-file record (`data/forms.json`, `data/layout.json`), named by its `name`.
    Whole { file: &'static str, field: &'static str },
}

struct Kind {
    name: &'static str,
    source: Source,
}

const FORMS: &str = "data/forms.json";

const KINDS: [Kind; 7] = [
    Kind { name: "part", source: Source::List { folder: "parts", key: "number" } },
    Kind { name: "symbol", source: Source::List { folder: "symbols", key: "key" } },
    Kind { name: "title_block", source: Source::Whole { file: FORMS, field: "title_blocks" } },
    Kind { name: "plot_frame", source: Source::Whole { file: FORMS, field: "frames" } },
    Kind { name: "macro", source: Source::Whole { file: "data/layout.json", field: "macros" } },
    Kind { name: "report_scheme", source: Source::Whole { file: FORMS, field: "schemes" } },
    Kind { name: "property_scheme", source: Source::Whole { file: "data/property_db.json", field: "schemes" } },
];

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

/// The file of an item with its name (none: the key).
fn wrap(kind: &Kind, key: &str, name: Option<String>, item: Box<RawValue>) -> Result<Vec<u8>, String> {
    let name = name.unwrap_or_else(|| key.to_string());
    let id = crate::storage::sha256(format!("{STANDARD}/{}/{key}", kind.name).as_bytes())[..32].to_string();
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

/// Takes the items out of the files of the split format and puts them into library
/// files (in place, the content of every file as the project writes it). Returns the
/// paths in `data/` the items came from. An item without a usable key stays where it
/// was.
pub fn extract(files: &mut Files) -> Result<Vec<String>, String> {
    let mut moved = Vec::new();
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
                    let content = wrap(kind, &text, head.text("name"), item)?;
                    files.remove(&path);
                    files.insert(file, content);
                    moved.push(path);
                }
            }
            Source::Whole { file, field } => {
                let Some(content) = files.get(file) else { continue };
                let mut fields: BTreeMap<String, Box<RawValue>> = serde_json::from_slice(content).map_err(|e| e.to_string())?;
                let Some(list) = fields.get(field).and_then(|raw| serde_json::from_str::<Vec<Box<RawValue>>>(raw.get()).ok()) else { continue };
                let names: Vec<Option<String>> = list.iter().map(|item| Head::of(item).text("name").filter(|n| !n.is_empty())).collect();
                let stems: Vec<String> = names.iter().flatten().map(|n| stem_of(n)).collect();
                // Items without a unique name stay in the forms.
                if list.is_empty() || stems.len() != list.len() || stems.iter().collect::<BTreeSet<_>>().len() != list.len() {
                    continue;
                }
                for ((item, name), stem) in list.into_iter().zip(&names).zip(&stems) {
                    files.insert(format!("{}{stem}.json", item_dir(kind)), wrap(kind, name.as_deref().unwrap_or_default(), name.clone(), item)?);
                }
                files.insert(order_path(kind), order_file(&stems)?);
                fields.remove(field);
                files.insert(file.into(), canonical(&fields)?);
            }
        }
    }
    Ok(moved)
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
            Source::Whole { file, field } => {
                if items.is_empty() {
                    continue;
                }
                let order = order.unwrap_or_default();
                let rank = |stem: &str| order.iter().position(|s| s == stem).unwrap_or(usize::MAX);
                items.sort_by_key(|(stem, _)| rank(stem));
                let mut fields: BTreeMap<String, Box<RawValue>> = match files.get(file) {
                    Some(content) => serde_json::from_slice(content).map_err(|e| e.to_string())?,
                    None => BTreeMap::new(),
                };
                let list: Vec<&RawValue> = items.iter().map(|(_, envelope)| &*envelope.item).collect();
                fields.insert(field.into(), serde_json::value::to_raw_value(&list).map_err(|e| e.to_string())?);
                files.insert(file.into(), canonical(&fields)?);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
