//! Data of `crate::plugs` that the project file holds (see `docs/architecture.md`).


use crate::symbols::PinKind;
use serde::{Deserialize, Serialize};

/// Plug data beyond the placed pins.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PlugData {
    /// Pin designations in plug order; a pin not listed takes its place by designation
    /// (`model::manual_rank`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    /// The device id ([`crate::Project::device_id`]) of the counterpart plug, whose pins mate
    /// with the pins of the same designation (E-08-098); set on both plugs by
    /// `plugs::couple`. A rename of either plug keeps the coupling.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mate: Option<u64>,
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
