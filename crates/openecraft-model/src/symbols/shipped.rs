//! The shipped symbols (roadmap 3.32): one library file per symbol in
//! `library/<standard>/symbol/` of this crate, in the shape a project folder writes a symbol
//! (`openecraft_core::storage::library`: the envelope with the `UserSymbol` as its item), in
//! the order of `library/<standard>/symbol.order.json`. `build.rs` embeds them.
//!
//! A standard can hold another drawing of a key an earlier standard has (`nfpa/symbol/coil`,
//! `ch/symbol/term`): [`super::library`] has the first drawing of every key in the order of
//! [`STANDARDS`] and the aliases of the national sets and of NFPA ([`national`]); every
//! drawing is found by its standard and key ([`drawing`]), which is how a project's list of
//! standards resolves a key (`symlib::SymbolStandards`).

use super::{national, SymbolDef};
use crate::symlib::{to_def, UserSymbol};
use openecraft_parts::FnKind;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// Every standard folder: its name, its order file and its symbol files (stem, text).
type Folder = (&'static str, &'static str, &'static [(&'static str, &'static str)]);

pub(super) const FILES: &[Folder] = include!(concat!(env!("OUT_DIR"), "/symbols.rs"));

/// The order of the shipped standards: a key without a list of standards resolves from the
/// first that has it. A folder not named comes last.
pub const STANDARDS: [&str; 4] = ["iec", "nfpa", "ch", "general"];

/// The fields of a library file the shipped symbols use.
#[derive(Deserialize)]
struct File {
    kind: String,
    standard: String,
    item: UserSymbol,
}

pub(super) struct Shipped {
    pub(super) defs: Vec<SymbolDef>,
    /// The index of every key of `defs`.
    index: HashMap<&'static str, usize>,
    /// Every drawing by standard and key, the standards in the order of [`STANDARDS`].
    drawings: Vec<(&'static str, HashMap<&'static str, At>)>,
    /// The drawings that are not the first of their key.
    others: Vec<SymbolDef>,
    kinds: HashMap<&'static str, FnKind>,
    classes: HashMap<&'static str, &'static str>,
    latching: HashSet<&'static str>,
}

/// Where a drawing is: in `defs`, as the first drawing of its key, or in `others`.
#[derive(Clone, Copy)]
enum At {
    First(usize),
    Other(usize),
}

impl Shipped {
    fn at(&self, at: At) -> &SymbolDef {
        match at {
            At::First(i) => &self.defs[i],
            At::Other(i) => &self.others[i],
        }
    }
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
    let mut shipped = Shipped { defs: Vec::new(), index: HashMap::new(), drawings: Vec::new(), others: Vec::new(), kinds: HashMap::new(), classes: HashMap::new(), latching: HashSet::new() };
    for (folder, stem, text) in files(all) {
        let (standard, item) = read_file(text).unwrap_or_else(|e| panic!("library/{folder}/symbol/{stem}.json: {e}"));
        assert_eq!(standard, folder, "library/{folder}/symbol/{stem}.json names another standard");
        let def = to_def(&item);
        if shipped.drawings.last().is_none_or(|d| d.0 != folder) {
            shipped.drawings.push((folder, HashMap::new()));
        }
        let first = !shipped.index.contains_key(def.key);
        let at = if first { At::First(shipped.defs.len()) } else { At::Other(shipped.others.len()) };
        let previous = shipped.drawings.last_mut().expect("standard").1.insert(def.key, at);
        assert!(previous.is_none(), "library/{folder}/symbol/{stem}.json: a second drawing of {} in {folder}", def.key);
        // The first drawing of a key is the one without a list of standards; a later one is
        // found by its standard, and by its alias if it has one.
        let (key, def) = match first {
            true => (def.key, def),
            false => {
                let alias = national::nfpa_alias(def.key).filter(|_| folder == "nfpa");
                // Another drawing of a key is still that key: the checks go by its category
                // (the solenoid coils of the electro-fluid links); an alias keeps its own.
                let category = shipped.defs[shipped.index[def.key]].category;
                shipped.others.push(SymbolDef { category, ..def.clone() });
                match alias {
                    Some(alias) => (alias, def),
                    None => continue,
                }
            }
        };
        if let Some(kind) = item.function_kind {
            // A 4-pole main switch is written as a 3-pole one and told by its connection points.
            shipped.kinds.insert(key, kind.for_points(item.pins.iter().map(|pin| pin.label.as_str())));
        }
        if !item.class.is_empty() {
            shipped.classes.insert(key, Box::leak(item.class.clone().into_boxed_str()));
        }
        if item.latching {
            shipped.latching.insert(key);
        }
        shipped.index.insert(key, shipped.defs.len());
        shipped.defs.push(SymbolDef { key, ..def });
    }
    let (drawings, others) = (&shipped.drawings, &shipped.others);
    // The Swiss drawings are of IEC keys, read before them: never the first of their key.
    national::add(&mut shipped.defs, |standard, key| match *drawings.iter().find(|d| d.0 == standard)?.1.get(key)? {
        At::First(_) => None,
        At::Other(i) => Some(others[i].clone()),
    });
    for (i, def) in shipped.defs.iter().enumerate() {
        shipped.index.entry(def.key).or_insert(i);
    }
    shipped
}

/// The shipped symbol `key`: its first drawing in the order of [`STANDARDS`], or an alias.
pub(super) fn builtin(key: &str) -> Option<&'static SymbolDef> {
    let shipped = get();
    shipped.index.get(key).map(|&i| &shipped.defs[i])
}

/// The drawing of `key` in the shipped standard `standard`, with the standard's name.
pub fn drawing(standard: &str, key: &str) -> Option<(&'static str, &'static SymbolDef)> {
    let shipped = get();
    let (name, drawings) = shipped.drawings.iter().find(|d| d.0 == standard)?;
    drawings.get(key).map(|&at| (*name, shipped.at(at)))
}

/// The shipped standards with a drawing of `key`, in the order of [`STANDARDS`].
pub fn standards_of(key: &str) -> Vec<&'static str> {
    get().drawings.iter().filter(|d| d.1.contains_key(key)).map(|d| d.0).collect()
}

/// Whether the shipped standard `standard` holds any symbol.
pub fn holds(standard: &str) -> bool {
    get().drawings.iter().any(|d| d.0 == standard && !d.1.is_empty())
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
