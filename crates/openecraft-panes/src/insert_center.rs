//! The Insert center (EPLAN's *Insert center*): one place to find symbols, macros,
//! devices (parts with function templates) and unplaced functions by a search with
//! `*` / `?` placeholders (also by abbreviations and synonyms, `openecraft_core::keywords`),
//! with favorites and the recently used entries first. No UI
//! code: `app/insert_center_ui.rs` draws it and places what is chosen.

use openecraft_core::{
    item_number::ItemNumber,
    item_schemes::Node,
    model::{natural_cmp, Project},
    parts::PartsDb,
    symbols::SymbolRef,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Storage key of the favorites and recently used entries.
pub const STORAGE_KEY: &str = "insert_center";

/// At most this many recently used entries are kept.
pub const RECENT: usize = 20;

/// A node of the symbol and macro trees: built-in symbols by the segments of their item
/// numbers (`openecraft_core::item_schemes`), user symbols by their library.
pub type CatalogNode = Node<Entry>;

struct CatalogKey {
    symbols: openecraft_core::symlib::Symbols,
    parts: Vec<openecraft_core::parts::Part>,
    db: PartsDb,
    query: String,
    lang: openecraft_i18n::Lang,
}

/// Keep sorting, translations and wildcard matching out of scrolling frames.
#[derive(Default)]
pub struct CatalogCache {
    key: Option<CatalogKey>,
    groups: Arc<Vec<CatalogNode>>,
}

impl CatalogCache {
    pub fn get(&mut self, prj: &Project, db: &PartsDb, center: &InsertCenter) -> Arc<Vec<CatalogNode>> {
        let symbols = prj.symbol_table();
        let lang = openecraft_i18n::lang();
        if self.key.as_ref().is_none_or(|key| !key.symbols.same_snapshot(&symbols) || key.parts != prj.parts || key.db != *db || key.query != center.query || key.lang != lang) {
            self.groups = Arc::new(symbol_tree(prj, db, center));
            self.key = Some(CatalogKey { symbols, parts: prj.parts.clone(), db: db.clone(), query: center.query.clone(), lang });
        }
        self.groups.clone()
    }
}

/// The title of a symbol set.
fn set_title(set: &str) -> String {
    use openecraft_core::symbols::Category;
    match set {
        "nfpa" => Category::Nfpa.title().to_string(),
        "gb" => Category::Gb.title().to_string(),
        "gost" => Category::Gost.title().to_string(),
        "jis" => Category::Jis.title().to_string(),
        _ => openecraft_i18n::tr("IEC (IEC 60617)").to_string(),
    }
}

/// The symbols the search finds: first a node per user library, then the built-in symbols
/// as the tree of their numbers (trade, area, category), below a node per symbol set when
/// more than one set has symbols to show.
pub fn symbol_tree(prj: &Project, db: &PartsDb, center: &InsertCenter) -> Vec<CatalogNode> {
    use openecraft_core::item_schemes::{self, symbol_set, tree};
    use openecraft_core::symbols::{self, Category};
    use openecraft_i18n::tr;
    let searching = !center.query.trim().is_empty();
    let mut out = Vec::new();
    let user = listed_user_symbols(prj, db);
    let mut libraries: Vec<&str> = user.iter().map(|d| d.library).collect();
    libraries.dedup();
    for lib in libraries {
        let title = format!("{}: {lib}", Category::User.title());
        let items: Vec<(ItemNumber, Entry)> = user
            .iter()
            .filter(|d| d.library == lib && (!searching || center.matches(&[d.name, tr(d.name), d.letter, &title])))
            .filter_map(|d| Some((ItemNumber::from_segments([d.name])?, Entry::Symbol(d.key.to_string()))))
            .collect();
        if !items.is_empty() {
            let initially_open = items.len() <= item_schemes::LARGE_NODE;
            out.push(Node { prefix: format!("user:{lib}"), title, children: Vec::new(), items, initially_open });
        }
    }
    let Some(scheme) = item_schemes::scheme("symbol") else { return out };
    let mut sets: Vec<(&str, Vec<(ItemNumber, Entry)>)> = Vec::new();
    for d in symbols::library() {
        let Some(number) = item_schemes::symbol_number(d.key) else { continue };
        if searching && !center.matches(&[d.name, tr(d.name), d.letter, d.category.title()]) {
            continue;
        }
        let set = symbol_set(d.category);
        let item = (number.clone(), Entry::Symbol(d.key.to_string()));
        match sets.iter_mut().find(|(s, _)| *s == set) {
            Some((_, list)) => list.push(item),
            None => sets.push((set, vec![item])),
        }
    }
    sets.sort_by_key(|(set, _)| SETS.iter().position(|s| s == set));
    if let [(_, items)] = sets.as_mut_slice() {
        let root = tree(scheme, std::mem::take(items));
        out.extend(root.children);
        if !root.items.is_empty() {
            out.push(Node { prefix: "symbols".into(), title: tr("Symbols").to_string(), children: Vec::new(), items: root.items, initially_open: true });
        }
    } else {
        for (set, items) in sets {
            let root = tree(scheme, items);
            out.push(Node { prefix: format!("set:{set}"), title: set_title(set), children: root.children, items: root.items, initially_open: set == "iec" });
        }
    }
    if searching {
        open_all(&mut out);
    }
    out
}

/// The symbol sets in the order of their nodes.
const SETS: [&str; 6] = ["iec", "nfpa", "gb", "gost", "jis", "user"];

/// A search opens every node it found something in.
fn open_all(nodes: &mut [CatalogNode]) {
    for n in nodes {
        n.initially_open = true;
        open_all(&mut n.children);
    }
}

/// The macros of a library the search finds, as the tree of their category paths.
pub fn macro_tree(lib: &openecraft_core::macros::MacroLibrary, center: &InsertCenter) -> CatalogNode {
    let searching = !center.query.trim().is_empty();
    let items = lib
        .macros
        .iter()
        .filter(|m| !searching || center.matches(&[&m.name, &m.category, &m.description]))
        .filter_map(|m| Some((openecraft_core::item_numbers::macro_number(&m.category, &m.name)?, Entry::Macro(m.name.clone()))))
        .collect();
    let mut root = match openecraft_core::item_schemes::scheme("macro") {
        Some(scheme) => openecraft_core::item_schemes::tree(scheme, items),
        None => Node { prefix: String::new(), title: String::new(), children: Vec::new(), items, initially_open: true },
    };
    if searching {
        open_all(&mut root.children);
    }
    root
}

/// Unplaced functions change with project edits, catalog edits or language, not scrolling.
#[derive(Default)]
pub struct UnplacedCache {
    key: Option<(u64, openecraft_i18n::Lang, PartsDb)>,
    entries: Vec<openecraft_core::unplaced::Unplaced>,
}

impl UnplacedCache {
    pub fn get(&mut self, prj: &Project, db: &PartsDb, revision: u64) -> &[openecraft_core::unplaced::Unplaced] {
        let lang = openecraft_i18n::lang();
        if self.key.as_ref().is_none_or(|(rev, language, catalog)| *rev != revision || *language != lang || catalog != db) {
            self.entries = openecraft_core::unplaced::device_functions(prj, Some(db));
            self.entries.extend(openecraft_core::unplaced::plc_channels(prj));
            self.entries.extend(openecraft_core::unplaced::potentials(prj));
            self.key = Some((revision, lang, db.clone()));
        }
        &self.entries
    }
}

/// What an entry inserts; its key (`symbol:coil`, `macro:Motor`, `part:3RT2016`) is
/// stored in the favorites and the recent list.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Entry {
    Symbol(String),
    Macro(String),
    Part(String),
}

impl Entry {
    pub fn key(&self) -> String {
        match self {
            Entry::Symbol(k) => format!("symbol:{k}"),
            Entry::Macro(n) => format!("macro:{n}"),
            Entry::Part(n) => format!("part:{n}"),
        }
    }

    pub fn from_key(key: &str) -> Option<Entry> {
        let (kind, name) = key.split_once(':')?;
        if name.is_empty() {
            return None;
        }
        Some(match kind {
            "symbol" => Entry::Symbol(name.into()),
            "macro" => Entry::Macro(name.into()),
            "part" => Entry::Part(name.into()),
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InsertCenter {
    pub favorites: Vec<String>,
    /// Newest first.
    pub recent: Vec<String>,
    /// Tiles instead of a list.
    pub tiles: bool,
    #[serde(skip)]
    pub query: String,
    #[serde(skip)]
    pub variant_part: Option<String>,
}

impl InsertCenter {
    /// An entry was inserted: it moves to the front of the recent list.
    pub fn used(&mut self, e: &Entry) {
        let k = e.key();
        self.recent.retain(|r| *r != k);
        self.recent.insert(0, k);
        self.recent.truncate(RECENT);
    }

    pub fn is_favorite(&self, e: &Entry) -> bool {
        self.favorites.contains(&e.key())
    }

    pub fn toggle_favorite(&mut self, e: &Entry) {
        let k = e.key();
        if self.favorites.contains(&k) {
            self.favorites.retain(|f| *f != k);
        } else {
            self.favorites.push(k);
        }
    }

    /// Moves the favorite `key` before the favorite `before` (`None`: to the end) in the
    /// stored list, where the favorites not shown here keep their places; whether the
    /// order changed.
    pub fn move_favorite(&mut self, key: &str, before: Option<&str>) -> bool {
        openecraft_core::model::move_before_by(&mut self.favorites, key, before, |v, k| v.iter().position(|f| f == k).ok_or(())).unwrap_or(false)
    }

    /// Whether the texts of an entry match the search (all words, `*` / `?` placeholders);
    /// the abbreviations and synonyms of the texts count too ("RCD", "MCB", "FI").
    pub fn matches(&self, texts: &[&str]) -> bool {
        let mut all = texts.join(" ");
        let keywords = openecraft_core::keywords::keywords(&all);
        all.push(' ');
        all.push_str(&keywords);
        self.query.split_whitespace().all(|w| crate::commands::wildcard_match(w, &all))
    }

    /// The favorites, then the recent entries, as entries (unknown keys skipped).
    pub fn favorites(&self) -> Vec<Entry> {
        self.favorites.iter().filter_map(|k| Entry::from_key(k)).collect()
    }

    /// The favorites `shown` keeps: those the open project and the libraries resolve; the
    /// Move up / Move down steps go over these only.
    pub fn shown_favorites(&self, shown: impl Fn(&Entry) -> bool) -> Vec<Entry> {
        self.favorites().into_iter().filter(|e| shown(e)).collect()
    }

    pub fn recent(&self) -> Vec<Entry> {
        self.recent.iter().filter_map(|k| Entry::from_key(k)).collect()
    }

    /// Favorites as JSON (exported and imported in the Insert center).
    pub fn favorites_json(&self) -> String {
        serde_json::to_string_pretty(&self.favorites).unwrap_or_default()
    }

    /// Adds the favorites of an exported file; returns how many were new.
    pub fn import_favorites(&mut self, text: &str) -> Result<usize, String> {
        let list: Vec<String> = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let mut n = 0;
        for k in list.into_iter().filter(|k| Entry::from_key(k).is_some()) {
            if !self.favorites.contains(&k) {
                self.favorites.push(k);
                n += 1;
            }
        }
        Ok(n)
    }
}

/// Registered symbols of the project symbol library, sorted by library and name.
pub fn listed_user_symbols(prj: &Project, db: &PartsDb) -> Vec<SymbolRef> {
    // Place catalog cards from their single device entry. Loose EMA symbols remain available.
    let represented: std::collections::HashSet<&str> = prj
        .parts
        .iter()
        .chain(&db.parts)
        .filter(|p| p.eplan_variants.iter().any(|v| !v["symbol"]["plc_channel"].is_null()))
        .flat_map(|p| &p.eplan_variants)
        .filter_map(|v| v["symbol"]["key"].as_str())
        .collect();
    let mut families = std::collections::BTreeMap::new();
    for sym in prj.symbols.iter().filter(|s| !represented.contains(s.key.as_str())) {
        if let Some(c) = &sym.plc_channel {
            let first = families.entry(c.family.as_str()).or_insert((c.index, &sym.key));
            if c.index < first.0 {
                *first = (c.index, &sym.key);
            }
        }
    }
    let mut v: Vec<SymbolRef> = prj
        .symbols
        .iter()
        .filter(|s| {
            if represented.contains(s.key.as_str()) {
                return false;
            }
            let family = s.key.strip_prefix("user:ema:").and_then(|k| k.rsplit_once(':')).and_then(|(k, _)| k.rsplit_once(':')).map(|(f, _)| f);
            family.and_then(|f| families.get(f)).is_none_or(|(_, first)| *first == &s.key)
        })
        .filter_map(|u| prj.symbol(&u.key))
        .collect();
    v.sort_by(|a, b| a.library.cmp(b.library).then(natural_cmp(a.name, b.name)));
    v
}

#[cfg(test)]
mod tests;
