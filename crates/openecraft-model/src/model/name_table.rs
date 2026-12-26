//! The names of the devices in memory (roadmap 2.2b PR 2, plan 2.2 decision 9): a table of
//! [`ObjectName`] rows by hidden id, with the tag index derived from the rows.
//!
//! The rows are the one place that says which id a device has. The tag text of a device is the
//! text of its row, and the index `tag -> id` is made from the rows, so that the calls of the
//! project by tag ([`NameTable::get`], `iter` in the order of the tags) cost what they did
//! when this was a map by tag. The references of the project still hold text (plan 2.2b
//! PR 3 and 4), so a row holds the whole tag as written (`verbatim`); the split into
//! the levels of the structure and the own name is made when the project is written
//! ([`crate::Project::names`]).
//!
//! One name has one id: giving a tag another id replaces the first. Two tags may hold one id
//! for the time between two ops of the engine (a swap sets the ids one by one): the row of the
//! id is then the one set last, and the end of the swap is the state again where every tag has
//! its own row. Two rows with equal names that a file or a merge brings are joined to
//! the lower id by [`crate::Project::resolve_names`], to theirs by `collab::merge`
//! (decision 10).
//!
//! A clone shares the rows and the tags; the first change after it copies both lists, not the rows (roadmap 2.4, PR E5).

use crate::model::names::{Kind, ObjectName};
use serde::de::{Deserialize, Deserializer};
use serde::ser::{Serialize, Serializer};
use std::borrow::Borrow;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// The names of the devices by id, with their tags in order.
#[derive(Clone, Debug, Default)]
pub struct NameTable {
    rows: Arc<HashMap<u64, Arc<ObjectName>>>,
    tags: Arc<BTreeMap<String, u64>>,
}

impl PartialEq for NameTable {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.tags, &other.tags) || self.tags == other.tags
    }
}

impl Eq for NameTable {}

impl NameTable {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.tags.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tags.is_empty()
    }

    /// The id of the device with `tag`.
    pub fn get<Q: ?Sized + Ord>(&self, tag: &Q) -> Option<&u64>
    where
        String: Borrow<Q>,
    {
        self.tags.get(tag)
    }

    pub fn get_key_value<Q: ?Sized + Ord>(&self, tag: &Q) -> Option<(&String, &u64)>
    where
        String: Borrow<Q>,
    {
        self.tags.get_key_value(tag)
    }

    pub fn contains_key<Q: ?Sized + Ord>(&self, tag: &Q) -> bool
    where
        String: Borrow<Q>,
    {
        self.tags.contains_key(tag)
    }

    /// The row of the device `id`.
    pub fn row(&self, id: u64) -> Option<&ObjectName> {
        self.rows.get(&id).map(|r| &**r)
    }

    /// The tag of the device `id`: the text of its row.
    pub fn tag_of(&self, id: u64) -> Option<&str> {
        self.rows.get(&id).map(|r| r.verbatim.as_str())
    }

    /// Gives the device `tag` the id `id`: the id the tag had is gone. Returns the id the tag had.
    pub fn insert(&mut self, tag: String, id: u64) -> Option<u64> {
        let old = Arc::make_mut(&mut self.tags).insert(tag.clone(), id);
        if let Some(old) = old.filter(|o| *o != id) {
            self.drop_row(old, &tag);
        }
        Arc::make_mut(&mut self.rows).insert(id, Arc::new(ObjectName { id, kind: Kind::Device, verbatim: tag, ..Default::default() }));
        old
    }

    /// Takes the row of `id` out when it is the row of `tag`.
    fn drop_row(&mut self, id: u64, tag: &str) {
        if self.rows.get(&id).is_some_and(|r| r.verbatim == tag) {
            Arc::make_mut(&mut self.rows).remove(&id);
        }
    }

    pub fn remove<Q: ?Sized + Ord>(&mut self, tag: &Q) -> Option<u64>
    where
        String: Borrow<Q>,
    {
        if !self.tags.contains_key(tag) {
            return None;
        }
        let (tag, id) = Arc::make_mut(&mut self.tags).remove_entry(tag)?;
        self.drop_row(id, &tag);
        Some(id)
    }

    /// Moves the name of the device `id` from `from` to `to` ([`crate::ops::rename_device`]).
    pub fn rename(&mut self, from: &str, to: &str) -> Option<u64> {
        let id = self.remove(from)?;
        self.insert(to.to_string(), id);
        Some(id)
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&String, &u64) -> bool) {
        let gone: Vec<String> = self.tags.iter().filter(|(tag, id)| !keep(tag, id)).map(|(tag, _)| tag.clone()).collect();
        for tag in gone {
            self.remove(&tag);
        }
    }

    pub fn keys(&self) -> std::collections::btree_map::Keys<'_, String, u64> {
        self.tags.keys()
    }

    pub fn values(&self) -> std::collections::btree_map::Values<'_, String, u64> {
        self.tags.values()
    }

    /// The tags with their ids, in the order of the tags.
    pub fn iter(&self) -> std::collections::btree_map::Iter<'_, String, u64> {
        self.tags.iter()
    }

    /// The rows by id, in the order of the ids.
    pub fn rows(&self) -> Vec<&ObjectName> {
        let mut rows: Vec<&ObjectName> = self.rows.values().map(|r| &**r).collect();
        rows.sort_by_key(|r| r.id);
        rows
    }

    pub fn entry(&mut self, tag: String) -> Entry<'_> {
        Entry { table: self, tag }
    }

    /// For `skip_serializing_if` of `Project::names`: the store form writes the rows
    /// instead.
    pub fn skip(&self) -> bool {
        self.is_empty() || crate::model::structure_refs::Rows::stored_names().is_some()
    }
}

/// A place of the table by tag.
pub struct Entry<'a> {
    table: &'a mut NameTable,
    tag: String,
}

impl<'a> Entry<'a> {
    /// The id of the tag, which gets `id` when it has none.
    pub fn or_insert(self, id: u64) -> &'a u64 {
        if !self.table.tags.contains_key(&self.tag) {
            self.table.insert(self.tag.clone(), id);
        }
        &self.table.tags[&self.tag]
    }
}

impl<'a> IntoIterator for &'a NameTable {
    type Item = (&'a String, &'a u64);
    type IntoIter = std::collections::btree_map::Iter<'a, String, u64>;
    fn into_iter(self) -> Self::IntoIter {
        self.tags.iter()
    }
}

impl<Q: ?Sized + Ord> std::ops::Index<&Q> for NameTable
where
    String: Borrow<Q>,
{
    type Output = u64;
    fn index(&self, tag: &Q) -> &u64 {
        &self.tags[tag]
    }
}

impl FromIterator<(String, u64)> for NameTable {
    fn from_iter<I: IntoIterator<Item = (String, u64)>>(iter: I) -> Self {
        let mut table = NameTable::new();
        for (tag, id) in iter {
            table.insert(tag, id);
        }
        table
    }
}

impl Serialize for NameTable {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.tags.serialize(s)
    }
}

impl<'de> Deserialize<'de> for NameTable {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        BTreeMap::<String, u64>::deserialize(d).map(|m| m.into_iter().collect())
    }
}

#[cfg(test)]
mod tests;
