//! Data of `crate::props` that the project file holds (see `docs/architecture.md`).

use super::*;
use serde::{Deserialize, Serialize};

impl Project {
    /// Number of symbols that were taken from each scheme.
    pub fn scheme_usage(&self) -> std::collections::BTreeMap<String, usize> {
        let mut out = std::collections::BTreeMap::new();
        for s in self.pages.iter().flat_map(|pg| pg.symbols.iter()).filter(|s| !s.scheme.is_empty()) {
            *out.entry(s.scheme.clone()).or_insert(0) += 1;
        }
        out
    }
}

impl super::properties::Library {
    /// The schemes that nothing uses: no symbol was taken from them (`used`, see
    /// [`Project::scheme_usage`]) and they are no default of a symbol variant or
    /// function definition.
    pub fn unused_schemes(&self, used: &std::collections::BTreeMap<String, usize>) -> Vec<&Scheme> {
        let defaults = |name: &str| self.symbol_schemes.values().any(|n| n == name) || self.functions.iter().any(|d| d.scheme == name);
        self.schemes.iter().filter(|s| !used.contains_key(&s.name) && !defaults(&s.name)).collect()
    }
}

/// A placement scheme: properties with their positions relative to [`reference`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Scheme {
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub entries: Vec<PlacedProp>,
    /// Entry of the connection point designations of the symbols using the scheme.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin_labels: Option<ArrangedText>,
    /// Entry of the contact image of the coils using the scheme.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact_image: Option<ArrangedText>,
    #[serde(skip)]
    pub builtin: bool,
}
