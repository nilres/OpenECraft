//! Data of `crate::plugs` that the project file holds (see `docs/architecture.md`).


use crate::symbols::PinKind;
use serde::{Deserialize, Serialize};

/// Plug data beyond the placed pins.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PlugData {
    /// Pin designations in plug order of an older file or clip: turned into the keys of the
    /// pins on load (`model::terminal_order::upgrade`), so empty in a project read.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[deprecated(note = "the order of a plug is on its pins (`SymbolInst::sort_key`, `plugs::move_pin`)")]
    pub order: Vec<String>,
}

/// A plug pin symbol as placed in the schematic.
#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    pub page: usize,
    pub sym: usize,
    pub id: u64,
    pub label: String,
    pub kind: PinKind,
}
