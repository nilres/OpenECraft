//! Data of `crate::config` that the project file holds (see `docs/architecture.md`).


use crate::model::BTreeMap;
use serde::{Deserialize, Serialize};
use openecraft_i18n::tr_fmt;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Configuration {
    pub options: Vec<ConfigOption>,
    pub rules: Vec<Rule>,
}

/// Inserts a page macro when the condition holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Rule {
    #[serde(rename = "macro")]
    pub macro_name: String,
    /// Variant of the macro; empty: its first variant.
    pub variant: String,
    /// Placeholder values `KEY=value; KEY2=value` (may use `{OPTION}`).
    pub values: String,
    /// `OPTION=value`, `OPTION!=value`, `OPTION=a|b`, joined by `&`; empty: always.
    pub condition: String,
}

/// An option with its choices and the chosen value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ConfigOption {
    pub name: String,
    /// Allowed values; empty: any value.
    pub choices: Vec<String>,
    pub value: String,
}

impl Configuration {
    pub fn is_empty(&self) -> bool {
        self.options.is_empty() && self.rules.is_empty()
    }

    pub fn option(&self, name: &str) -> Option<&ConfigOption> {
        self.options.iter().find(|o| o.name == name)
    }

    /// Option values by name.
    pub fn values(&self) -> BTreeMap<String, String> {
        self.options.iter().map(|o| (o.name.clone(), o.value.clone())).collect()
    }

    /// Whether a condition holds for the chosen option values.
    pub fn holds(&self, condition: &str) -> Result<bool, String> {
        for clause in condition.split('&').map(str::trim).filter(|c| !c.is_empty()) {
            let (name, values, negated) = match clause.split_once("!=") {
                Some((n, v)) => (n, v, true),
                None => match clause.split_once('=') {
                    Some((n, v)) => (n, v, false),
                    None => return Err(tr_fmt!("Condition '{}' needs OPTION=value", clause)),
                },
            };
            // `A == b` is a typo of `A=b`, not a comparison with "= b".
            if name.trim().is_empty() || values.trim_start().starts_with('=') {
                return Err(tr_fmt!("Condition '{}' needs OPTION=value", clause));
            }
            let Some(o) = self.option(name.trim()) else { return Err(tr_fmt!("Unknown option {}", name.trim())) };
            let any = values.split('|').any(|v| v.trim() == o.value.trim());
            if any == negated {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
