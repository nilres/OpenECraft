//! Records of plugins (roadmap 2.47): data of a kind a plugin declares, kept in the project like its own. The
//! definition of a kind travels with the project, so that the records are undone, merged and compared where the
//! plugin is missing.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// A kind of records, kept under its key `<plugin>.<name>` ([`super::Project::record_kinds`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecordKind {
    pub title: String,
    /// Raised by the plugin with every change of the fields.
    #[serde(skip_serializing_if = "is_zero")]
    pub version: u32,
    pub fields: BTreeMap<String, RecordField>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecordField {
    pub title: String,
    #[serde(rename = "type")]
    pub kind: FieldKind,
    #[serde(skip_serializing_if = "MergeRule::is_default")]
    pub merge: MergeRule,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    #[default]
    Text,
    Number,
    Flag,
    /// A list of texts.
    List,
    /// An object of the project by its hidden ID (0: none).
    Object,
}

/// What a merge takes where both sides changed a field differently.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MergeRule {
    /// Neither: the conflict is reported.
    #[default]
    Conflict,
    /// The value here.
    Ours,
    Max,
    Min,
    /// A list with what either side has, without what one of them took away.
    Union,
}

impl MergeRule {
    pub fn is_default(&self) -> bool {
        *self == MergeRule::Conflict
    }

    /// The value of a field both sides changed from `base`; none: a conflict.
    pub fn merge(self, base: Option<&Value>, ours: Option<&Value>, theirs: Option<&Value>) -> Option<Value> {
        let (ours, theirs) = (ours?, theirs?);
        match self {
            MergeRule::Conflict => None,
            MergeRule::Ours => Some(ours.clone()),
            MergeRule::Max | MergeRule::Min => {
                let (a, b) = (ours.as_f64()?, theirs.as_f64()?);
                Some(if (a >= b) == (self == MergeRule::Max) { ours } else { theirs }.clone())
            }
            MergeRule::Union => {
                let (a, b) = (ours.as_array()?, theirs.as_array()?);
                let old = base.and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
                let mut out: Vec<Value> = a.iter().filter(|v| b.contains(v) || !old.contains(v)).cloned().collect();
                out.extend(b.iter().filter(|v| !a.contains(v) && !old.contains(v)).cloned());
                Some(Value::Array(out))
            }
        }
    }
}

/// A record, kept under its hidden ID ([`super::Project::records`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    /// The key of its kind.
    pub kind: String,
    pub fields: BTreeMap<String, Value>,
    /// The rules of its fields other than [`MergeRule::Conflict`], from the definition when it was written: git merges
    /// one file at a time, without the file of the definitions.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub merge: BTreeMap<String, MergeRule>,
}

impl Record {
    /// The names of the fields whose values differ.
    pub fn changed<'a>(&'a self, other: &'a Record) -> Vec<&'a str> {
        let mut names: Vec<&str> = self.fields.keys().chain(other.fields.keys()).map(String::as_str).filter(|n| self.fields.get(*n) != other.fields.get(*n)).collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    pub fn put(&mut self, field: &str, value: Option<&Value>) {
        match value {
            Some(v) => _ = self.fields.insert(field.to_string(), v.clone()),
            None => _ = self.fields.remove(field),
        }
    }
}

#[cfg(test)]
mod tests;
