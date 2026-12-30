//! Groups of the items of a page (roadmap F02.8): what is moved, copied and deleted together. Groups nest.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Items of a page and groups of them that belong together. An item that is gone from the page may still be named.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Group {
    pub items: BTreeSet<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<Group>,
}

impl Group {
    pub fn contains(&self, id: u64) -> bool {
        self.items.contains(&id) || self.groups.iter().any(|g| g.contains(id))
    }

    /// The items of the group and of the groups in it.
    pub fn all(&self) -> BTreeSet<u64> {
        self.groups.iter().flat_map(Group::all).chain(self.items.iter().copied()).collect()
    }

    /// The group with the new ids of its items, without those that have none. What is left of a group of one member is
    /// that member: a group in it, or nothing.
    fn remapped(&self, new: &impl Fn(u64) -> Option<u64>) -> Option<Group> {
        let items: BTreeSet<u64> = self.items.iter().filter_map(|id| new(*id)).collect();
        let mut groups = Vec::new();
        let mut single = items;
        for g in &self.groups {
            match g.remapped(new) {
                Some(g) => groups.push(g),
                None => single.extend(g.all().into_iter().filter_map(new)),
            }
        }
        match (single.len(), groups.len()) {
            (0, 1) => groups.pop(),
            (0, 0) | (1, 0) => None,
            _ => Some(Group { items: single, groups }),
        }
    }
}

/// `groups` with the new ids of their items; an item without one leaves its group, and a group of less than two members
/// is none any more.
pub fn remapped(groups: &[Group], new: impl Fn(u64) -> Option<u64>) -> Vec<Group> {
    groups.iter().filter_map(|g| g.remapped(&new)).collect()
}

/// The groups of which `items` holds every item, also those in a group it holds only a part of.
pub fn within(groups: &[Group], items: &BTreeSet<u64>) -> Vec<Group> {
    groups.iter().flat_map(|g| if g.all().is_subset(items) { vec![g.clone()] } else { within(&g.groups, items) }).collect()
}

#[cfg(test)]
mod tests;
