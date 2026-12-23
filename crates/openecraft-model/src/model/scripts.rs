//! Stored scripts (roadmap 2.44, `docs/architecture/automation.md#stored-scripts`): a library kind whose items are
//! sequences of registered commands. `openecraft-api` offers each as the command `script_<name>` and runs it as one
//! step; here is only their data.

use openecraft_base::params::Param;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The command of a script is its name after this.
pub const COMMAND_PREFIX: &str = "script_";

/// The key of an argument object that is an expression of the format language, not a literal: `{"=": "tag"}`.
pub const EXPRESSION: &str = "=";

/// The name of the element of a `for_each` in the expressions of its step, unless the step gives another.
pub const ELEMENT: &str = "item";

/// A sequence of commands with parameters of its own.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Script {
    /// snake_case; the command is `script_<name>`.
    pub name: String,
    /// What it does, the help of its command.
    pub help: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Param>,
    /// The changes of the project it runs after by itself; none: only when it is called.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on: Option<Trigger>,
    pub steps: Vec<Step>,
}

/// The changes a [`Script`] runs after, named as in the subscription of an event handler; empty for every change.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Trigger {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub areas: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<String>,
}

impl Script {
    /// The name of its command.
    pub fn command(&self) -> String {
        format!("{COMMAND_PREFIX}{}", self.name)
    }
}

/// One command of a [`Script`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Step {
    pub command: String,
    /// The arguments: literals, or expressions as [`EXPRESSION`] objects, also inside lists and objects.
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub args: Map<String, Value>,
    /// An expression; the step runs only when it is true. Empty: always. Asked for every element of `for_each`.
    #[serde(rename = "if", skip_serializing_if = "String::is_empty")]
    pub condition: String,
    /// The path of a list (of a parameter or an earlier result); the step runs once per element. Empty: once.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub for_each: String,
    /// What the expressions call the element; empty: [`ELEMENT`].
    #[serde(rename = "as", skip_serializing_if = "String::is_empty")]
    pub element: String,
    /// What later expressions call the answer of the step; with `for_each` the list of the answers. Empty: not kept.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub result: String,
}

impl Step {
    /// What the expressions of the step call the element of its `for_each`.
    pub fn element(&self) -> &str {
        if self.element.is_empty() { ELEMENT } else { &self.element }
    }
}

#[cfg(test)]
mod tests;
