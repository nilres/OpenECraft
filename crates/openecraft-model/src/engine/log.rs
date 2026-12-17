//! The log of applied transactions (undo and redo are entries too).

use serde::{Deserialize, Serialize};

use super::txn::Txn;

/// Why an entry is in the log: a transaction applied as it came, or an undo or redo of one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Do,
    Undo,
    Redo,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub seq: u64,
    #[serde(default)]
    pub kind: Kind,
    pub txn: Txn,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Log {
    entries: Vec<Entry>,
    /// Most entries kept; the oldest are dropped on push. Not saved: zero means no limit.
    #[serde(skip)]
    pub(super) limit: usize,
}

impl Log {
    pub(super) fn push(&mut self, kind: Kind, txn: Txn) -> u64 {
        let seq = self.entries.last().map_or(0, |e| e.seq) + 1;
        self.entries.push(Entry { seq, kind, txn });
        if self.limit > 0 {
            self.trim(self.limit);
        }
        seq
    }

    /// Forgets all entries.
    pub(super) fn clear(&mut self) {
        self.entries.clear();
    }

    /// Drops the oldest entries beyond `max`; the others keep their numbers.
    pub(super) fn trim(&mut self, max: usize) {
        let extra = self.entries.len().saturating_sub(max);
        self.entries.drain(..extra);
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests;
