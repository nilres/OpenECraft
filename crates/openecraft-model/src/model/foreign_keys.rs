//! The IDs other systems gave the objects of the project (roadmap 3.22,
//! `docs/architecture/storage.md`, "Interchange"): by system, the foreign ID of each
//! object. A system is a name such as `eplan`, a PLC exchange format or a customer's ERP;
//! a foreign ID is unique in its system, and an object has at most one per system.
//!
//! A key stays when its object is deleted, so that a second import from the system says
//! the object was deleted here instead of creating it again; the check of keys without an
//! object lists them. A copy of an object gets a new id, so it carries no key.
//!
//! The keys of a system are shared between copies of the project until one of them changes
//! them, and beside the map by foreign ID they have an index by object, built the first time
//! an object is looked up, so that an import or an export of many objects finds each key
//! without a search through the system (3.22 follow-ups PR 4).

use openecraft_parts::Shared;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::OnceLock;

/// Foreign keys by system, then by foreign ID.
#[derive(Clone, Default, PartialEq)]
pub struct ForeignKeys(BTreeMap<String, Shared<Keys>>);

impl Eq for ForeignKeys {}

/// The keys of one system: the object of each foreign ID and, once asked for, the foreign
/// IDs of each object. An object has one key per system when written by `TypedOp::ForeignKey`;
/// a hand-edited or merged file may give it more, which the index keeps all of.
#[derive(Clone, Default)]
struct Keys {
    by_foreign: BTreeMap<String, u64>,
    by_object: OnceLock<BTreeSet<(u64, String)>>,
}

impl PartialEq for Keys {
    fn eq(&self, other: &Self) -> bool {
        self.by_foreign == other.by_foreign
    }
}

impl Eq for Keys {}

impl Keys {
    fn by_object(&self) -> &BTreeSet<(u64, String)> {
        self.by_object.get_or_init(|| self.by_foreign.iter().map(|(f, o)| (*o, f.clone())).collect())
    }

    /// The foreign ID of `object`; the first in order if it has more than one.
    fn foreign(&self, object: u64) -> Option<&str> {
        self.by_object().range((object, String::new())..).next().filter(|(o, _)| *o == object).map(|(_, f)| f.as_str())
    }

    fn put(&mut self, foreign: &str, object: Option<u64>) {
        let was = match object {
            Some(id) => self.by_foreign.insert(foreign.to_string(), id),
            None => self.by_foreign.remove(foreign),
        };
        if let Some(index) = self.by_object.get_mut() {
            if let Some(was) = was {
                index.remove(&(was, foreign.to_string()));
            }
            if let Some(id) = object {
                index.insert((id, foreign.to_string()));
            }
        }
    }
}

/// One foreign key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ForeignKey<'a> {
    pub system: &'a str,
    pub foreign: &'a str,
    pub object: u64,
}

impl ForeignKeys {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The object with the foreign ID `foreign` of `system`.
    pub fn object(&self, system: &str, foreign: &str) -> Option<u64> {
        self.0.get(system)?.by_foreign.get(foreign).copied()
    }

    /// The foreign ID of `object` in `system` (the first in order should it have more).
    pub fn foreign(&self, system: &str, object: u64) -> Option<&str> {
        self.0.get(system)?.foreign(object)
    }

    /// The systems that have keys, in order.
    pub fn systems(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    /// Every key, by system and foreign ID.
    pub fn iter(&self) -> impl Iterator<Item = ForeignKey<'_>> {
        self.0.iter().flat_map(|(system, keys)| keys.by_foreign.iter().map(move |(foreign, object)| ForeignKey { system, foreign, object: *object }))
    }

    /// The keys of `system`.
    pub fn of_system<'a>(&'a self, system: &'a str) -> impl Iterator<Item = ForeignKey<'a>> {
        self.0.get_key_value(system).into_iter().flat_map(|(system, keys)| keys.by_foreign.iter().map(move |(foreign, object)| ForeignKey { system, foreign, object: *object }))
    }

    /// Sets the key `foreign` of `system` to `object`, or takes it away (`None`). An empty
    /// system is removed, so that equal keys are equal tables. A change of a session goes
    /// through `TypedOp::ForeignKey`, which keeps one key per object and system.
    pub fn put(&mut self, system: &str, foreign: &str, object: Option<u64>) {
        match object {
            Some(_) => self.0.entry(system.to_string()).or_default().make_mut().put(foreign, object),
            None => {
                if let Some(keys) = self.0.get_mut(system) {
                    if !keys.by_foreign.contains_key(foreign) {
                        return;
                    }
                    keys.make_mut().put(foreign, None);
                    if keys.by_foreign.is_empty() {
                        self.0.remove(system);
                    }
                }
            }
        }
    }

    /// Calls `f` for every key that differs between `self` and `other` (`None`: no key),
    /// by system and foreign ID.
    pub(crate) fn changed(&self, other: &ForeignKeys, mut f: impl FnMut(&str, &str, Option<u64>, Option<u64>)) {
        let empty = BTreeMap::new();
        let systems: BTreeSet<&String> = self.0.keys().chain(other.0.keys()).collect();
        for system in systems {
            let (a, b) = (self.0.get(system), other.0.get(system));
            if a == b {
                continue;
            }
            let (a, b) = (a.map_or(&empty, |k| &k.by_foreign), b.map_or(&empty, |k| &k.by_foreign));
            for (foreign, id) in a {
                match b.get(foreign) {
                    Some(x) if x == id => {}
                    x => f(system, foreign, Some(*id), x.copied()),
                }
            }
            for (foreign, id) in b.iter().filter(|(k, _)| !a.contains_key(*k)) {
                f(system, foreign, None, Some(*id));
            }
        }
    }
}

impl fmt::Debug for ForeignKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.0.iter().map(|(system, keys)| (system, &keys.by_foreign))).finish()
    }
}

impl Serialize for ForeignKeys {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_map(self.0.iter().map(|(system, keys)| (system, &keys.by_foreign)))
    }
}

impl<'de> Deserialize<'de> for ForeignKeys {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let systems = BTreeMap::<String, BTreeMap<String, u64>>::deserialize(d)?;
        Ok(ForeignKeys(systems.into_iter().filter(|(_, keys)| !keys.is_empty()).map(|(system, by_foreign)| (system, Shared::new(Keys { by_foreign, by_object: OnceLock::new() }))).collect()))
    }
}

#[cfg(test)]
mod tests;
