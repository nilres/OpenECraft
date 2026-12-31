//! The numbering schemes of the project (roadmap 3.7): a library kind whose items say which segments the item
//! numbers of a kind have, in place of the shipped scheme (`crate::item_schemes`). Here is only their data; which
//! scheme applies and which numbers fit it is `openecraft_core::item_numbers`.

use crate::item_number::ItemNumber;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

/// The library kind.
pub const KIND: &str = "numbering_scheme";

/// The key of the segment that counts the connection points of the item.
pub const POINTS: &str = "points";

/// The segments of the item numbers of a kind.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ItemScheme {
    /// The kind of library item it numbers, which is its key: `symbol`, `function_definition`.
    pub kind: String,
    /// Empty: those of the shipped scheme, for a scheme that only orders the tree.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub segments: Vec<Segment>,
    /// The entries of the tree the user moved: the number of an item, or the one a node stands for, and its
    /// key of `crate::sort_key` among the entries of its node.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub order: BTreeMap<String, String>,
}

/// A segment of an [`ItemScheme`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Segment {
    pub key: String,
    /// Shown for it; empty: that of the shipped segment of the key, else the key.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The step of new numbers.
    #[serde(skip_serializing_if = "is_one")]
    pub step: u32,
}

impl Default for Segment {
    fn default() -> Segment {
        Segment { key: String::new(), name: String::new(), step: 1 }
    }
}

fn is_one(step: &u32) -> bool {
    *step == 1
}

impl ItemScheme {
    /// Whether it can number anything: it has segments, each with a key of its own and a step.
    pub fn is_valid(&self) -> bool {
        let mut seen = HashSet::new();
        !self.segments.is_empty() && self.segments.iter().all(|s| !s.key.trim().is_empty() && s.step > 0 && seen.insert(s.key.trim()))
    }

    /// Whether it says anything about its kind: it can number it, or orders its tree by the shipped segments.
    pub fn applies(&self) -> bool {
        self.is_valid() || (self.segments.is_empty() && !self.order.is_empty())
    }

    /// Whether a number has the segments of the scheme.
    pub fn fits(&self, n: &ItemNumber) -> bool {
        n.len() == self.segments.len()
    }

    /// The connection points a number names; `None` without such a segment and for other text (`n`: any number).
    pub fn points(&self, n: &ItemNumber) -> Option<usize> {
        let at = self.segments.iter().position(|s| s.key == POINTS)?;
        n.segments().get(at)?.parse().ok()
    }
}

#[cfg(test)]
mod tests;
