//! The copies of project symbols a part carries ([`Part::symbols`]): the functions of a part name a symbol
//! the user drew by its key, and the copy lets a project without that symbol place it all the same. An entry is
//!
//! ```json
//! { "symbol": { "key": "user:valve", … }, "copied_from": { "key": "user:valve", "name": "Valve", "date": "2026-12-29" } }
//! ```
//!
//! `symbol` is the definition as the project stores it, `symbol.key` the key the functions name. An entry whose
//! `symbol` has no drawing is kept as it is and not used: a later version can refer to a stored symbol that way.
//! `openecraft_model::model::part_symbols` makes the copies and takes them into a project.

use crate::{Part, Shared};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What to do when a project has another drawing under the key of a copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Clash {
    /// The project keeps its symbol, the part is placed with that one.
    Keep,
    /// The project's symbol becomes the copy, wherever it is placed.
    Replace,
    /// The copy comes beside the project's symbol under a new key, which the part names from then on.
    Rename,
}

/// An entry of [`Part::symbols`] as the lists show it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Copied<'a> {
    pub key: &'a str,
    pub name: &'a str,
    /// Key and name of the project symbol it was copied from, and the day (YYYY-MM-DD).
    pub from_key: &'a str,
    pub from_name: &'a str,
    pub date: &'a str,
}

/// The key the functions name the copy by.
pub fn key(entry: &Value) -> Option<&str> {
    entry["symbol"]["key"].as_str()
}

/// The copies of the part in their order.
pub fn list(part: &Part) -> Vec<Copied<'_>> {
    let copied = |e| {
        let from = |field: &str| Value::as_str(&Value::get(e, "copied_from")?[field]);
        Some(Copied { key: key(e)?, name: e["symbol"]["name"].as_str().unwrap_or_default(), from_key: from("key").unwrap_or_default(), from_name: from("name").unwrap_or_default(), date: from("date").unwrap_or_default() })
    };
    part.symbols.iter().filter_map(|e| copied(e.as_ref())).collect()
}

impl Part {
    /// The copy with the key `key`.
    pub fn symbol_copy(&self, key: &str) -> Option<&Value> {
        self.symbols.iter().map(Shared::as_ref).find(|e| self::key(e) == Some(key))
    }

    /// The symbols the part itself names: those of its functions, its own one and that on installation plans.
    pub fn symbol_names(&self) -> impl Iterator<Item = &str> {
        self.functions.iter().map(|f| &f.symbol).chain([&self.symbol, &self.plan_symbol]).map(|s| s.trim()).filter(|s| !s.is_empty())
    }

    /// Adds the copies of `known` this part names and has none of.
    pub(crate) fn keep_symbol_copies(&mut self, known: &Part) {
        // A placed key can go on with values and a scale (`user:x?n=2@0.5`).
        let names = |part: &Part, key: &str| part.symbol_names().any(|s| s.strip_prefix(key).is_some_and(|rest| rest.is_empty() || rest.starts_with(['?', '@'])));
        for copy in &known.symbols {
            if key(copy).is_some_and(|k| self.symbol_copy(k).is_none() && names(self, k)) {
                self.symbols.push(copy.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests;
