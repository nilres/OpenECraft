//! The IDs other systems gave the objects of the project (roadmap 3.22,
//! `docs/architecture/storage.md`, "Interchange"): by system, the foreign ID of each
//! object. A system is a name such as `eplan`, a PLC exchange format or a customer's ERP;
//! a foreign ID is unique in its system, and an object has at most one per system.
//!
//! A key stays when its object is deleted, so that a second import from the system says
//! the object was deleted here instead of creating it again; the check of keys without an
//! object lists them. A copy of an object gets a new id, so it carries no key.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Foreign keys by system, then by foreign ID.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ForeignKeys(BTreeMap<String, BTreeMap<String, u64>>);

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
        self.0.get(system)?.get(foreign).copied()
    }

    /// The foreign ID of `object` in `system`.
    pub fn foreign(&self, system: &str, object: u64) -> Option<&str> {
        self.0.get(system)?.iter().find(|(_, o)| **o == object).map(|(f, _)| f.as_str())
    }

    /// The systems that have keys, in order.
    pub fn systems(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    /// Every key, by system and foreign ID.
    pub fn iter(&self) -> impl Iterator<Item = ForeignKey<'_>> {
        self.0.iter().flat_map(|(system, keys)| keys.iter().map(move |(foreign, object)| ForeignKey { system, foreign, object: *object }))
    }

    /// The keys of `system`.
    pub fn of_system<'a>(&'a self, system: &'a str) -> impl Iterator<Item = ForeignKey<'a>> {
        self.0.get_key_value(system).into_iter().flat_map(|(system, keys)| keys.iter().map(move |(foreign, object)| ForeignKey { system, foreign, object: *object }))
    }

    /// Sets the key `foreign` of `system` to `object`, or takes it away (`None`). An empty
    /// system is removed, so that equal keys are equal tables. A change of a session goes
    /// through `TypedOp::ForeignKey`, which keeps one key per object and system.
    pub fn put(&mut self, system: &str, foreign: &str, object: Option<u64>) {
        match object {
            Some(id) => {
                self.0.entry(system.to_string()).or_default().insert(foreign.to_string(), id);
            }
            None => {
                if let Some(keys) = self.0.get_mut(system) {
                    keys.remove(foreign);
                    if keys.is_empty() {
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
        let systems: std::collections::BTreeSet<&String> = self.0.keys().chain(other.0.keys()).collect();
        for system in systems {
            let (a, b) = (self.0.get(system).unwrap_or(&empty), other.0.get(system).unwrap_or(&empty));
            if a == b {
                continue;
            }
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

#[cfg(test)]
mod tests;
