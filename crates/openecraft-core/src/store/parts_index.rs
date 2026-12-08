//! The search index of the parts of a project folder (roadmap 3.10): `.cache/parts-index.json`,
//! the number, the hash of the part and the searched text (`Part::text_fields`, in lower case)
//! of every library file of a part, with the file's stamp (`storage::stamps`).
//!
//! - The index is a cache, never the project: it is rebuilt from the part files when it is
//!   missing, damaged or of another format, version or list of searched fields; a file whose
//!   stamp no longer holds is read again (a file whose size and times hold as stamped is not
//!   read). It is never an error: a file that cannot be read stays out of it. A folder whose
//!   `.cache/` cannot be written (a share read only), or whose `.cache/` or index is a link,
//!   gets no index: the search runs without it. Searching (a tool that only reads the project)
//!   may write the index: `.cache/` is no part of the project.
//! - A search through it ([`Narrowing::search`]) gives the hits of the search without it: the
//!   index only leaves out parts of the project whose indexed text lacks a word of the query,
//!   and the query is applied to the rest as before. A part counts as indexed only while the
//!   part in memory hashes as the file did ([`PartsIndex::narrowing`]): a part edited in memory,
//!   or whose file another program changed, is always searched.

use super::layout::{rel_path, walk_listed, CACHE};
use crate::fsys::FileSystem;
use crate::storage::library;
use crate::storage::stamps::{self, Listed, Stamp};
use openecraft_parts::api::{PartQuery, SearchResult};
use openecraft_parts::{Part, TEXT_FIELDS};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// The index in the project folder, in [`CACHE`].
pub const FILE: &str = "parts-index.json";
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
    /// The hash of the part ([`record`]).
    pub record: String,
    /// The fields of [`Part::text_fields`] in lower case, one per line.
    pub text: String,
}

impl Entry {
    fn of(part: &Part, stamp: Stamp) -> Entry {
        Entry { stamp, number: part.number.clone(), record: record(part), text: text(part) }
    }
}

/// The text of a part the index searches: a word without white space is in it exactly when
/// [`Part::matches_text`] finds it in one of the fields.
pub fn text(part: &Part) -> String {
    part.text_fields().iter().map(|f| f.to_lowercase()).collect::<Vec<_>>().join("\n")
}

/// The hash of a part as the index compares it with the part in memory.
pub fn record(part: &Part) -> String {
    stamps::hash(&serde_json::to_vec(part).unwrap_or_default())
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
    /// The searched fields ([`TEXT_FIELDS`]): an index of other fields is built anew.
    fields: Vec<String>,
    files: BTreeMap<String, Entry>,
}

/// What [`open`] did to bring the index up to date.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Refresh {
    /// The index on disk was missing, damaged or of another version: built anew.
    pub rebuilt: bool,
    /// Part files read (new, changed, or changed too recently to trust their stamp).
    pub read: usize,
    /// The index was written.
    pub written: bool,
}

impl PartsIndex {
    /// The index of the bytes of its file; none when they are no index of this version and
    /// these searched fields.
    pub fn decode(bytes: &[u8]) -> Option<PartsIndex> {
        let disk: Disk = serde_json::from_slice(bytes).ok()?;
        (disk.format == FORMAT && disk.version == VERSION && disk.fields == TEXT_FIELDS).then_some(PartsIndex { files: disk.files })
    }

    /// The bytes of the file of the index.
    pub fn encode(&self) -> Vec<u8> {
        let disk = Disk { format: FORMAT.into(), version: VERSION, fields: TEXT_FIELDS.map(String::from).to_vec(), files: self.files.clone() };
        serde_json::to_vec(&disk).unwrap_or_default()
    }

    /// The texts of those parts of the project (`own`) that are as their files were indexed:
    /// what a search narrows by. Built for the parts as they are now; a change of the parts
    /// needs a new one.
    pub fn narrowing(&self, own: &[Part]) -> Narrowing {
        let mut by_number: HashMap<&str, Vec<&Entry>> = HashMap::new();
        for entry in self.files.values() {
            by_number.entry(&entry.number).or_default().push(entry);
        }
        let texts = own
            .iter()
            .filter_map(|p| {
                let entries = by_number.get(p.number.as_str())?;
                let record = record(p);
                entries.iter().find(|e| e.record == record).map(|e| (p.number.clone(), e.text.clone()))
            })
            .collect();
        Narrowing { texts }
    }
}

/// The searched texts of the parts of the project the index holds as they are in memory, by
/// number ([`PartsIndex::narrowing`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Narrowing {
    texts: HashMap<String, String>,
}

impl Narrowing {
    /// The number of parts known.
    pub fn len(&self) -> usize {
        self.texts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.texts.is_empty()
    }

    /// Which of `parts` may match all `words` (in lower case): those not known and those whose
    /// text holds every word. None when the index cannot tell (a word holding a line end).
    fn narrow<'a>(&self, words: &[String], parts: impl IntoIterator<Item = &'a Part>) -> Option<Vec<&'a Part>> {
        if words.iter().any(|w| w.contains('\n')) {
            return None;
        }
        Some(parts.into_iter().filter(|p| self.texts.get(&p.number).is_none_or(|text| words.iter().all(|w| text.contains(w.as_str())))).collect())
    }

    /// The parts of the project (`own`) that may hold the filter text `text` as
    /// [`Part::matches_text`] looks for it: a list to filter as before, with fewer parts.
    pub fn filter_text<'a>(&self, text: &str, own: &'a [Part]) -> Vec<&'a Part> {
        if text.is_empty() {
            return own.iter().collect();
        }
        self.narrow(&[text.to_lowercase()], own).unwrap_or_else(|| own.iter().collect())
    }

    /// [`PartQuery::search`] of the parts of the project (`own`, which the narrowing is of)
    /// and `others` (the built-in catalog), with the same result.
    pub fn search(&self, query: &PartQuery, own: &[Part], others: &[&Part], revision: u64) -> SearchResult {
        let words: Vec<String> = query.q.as_deref().unwrap_or("").split_whitespace().map(str::to_lowercase).collect();
        let own: Vec<&Part> = if words.is_empty() { own.iter().collect() } else { self.narrow(&words, own).unwrap_or_else(|| own.iter().collect()) };
        let parts: Vec<Part> = own.into_iter().chain(others.iter().copied()).cloned().collect();
        query.search(&parts, revision)
    }
}

/// The index of the project folder `dir`, brought up to date with the library files of its
/// parts and written back when it changed. None when the folder cannot hold it: `.cache/` or
/// the index is a link, or `.cache/` cannot be written. Never fails otherwise: what cannot be
/// read is left out.
pub fn open(fs: &dyn FileSystem, dir: &Path) -> Option<(PartsIndex, Refresh)> {
    let cache = dir.join(CACHE);
    let path = cache.join(FILE);
    if fs.link_target(&cache).is_some() || fs.link_target(&path).is_some() {
        return None;
    }
    fs.create_dir_all(&cache).ok()?;
    // Taken before the folder is listed (`stamps::check`); none: nothing can be written.
    let taken = stamps::now(fs, &cache)?;
    let known = fs.read(&path).ok().and_then(|bytes| PartsIndex::decode(&bytes));
    let mut refresh = Refresh { rebuilt: known.is_none(), ..Default::default() };
    let known = known.unwrap_or_default();
    let part_dir = library::part_dir();
    let listed: Vec<Listed> = walk_listed(fs, &dir.join(&part_dir))
        .into_iter()
        .map(|(path, stat)| Listed { name: rel_path(dir, &path), path, stat })
        .filter(|file| file.name.starts_with(part_dir.as_str()) && file.name.ends_with(".json"))
        .collect();
    let resolution = stamps::resolution(listed.iter().map(|file| &file.stat));
    let mut index = PartsIndex::default();
    for file in &listed {
        let old = known.files.get(&file.name);
        if let Some(entry) = old.filter(|entry| file.through(fs).is_some_and(|stat| entry.stamp.holds(&stat, resolution))) {
            index.files.insert(file.name.clone(), entry.clone());
            continue;
        }
        let Ok(content) = fs.read(&file.path) else { continue };
        refresh.read += 1;
        let stamp = file.stamp(fs, stamps::hash(&content), Some(taken));
        match old.filter(|entry| entry.stamp.hash == stamp.hash) {
            Some(entry) => {
                index.files.insert(file.name.clone(), Entry { stamp, ..entry.clone() });
            }
            None => {
                if let Some(part) = library::read_part(&content) {
                    index.files.insert(file.name.clone(), Entry::of(&part, stamp));
                }
            }
        }
    }
    if refresh.rebuilt || index != known {
        refresh.written = fs.write_atomic(&path, &index.encode()).is_ok();
    }
    Some((index, refresh))
}

#[cfg(test)]
mod tests;
