//! Data of `crate::translation` that the project file holds (see `docs/architecture.md`).


use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Languages {
    /// Language the project texts are written in (ISO 639-1 code).
    pub source: String,
    /// Further languages of the documentation.
    pub targets: Vec<String>,
    /// Source line → language code → translation; `%0` to `%99` in a line stand for its numbers
    /// (`crate::translation::placeholders`).
    pub dictionary: BTreeMap<String, BTreeMap<String, String>>,
    /// Source line → languages whose translation a machine made and no person has set since (roadmap 4.13).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub machine: BTreeMap<String, BTreeSet<String>>,
}
