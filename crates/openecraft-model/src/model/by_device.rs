//! The tables of the project that hold data by device (roadmap 2.2b PR 2, `docs/architecture.md`):
//! [`ByDevice<T>`] for `Project::{devices, strips, plugs, plc_cards}`.
//!
//! A row is kept under the hidden id of its device ([`crate::objectid`]), so a rename moves
//! the tag and nothing else ([`ByDevice::rename`]). The references of the project still hold
//! the tag as text, so the table answers calls by tag, as a `BTreeMap<String, T>` did, and
//! walks its rows in the order of the tags: reports and exports keep their order. The tag
//! index is the text of the name of each id; the exchange form writes the map by tag, the store
//! form by the id of the device (`~17`, roadmap 2.2b PR 5d), so a rename changes no row of a file.
//!
//! A row put in by its tag alone (the callers know no id) gets a pending id of its own until
//! [`crate::Project::sync_device_ids`] gives it the id the project has for the tag
//! ([`ByDevice::set_id`]). Ids take no part in `==`: two tables are equal when they hold the
//! same values under the same tags; that the ids are the project's is the check of
//! [`ByDevice::ids_agree`] (`verify`).
//!
//! The rows are shared and copied on write (roadmap 2.4, PR E5), as the pages are ([`super::PageList`]): a
//! clone of a table (a snapshot, a query input, the committed project of the history) costs a few
//! reference counts. The first edit after it copies the list of the rows, but only the row it changes;
//! the tags are copied when one is added, removed or renamed.

use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};
use serde::ser::{Serialize, SerializeMap, Serializer};
use std::borrow::Borrow;
use std::collections::{BTreeMap, HashMap};
use std::marker::PhantomData;
use std::ops::Index;
use std::sync::Arc;

/// The first pending id: above every client number a project hands out.
const PENDING: u64 = 1 << 63;

/// Whether `id` is one a table made for a row without an id.
pub fn is_pending(id: u64) -> bool {
    id & PENDING != 0
}

/// Rows by the id of their device, with the calls and the order of the tags.
#[derive(Debug)]
pub struct ByDevice<T> {
    rows: Arc<HashMap<u64, Arc<T>>>,
    tags: Arc<BTreeMap<String, u64>>,
    pending: u64,
}

impl<T> Clone for ByDevice<T> {
    fn clone(&self) -> Self {
        ByDevice { rows: Arc::clone(&self.rows), tags: Arc::clone(&self.tags), pending: self.pending }
    }
}

impl<T> Default for ByDevice<T> {
    fn default() -> Self {
        ByDevice { rows: Arc::default(), tags: Arc::default(), pending: 0 }
    }
}

/// Shared rows are equal without being read.
impl<T: PartialEq> PartialEq for ByDevice<T> {
    fn eq(&self, other: &Self) -> bool {
        let same_tags = Arc::ptr_eq(&self.tags, &other.tags);
        same_tags && Arc::ptr_eq(&self.rows, &other.rows)
            || self.tags.len() == other.tags.len() && self.iter().zip(other.iter()).all(|(a, b)| (same_tags || a.0 == b.0) && (std::ptr::eq(a.1, b.1) || a.1 == b.1))
    }
}

impl<T: Eq> Eq for ByDevice<T> {}

impl<T> ByDevice<T> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.tags.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tags.is_empty()
    }

    pub fn clear(&mut self) {
        self.rows = Arc::default();
        self.tags = Arc::default();
    }

    fn fresh(&mut self) -> u64 {
        self.pending += 1;
        PENDING | self.pending
    }

    pub fn get<Q: ?Sized + Ord>(&self, tag: &Q) -> Option<&T>
    where
        String: Borrow<Q>,
    {
        self.shared(tag).map(|row| &**row)
    }

    /// The row of `tag` as the table shares it: to hold it without a copy, or to tell by its address
    /// that it did not change.
    pub fn shared<Q: ?Sized + Ord>(&self, tag: &Q) -> Option<&Arc<T>>
    where
        String: Borrow<Q>,
    {
        self.tags.get(tag).and_then(|id| self.rows.get(id))
    }

    /// The row of `tag` to change: it is copied when another table shares it.
    pub fn get_mut<Q: ?Sized + Ord>(&mut self, tag: &Q) -> Option<&mut T>
    where
        String: Borrow<Q>,
        T: Clone,
    {
        let id = self.tags.get(tag)?;
        Arc::make_mut(&mut self.rows).get_mut(id).map(Arc::make_mut)
    }

    pub fn get_key_value<Q: ?Sized + Ord>(&self, tag: &Q) -> Option<(&String, &T)>
    where
        String: Borrow<Q>,
    {
        let (tag, id) = self.tags.get_key_value(tag)?;
        Some((tag, self.rows.get(id)?))
    }

    pub fn contains_key<Q: ?Sized + Ord>(&self, tag: &Q) -> bool
    where
        String: Borrow<Q>,
    {
        self.tags.contains_key(tag)
    }

    /// The id the row of `tag` is kept under.
    pub fn id_of<Q: ?Sized + Ord>(&self, tag: &Q) -> Option<u64>
    where
        String: Borrow<Q>,
    {
        self.tags.get(tag).copied()
    }

    /// The tag of the row kept under `id`.
    pub fn tag_of(&self, id: u64) -> Option<&String> {
        self.tags.iter().find(|(_, i)| **i == id).map(|(t, _)| t)
    }

    /// Puts a row under `tag`; the row of that tag, if there was one, is returned.
    pub fn insert(&mut self, tag: String, row: T) -> Option<T>
    where
        T: Clone,
    {
        self.put(tag, Arc::new(row)).map(Arc::unwrap_or_clone)
    }

    /// [`ByDevice::insert`] for a row another table shares, without a copy.
    pub fn put(&mut self, tag: String, row: Arc<T>) -> Option<Arc<T>> {
        if let Some(id) = self.tags.get(&tag) {
            return Arc::make_mut(&mut self.rows).insert(*id, row);
        }
        let id = self.fresh();
        Arc::make_mut(&mut self.tags).insert(tag, id);
        Arc::make_mut(&mut self.rows).insert(id, row);
        None
    }

    /// Puts every row of `other` under its tag, sharing it.
    pub fn put_all(&mut self, other: &Self) {
        for (tag, id) in other.tags.iter() {
            self.put(tag.clone(), Arc::clone(&other.rows[id]));
        }
    }

    /// A table of the rows of `tags`, those this one has, sharing them.
    pub fn only<'t, Q: ?Sized + Ord + 't>(&self, tags: impl IntoIterator<Item = &'t Q>) -> Self
    where
        String: Borrow<Q>,
    {
        let mut out = ByDevice::new();
        for tag in tags {
            if let Some((tag, id)) = self.tags.get_key_value(tag) {
                out.put(tag.clone(), Arc::clone(&self.rows[id]));
            }
        }
        out
    }

    /// Puts a row under `tag` and `id`. A row the tag had before goes, and so does the row of
    /// another tag that holds `id`: an id names one device.
    pub fn insert_with_id(&mut self, tag: String, id: u64, row: T) -> Option<T>
    where
        T: Clone,
    {
        let old = self.remove(&tag);
        if self.rows.contains_key(&id) {
            if let Some(other) = self.tag_of(id).cloned() {
                self.remove(&other);
            }
        }
        Arc::make_mut(&mut self.tags).insert(tag, id);
        Arc::make_mut(&mut self.rows).insert(id, Arc::new(row));
        old
    }

    pub fn remove<Q: ?Sized + Ord>(&mut self, tag: &Q) -> Option<T>
    where
        String: Borrow<Q>,
        T: Clone,
    {
        self.take(tag).map(|(_, row)| Arc::unwrap_or_clone(row))
    }

    /// Takes the row of `tag` out with its id; a table without it stays shared.
    fn take<Q: ?Sized + Ord>(&mut self, tag: &Q) -> Option<(u64, Arc<T>)>
    where
        String: Borrow<Q>,
    {
        let id = *self.tags.get(tag)?;
        Arc::make_mut(&mut self.tags).remove(tag);
        Some((id, Arc::make_mut(&mut self.rows).remove(&id)?))
    }

    /// Takes the row of `tag` out with its id.
    pub fn remove_with_id(&mut self, tag: &str) -> Option<(u64, T)>
    where
        T: Clone,
    {
        self.take(tag).map(|(id, row)| (id, Arc::unwrap_or_clone(row)))
    }

    /// Moves the row of the tag `from` to the tag `to`, keeping its id. Refused (`false`) when
    /// `from` has no row or `to` has one, unless both are the same.
    pub fn rename(&mut self, from: &str, to: &str) -> bool {
        if from == to {
            return self.tags.contains_key(from);
        }
        if self.tags.contains_key(to) || !self.tags.contains_key(from) {
            return false;
        }
        let tags = Arc::make_mut(&mut self.tags);
        if let Some(id) = tags.remove(from) {
            tags.insert(to.to_string(), id);
        }
        true
    }

    /// Moves the rows read under the key of the id of their device (`~17`, read as `?17`:
    /// [`super::device_ref::read_key`]) to the tag `tag_of` gives the id; a row of an id without
    /// one, or whose tag has a row already, keeps its `?17` (`verify` lists it).
    pub fn resolve_keys(&mut self, tag_of: impl Fn(u64) -> Option<String>) {
        let waiting: Vec<(String, u64)> = self.tags.keys().filter_map(|t| Some((t.clone(), t.strip_prefix('?')?.parse().ok()?))).collect();
        for (text, id) in waiting {
            if let Some(tag) = tag_of(id) {
                self.rename(&text, &tag);
            }
        }
    }

    /// Keeps every row under a pending id, in the order of the tags: the table as reading
    /// it gives it.
    pub fn forget_ids(&mut self) {
        let mut rows = HashMap::with_capacity(self.rows.len());
        self.pending = 0;
        for id in Arc::make_mut(&mut self.tags).values_mut() {
            self.pending += 1;
            let pending = PENDING | self.pending;
            if let Some(row) = self.rows.get(id) {
                rows.insert(pending, Arc::clone(row));
            }
            *id = pending;
        }
        self.rows = Arc::new(rows);
    }

    /// Keeps the row of `tag` under `id` (a pending id becomes the id of the device).
    pub fn set_id(&mut self, tag: &str, id: u64) {
        let Some(old) = self.tags.get(tag).copied() else { return };
        if old == id {
            return;
        }
        // The id is taken by the row of another tag: that row goes to a pending id.
        if self.rows.contains_key(&id) {
            if let Some(other) = self.tag_of(id).cloned() {
                let spare = self.fresh();
                self.move_row(id, spare);
                Arc::make_mut(&mut self.tags).insert(other, spare);
            }
        }
        self.move_row(old, id);
        Arc::make_mut(&mut self.tags).insert(tag.to_string(), id);
    }

    fn move_row(&mut self, from: u64, to: u64) {
        let rows = Arc::make_mut(&mut self.rows);
        if let Some(row) = rows.remove(&from) {
            rows.insert(to, row);
        }
    }

    /// Whether every row is kept under the id `id_of` gives its tag (`None`: no id yet).
    pub fn ids_agree(&self, id_of: impl Fn(&str) -> Option<u64>) -> bool {
        self.tags.iter().all(|(tag, id)| id_of(tag).is_none_or(|x| x == *id))
    }

    pub fn keys(&self) -> std::collections::btree_map::Keys<'_, String, u64> {
        self.tags.keys()
    }

    /// The rows in the order of their tags.
    pub fn iter(&self) -> Iter<'_, T> {
        Iter { tags: self.tags.iter(), rows: &self.rows }
    }

    pub fn values(&self) -> impl DoubleEndedIterator<Item = &T> + ExactSizeIterator {
        self.iter().map(|(_, row)| row)
    }

    /// The rows in the order of their tags, to change. A walk that changes few of them picks them with
    /// [`IterMut::filter`] right after this, or takes [`ByDevice::update`]: a shared row is copied when it is handed out.
    pub fn iter_mut(&mut self) -> IterMut<'_, T> {
        let mut rows: HashMap<u64, &mut Arc<T>> = Arc::make_mut(&mut self.rows).iter_mut().map(|(id, row)| (*id, row)).collect();
        let sorted: Vec<(&String, &mut Arc<T>)> = self.tags.iter().filter_map(|(tag, id)| rows.remove(id).map(|row| (tag, row))).collect();
        IterMut(sorted.into_iter())
    }

    pub fn values_mut(&mut self) -> ValuesMut<'_, T> {
        ValuesMut(self.iter_mut())
    }

    /// Runs `f` on every row, in the order of the tags, for a walk that changes few of them and knows which only
    /// by doing it: a shared row `f` leaves equal stays shared.
    pub fn update(&mut self, mut f: impl FnMut(&String, &mut T))
    where
        T: Clone + PartialEq,
    {
        for (tag, id) in self.tags.iter() {
            if let Some(own) = Arc::get_mut(&mut self.rows).and_then(|rows| rows.get_mut(id)).and_then(Arc::get_mut) {
                f(tag, own);
                continue;
            }
            let Some(row) = self.rows.get(id) else { continue };
            let mut copy = T::clone(row);
            f(tag, &mut copy);
            if copy != **row {
                Arc::make_mut(&mut self.rows).insert(*id, Arc::new(copy));
            }
        }
    }

    /// Keeps the rows `keep` says yes to, called in the order of the tags.
    pub fn retain(&mut self, mut keep: impl FnMut(&String, &T) -> bool) {
        let gone: Vec<String> = self.iter().filter(|(tag, row)| !keep(tag, row)).map(|(tag, _)| tag.clone()).collect();
        for tag in gone {
            self.take(&tag);
        }
    }

    pub fn entry(&mut self, tag: String) -> Entry<'_, T> {
        match self.tags.get(&tag) {
            Some(id) => Entry::Occupied(OccupiedEntry { id: *id, tag, table: self }),
            None => Entry::Vacant(VacantEntry { tag, table: self }),
        }
    }
}

/// The rows in the order of their tags.
pub struct Iter<'a, T> {
    tags: std::collections::btree_map::Iter<'a, String, u64>,
    rows: &'a HashMap<u64, Arc<T>>,
}

/// The rows to change, in the order of their tags.
pub struct IterMut<'a, T>(std::vec::IntoIter<(&'a String, &'a mut Arc<T>)>);

impl<'a, T: Clone> IterMut<'a, T> {
    /// `Iterator::filter` that copies the rows kept only.
    pub fn filter(self, mut keep: impl FnMut(&(&'a String, &T)) -> bool) -> impl DoubleEndedIterator<Item = (&'a String, &'a mut T)> {
        self.0.filter(move |(tag, row)| keep(&(*tag, &***row))).map(|(tag, row)| (tag, Arc::make_mut(row)))
    }
}

impl<'a, T: Clone> Iterator for IterMut<'a, T> {
    type Item = (&'a String, &'a mut T);

    fn next(&mut self) -> Option<Self::Item> {
        self.0.next().map(|(tag, row)| (tag, Arc::make_mut(row)))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl<T: Clone> ExactSizeIterator for IterMut<'_, T> {}

/// The rows to change without their tags.
pub struct ValuesMut<'a, T>(IterMut<'a, T>);

impl<'a, T: Clone> ValuesMut<'a, T> {
    /// `Iterator::filter` that copies the rows kept only.
    pub fn filter(self, mut keep: impl FnMut(&&T) -> bool) -> impl DoubleEndedIterator<Item = &'a mut T> {
        self.0.filter(move |(_, row)| keep(row)).map(|(_, row)| row)
    }
}

impl<'a, T: Clone> Iterator for ValuesMut<'a, T> {
    type Item = &'a mut T;

    fn next(&mut self) -> Option<&'a mut T> {
        self.0.next().map(|(_, row)| row)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl<T: Clone> ExactSizeIterator for ValuesMut<'_, T> {}

impl<'a, T> Iterator for Iter<'a, T> {
    type Item = (&'a String, &'a T);

    fn next(&mut self) -> Option<Self::Item> {
        let (tag, id) = self.tags.next()?;
        Some((tag, &self.rows[id]))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.tags.size_hint()
    }
}

impl<T> DoubleEndedIterator for Iter<'_, T> {
    fn next_back(&mut self) -> Option<Self::Item> {
        let (tag, id) = self.tags.next_back()?;
        Some((tag, &self.rows[id]))
    }
}

impl<T> ExactSizeIterator for Iter<'_, T> {}

impl<'a, T> IntoIterator for &'a ByDevice<T> {
    type Item = (&'a String, &'a T);
    type IntoIter = Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a, T: Clone> IntoIterator for &'a mut ByDevice<T> {
    type Item = (&'a String, &'a mut T);
    type IntoIter = IterMut<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

impl<T: Clone> IntoIterator for ByDevice<T> {
    type Item = (String, T);
    type IntoIter = std::vec::IntoIter<(String, T)>;

    fn into_iter(self) -> Self::IntoIter {
        let (mut rows, tags) = (Arc::unwrap_or_clone(self.rows), Arc::unwrap_or_clone(self.tags));
        let all: Vec<(String, T)> = tags.into_iter().filter_map(|(tag, id)| rows.remove(&id).map(|row| (tag, Arc::unwrap_or_clone(row)))).collect();
        all.into_iter()
    }
}

impl<T> FromIterator<(String, T)> for ByDevice<T> {
    fn from_iter<I: IntoIterator<Item = (String, T)>>(rows: I) -> Self {
        let mut table = ByDevice::new();
        table.extend(rows);
        table
    }
}

impl<T> Extend<(String, T)> for ByDevice<T> {
    fn extend<I: IntoIterator<Item = (String, T)>>(&mut self, rows: I) {
        for (tag, row) in rows {
            self.put(tag, Arc::new(row));
        }
    }
}

impl<T, Q: ?Sized + Ord> Index<&Q> for ByDevice<T>
where
    String: Borrow<Q>,
{
    type Output = T;

    fn index(&self, tag: &Q) -> &T {
        self.get(tag).expect("no row for this device tag")
    }
}

/// A place of a table, as `BTreeMap::entry` gives it.
pub enum Entry<'a, T> {
    Occupied(OccupiedEntry<'a, T>),
    Vacant(VacantEntry<'a, T>),
}

pub struct OccupiedEntry<'a, T> {
    id: u64,
    tag: String,
    table: &'a mut ByDevice<T>,
}

pub struct VacantEntry<'a, T> {
    tag: String,
    table: &'a mut ByDevice<T>,
}

impl<'a, T: Clone> OccupiedEntry<'a, T> {
    pub fn key(&self) -> &String {
        &self.tag
    }

    pub fn get(&self) -> &T {
        &self.table.rows[&self.id]
    }

    pub fn get_mut(&mut self) -> &mut T {
        Arc::make_mut(Arc::make_mut(&mut self.table.rows).get_mut(&self.id).expect("row of an occupied entry"))
    }

    pub fn into_mut(self) -> &'a mut T {
        Arc::make_mut(Arc::make_mut(&mut self.table.rows).get_mut(&self.id).expect("row of an occupied entry"))
    }

    pub fn insert(&mut self, row: T) -> T {
        std::mem::replace(self.get_mut(), row)
    }

    pub fn remove(self) -> T {
        self.table.remove(&self.tag).expect("row of an occupied entry")
    }
}

impl<'a, T: Clone> VacantEntry<'a, T> {
    pub fn key(&self) -> &String {
        &self.tag
    }

    pub fn insert(self, row: T) -> &'a mut T {
        let id = self.table.fresh();
        Arc::make_mut(&mut self.table.tags).insert(self.tag, id);
        Arc::make_mut(Arc::make_mut(&mut self.table.rows).entry(id).or_insert_with(|| Arc::new(row)))
    }
}

impl<'a, T: Clone> Entry<'a, T> {
    pub fn or_insert(self, row: T) -> &'a mut T {
        self.or_insert_with(|| row)
    }

    pub fn or_insert_with(self, make: impl FnOnce() -> T) -> &'a mut T {
        match self {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(e) => e.insert(make()),
        }
    }

    pub fn or_default(self) -> &'a mut T
    where
        T: Default,
    {
        self.or_insert_with(T::default)
    }

    pub fn and_modify(self, change: impl FnOnce(&mut T)) -> Self {
        match self {
            Entry::Occupied(mut e) => {
                change(e.get_mut());
                Entry::Occupied(e)
            }
            vacant => vacant,
        }
    }
}

/// The store form keys a row by the id of its device (`~17`, roadmap 2.2b PR 5d), in the order of
/// the keys, so that a rename changes no row; the exchange form by its tag.
impl<T: Serialize> Serialize for ByDevice<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut rows: Vec<(std::borrow::Cow<str>, &T)> = self.iter().map(|(tag, row)| (super::device_ref::device_key(tag, self.id_of(tag.as_str()).filter(|id| !is_pending(*id))), row)).collect();
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        let mut map = s.serialize_map(Some(rows.len()))?;
        for (key, row) in rows {
            map.serialize_entry(&key, row)?;
        }
        map.end()
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for ByDevice<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Rows<T>(PhantomData<T>);

        impl<'de, T: Deserialize<'de>> Visitor<'de> for Rows<T> {
            type Value = ByDevice<T>;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("rows by device tag")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut table = ByDevice::new();
                while let Some((tag, row)) = map.next_entry::<String, T>()? {
                    table.put(super::device_ref::read_key(tag), Arc::new(row));
                }
                Ok(table)
            }
        }

        d.deserialize_map(Rows(PhantomData))
    }
}

#[cfg(test)]
mod tests;
