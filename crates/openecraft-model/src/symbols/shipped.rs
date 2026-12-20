//! The shipped symbols (roadmap 3.32): one library file per symbol in
//! `library/<standard>/symbol/` of this crate, in the shape a project folder writes a symbol
//! (`openecraft_core::storage::library`: the envelope with the `UserSymbol` as its item), in
//! the order of `library/<standard>/symbol.order.json`. `build.rs` embeds them; the national
//! sets are still drawn from the IEC symbols ([`national`]).

use super::{national, SymbolDef};
use crate::symlib::{to_def, UserSymbol};
use openecraft_parts::FnKind;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// Every standard folder: its name, its order file and its symbol files (stem, text).
type Folder = (&'static str, &'static str, &'static [(&'static str, &'static str)]);

pub(super) const FILES: &[Folder] = include!(concat!(env!("OUT_DIR"), "/symbols.rs"));

/// The order of the shipped standards in [`super::library`]; a folder not named comes last.
const STANDARDS: [&str; 3] = ["iec", "nfpa", "general"];

/// The fields of a library file the shipped symbols use.
#[derive(Deserialize)]
struct File {
    kind: String,
    standard: String,
    item: UserSymbol,
}

pub(super) struct Shipped {
    pub(super) defs: Vec<SymbolDef>,
    kinds: HashMap<&'static str, FnKind>,
    classes: HashMap<&'static str, &'static str>,
    latching: HashSet<&'static str>,
}

pub(super) fn get() -> &'static Shipped {
    static SHIPPED: OnceLock<Shipped> = OnceLock::new();
    SHIPPED.get_or_init(|| load(FILES))
}

/// The symbol of a library file of the kind `symbol`, with its standard.
pub fn read_file(text: &str) -> Result<(String, UserSymbol), String> {
    let file: File = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if file.kind != "symbol" {
        return Err(format!("a library file of the kind {}, not symbol", file.kind));
    }
    Ok((file.standard, file.item))
}

/// The folders in the order of [`STANDARDS`], each with its files in the order of its order
/// file, the files it does not name after them by stem: a file added without an entry in the
/// order file (a contributed symbol) is read as well.
fn files(all: &[Folder]) -> Vec<(&'static str, &'static str, &'static str)> {
    let mut folders: Vec<&Folder> = all.iter().collect();
    folders.sort_by_key(|f| STANDARDS.iter().position(|s| *s == f.0).unwrap_or(STANDARDS.len()));
    let mut out = Vec::new();
    for &(standard, order, files) in folders {
        let order: Vec<String> = serde_json::from_str(order).unwrap_or_else(|e| panic!("library/{standard}/symbol.order.json: {e}"));
        let at = |stem: &str| order.iter().position(|o| o == stem).unwrap_or(order.len());
        let mut files: Vec<&(&str, &str)> = files.iter().collect();
        files.sort_by_key(|f| (at(f.0), f.0));
        out.extend(files.into_iter().map(|&(stem, text)| (standard, stem, text)));
    }
    out
}

fn load(all: &[Folder]) -> Shipped {
    let mut shipped = Shipped { defs: Vec::new(), kinds: HashMap::new(), classes: HashMap::new(), latching: HashSet::new() };
    for (folder, stem, text) in files(all) {
        let (standard, item) = read_file(text).unwrap_or_else(|e| panic!("library/{folder}/symbol/{stem}.json: {e}"));
        assert_eq!(standard, folder, "library/{folder}/symbol/{stem}.json names another standard");
        let def = to_def(&item);
        if let Some(kind) = item.function_kind {
            // A 4-pole main switch is written as a 3-pole one and told by its connection points.
            shipped.kinds.insert(def.key, kind.for_points(item.pins.iter().map(|pin| pin.label.as_str())));
        }
        if !item.class.is_empty() {
            shipped.classes.insert(def.key, Box::leak(item.class.clone().into_boxed_str()));
        }
        if item.latching {
            shipped.latching.insert(def.key);
        }
        shipped.defs.push(def);
    }
    national::add(&mut shipped.defs);
    shipped
}

/// Function kind of a shipped symbol (parts and function templates).
pub fn iec_kind(key: &str) -> Option<FnKind> {
    get().kinds.get(key).copied()
}

/// The letter-code class a shipped symbol names (`letter_codes`).
pub fn shipped_class(key: &str) -> Option<&'static str> {
    get().classes.get(key).copied()
}

/// A shipped switch with a detent: it stays where it was put.
pub(super) fn latching(key: &str) -> bool {
    get().latching.contains(key)
}

#[cfg(test)]
mod tests;
