//! The monitored parts of a project (roadmap F04.13): the parts it is meant to use, with their number, entered before or
//! while the schematic is drawn. How many are used is counted by `openecraft_analysis::monitored`.

use serde::{Deserialize, Serialize};

/// An entry of the list. A part can have several, one for each place it is meant for.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MonitoredPart {
    /// The part number.
    pub part: String,
    /// How many of the part the project may use for this entry.
    pub allowed: u32,
    /// The part of the plant it is meant for, e.g. `Conveyor 15`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub section: String,
    /// What it does there.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
}
