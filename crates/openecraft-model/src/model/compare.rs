//! Data of `crate::compare` that the project file holds (see `docs/architecture.md`).


use super::Project;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// A named state of the whole project.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Baseline {
    pub name: String,
    pub date: String,
    pub author: String,
    pub description: String,
    /// Left out when it is the default project: the record of a baseline in a project folder names
    /// its snapshot instead.
    #[serde(skip_serializing_if = "Stored::is_default")]
    pub project: Stored,
    /// The name of the revision whose release stored it (plan 3.19 PR 2); empty for one made by
    /// hand. In a project folder the records of the released revision and of the baseline name
    /// the same snapshot, of the project.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub revision: String,
    /// The snapshot of a project folder that holds the project (`revisions/<snapshot>.json`, plan
    /// 3.19): its record on disk has no project then. Empty until a save of a folder takes it.
    /// Last, where a save of a folder writes it (the merge driver compares in this order).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub snapshot: String,
}

/// Stored project. Shared, so that undo snapshots stay cheap.
#[derive(Clone, Debug, Default)]
pub struct Stored(pub Arc<Project>);

/// A baseline has structure rows of its own: its pages keep their texts in the store form
/// ([`super::structure_refs::nested`]).
impl Serialize for Stored {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        super::structure_refs::nested(|| self.0.serialize(s))
    }
}

impl<'de> Deserialize<'de> for Stored {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Stored, D::Error> {
        super::structure_refs::nested(|| Arc::<Project>::deserialize(d)).map(Stored)
    }
}

impl Stored {
    /// Whether it is the project a record without one reads as.
    pub fn is_default(&self) -> bool {
        *self.0 == Project::default()
    }
}

impl PartialEq for Stored {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}
