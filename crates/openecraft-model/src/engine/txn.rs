//! A transaction: a group of operations, the unit of undo.

use serde::{Deserialize, Serialize};

use super::op::Op;

/// Who works on the project; every client has its own undo and redo stacks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ClientId(pub u64);

/// The front end a transaction came from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    #[default]
    Editor,
    Cli,
    Mcp,
    Plugin,
    Import,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Txn {
    pub client: ClientId,
    pub origin: Origin,
    /// Name of the command that made it (empty for direct edits).
    pub command: String,
    /// Supplied by the caller: the core has no clock on wasm.
    pub time_ms: u64,
    pub ops: Vec<Op>,
}

impl Txn {
    pub fn new(client: ClientId, origin: Origin, command: &str, time_ms: u64, ops: Vec<Op>) -> Txn {
        Txn { client, origin, command: command.to_string(), time_ms, ops }
    }

    /// Takes this transaction back: the inverse ops in reverse order.
    pub fn inverse(&self) -> Txn {
        Txn { ops: self.ops.iter().rev().map(Op::inverse).collect(), ..self.clone() }
    }
}

#[cfg(test)]
mod tests;
