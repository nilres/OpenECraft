//! The open-time indexes of the open cache (plan 3.27, section 4): what an open derives from
//! the files beyond the model, kept as named and versioned parts of the cache beside the
//! sections (`store::cache`), so that an open from the cache takes them instead of deriving
//! them again.
//!
//! - An index is a pure function of the files (and of the build, which the header of the
//!   cache checks). Each has a name and a version of its own: a part of another version, or
//!   of an index this build does not know, is not taken, and the index is rebuilt.
//! - [`Feeds`] says which files an index is derived from: an open that reads changed files
//!   alone (`layout::ProjectFolder::patched`) rebuilds the indexes they feed and keeps the
//!   others; the cache it writes holds only the indexes that still hold.
//! - The open measured in phases (`crate::phases`, `OPENECRAFT_CACHE_LOG`) chose the first:
//!   normalising (`Project::normalize`) is the largest phase of an open from the cache that
//!   is a pure function of the files, about a fifth of it at 1,000 pages ([`NORMALISED`]).
//!   The symbol table it builds costs nothing measurable and is built only when used, so it
//!   has no index; the indexes of 3.14 (navigation) and 3.15 (history) join [`INDEXES`] as
//!   they are built.

use crate::model::Project;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The start of the name of an index's part in the cache: `index/<name>/<version>`.
pub const PREFIX: &str = "index/";

/// The files of a project folder an index is derived from: a change of one rebuilds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feeds {
    /// The engineering files of the pages (`pages/<id>.json`, their graphics files) and the
    /// index of the folder, which holds the order of the pages and which of them it lists
    /// (`storage::page_order`).
    Pages,
    /// The files but the pages: the index, `data/`, the library, the embedded files.
    Rest,
    /// Every file.
    All,
}

/// The index of a project folder (`store::layout`): the fields of the project and the order
/// of its pages.
const FOLDER_INDEX: &str = "project.json";

impl Feeds {
    /// Whether the file `rel` (a path in the folder) feeds an index of these files.
    pub fn fed_by(self, rel: &str) -> bool {
        let page = rel.starts_with("pages/");
        match self {
            Feeds::Pages => page || rel == FOLDER_INDEX,
            Feeds::Rest => !page,
            Feeds::All => true,
        }
    }
}

/// An open-time index.
pub struct Index {
    pub name: &'static str,
    pub version: u32,
    pub feeds: Feeds,
    /// The index of a project whose sections the cache holds; none when the project gives
    /// none (the open then derives it again).
    build: fn(&Project) -> Option<Vec<u8>>,
}

impl Index {
    /// The name of its part in the cache.
    pub fn part(&self) -> String {
        format!("{PREFIX}{}/{}", self.name, self.version)
    }

    /// The index of `prj`, the project whose sections the cache holds.
    pub fn build(&self, prj: &Project) -> Option<Vec<u8>> {
        crate::phases::time(self.name, || (self.build)(prj))
    }
}

/// What normalising a project read from its files derives ([`Normalised`]).
pub const NORMALISED: Index = Index { name: "normalised", version: 1, feeds: Feeds::All, build: Normalised::build };

/// The indexes this build keeps in the open cache.
pub const INDEXES: &[Index] = &[NORMALISED];

/// The indexes of `prj`, the project whose sections the cache holds, as parts of the cache.
pub fn build(prj: &Project) -> Vec<(String, Vec<u8>)> {
    crate::phases::time("indexes", || INDEXES.iter().filter_map(|index| Some((index.part(), index.build(prj)?))).collect())
}

/// The part of `index` among the `parts` of a cache, at its version.
pub fn find<'a>(parts: &[(&str, &'a [u8])], index: &Index) -> Option<&'a [u8]> {
    let name = index.part();
    parts.iter().find(|(part, _)| *part == name).map(|(_, bytes)| *bytes)
}

/// The `parts` of a cache that still hold after the files `changed` changed: those of the
/// indexes this build knows, at their version, that none of the files feeds.
pub fn kept<'a, 'b>(parts: impl IntoIterator<Item = (&'a str, &'b [u8])>, changed: &BTreeSet<String>) -> Vec<(&'a str, &'b [u8])> {
    let holds = |part: &str| INDEXES.iter().any(|index| index.part() == part && !changed.iter().any(|rel| index.feeds.fed_by(rel)));
    parts.into_iter().filter(|(part, _)| holds(part)).collect()
}

/// What normalising (`Project::normalize`) derives from the files of a project, for an open
/// from sections of a normalised project: the counter of ids and the file format, and what
/// tells the sections are the ones it was made with. Built only when normalising the project
/// as its sections give it changes nothing but the counter (one changed since its open, or
/// saved without its ids in sync, has none: its open normalises), and only when taking it into
/// the project as its sections give it, whose references to devices and cables are not
/// written, binds them as normalising does (the references take no part in `==`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Normalised {
    pub next_id: u64,
    pub format: u32,
    pub pages: usize,
    pub device_ids: usize,
}

impl Normalised {
    /// That of `prj`, normalised.
    pub fn of(prj: &Project) -> Normalised {
        Normalised { next_id: prj.next_id, format: prj.format, pages: prj.pages.len(), device_ids: prj.names.len() }
    }

    /// The index of `prj` as its sections give it (`sections::encode`): the counter of a
    /// working copy's client is not in them, the project is read for client 0.
    fn build(prj: &Project) -> Option<Vec<u8>> {
        let mut read = prj.clone();
        if read.client != 0 {
            read.client = 0;
            read.next_id = Project::default().next_id;
        }
        let mut normalised = read.clone();
        normalised.normalize();
        read.next_id = normalised.next_id;
        if normalised != read {
            return None;
        }
        let bytes = serde_json::to_vec(&Normalised::of(&normalised)).ok()?;
        read.unbind_devices();
        (Normalised::take(&bytes, &mut read) && read == normalised && read.bound_ids() == normalised.bound_ids()).then_some(bytes)
    }

    /// Takes the index `bytes` into `prj`, decoded and resolved from the sections it was built
    /// with, and binds its devices and cables ([`Project::bind_devices`]: what normalising
    /// derives that the sections do not hold); whether it fits: otherwise `prj` is to be
    /// normalised.
    pub fn take(bytes: &[u8], prj: &mut Project) -> bool {
        crate::phases::time("normalised", || {
            let Ok(index) = serde_json::from_slice::<Normalised>(bytes) else { return false };
            prj.next_id = prj.next_id.max(index.next_id);
            if Normalised::of(prj) != index {
                return false;
            }
            prj.bind_devices();
            true
        })
    }
}

#[cfg(test)]
mod tests;
