//! The search index of the parts of a project folder (roadmap 3.10): `.cache/parts-index.json`,
//! the number and the searched text (`Part::text_fields`, in lower case) of every library file
//! of a part, with the file's stamp (`storage::stamps`).
//!
//! - The index is a cache, never the project: it is rebuilt from the part files when it is
//!   missing, damaged or of another format or version, and a file whose stamp changed is read
//!   again (a file whose size and times hold as stamped is not read). It is never an error: a
//!   file that cannot be read stays out of it, and an index that cannot be written is built
//!   again next time.
//! - A search through it ([`PartsIndex::search`]) gives the hits of the search without it: the
//!   index only leaves out parts of the project whose indexed text lacks a word of the query,
//!   and the query is applied to the rest as before. A part the index does not know (not saved
//!   yet) is always searched.

use super::layout::{rel_path, walk_listed, write_atomic};
use crate::fsys::FileSystem;
use crate::storage::library;
use crate::storage::stamps::{self, Listed, Stamp, Table};
use openecraft_parts::api::{PartQuery, SearchResult};
use openecraft_parts::Part;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

/// The folder of the caches in a project folder.
pub const CACHE: &str = ".cache";
/// The index in the project folder.
pub const FILE: &str = ".cache/parts-index.json";
/// The format named by the header of the index.
pub const FORMAT: &str = "openecraft.parts-index";
/// The version of the index: another version is rebuilt.
pub const VERSION: u32 = 1;

/// A library file of a part as the index knows it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub stamp: Stamp,
    /// The part number written in the file.
    pub number: String,
    /// The fields of [`Part::text_fields`] in lower case, one per line.
    pub text: String,
}

impl Entry {
    fn of(part: &Part, stamp: Stamp) -> Entry {
        Entry { stamp, number: part.number.clone(), text: text(part) }
    }
}

/// The text of a part the index searches: a word without white space is in it exactly when
/// [`Part::matches_text`] finds it in one of the fields.
pub fn text(part: &Part) -> String {
    part.text_fields().iter().map(|f| f.to_lowercase()).collect::<Vec<_>>().join("\n")
}

/// The index: the library files of the parts by their path in the folder.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartsIndex {
    pub files: BTreeMap<String, Entry>,
}

/// The index on disk: the header and the files.
#[derive(Serialize, Deserialize)]
struct Disk {
    format: String,
    version: u32,
    files: BTreeMap<String, Entry>,
}

/// What [`open`] did to bring the index up to date.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Refresh {
    /// The index on disk was missing, damaged or of another version: built anew.
    pub rebuilt: bool,
    /// Part files read (new or changed).
    pub read: usize,
    /// The index was written.
    pub written: bool,
}

impl PartsIndex {
    /// The index of the bytes of its file; none when they are no index of this version.
    pub fn decode(bytes: &[u8]) -> Option<PartsIndex> {
        let disk: Disk = serde_json::from_slice(bytes).ok()?;
        (disk.format == FORMAT && disk.version == VERSION).then_some(PartsIndex { files: disk.files })
    }

    /// The bytes of the file of the index.
    pub fn encode(&self) -> Vec<u8> {
        let disk = Disk { format: FORMAT.into(), version: VERSION, files: self.files.clone() };
        serde_json::to_vec(&disk).unwrap_or_default()
    }

    /// Which of `parts` may match all `words` (in lower case): those the index does not know
    /// and those whose indexed text holds every word. None when the index cannot tell (a word
    /// holding a line end).
    fn narrow<'a>(&self, words: &[String], parts: impl IntoIterator<Item = &'a Part>) -> Option<Vec<&'a Part>> {
        if words.iter().any(|w| w.contains('\n')) {
            return None;
        }
        let mut known: HashSet<&str> = HashSet::new();
        let mut hits: HashSet<&str> = HashSet::new();
        for entry in self.files.values() {
            known.insert(&entry.number);
            if words.iter().all(|w| entry.text.contains(w.as_str())) {
                hits.insert(&entry.number);
            }
        }
        Some(parts.into_iter().filter(|p| !known.contains(p.number.as_str()) || hits.contains(p.number.as_str())).collect())
    }

    /// The parts of the project (`own`) that may hold the filter text `text` as
    /// [`Part::matches_text`] looks for it: a list to filter as before, with fewer parts.
    pub fn filter_text<'a>(&self, text: &str, own: &'a [Part]) -> Vec<&'a Part> {
        if text.is_empty() {
            return own.iter().collect();
        }
        self.narrow(&[text.to_lowercase()], own).unwrap_or_else(|| own.iter().collect())
    }

    /// [`PartQuery::search`] of the parts of the project (`own`, which the index is of) and
    /// `others` (the built-in catalog), with the same result, through the index.
    pub fn search(&self, query: &PartQuery, own: &[Part], others: &[&Part], revision: u64) -> SearchResult {
        let words: Vec<String> = query.q.as_deref().unwrap_or("").split_whitespace().map(str::to_lowercase).collect();
        let own: Vec<&Part> = if words.is_empty() { own.iter().collect() } else { self.narrow(&words, own).unwrap_or_else(|| own.iter().collect()) };
        let parts: Vec<Part> = own.into_iter().chain(others.iter().copied()).cloned().collect();
        query.search(&parts, revision)
    }
}

/// The index of the project folder `dir`, brought up to date with the library files of its
/// parts, and written back when it changed. Never fails: what cannot be read is left out.
pub fn open(fs: &dyn FileSystem, dir: &Path) -> (PartsIndex, Refresh) {
    let path = dir.join(FILE);
    let known = fs.read(&path).ok().and_then(|bytes| PartsIndex::decode(&bytes));
    let mut refresh = Refresh { rebuilt: known.is_none(), ..Default::default() };
    let known = known.unwrap_or_default();
    let part_dir = library::part_dir();
    let listed: Vec<Listed> = walk_listed(fs, &dir.join(&part_dir))
        .into_iter()
        .map(|(path, stat)| Listed { name: rel_path(dir, &path), path, stat })
        .filter(|file| file.name.starts_with(part_dir.as_str()) && file.name.ends_with(".json"))
        .collect();
    let _ = fs.create_dir_all(&dir.join(CACHE));
    let taken = stamps::now(fs, &dir.join(CACHE));
    let stamped: Table = known.files.iter().map(|(name, entry)| (name.clone(), entry.stamp.clone())).collect();
    // A file that cannot be read makes the whole check fail: then each file is looked at alone.
    let checked = stamps::check(fs, &listed, &stamped, taken, &|_| true).ok();
    let mut index = PartsIndex::default();
    for file in &listed {
        let stamp = match checked.as_ref().and_then(|table| table.get(&file.name)) {
            Some(stamp) => stamp.clone(),
            None => match fs.read(&file.path) {
                Ok(content) => file.stamp(fs, stamps::hash(&content), taken),
                Err(_) => continue,
            },
        };
        match known.files.get(&file.name).filter(|entry| !stamp.hash.is_empty() && entry.stamp.hash == stamp.hash) {
            Some(entry) => {
                index.files.insert(file.name.clone(), Entry { stamp, ..entry.clone() });
            }
            None => {
                refresh.read += 1;
                if let Some(part) = fs.read(&file.path).ok().and_then(|content| library::read_part(&content)) {
                    index.files.insert(file.name.clone(), Entry::of(&part, stamp));
                }
            }
        }
    }
    if refresh.rebuilt || index != known {
        refresh.written = write_atomic(fs, &path, &index.encode()).is_ok();
    }
    (index, refresh)
}

#[cfg(test)]
mod tests;
