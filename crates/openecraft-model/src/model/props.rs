//! Data of `crate::props` that the project file holds (see `docs/architecture.md`).

use super::*;
use serde::{Deserialize, Serialize};

impl super::properties::Library {
    /// The schemes that nothing uses: no symbol was taken from them (`used`, see
    /// [`Project::scheme_usage`]) and they are no default of a symbol variant or
    /// function definition, which name it by its ID (`id_of` its name) or its name.
    pub fn unused_schemes(&self, used: &std::collections::BTreeMap<String, usize>, id_of: &dyn Fn(&str) -> String) -> Vec<&Scheme> {
        let defaults = |s: &Scheme| {
            let id = id_of(&s.name);
            let named = |r: &str| !r.is_empty() && (r == id || r == s.name);
            self.symbol_schemes.values().any(|r| named(r)) || self.functions.iter().any(|d| named(&d.scheme))
        };
        self.schemes.iter().filter(|s| !used.contains_key(&s.name) && !defaults(s)).collect()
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
    /// Form and options of that contact image; None leaves the symbols theirs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact_image_style: Option<super::ContactImageStyle>,
    #[serde(skip)]
    pub builtin: bool,
}
